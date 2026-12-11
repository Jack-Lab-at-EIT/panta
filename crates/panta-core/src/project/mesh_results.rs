//! 索引网格所附的标量结果资产。目录绑定网格修订，数值块独立校验。

use super::mesh_assets::{self, MeshAssetPublication};
use super::model::MeshAssetRef;
use super::{ProjectError, resolve_asset_path};
use panta_mesh::{FieldAssociation, IndexedRemeshCapability, ScalarField};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PNTRES\0\0";
const VERSION: u32 = 2;
const HEADER_SIZE: usize = 16;
const MAX_DIRECTORY_BYTES: usize = 16 * 1024 * 1024;
const TUPLE_BYTES: usize = size_of::<f64>();
const BUFFER_BYTES: usize = 16 * 1024;
const MISSING_VALUE: u64 = 0x7ff8_0000_0000_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshResultField {
    pub name: String,
    pub units: String,
    pub association: FieldAssociation,
}

impl From<&ScalarField> for MeshResultField {
    fn from(field: &ScalarField) -> Self {
        Self {
            name: field.name.clone(),
            units: field.units.clone(),
            association: field.association,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct IndexedImport {
    pub(super) results: Option<ResultRef>,
    pub(super) fields: Vec<MeshResultField>,
    pub(super) coordinate_scale_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) remesh: Option<IndexedRemeshCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) series: Option<Vec<SeriesResultFrame>>,
}

impl IndexedImport {
    pub(super) fn validate(&self, root: &Path) -> Result<(), ProjectError> {
        if let Some(series) = &self.series {
            if self.results.is_some()
                || !self.fields.is_empty()
                || series.is_empty()
                || series.len() > super::series_import::MAX_PVD_FRAMES
                || series.iter().any(|frame| !frame.time_s.is_finite())
                || series
                    .windows(2)
                    .any(|pair| pair[0].time_s >= pair[1].time_s)
            {
                return Err(invalid("invalid indexed mesh result series"));
            }
            for frame in series {
                frame.results.validate(root)?;
            }
        } else if let Some(results) = &self.results {
            results.validate(root)?;
        } else if !self.fields.is_empty() {
            return Err(invalid("mesh fields have no result asset"));
        }
        if !self.coordinate_scale_mm.is_finite() || self.coordinate_scale_mm <= 0.0 {
            return Err(invalid("invalid indexed mesh source units"));
        }
        Ok(())
    }

