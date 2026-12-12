//! PVD 字段暂存文件的私有格式和生命周期。

use super::{MAX_DECODED_SERIES_BYTES, ProjectError, SeriesFramePayload, import};
use panta_mesh::{FieldAssociation, ScalarField};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const SERIES_VALUE_BUFFER_BYTES: usize = 16 * 1024;
// 已校验的场值为有限数，因此 NaN 位型可无损保留缺失值标记。
const MISSING_VALUE_BITS: u64 = 0x7ff8_0000_0000_0000;

#[derive(Clone, Copy)]
pub(super) struct SpilledFrame {
    pub(super) time_s: f64,
    offset: u64,
    length: u64,
}

/// 独占系统临时目录中的文件；文件描述符关闭后由 Drop 删除路径。
pub(super) struct SeriesSpill {
    pub(super) path: PathBuf,
    file: Option<File>,
}

impl SeriesSpill {
    pub(super) fn new() -> Result<Self, ProjectError> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir();
        for _ in 0..32 {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = directory.join(format!(
                "panta-pvd-series-{}-{id}.stage",
                std::process::id()
            ));
            let mut options = OpenOptions::new();
            options.read(true).write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(staging_error(error)),
            }
        }
        Err(ProjectError::Io(
            "could not allocate a unique PVD staging file".to_owned(),
        ))
    }

    pub(super) fn append(
        &mut self,
        time_s: f64,
        fields: &[ScalarField],
        skipped_arrays: &[String],
        cancelled: impl Fn() -> bool,
    ) -> Result<SpilledFrame, ProjectError> {
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| ProjectError::Io("PVD staging file is closed".to_owned()))?;
        let offset = file.stream_position().map_err(staging_error)?;
        let mut writer = file;
        write_count(&mut writer, fields.len())?;
        let mut value_bytes = Vec::with_capacity(SERIES_VALUE_BUFFER_BYTES);
        for field in fields {
            if cancelled() {
                return Err(import::import_cancelled());
            }
            writer
                .write_all(&[match field.association {
                    FieldAssociation::Point => 0,
                    FieldAssociation::Cell => 1,
                }])
                .map_err(staging_error)?;
            write_string(&mut writer, &field.name)?;
            write_string(&mut writer, &field.units)?;
            write_count(&mut writer, field.values.len())?;
            value_bytes.clear();
            for (index, value) in field.values.iter().enumerate() {
                if index % 4096 == 0 && cancelled() {
                    return Err(import::import_cancelled());
                }
                let bits = value.map_or(MISSING_VALUE_BITS, f64::to_bits);
                value_bytes.extend_from_slice(&bits.to_le_bytes());
                if value_bytes.len() == SERIES_VALUE_BUFFER_BYTES {
                    writer.write_all(&value_bytes).map_err(staging_error)?;
                    value_bytes.clear();
                }
            }
            if !value_bytes.is_empty() {
                writer.write_all(&value_bytes).map_err(staging_error)?;
            }
        }
        write_count(&mut writer, skipped_arrays.len())?;
        for name in skipped_arrays {
            if cancelled() {
                return Err(import::import_cancelled());
            }
            write_string(&mut writer, name)?;
        }
        writer.flush().map_err(staging_error)?;
        let end = writer.stream_position().map_err(staging_error)?;
        Ok(SpilledFrame {
            time_s,
            offset,
            length: end - offset,
        })
    }

    pub(super) fn read(
        &mut self,
        frame: SpilledFrame,
        mut check_cancel: impl FnMut() -> Result<(), ProjectError>,
    ) -> Result<SeriesFramePayload, ProjectError> {
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| ProjectError::Io("PVD staging file is closed".to_owned()))?;
        file.seek(SeekFrom::Start(frame.offset))
            .map_err(staging_error)?;
        let mut limited = (&mut *file).take(frame.length);
        let field_count = read_count(&mut limited)?;
        let max_field_count = (MAX_DECODED_SERIES_BYTES / size_of::<ScalarField>())
            .min((limited.limit() / 25) as usize);
        if field_count > max_field_count {
            return Err(invalid_spill());
        }
        let mut fields = Vec::new();
        fields
            .try_reserve_exact(field_count)
            .map_err(staging_error)?;
        let mut value_bytes = vec![0_u8; SERIES_VALUE_BUFFER_BYTES];
        for _ in 0..field_count {
            check_cancel()?;
            let mut association = [0_u8; 1];
            limited
                .read_exact(&mut association)
                .map_err(staging_error)?;
            let association = match association[0] {
                0 => FieldAssociation::Point,
                1 => FieldAssociation::Cell,
                _ => return Err(invalid_spill()),
            };
            let max_string_length = limited.limit() as usize;
            let name = read_string(&mut limited, max_string_length)?;
            let max_string_length = limited.limit() as usize;
            let units = read_string(&mut limited, max_string_length)?;
            let value_count = read_count(&mut limited)?;
            let max_value_count = (MAX_DECODED_SERIES_BYTES / size_of::<Option<f64>>())
                .min((limited.limit() / size_of::<f64>() as u64) as usize);
            if value_count > max_value_count {
                return Err(invalid_spill());
            }
            let mut values = Vec::new();
            values
                .try_reserve_exact(value_count)
                .map_err(staging_error)?;
            let mut remaining = value_count;
            while remaining > 0 {
                check_cancel()?;
                let count = remaining.min(SERIES_VALUE_BUFFER_BYTES / size_of::<f64>());
                let bytes = &mut value_bytes[..count * size_of::<f64>()];
                limited.read_exact(bytes).map_err(staging_error)?;
                let (values_bytes, remainder) = bytes.as_chunks::<8>();
                if !remainder.is_empty() {
                    return Err(invalid_spill());
                }
                for bytes in values_bytes {
                    let bits = u64::from_le_bytes(*bytes);
                    if bits == MISSING_VALUE_BITS {
                        values.push(None);
                    } else {
                        let value = f64::from_bits(bits);
                        if !value.is_finite() {
                            return Err(invalid_spill());
                        }
                        values.push(Some(value));
                    }
                }
                remaining -= count;
            }
            fields.push(ScalarField {
                association,
                name,
                units,
                values,
            });
        }
        let skipped_count = read_count(&mut limited)?;
        let max_skipped_count =
            (MAX_DECODED_SERIES_BYTES / size_of::<String>()).min((limited.limit() / 8) as usize);
        if skipped_count > max_skipped_count {
            return Err(invalid_spill());
        }
        let mut skipped_arrays = Vec::new();
        skipped_arrays
            .try_reserve_exact(skipped_count)
            .map_err(staging_error)?;
        for _ in 0..skipped_count {
            check_cancel()?;
            let max_string_length = limited.limit() as usize;
            skipped_arrays.push(read_string(&mut limited, max_string_length)?);
        }
        if limited.limit() != 0 {
            return Err(invalid_spill());
        }
        Ok(SeriesFramePayload {
            time_s: frame.time_s,
            fields,
            skipped_arrays,
        })
    }
}

