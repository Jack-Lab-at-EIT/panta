//! 原生格式解码器与统一导入预览 DTO 的映射。

use crate::bridge;
use crate::indexed_import::indexed_import_prepare;
use panta_core::project::{
    self, ImportFormat, ImportPreview, ImportPreviewKind, PreparedImport, ProjectError,
};
use std::path::Path;

pub(super) fn file_import_format(filename: &str) -> bridge::FileImportFormat {
    match ImportFormat::detect(Path::new(filename)) {
        Ok(ImportFormat::Stl) => bridge::FileImportFormat::Stl,
        Ok(ImportFormat::Step | ImportFormat::Iges) => bridge::FileImportFormat::Geometry,
        Ok(
            ImportFormat::Vtu
            | ImportFormat::Vtp
            | ImportFormat::Vtk
            | ImportFormat::Pvd
            | ImportFormat::Pvtu
            | ImportFormat::Pvtp,
        ) => bridge::FileImportFormat::IndexedGrid,
        Err(_) => bridge::FileImportFormat::Unsupported,
    }
}

pub(super) fn prepare_import(
    scope: project::NativeImportScope,
    filename: &Path,
    backend: &bridge::FileExchangeBackend,
    preferred_preview_threads: u32,
) -> Result<PreparedImport, ProjectError> {
    let source = project::NativeImportSource::read(scope, filename)?;
    let parse_error =
        |error: cxx::Exception| ProjectError::ImportParseFailed(error.what().to_owned());
    let preview = match source.format() {
        ImportFormat::Step | ImportFormat::Iges => {
            let data =
                source.decode_geometry(preferred_preview_threads, |format, bytes, threads| {
                    if format == ImportFormat::Step {
                        backend.decode_step(bytes, threads)
                    } else {
                        backend.decode_iges(bytes, threads)
                    }
                    .map_err(parse_error)
                })?;
            PreparedImport::Geometry(Box::new(prepare_geometry(source, data)?))
        }
        ImportFormat::Vtu
        | ImportFormat::Vtp
        | ImportFormat::Vtk
        | ImportFormat::Pvd
        | ImportFormat::Pvtu
        | ImportFormat::Pvtp => PreparedImport::Indexed(indexed_import_prepare(source, backend)?),
        ImportFormat::Stl => {
            return Err(ProjectError::ImportInvalidFile(
                filename.display().to_string(),
            ));
        }
    };
    Ok(preview)
}

fn prepare_geometry(
    source: project::NativeImportSource,
    input: bridge::GeometryImportData,
) -> Result<project::PreparedGeometryImport, ProjectError> {
    if !input.preview_error.is_empty() {
        return Err(ProjectError::ImportPreviewFailed(input.preview_error));
    }
    source.prepare_geometry(project::GeometryImportInput {
        mesh: geometry_surface(&input.coordinates, &input.corner_normals)?,
        layers: input
            .layers
            .into_iter()
            .map(|layer| project::GeometryLayer {
                name: layer.name,
                ranges: layer
                    .ranges
                    .into_iter()
                    .map(|range| project::TriangleRange {
                        begin: range.begin,
                        end: range.end,
                    })
                    .collect(),
            })
            .collect(),
        brep: input.brep,
        embedded_triangle_count: input.embedded_triangle_count,
        can_mesh_solid: input.can_mesh_solid,
        source_units: input.source_units,
    })
}

pub(super) fn geometry_surface(
    coordinates: &[f64],
    corner_normals: &[f32],
) -> Result<panta_mesh::SurfaceMesh, ProjectError> {
    let (triangles, remainder) = coordinates.as_chunks::<9>();
    if !remainder.is_empty() {
        return Err(ProjectError::ImportParseFailed(
            "invalid geometry triangle buffer".to_owned(),
        ));
    }
    let mut surface_triangles = Vec::new();
    surface_triangles
        .try_reserve_exact(triangles.len())
        .map_err(|error| ProjectError::ImportParseFailed(error.to_string()))?;
    surface_triangles.extend(triangles.iter().map(|triangle| {
        [
            [triangle[0], triangle[1], triangle[2]],
            [triangle[3], triangle[4], triangle[5]],
            [triangle[6], triangle[7], triangle[8]],
        ]
    }));
    let mut surface = panta_mesh::SurfaceMesh::new(surface_triangles);
    if !corner_normals.is_empty() {
        let (normals, remainder) = corner_normals.as_chunks::<9>();
        if !remainder.is_empty() || normals.len() != triangles.len() {
            return Err(ProjectError::ImportParseFailed(
                "invalid geometry corner normal buffer".to_owned(),
            ));
        }
        surface
            .corner_normals
            .try_reserve_exact(normals.len())
            .map_err(|error| ProjectError::ImportParseFailed(error.to_string()))?;
        surface.corner_normals.extend(normals.iter().map(|normal| {
            [
                [normal[0], normal[1], normal[2]],
                [normal[3], normal[4], normal[5]],
                [normal[6], normal[7], normal[8]],
            ]
        }));
    }
    if !surface.has_valid_corner_normals() {
        return Err(ProjectError::ImportParseFailed(
            "invalid geometry corner normal values".to_owned(),
        ));
    }
    Ok(surface)
}

pub(super) fn native_import_preview(preview: &ImportPreview) -> bridge::NativeImportPreviewInfo {
    match &preview.kind {
        ImportPreviewKind::Stl => bridge::NativeImportPreviewInfo {
            surface: crate::stl_import_preview(preview.surface.clone()),
            format: bridge::FileImportFormat::Stl,
            ..Default::default()
        },
        ImportPreviewKind::Geometry {
            has_brep,
            has_embedded_mesh,
            source_units,
        } => bridge::NativeImportPreviewInfo {
            surface: crate::stl_import_preview(preview.surface.clone()),
            format: bridge::FileImportFormat::Geometry,
            source_units: source_units.clone(),
            has_brep: *has_brep,
            has_embedded_mesh: *has_embedded_mesh,
            ..Default::default()
        },
        ImportPreviewKind::Indexed {
            coordinate_scale_mm,
            tetrahedra,
            fields,
            skipped_arrays,
        } => bridge::NativeImportPreviewInfo {
            surface: crate::stl_import_preview(preview.surface.clone()),
            format: bridge::FileImportFormat::IndexedGrid,
            tetrahedra: *tetrahedra as u64,
            fields: fields
                .iter()
                .cloned()
                .map(crate::indexed_import::field_item)
                .collect(),
            skipped_arrays: skipped_arrays.clone(),
            coordinate_scale_mm: coordinate_scale_mm.unwrap_or_default(),
            ..Default::default()
        },
    }
}

pub(super) fn begin_import_preview(
    service: &mut crate::ProjectService,
    source: &str,
    backend: cxx::UniquePtr<bridge::FileExchangeBackend>,
    preferred_preview_threads: u32,
) -> bridge::ImportRequestResult {
    let source = Path::new(source);
    service
        .service
        .begin_import_preview(source, move |scope, source| {
            let backend = backend.as_ref().ok_or_else(|| {
                ProjectError::ImportParseFailed(
                    "native file exchange backend unavailable".to_owned(),
                )
            })?;
            prepare_import(scope, source, backend, preferred_preview_threads)
        })
        .into()
}