    pub(super) fn frame(&self, index: usize) -> Result<IndexedResultFrame<'_>, ProjectError> {
        match &self.series {
            Some(series) => {
                let frame = series
                    .get(index)
                    .ok_or_else(|| invalid("unknown indexed mesh result frame"))?;
                Ok(IndexedResultFrame {
                    results: Some(&frame.results),
                    fields: &frame.fields,
                    time: Some(frame.time_s),
                })
            }
            None if index == 0 => Ok(IndexedResultFrame {
                results: self.results.as_ref(),
                fields: &self.fields,
                time: None,
            }),
            None => Err(invalid("unknown indexed mesh result frame")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeriesResultFrame {
    pub(super) time_s: f64,
    pub(super) results: ResultRef,
    pub(super) fields: Vec<MeshResultField>,
}

pub(super) struct IndexedResultFrame<'a> {
    pub(super) results: Option<&'a ResultRef>,
    pub(super) fields: &'a [MeshResultField],
    pub(super) time: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResultRef {
    pub(super) relative_path: String,
    digest: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Directory {
    mesh: String,
    revision: u64,
    mesh_digest: String,
    fields: Vec<FieldEntry>,
    skipped_arrays: Vec<String>,
    time: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldEntry {
    field: MeshResultField,
    count: u64,
    digest: String,
}

struct LocatedField {
    entry: FieldEntry,
    offset: u64,
    length: u64,
}

/// 保持同一只读文件句柄，避免目录与数值来自不同的文件实例。
pub(super) struct ResultReader {
    file: File,
    path: PathBuf,
    fields: Vec<LocatedField>,
    pub(super) skipped_arrays: Vec<String>,
    pub(super) time: Option<f64>,
}

/// 在工程写租约内先发布结果文件，清单提交前失败时由发布对象回滚。
pub(super) fn publish(
    root: &Path,
    mesh: &MeshAssetRef,
    fields: &[ScalarField],
    skipped_arrays: &[String],
    time: Option<f64>,
) -> Result<(ResultRef, MeshAssetPublication), ProjectError> {
    let entries = fields
        .iter()
        .map(|field| {
            let mut hash = Sha256::new();
            visit_encoded_values(&field.values, |bytes| {
                hash.update(bytes);
                Ok(())
            })?;
            Ok(FieldEntry {
                field: MeshResultField::from(field),
                count: field.values.len() as u64,
                digest: panta_mesh::format_asset_digest(hash.finalize().as_ref()),
            })
        })
        .collect::<io::Result<_>>()
        .map_err(write_error)?;
    let directory = serde_json::to_vec(&Directory {
        mesh: mesh.id.clone(),
        revision: mesh.revision,
        mesh_digest: mesh.digest.clone(),
        fields: entries,
        skipped_arrays: skipped_arrays.to_vec(),
        time,
    })
    .map_err(write_error)?;
    if directory.len() > MAX_DIRECTORY_BYTES || time.is_some_and(|value| !value.is_finite()) {
        return Err(write_error("invalid mesh result directory size or time"));
    }
    let mut header = [0; HEADER_SIZE];
    header[..8].copy_from_slice(MAGIC);
    header[8..12].copy_from_slice(&VERSION.to_le_bytes());
    header[12..16].copy_from_slice(&(directory.len() as u32).to_le_bytes());
    let digest = directory_digest(&header, &directory);
    let reference = ResultRef {
        relative_path: format!("assets/results/{}-{}.presult", mesh.id, &digest[7..]),
        digest,
    };
    let path = reference.resolve(root)?;
    let receipt_digest = if path.try_exists().map_err(write_error)? {
        // 崩溃残留只有在所有字段都和本次写入一致时才可复用。
        let expected: Vec<_> = fields.iter().map(MeshResultField::from).collect();
        let mut existing = reference.open(root, mesh, &expected).map_err(write_error)?;
        for field in &existing.fields {
            visit_field_bytes(&mut existing.file, field, &existing.path, |_| Ok(()))
                .map_err(write_error)?;
        }
        None
    } else {
        let parent = path
            .parent()
            .ok_or_else(|| write_error("mesh result has no asset directory"))?;
        fs::create_dir_all(parent).map_err(write_error)?;
        let mut receipt_hash = Sha256::new();
        receipt_hash.update(header);
        receipt_hash.update(&directory);
        mesh_assets::publish_new_file(
            &path,
            |writer| {
                writer.write_all(&header)?;
                writer.write_all(&directory)?;
                for field in fields {
                    visit_encoded_values(&field.values, |bytes| {
                        writer.write_all(bytes)?;
                        receipt_hash.update(bytes);
                        Ok(())
                    })?;
                }
                Ok(())
            },
            || Ok(()),
        )
        .map_err(write_error)?;
        Some(panta_mesh::format_asset_digest(
            receipt_hash.finalize().as_ref(),
        ))
    };
    Ok((
        reference,
        MeshAssetPublication {
            path,
            created: receipt_digest.is_some(),
            receipt_digest,
            committed: false,
        },
    ))
}

impl ResultRef {
    pub(super) fn validate(&self, root: &Path) -> Result<(), ProjectError> {
        self.resolve(root).map(|_| ())
    }

    fn resolve(&self, root: &Path) -> Result<PathBuf, ProjectError> {
        if !super::model::is_sha256_digest(&self.digest)
            || Path::new(&self.relative_path)
                .extension()
                .is_none_or(|value| value != "presult")
        {
            return Err(invalid("invalid mesh result reference"));
        }
        resolve_asset_path(root, &self.relative_path)
    }

    /// 校验目录、网格绑定及文件范围，字段数据延迟到选中时校验。
    pub(super) fn open(
        &self,
        root: &Path,
        mesh: &MeshAssetRef,
        expected_fields: &[MeshResultField],
    ) -> Result<ResultReader, ProjectError> {
        let path = self.resolve(root)?;
        let mut file = File::open(&path).map_err(|error| read_error(&path, error))?;
        let metadata = file.metadata().map_err(|error| read_error(&path, error))?;
        if !metadata.is_file() || metadata.len() < HEADER_SIZE as u64 {
            return Err(invalid("invalid mesh result file length"));
        }
        let mut header = [0; HEADER_SIZE];
        file.read_exact(&mut header)
            .map_err(|error| read_error(&path, error))?;
        if &header[..8] != MAGIC || header[8..12] != VERSION.to_le_bytes() {
            return Err(invalid("unsupported mesh result format or version"));
        }
        let directory_len =
            u32::from_le_bytes([header[12], header[13], header[14], header[15]]) as usize;
        let mut offset = HEADER_SIZE as u64 + directory_len as u64;
        if directory_len == 0 || directory_len > MAX_DIRECTORY_BYTES || offset > metadata.len() {
            return Err(invalid("invalid mesh result directory length"));
        }
        let mut bytes = vec![0; directory_len];
        file.read_exact(&mut bytes)
            .map_err(|error| read_error(&path, error))?;
        if directory_digest(&header, &bytes) != self.digest {
            return Err(invalid(
                "mesh result directory digest does not match the manifest",
            ));
        }
        let directory: Directory = serde_json::from_slice(&bytes)
            .map_err(|error| invalid(format!("invalid mesh result directory: {error}")))?;
        if directory.mesh != mesh.id
            || directory.revision != mesh.revision
            || directory.mesh_digest != mesh.digest
            || !directory
                .fields
                .iter()
                .map(|entry| &entry.field)
                .eq(expected_fields)
            || directory.time.is_some_and(|value| !value.is_finite())
        {
            return Err(invalid(
                "mesh result is bound to a different mesh or field catalog",
            ));
        }
        let mut fields = Vec::with_capacity(directory.fields.len());
        for entry in directory.fields {
            if !super::model::is_sha256_digest(&entry.digest) {
                return Err(invalid("invalid mesh result field digest"));
            }
            let length = entry
                .count
                .checked_mul(TUPLE_BYTES as u64)
                .ok_or_else(|| invalid("invalid mesh result field length"))?;
            let end = offset
                .checked_add(length)
                .filter(|&end| end <= metadata.len())
                .ok_or_else(|| invalid("mesh result field exceeds the file length"))?;
            fields.push(LocatedField {
                entry,
                offset,
                length,
            });
            offset = end;
        }
        if offset != metadata.len() {
            return Err(invalid("unexpected bytes after the mesh result fields"));
        }
        Ok(ResultReader {
            file,
            path,
            fields,
            skipped_arrays: directory.skipped_arrays,
            time: directory.time,
        })
    }
}

impl IndexedResultFrame<'_> {
    pub(super) fn open(
        &self,
        root: &Path,
        mesh: &MeshAssetRef,
    ) -> Result<ResultReader, ProjectError> {
        let reader = self
            .results
            .ok_or_else(|| invalid("no indexed mesh results"))?
            .open(root, mesh, self.fields)?;
        if self.time.is_some() && self.time != reader.time {
            return Err(invalid("mesh result time does not match the manifest"));
        }
        Ok(reader)
    }
}

impl ResultReader {
    /// 数组长度由网格的节点数或单元数约束。单次读取只加载目标字段。
    pub(super) fn read_field(
        &mut self,
        index: usize,
        expected_count: usize,
    ) -> Result<ScalarField, ProjectError> {
        let (field, values) =
            self.read_field_values(index, expected_count, std::convert::identity)?;
        Ok(ScalarField {
            association: field.association,
            name: field.name.clone(),
            units: field.units.clone(),
            values,
        })
    }

    /// 显示不需要保留字段元数据，直接将缺失值解码为 NaN。
    pub(super) fn read_display_field(
        &mut self,
        index: usize,
        expected_count: usize,
    ) -> Result<Vec<f64>, ProjectError> {
        let (field, values) =
            self.read_field_values(index, expected_count, |value| value.unwrap_or(f64::NAN))?;
        if field.name.is_empty() {
            return Err(invalid("Invalid mesh scalar field "));
        }
        Ok(values)
    }

    fn read_field_values<T>(
        &mut self,
        index: usize,
        expected_count: usize,
        mut convert: impl FnMut(Option<f64>) -> T,
    ) -> Result<(&MeshResultField, Vec<T>), ProjectError> {
        let field = self
            .fields
            .get(index)
            .ok_or_else(|| invalid("unknown mesh scalar field"))?;
        if field.entry.count != expected_count as u64 {
            return Err(invalid(format!(
                "mesh result field {} has the wrong tuple count",
                field.entry.field.name
            )));
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(expected_count)
            .map_err(|error| invalid(format!("cannot allocate mesh result field: {error}")))?;
        visit_field_bytes(&mut self.file, field, &self.path, |bytes| {
            for tuple in bytes.as_chunks::<TUPLE_BYTES>().0 {
                let bits = u64::from_le_bytes(*tuple);
                let value = f64::from_bits(bits);
                let decoded = match bits {
                    MISSING_VALUE => None,
                    _ if value.is_finite() => Some(value),
                    _ => return Err(invalid("invalid mesh result field value")),
                };
                values.push(convert(decoded));
            }
            Ok(())
        })?;
        Ok((&field.entry.field, values))
    }
}

fn directory_digest(header: &[u8; HEADER_SIZE], directory: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(header);
    hash.update(directory);
    panta_mesh::format_asset_digest(hash.finalize().as_ref())
}

fn visit_encoded_values(
    values: &[Option<f64>],
    mut consume: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut buffer = [0; BUFFER_BYTES];
    for chunk in values.chunks(BUFFER_BYTES / TUPLE_BYTES) {
        for (value, bytes) in chunk.iter().zip(buffer.as_chunks_mut::<TUPLE_BYTES>().0) {
            let bits = match value {
                None => MISSING_VALUE,
                Some(value) if value.is_finite() => value.to_bits(),
                Some(_) => return Err(io::Error::other("invalid mesh result field value")),
            };
            bytes.copy_from_slice(&bits.to_le_bytes());
        }
        consume(&buffer[..chunk.len() * TUPLE_BYTES])?;
    }
    Ok(())
}

fn visit_field_bytes(
    file: &mut File,
    field: &LocatedField,
    path: &Path,
    mut consume: impl FnMut(&[u8]) -> Result<(), ProjectError>,
) -> Result<(), ProjectError> {
    file.seek(SeekFrom::Start(field.offset))
        .map_err(|error| read_error(path, error))?;
    let mut hash = Sha256::new();
    let mut remaining = field.length;
    let mut buffer = [0; BUFFER_BYTES];
    while remaining != 0 {
        let length = remaining.min(BUFFER_BYTES as u64) as usize;
        file.read_exact(&mut buffer[..length])
            .map_err(|error| read_error(path, error))?;
        let bytes = &buffer[..length];
        hash.update(bytes);
        consume(bytes)?;
        remaining -= length as u64;
    }
    if panta_mesh::format_asset_digest(hash.finalize().as_ref()) != field.entry.digest {
        return Err(invalid(format!(
            "mesh result field {} digest does not match the directory",
            field.entry.field.name
        )));
    }
    Ok(())
}

fn read_error(path: &Path, error: io::Error) -> ProjectError {
    ProjectError::Io(format!("{}: {error}", path.display()))
}

fn write_error(error: impl std::fmt::Display) -> ProjectError {
    ProjectError::ImportAssetWriteFailed(error.to_string())
}

fn invalid(detail: impl Into<String>) -> ProjectError {
    ProjectError::ManifestInvalid(detail.into())
}

#[cfg(test)]
mod tests;
