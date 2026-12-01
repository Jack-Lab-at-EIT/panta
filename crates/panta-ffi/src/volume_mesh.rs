//! 桌面体网格请求、取消令牌和边界显示缓冲的 CXX 适配。

use crate::{ProjectOperationCompletion, bridge, mesh, project::ProjectService};
use panta_core::project::{self, ProjectError};
use panta_core::solver::FillMeshPlan;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct VolumeMeshRequest(project::PreparedImportVolumeMesh);
pub struct VolumeMeshCancellation(Arc<AtomicBool>);

pub(super) fn volume_mesh_begin(
    service: &mut ProjectService,
    part: &str,
    size_mm: f64,
) -> Result<Box<VolumeMeshRequest>, ProjectError> {
    service
        .service
        .begin_import_volume_mesh(part, size_mm)
        .map(|request| Box::new(VolumeMeshRequest(request)))
}

pub(super) fn volume_mesh_cancellation(request: &VolumeMeshRequest) -> Box<VolumeMeshCancellation> {
    Box::new(VolumeMeshCancellation(request.0.cancellation()))
}

pub(super) fn volume_mesh_cancel(handle: &VolumeMeshCancellation) {
    handle.0.store(true, Ordering::Release);
}

pub(super) fn volume_mesh_source(request: &VolumeMeshRequest) -> Result<Vec<f64>, ProjectError> {
    let surface = request.0.read_surface()?;
    mesh::mesh_coordinates(&surface).map_err(ProjectError::CommandInvalid)
}

pub(super) fn volume_mesh_finish(
    request: Box<VolumeMeshRequest>,
    data: bridge::TetMeshData,
    error: &str,
) -> Box<ProjectOperationCompletion> {
    let outcome = if error.is_empty() {
        mesh::tet_mesh_from_data(data).map_err(ProjectError::CommandInvalid)
    } else {
        Err(ProjectError::CommandInvalid(error.to_owned()))
    };
    Box::new(ProjectOperationCompletion {
        completion: Ok(request.0.finish(outcome)),
    })
}

pub(super) fn volume_mesh_preview(
    project_path: &str,
    part: &str,
    selected_asset: &str,
) -> io::Result<bridge::VolumeMeshPreview> {
    let service =
        crate::step_mesh::mesh_cli_open_project(project_path).map_err(io::Error::other)?;
    let project = &service.service;
    let (asset, revision) = resolve_volume(project, part, selected_asset)?;
    let mesh = project
        .read_generated_volume_mesh(&asset)
        .map_err(io::Error::other)?;
    let mut coordinates = Vec::new();
    coordinates
        .try_reserve_exact(mesh.boundary.len().saturating_mul(9))
        .map_err(io::Error::other)?;
    for face in &mesh.boundary {
        for node in face.nodes {
            coordinates.extend_from_slice(&mesh.nodes[node as usize]);
        }
    }
    Ok(bridge::VolumeMeshPreview {
        asset,
        surface: bridge::SurfaceMeshSnapshot {
            coordinates,
            revision,
        },
    })
}

pub(super) fn volume_mesh_catalog(
    project_path: &str,
) -> io::Result<Vec<bridge::VolumeMeshVersion>> {
    let service =
        crate::step_mesh::mesh_cli_open_project(project_path).map_err(io::Error::other)?;
    let project = &service.service;
    let mut result = Vec::new();
    for part in project.imports().map_err(io::Error::other)? {
        if part.mesh_type != "solid-3d" {
            continue;
        }
        let binding = FillMeshPlan::for_part(project, &part.id).ok().flatten();
        let bound = binding
            .as_ref()
            .map_or("", |binding| binding.asset.as_str());
        let mut versions = project.volume_mesh_versions_for_import(&part.id);
        if let Some(revision) = project.volume_asset_revision(bound)
            && !versions.iter().any(|(asset, _)| asset == bound)
        {
            versions.insert(0, (bound.to_owned(), revision));
        }
        for (asset, revision) in versions {
            let analysis = asset == bound;
            let available = project.require_generated_volume_mesh_file(&asset).is_ok();
            let tetrahedra = if analysis && available {
                project
                    .generated_volume_tet_count(&asset)
                    .unwrap_or_default()
            } else {
                0
            };
            result.push(bridge::VolumeMeshVersion {
                part: part.id.clone(),
                asset,
                revision,
                analysis,
                available,
                tetrahedra,
            });
        }
    }
    Ok(result)
}

pub(super) fn volume_mesh_bind(project_path: &str, part: &str, asset: &str) -> io::Result<()> {
    let service =
        crate::step_mesh::mesh_cli_open_project(project_path).map_err(io::Error::other)?;
    let project = &service.service;
    let (asset, _) = resolve_volume(project, part, asset)?;
    FillMeshPlan::bind(project, part, &asset).map(|_| ())
}

fn resolve_volume(
    project: &project::ProjectService,
    part: &str,
    selected: &str,
) -> io::Result<(String, u64)> {
    if !selected.is_empty()
        && let Some(version) = project
            .volume_mesh_versions_for_import(part)
            .into_iter()
            .find(|(asset, _)| asset == selected)
    {
        return Ok(version);
    }
    let binding = FillMeshPlan::for_part(project, part)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Generate a volume mesh first."))?;
    if !selected.is_empty() && selected != binding.asset {
        return Err(io::Error::other(
            "The volume mesh belongs to a different part.",
        ));
    }
    let revision = project
        .volume_asset_revision(&binding.asset)
        .ok_or_else(|| io::Error::other("The volume mesh revision is missing."))?;
    Ok((binding.asset, revision))
}