impl Drop for SeriesSpill {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}

fn write_count(writer: &mut impl Write, count: usize) -> Result<(), ProjectError> {
    let count = u64::try_from(count)
        .map_err(|_| ProjectError::Io("PVD staging data is too large".to_owned()))?;
    writer
        .write_all(&count.to_le_bytes())
        .map_err(staging_error)
}

fn read_count(reader: &mut impl Read) -> Result<usize, ProjectError> {
    let mut bytes = [0_u8; 8];
    reader.read_exact(&mut bytes).map_err(staging_error)?;
    usize::try_from(u64::from_le_bytes(bytes)).map_err(|_| invalid_spill())
}

fn write_string(writer: &mut impl Write, value: &str) -> Result<(), ProjectError> {
    write_count(writer, value.len())?;
    writer.write_all(value.as_bytes()).map_err(staging_error)
}

fn read_string(reader: &mut impl Read, max_length: usize) -> Result<String, ProjectError> {
    let length = read_count(reader)?;
    if length > max_length.min(MAX_DECODED_SERIES_BYTES) {
        return Err(invalid_spill());
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).map_err(staging_error)?;
    bytes.resize(length, 0);
    reader.read_exact(&mut bytes).map_err(staging_error)?;
    String::from_utf8(bytes).map_err(|_| invalid_spill())
}

fn staging_error(error: impl std::fmt::Display) -> ProjectError {
    ProjectError::Io(error.to_string())
}

pub(super) fn invalid_spill() -> ProjectError {
    ProjectError::Io("invalid PVD staging data".to_owned())
}
