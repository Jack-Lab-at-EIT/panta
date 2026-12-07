//! 逐帧转换归档 VTU，最后发布引用完整帧目录的 PVD 索引。

use super::{
    Cancellable, ExportDestination, OutputStamp, ProjectError, check_cancelled, invalid, io_error,
    output_stamp,
};
use crate::solver::{FillHistoryRun, FillStage, ResultFrame};
use panta_file_exchange::export::{self, NativeEncoder, Output, PvdFrame, write_pvd_index};
use panta_file_exchange::import::read_source_checked;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct FillSeries(Vec<ArchivedFrame>);

struct ArchivedFrame {
    source: ResultFrame,
    stamp: OutputStamp,
}

impl FillSeries {
    pub(super) fn is_exportable(run: &FillHistoryRun) -> bool {
        let frames = &run.update.frames;
        matches!(
            run.update.stage,
            FillStage::Completed | FillStage::CompletedWithWarnings
        ) && frames.first().is_some_and(|frame| frame.time_s.is_finite())
            && frames
                .windows(2)
                .all(|pair| pair[1].time_s.is_finite() && pair[1].time_s > pair[0].time_s)
    }

    pub(super) fn capture(
        run: FillHistoryRun,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, ProjectError> {
        if let Some(reason) = run.unavailable_reason {
            return Err(invalid(&reason));
        }
        if !Self::is_exportable(&run) {
            return Err(invalid(
                "PVD requires a completed Fill job with strictly increasing finite frame times.",
            ));
        }
        let frames = run
            .update
            .frames
            .into_iter()
            .map(|source| {
                check_cancelled(cancelled)?;
                let stamp = output_stamp(&source.path)
                    .ok()
                    .flatten()
                    .ok_or_else(|| missing_frame(&source.path))?;
                Ok(ArchivedFrame { source, stamp })
            })
            .collect::<Result<_, ProjectError>>()?;
        Ok(Self(frames))
    }

    pub(super) fn publish(
        &self,
        destination: &ExportDestination,
        revision: u64,
        encoder: &impl NativeEncoder,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        let parent = destination
            .path
            .parent()
            .ok_or_else(|| invalid("Choose an export directory."))?;
        let mut directory = FrameDirectory::reserve(parent).map_err(io_error)?;
        let mut frames = Vec::with_capacity(self.0.len());
        for (index, frame) in self.0.iter().enumerate() {
            check_cancelled(cancelled)?;
            let bytes = frame.read(cancelled)?;
            let name = format!("frame-{:06}.vtu", index + 1);
            let path = directory.path.join(&name);
            let output = Output::FillFrame {
                source: &bytes,
                time_s: frame.source.time_s,
                mesh_revision: revision,
            };
            write_frame(&path, output, encoder, cancelled)
                .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
            frames.push(PvdFrame {
                time_s: frame.source.time_s,
                file: format!("{}/{name}", directory.name),
            });
        }
        destination.publish(|writer| write_pvd_index(writer, &frames), cancelled)?;
        directory.published = true;
        Ok(())
    }
}

impl ArchivedFrame {
    fn read(&self, cancelled: &impl Fn() -> bool) -> Result<Vec<u8>, ProjectError> {
        let path = &self.source.path;
        self.check_stamp()?;
        let snapshot = read_source_checked(path, cancelled);
        check_cancelled(cancelled)?;
        let bytes = snapshot
            .map_err(|error| ProjectError::Io(error.to_string()))?
            .bytes;
        self.check_stamp()?;
        Ok(bytes)
    }

    fn check_stamp(&self) -> Result<(), ProjectError> {
        if output_stamp(&self.source.path).ok().flatten().as_ref() == Some(&self.stamp) {
            Ok(())
        } else {
            Err(missing_frame(&self.source.path))
        }
    }
}

fn missing_frame(path: &Path) -> ProjectError {
    invalid(&format!(
        "The archived Fill frame is missing or changed: {}",
        path.display()
    ))
}

fn write_frame(
    path: &Path,
    output: Output<'_>,
    encoder: &impl NativeEncoder,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    let file = fs::File::create_new(path)?;
    let mut writer = Cancellable {
        writer: BufWriter::new(&file),
        cancelled,
    };
    export::write(&mut writer, output, encoder)?;
    writer.flush()?;
    file.sync_all()
}

struct FrameDirectory {
    name: String,
    path: PathBuf,
    published: bool,
}

impl FrameDirectory {
    fn reserve(parent: &Path) -> io::Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let process = std::process::id();
        for attempt in 0..32 {
            let name = format!("panta-frames-{process}-{stamp}-{attempt}");
            let path = parent.join(&name);
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        name,
                        path,
                        published: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Cannot reserve a Fill export frame directory.",
        ))
    }
}

impl Drop for FrameDirectory {
    fn drop(&mut self) {
        // 已发布的索引可能仍由外部查看器持有，不能删除它引用的帧。
        if !self.published {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
