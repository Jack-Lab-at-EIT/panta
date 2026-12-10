//! 按值传递几何修复工作输入、临时候选和工程写入终态。
use crate::project_bridge::GeometryRepairCatalogEntry;
use crate::{ProjectOperationCompletion, ProjectService, mesh, native_import, volume_mesh};
use panta_core::project::{self, ProjectError};
use panta_mesh::SurfaceMesh;

pub struct GeometryRepairSource(project::GeometryRepairSource);
pub struct GeometryRepairCandidate {
    source: project::GeometryRepairSource,
    brep: Vec<u8>,
    surface: SurfaceMesh,
    tolerance_mm: Option<f64>,
}
pub struct GeometryRepairCommit(project::PreparedGeometryRepairCommit);

pub(super) fn geometry_repair_catalog(service: &ProjectService) -> Vec<GeometryRepairCatalogEntry> {
    service
        .service
        .geometry_repair_catalog()
        .into_iter()
        .map(|(part, ordinals)| GeometryRepairCatalogEntry {
            part: part.to_owned(),
            ordinals,
        })
        .collect()
}

pub(super) fn geometry_repair_ordinals(
    service: &ProjectService,
    part: &str,
) -> Result<Vec<u32>, ProjectError> {
    service.service.geometry_repair_ordinals(part)
}

pub(super) fn geometry_repair_begin(
    service: &ProjectService,
    part: &str,
    ordinal: u32,
) -> Result<Box<GeometryRepairSource>, ProjectError> {
    service
        .service
        .geometry_repair_source(part, ordinal)
        .map(|source| Box::new(GeometryRepairSource(source)))
}

pub(super) fn geometry_repair_name(source: &GeometryRepairSource) -> &str {
    source.0.source_name()
}

pub(super) fn geometry_repair_format(source: &GeometryRepairSource) -> &str {
    source.0.format()
}

pub(super) fn geometry_repair_triangle_count(source: &GeometryRepairSource) -> u64 {
    source.0.triangle_count()
}

pub(super) fn geometry_repair_brep(source: &GeometryRepairSource) -> Result<Vec<u8>, ProjectError> {
    source.0.read_brep().map(Option::unwrap_or_default)
}

pub(super) fn geometry_repair_triangles(
    source: &GeometryRepairSource,
) -> Result<Vec<f64>, ProjectError> {
    mesh::mesh_coordinates(&source.0.read_surface()?).map_err(ProjectError::CommandInvalid)
}

pub(super) fn geometry_repair_candidate(
    source: Box<GeometryRepairSource>,
    brep: Vec<u8>,
    triangles: &[f64],
    tolerance_mm: f64,
) -> Result<Box<GeometryRepairCandidate>, ProjectError> {
    Ok(Box::new(GeometryRepairCandidate {
        tolerance_mm: (source.0.format() == "step").then_some(tolerance_mm),
        source: source.0,
        brep,
        surface: native_import::geometry_surface(triangles, &[])?,
    }))
}

pub(super) fn geometry_repair_commit_begin(
    service: &mut ProjectService,
    candidate: Box<GeometryRepairCandidate>,
) -> Result<Box<GeometryRepairCommit>, ProjectError> {
    service
        .service
        .begin_geometry_repair_commit(
            &candidate.source,
            candidate.brep,
            candidate.surface,
            candidate.tolerance_mm,
        )
        .map(|write| Box::new(GeometryRepairCommit(write)))
}

pub(super) fn geometry_repair_commit_finish(
    write: Box<GeometryRepairCommit>,
) -> Box<ProjectOperationCompletion> {
    Box::new(ProjectOperationCompletion {
        completion: Ok(write.0.finish()),
    })
}

pub(super) fn volume_mesh_begin_from_geometry(
    service: &mut ProjectService,
    part: &str,
    ordinal: u32,
    size_mm: f64,
) -> Result<Box<volume_mesh::VolumeMeshRequest>, ProjectError> {
    service
        .service
        .begin_import_volume_mesh_from_geometry(part, ordinal, size_mm)
        .map(|request| Box::new(volume_mesh::VolumeMeshRequest(request)))
}

pub(super) fn volume_mesh_matching(
    service: &ProjectService,
    part: &str,
    ordinal: u32,
    size_mm: f64,
) -> String {
    service
        .service
        .matching_import_volume_mesh(part, ordinal, size_mm)
        .map(|(asset, _)| asset)
        .unwrap_or_default()
}
