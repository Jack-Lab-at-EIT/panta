//! 工程导出选择、转换输入和取消信号的 CXX 投影。

use crate::{bridge, step_mesh::mesh_cli_open_project};
use panta_core::project::{self, ExportKind, MAX_VTU_SOURCE_BYTES, NativeEncoder, ProjectError};
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct ExportDestination(project::ExportDestination);
pub(super) struct ExportCancellation(AtomicBool);

pub(super) fn vtu_source_byte_limit() -> u64 {
    MAX_VTU_SOURCE_BYTES
}

pub(super) fn export_cancellation_new() -> Box<ExportCancellation> {
    Box::new(ExportCancellation(AtomicBool::new(false)))
}

pub(super) fn export_cancel(token: &ExportCancellation) {
    token.0.store(true, Ordering::Release);
}

pub(super) fn export_is_cancelled(token: &ExportCancellation) -> bool {
    token.0.load(Ordering::Acquire)
}

pub(super) fn export_catalog(
    path: &str,
    results: bool,
) -> Result<Vec<bridge::ExportChoice>, ProjectError> {
    let service = mesh_cli_open_project(path)?;
    Ok(service
        .service
        .export_choices(results)?
        .into_iter()
        .map(|row| {
            let extensions = row
                .extensions()
                .iter()
                .map(|extension| (*extension).to_owned())
                .collect();
            bridge::ExportChoice {
                selection: bridge::ExportSelection {
                    kind: match row.kind {
                        ExportKind::Geometry => bridge::ExportKind::Geometry,
                        ExportKind::Surface => bridge::ExportKind::Surface,
                        ExportKind::Volume => bridge::ExportKind::Volume,
                        ExportKind::Grid => bridge::ExportKind::Grid,
                        ExportKind::ImportedResult => bridge::ExportKind::ImportedResult,
                        ExportKind::FillFrame => bridge::ExportKind::FillFrame,
                    },
                    part: row.part,
                    key: row.key,
                    frame: 0,
                },
                extensions,
                part_name: row.part_name,
                revision: row.revision,
                analysis: row.analysis,
                started_ms: row.started_ms,
                times: row.times,
            }
        })
        .collect())
}

fn export_kind(kind: bridge::ExportKind) -> Result<ExportKind, ProjectError> {
    Ok(match kind {
        bridge::ExportKind::Geometry => ExportKind::Geometry,
        bridge::ExportKind::Surface => ExportKind::Surface,
        bridge::ExportKind::Volume => ExportKind::Volume,
        bridge::ExportKind::Grid => ExportKind::Grid,
        bridge::ExportKind::ImportedResult => ExportKind::ImportedResult,
        bridge::ExportKind::FillFrame => ExportKind::FillFrame,
        _ => {
            return Err(ProjectError::CommandInvalid(
                "Unknown export asset kind.".to_owned(),
            ));
        }
    })
}

pub(super) fn export_destination(
    project_path: &str,
    kind: bridge::ExportKind,
    path: &str,
) -> Result<Box<ExportDestination>, ProjectError> {
    project::ExportDestination::capture(
        Path::new(project_path),
        export_kind(kind)?,
        Path::new(path),
    )
    .map(|target| Box::new(ExportDestination(target)))
}

#[expect(clippy::boxed_local, reason = "CXX 移交已确认的目标快照")]
pub(super) fn export_prepare(
    project_path: &str,
    selection: &bridge::ExportSelection,
    target: Box<ExportDestination>,
    overwrite: bool,
    token: &ExportCancellation,
) -> Result<project::ExportJob, ProjectError> {
    let service = mesh_cli_open_project(project_path)?;
    service.service.prepare_export(
        project::ExportSelection {
            kind: export_kind(selection.kind)?,
            part: &selection.part,
            key: &selection.key,
            frame: selection.frame,
        },
        target.0,
        overwrite,
        || export_is_cancelled(token),
    )
}

struct Encoded(cxx::UniquePtr<cxx::CxxString>);
struct NativeBackend<'a>(&'a bridge::FileExchangeBackend);

impl AsRef<[u8]> for Encoded {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref().map_or(&[], cxx::CxxString::as_bytes)
    }
}

impl NativeEncoder for NativeBackend<'_> {
    type Encoded = Encoded;

    fn encode_step(&self, brep: &[u8]) -> io::Result<Encoded> {
        self.0
            .encode_step(brep)
            .map(Encoded)
            .map_err(io::Error::other)
    }

    fn encode_fill_vtu(&self, source: &[u8], time_s: f64, revision: u64) -> io::Result<Encoded> {
        self.0
            .encode_fill_vtu(source, time_s, revision)
            .map(Encoded)
            .map_err(io::Error::other)
    }
}

pub(super) fn export_file(
    project_path: &str,
    selection: &bridge::ExportSelection,
    target: Box<ExportDestination>,
    overwrite: bool,
    token: &ExportCancellation,
    backend: &bridge::FileExchangeBackend,
) -> Result<(), ProjectError> {
    export_prepare(project_path, selection, target, overwrite, token)?
        .publish(&NativeBackend(backend), || export_is_cancelled(token))
}
