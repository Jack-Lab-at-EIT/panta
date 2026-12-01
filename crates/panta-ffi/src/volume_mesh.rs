//! 桌面体网格请求、取消令牌和边界显示缓冲的 CXX 适配。

use crate::{ProjectOperationCompletion, bridge, mesh, project::ProjectService};
use panta_core::project::{self, ProjectError};
use panta_core::solver::{self, FillMeshPlan, resolve_volume_mesh};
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
    let (asset, revision) = resolve_volume_mesh(project, part, selected_asset)?;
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

pub(super) fn volume_mesh_catalog(project_path: &str) -> io::Result<Vec<bridge::PartVolumeMeshes>> {
    let service =
        crate::step_mesh::mesh_cli_open_project(project_path).map_err(io::Error::other)?;
    Ok(solver::volume_mesh_catalog(&service.service)
        .map_err(io::Error::other)?
        .into_iter()
        .map(|part| bridge::PartVolumeMeshes {
            part: part.part,
            diagnostic: part
                .diagnostic
                .map_or_else(String::new, |error| error.to_string()),
            versions: part
                .versions
                .into_iter()
                .map(|mesh| bridge::VolumeMeshVersion {
                    asset: mesh.asset,
                    revision: mesh.revision,
                    analysis: mesh.analysis,
                    available: mesh.available,
                    has_tetrahedra: mesh.tetrahedra.is_some(),
                    tetrahedra: mesh.tetrahedra.unwrap_or_default(),
                })
                .collect(),
        })
        .collect())
}

pub(super) fn volume_mesh_bind(project_path: &str, part: &str, asset: &str) -> io::Result<()> {
    let service =
        crate::step_mesh::mesh_cli_open_project(project_path).map_err(io::Error::other)?;
    let project = &service.service;
    let (asset, _) = resolve_volume_mesh(project, part, asset)?;
    FillMeshPlan::bind(project, part, &asset).map(|_| ())
}
