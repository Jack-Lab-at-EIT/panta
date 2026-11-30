//! 命令行宿主的工程网格适配，事务、质量和导出处置均由 core 执行。
use crate::{bridge, mesh::tet_mesh_from_data, project::ProjectService};
use panta_core::project::{self, ProjectCommand, ProjectError};
use panta_mesh::QualityDistribution;
use std::path::{self, Path};

pub(super) struct PreparedStepMesh(project::PreparedStepMesh);

pub(super) fn mesh_cli_open_project(path: &str) -> Result<Box<ProjectService>, ProjectError> {
    let path = path::absolute(path).map_err(|error| ProjectError::Io(error.to_string()))?;
    let mut service = crate::project::project_service_new();
    service.service.execute(ProjectCommand::Open { path })?;
    Ok(service)
}

pub(super) fn step_mesh_prepare(
    service: &ProjectService,
    source: &str,
    size_mm: &str,
) -> Result<Box<PreparedStepMesh>, ProjectError> {
    let size_mm = size_mm.parse::<f64>().map_err(|_| {
        ProjectError::CommandInvalid("maximum mesh size must be a number in millimeters".to_owned())
    })?;
    service
        .service
        .prepare_step_mesh(Path::new(source), size_mm)
        .map(|request| Box::new(PreparedStepMesh(request)))
}

pub(super) fn prepared_step_mesh_source(request: &PreparedStepMesh) -> &[u8] {
    request.0.source()
}

pub(super) fn prepared_step_mesh_size(request: &PreparedStepMesh) -> f64 {
    request.0.max_length_mm()
}

#[expect(clippy::boxed_local, reason = "CXX opaque 生成请求由调用方独占移交")]
pub(super) fn step_mesh_commit(
    service: &mut ProjectService,
    request: Box<PreparedStepMesh>,
    data: bridge::TetMeshData,
    source_face_count: u32,
    face_ids: Vec<u32>,
) -> Result<String, ProjectError> {
    let mesh = tet_mesh_from_data(data).map_err(ProjectError::CommandInvalid)?;
    let record =
        service
            .service
            .commit_step_mesh(request.0, mesh, source_face_count, face_ids, || false)?;
    Ok(record.id)
}

pub(super) fn step_mesh_list(service: &ProjectService) -> Result<String, ProjectError> {
    let records = service.service.generated_step_meshes()?;
    let mut lines = vec!["asset_id\trevision\tsource_sha256".to_owned()];
    lines.extend(records.iter().map(|record| {
        format!(
            "{}\t{}\t{}",
            record.id, record.revision, record.source_digest
        )
    }));
    Ok(lines.join("\n"))
}

pub(super) fn step_mesh_quality(
    service: &ProjectService,
    asset_id: &str,
) -> Result<String, ProjectError> {
    let (quality, volume, count) = service.service.generated_step_mesh_quality(asset_id)?;
    let distribution = |name, data: QualityDistribution| {
        format!(
            "{name} min={} p05={} p50={} p95={} max={}",
            data.min, data.p05, data.p50, data.p95, data.max
        )
    };
    Ok(format!(
        "mesh_asset={asset_id}\ntetrahedra={count}\nvolume_mm3={volume}\nworst_dihedral_element={}\nworst_radius_ratio_element={}\n{}\n{}",
        quality.worst_dihedral_element,
        quality.worst_radius_ratio_element,
        distribution("min_dihedral_deg", quality.min_dihedral_degrees),
        distribution("radius_ratio", quality.radius_ratio),
    ))
}

pub(super) fn step_mesh_export_vtu(
    service: &ProjectService,
    asset_id: &str,
    output: &str,
) -> Result<(), ProjectError> {
    service
        .service
        .export_generated_step_mesh_vtu(asset_id, Path::new(output), || false)
}

pub(super) fn step_mesh_section_vtu(
    service: &ProjectService,
    asset_id: &str,
    plane: bridge::MeshSectionPlane,
    output: &str,
) -> Result<(), ProjectError> {
    service.service.export_generated_step_mesh_section_vtu(
        asset_id,
        [plane.normal_x, plane.normal_y, plane.normal_z],
        plane.fraction,
        Path::new(output),
        || false,
    )
}
