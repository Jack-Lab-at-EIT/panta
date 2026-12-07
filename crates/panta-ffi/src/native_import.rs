//! 原生格式的来源快照、解码分派和工程导入的 CXX 适配。

use crate::indexed_import::{
    PreparedIndexedImport, indexed_import_preview, project_service_begin_indexed_import,
    pvd_import_prepare, xml_grid_import_prepare,
};
use crate::{ProjectService, bridge};
use panta_core::project::{self, ImportFormat, ProjectError};
use std::path::Path;

pub struct NativeImportScope(Result<project::NativeImportScope, ProjectError>);
pub struct NativeImportCancellation(Option<project::NativeImportCancellation>);
pub struct NativeImportSource(pub(super) project::NativeImportSource);
pub struct PreparedGeometryImport(project::PreparedGeometryImport);

pub enum NativeImportPreview {
    Geometry(Box<PreparedGeometryImport>),
    Indexed(Box<PreparedIndexedImport>),
    Failed(ProjectError),
}

pub(super) fn file_import_format(filename: &str) -> bridge::FileImportFormat {
    match ImportFormat::detect(Path::new(filename)) {
        Ok(ImportFormat::Stl) => bridge::FileImportFormat::Stl,
        Ok(ImportFormat::Step | ImportFormat::Iges) => bridge::FileImportFormat::Geometry,
        Ok(ImportFormat::Vtu | ImportFormat::Vtp | ImportFormat::Vtk | ImportFormat::Pvd) => {
            bridge::FileImportFormat::IndexedGrid
        }
        Err(_) => bridge::FileImportFormat::Unsupported,
    }
}

pub(super) fn native_import_prepare(
    scope: Box<NativeImportScope>,
    filename: &str,
    backend: &bridge::FileExchangeBackend,
) -> Box<NativeImportPreview> {
    Box::new(prepare(scope, filename, backend).unwrap_or_else(NativeImportPreview::Failed))
}

fn prepare(
    scope: Box<NativeImportScope>,
    filename: &str,
    backend: &bridge::FileExchangeBackend,
) -> Result<NativeImportPreview, ProjectError> {
    let source = native_import_source(scope, filename)?;
    let decode_error =
        |error: cxx::Exception| ProjectError::ImportParseFailed(error.what().to_owned());
    let bytes = native_import_bytes(&source);
    let preview = match source.0.format() {
        ImportFormat::Step => {
            let data = backend.decode_step(bytes).map_err(decode_error)?;
            NativeImportPreview::Geometry(geometry_import_prepare(source, data)?)
        }
        ImportFormat::Iges => {
            let data = backend.decode_iges(bytes).map_err(decode_error)?;
            NativeImportPreview::Geometry(geometry_import_prepare(source, data)?)
        }
        ImportFormat::Vtu => {
            let data = backend.decode_vtu(bytes).map_err(decode_error)?;
            NativeImportPreview::Indexed(xml_grid_import_prepare(source, data)?)
        }
        ImportFormat::Vtp => {
            let data = backend.decode_vtp(bytes).map_err(decode_error)?;
            NativeImportPreview::Indexed(xml_grid_import_prepare(source, data)?)
        }
        ImportFormat::Vtk => {
            NativeImportPreview::Indexed(Box::new(PreparedIndexedImport(source.0.prepare_vtk()?)))
        }
        ImportFormat::Pvd => NativeImportPreview::Indexed(pvd_import_prepare(source, backend)?),
        ImportFormat::Stl => {
            return Err(ProjectError::ImportInvalidFile(filename.to_owned()));
        }
    };
    Ok(preview)
}

pub(super) fn native_import_preview(
    preview: &NativeImportPreview,
) -> bridge::NativeImportPreviewInfo {
    match preview {
        NativeImportPreview::Geometry(preview) => geometry_import_preview(preview),
        NativeImportPreview::Indexed(preview) => indexed_import_preview(preview),
        NativeImportPreview::Failed(error) => bridge::NativeImportPreviewInfo {
            error: error.into(),
            ..Default::default()
        },
    }
}

