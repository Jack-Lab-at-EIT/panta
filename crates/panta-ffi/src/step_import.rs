//! STEP 文件快照和工程导入的 CXX 参数转换。

use crate::{ProjectService, bridge};
use panta_core::project::{self, ProjectError};
use std::path::Path;

pub struct NativeImportScope(project::NativeImportScope);
pub struct NativeImportCancellation(project::NativeImportCancellation);
pub struct NativeImportSource(pub(super) project::NativeImportSource);
pub struct PreparedStepImport(project::PreparedStepImport);

pub(super) fn native_import_cancellation(
    scope: &NativeImportScope,
) -> Box<NativeImportCancellation> {
    Box::new(NativeImportCancellation(scope.0.cancellation()))
}

pub(super) fn native_import_cancel(cancellation: &NativeImportCancellation) {
    cancellation.0.cancel();
}

pub(super) fn native_import_is_cancelled(cancellation: &NativeImportCancellation) -> bool {
    cancellation.0.is_cancelled()
}

pub(super) fn native_import_scope(
    service: &ProjectService,
) -> Result<Box<NativeImportScope>, ProjectError> {
    service
        .service
        .native_import_scope()
        .map(|scope| Box::new(NativeImportScope(scope)))
}

#[expect(clippy::boxed_local, reason = "CXX opaque 预览范围由调用方独占移交")]
pub(super) fn native_import_source(
    scope: Box<NativeImportScope>,
    filename: &str,
) -> Result<Box<NativeImportSource>, ProjectError> {
    project::NativeImportSource::read(scope.0, Path::new(filename))
        .map(|source| Box::new(NativeImportSource(source)))
}

pub(super) fn native_import_bytes(source: &NativeImportSource) -> &[u8] {
    source.0.bytes()
}

#[expect(clippy::boxed_local, reason = "CXX opaque 来源快照由调用方独占移交")]
pub(super) fn step_import_prepare(
    source: Box<NativeImportSource>,
    input: bridge::StepImportData,
) -> Result<Box<PreparedStepImport>, ProjectError> {
    let (triangles, remainder) = input.coordinates.as_chunks::<9>();
    if !remainder.is_empty() || input.coordinates.iter().any(|value| !value.is_finite()) {
        return Err(ProjectError::ImportParseFailed(
            "invalid STEP triangle buffer".to_owned(),
        ));
    }
    let mut surface = panta_mesh::SurfaceMesh {
        triangles: Vec::new(),
    };
    surface
        .triangles
        .try_reserve_exact(triangles.len())
        .map_err(|error| ProjectError::ImportParseFailed(error.to_string()))?;
    surface.triangles.extend(triangles.iter().map(|triangle| {
        [
            [triangle[0], triangle[1], triangle[2]],
            [triangle[3], triangle[4], triangle[5]],
            [triangle[6], triangle[7], triangle[8]],
        ]
    }));
    source
        .0
        .prepare(project::StepImportInput {
            mesh: surface,
            brep: input.brep,
            embedded_triangle_count: input.embedded_triangle_count,
            can_mesh_solid: input.can_mesh_solid,
            source_units: input.source_units,
        })
        .map(|preview| Box::new(PreparedStepImport(preview)))
}

pub(super) fn step_import_preview(preview: &PreparedStepImport) -> bridge::StepImportPreview {
    let summary =
        project::StlImportPreview::from_summary(preview.0.name().to_owned(), *preview.0.summary());
    bridge::StepImportPreview {
        surface: crate::stl_import_preview(summary),
        has_brep: preview.0.has_brep(),
        has_embedded_mesh: preview.0.has_embedded_mesh(),
        source_units: preview.0.source_units().to_owned(),
    }
}

pub(super) fn project_service_begin_step_import(
    service: &mut ProjectService,
    preview: Box<PreparedStepImport>,
    show_import_log: bool,
) -> bridge::StlPreviewRequestResult {
    service
        .service
        .begin_step_import(preview.0, show_import_log)
        .into()
}