#[expect(clippy::boxed_local, reason = "CXX 确认导入时移交预检快照")]
pub(super) fn project_service_begin_native_import(
    service: &mut ProjectService,
    preview: Box<NativeImportPreview>,
    show_import_log: bool,
    requested_scale: f64,
) -> bridge::StlPreviewRequestResult {
    match *preview {
        NativeImportPreview::Geometry(preview) => {
            project_service_begin_geometry_import(service, preview, show_import_log)
        }
        NativeImportPreview::Indexed(preview) => {
            project_service_begin_indexed_import(service, preview, show_import_log, requested_scale)
        }
        NativeImportPreview::Failed(error) => Err(error).into(),
    }
}

pub(super) fn native_import_cancellation(
    scope: &NativeImportScope,
) -> Box<NativeImportCancellation> {
    Box::new(NativeImportCancellation(
        scope
            .0
            .as_ref()
            .ok()
            .map(project::NativeImportScope::cancellation),
    ))
}

pub(super) fn native_import_cancel(cancellation: &NativeImportCancellation) {
    if let Some(token) = &cancellation.0 {
        token.cancel();
    }
}

pub(super) fn native_import_scope(service: &ProjectService) -> Box<NativeImportScope> {
    Box::new(NativeImportScope(service.service.native_import_scope()))
}

pub(super) fn native_import_scope_diagnostic(
    scope: &NativeImportScope,
) -> bridge::ProjectDiagnostic {
    scope.0.as_ref().err().map_or_default(Into::into)
}

#[expect(clippy::boxed_local, reason = "CXX opaque 预览范围由调用方独占移交")]
pub(super) fn native_import_source(
    scope: Box<NativeImportScope>,
    filename: &str,
) -> Result<Box<NativeImportSource>, ProjectError> {
    project::NativeImportSource::read(scope.0?, Path::new(filename))
        .map(|source| Box::new(NativeImportSource(source)))
}

pub(super) fn native_import_bytes(source: &NativeImportSource) -> &[u8] {
    source.0.bytes()
}

#[expect(clippy::boxed_local, reason = "CXX opaque 来源快照由调用方独占移交")]
pub(super) fn geometry_import_prepare(
    source: Box<NativeImportSource>,
    input: bridge::GeometryImportData,
) -> Result<Box<PreparedGeometryImport>, ProjectError> {
    let (triangles, remainder) = input.coordinates.as_chunks::<9>();
    if !remainder.is_empty() {
        return Err(ProjectError::ImportParseFailed(
            "invalid geometry triangle buffer".to_owned(),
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
        .prepare_geometry(project::GeometryImportInput {
            mesh: surface,
            brep: input.brep,
            embedded_triangle_count: input.embedded_triangle_count,
            can_mesh_solid: input.can_mesh_solid,
            source_units: input.source_units,
        })
        .map(|preview| Box::new(PreparedGeometryImport(preview)))
}

fn geometry_import_preview(preview: &PreparedGeometryImport) -> bridge::NativeImportPreviewInfo {
    let summary =
        project::StlImportPreview::from_summary(preview.0.name().to_owned(), *preview.0.summary());
    bridge::NativeImportPreviewInfo {
        surface: crate::stl_import_preview(summary),
        has_brep: preview.0.has_brep(),
        has_embedded_mesh: preview.0.has_embedded_mesh(),
        source_units: preview.0.source_units().to_owned(),
        ..Default::default()
    }
}

pub(super) fn project_service_begin_geometry_import(
    service: &mut ProjectService,
    preview: Box<PreparedGeometryImport>,
    show_import_log: bool,
) -> bridge::StlPreviewRequestResult {
    service
        .service
        .begin_geometry_import(preview.0, show_import_log)
        .into()
}
