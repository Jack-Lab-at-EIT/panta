//! 桌面体网格请求、取消令牌和边界显示缓冲的 CXX 适配。

#[cfg(test)]
use crate::mesh;
use crate::{ProjectOperationCompletion, bridge, project::ProjectService};
use panta_core::project::mesh_worker::MeshSurfaceStrategy;
use panta_core::project::{self, ProjectError, mesh_worker::MeshWorkerInput};
use panta_core::solver::{self, FillMeshPlan, resolve_volume_mesh};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct VolumeMeshPreview {
    asset: String,
    revision: u64,
    project_revision: u64,
    geometry_ordinal: u32,
    reuses_source: bool,
    surface: panta_mesh::IndexedSurface,
}

pub struct VolumeMeshRequest(project::PreparedImportVolumeMesh);
pub struct VolumeMeshCancellation(Arc<AtomicBool>);
pub struct VolumeMeshPreflight(
    Result<project::CheckedImportVolumeMesh, Box<project::ProjectOperationCompletion>>,
);

pub struct VolumeMeshMatch {
    matched: Option<project::VolumeMeshMatch>,
    warning: String,
}

pub(super) fn volume_mesh_check_existing(
    request: Box<VolumeMeshRequest>,
) -> Box<VolumeMeshPreflight> {
    Box::new(VolumeMeshPreflight(request.0.check_existing()))
}

pub(super) fn volume_mesh_preflight_info(
    preflight: &VolumeMeshPreflight,
) -> bridge::VolumeMeshPreflightInfo {
    preflight
        .0
        .as_ref()
        .map(|request| bridge::VolumeMeshPreflightInfo {
            needs_generation: !request.is_cancelled(),
            warning: request
                .reuse_warning()
                .map_or_else(String::new, ToString::to_string),
        })
        .unwrap_or_default()
}

pub(super) fn volume_mesh_completed_match(
    completion: &ProjectOperationCompletion,
) -> Box<VolumeMeshMatch> {
    let completion = completion.completion.as_ref().ok();
    Box::new(VolumeMeshMatch {
        matched: completion
            .and_then(|item| item.volume_mesh_match())
            .cloned(),
        warning: completion
            .and_then(|item| item.volume_mesh_warning())
            .map_or_else(String::new, ToString::to_string),
    })
}

pub(super) fn volume_mesh_match_info(matched: &VolumeMeshMatch) -> bridge::VolumeMeshMatchInfo {
    let mut info = bridge::VolumeMeshMatchInfo {
        warning: matched.warning.clone(),
        ..bridge::VolumeMeshMatchInfo::default()
    };
    if let Some(matched) = &matched.matched {
        info.asset.clone_from(&matched.asset_id);
        info.revision = matched.asset_revision;
        info.project_revision = matched.project_revision;
        info.size_mm = matched.size_mm;
        info.preserves_surface = matched.preserves_surface;
    }
    info
}

pub(super) fn volume_mesh_published_asset(completion: &ProjectOperationCompletion) -> String {
    completion
        .completion
        .as_ref()
        .ok()
        .and_then(|item| item.volume_mesh_published())
        .map_or_else(String::new, |(asset, _)| asset.to_owned())
}

pub(super) fn volume_mesh_synchronize_match(
    service: &mut ProjectService,
    matched: &VolumeMeshMatch,
) -> bridge::ProjectSnapshotResult {
    matched
        .matched
        .as_ref()
        .ok_or_else(|| ProjectError::CommandInvalid("no matching volume mesh".into()))
        .and_then(|matched| service.service.synchronize_volume_mesh_match(matched))
        .and_then(|()| service.service.current())
        .map(crate::project::project_snapshot)
        .into()
}

pub(super) fn volume_mesh_begin_from_geometry(
    service: &mut ProjectService,
    part: &str,
    ordinal: u32,
    size_mm: f64,
) -> Result<Box<VolumeMeshRequest>, ProjectError> {
    service
        .service
        .begin_import_volume_mesh_from_geometry(part, ordinal, size_mm)
        .map(|request| Box::new(VolumeMeshRequest(request)))
}

#[cfg(test)]
fn volume_mesh_begin(
    service: &mut ProjectService,
    part: &str,
    size_mm: f64,
) -> Result<Box<VolumeMeshRequest>, ProjectError> {
    volume_mesh_begin_from_geometry(service, part, 0, size_mm)
}

pub(super) fn volume_mesh_cancellation(request: &VolumeMeshRequest) -> Box<VolumeMeshCancellation> {
    Box::new(VolumeMeshCancellation(request.0.cancellation()))
}

pub(super) fn volume_mesh_cancel(handle: &VolumeMeshCancellation) {
    handle.0.store(true, Ordering::Release);
}

#[cfg(test)]
fn volume_mesh_source(request: &VolumeMeshRequest) -> Result<Vec<f64>, ProjectError> {
    let surface = request.0.read_surface()?;
    mesh::mesh_coordinates(&surface).map_err(ProjectError::CommandInvalid)
}

#[cfg(test)]
fn volume_mesh_finish(
    request: Box<VolumeMeshRequest>,
    outcome: Result<panta_mesh::TetMesh, ProjectError>,
) -> Box<ProjectOperationCompletion> {
    Box::new(ProjectOperationCompletion {
        completion: Ok(request.0.finish(outcome)),
    })
}

pub struct MeshWorkerInputHandle(MeshWorkerInput);

pub(super) fn mesh_worker_open() -> io::Result<Box<MeshWorkerInputHandle>> {
    let directory = std::env::current_dir()?;
    MeshWorkerInput::open(directory).map(|input| Box::new(MeshWorkerInputHandle(input)))
}

pub(super) fn mesh_worker_prepare_input(input: &mut MeshWorkerInputHandle) -> io::Result<()> {
    input.0.prepare()
}

pub(super) fn mesh_worker_cad_path(input: &MeshWorkerInputHandle) -> &str {
    input.0.cad_path()
}

pub(super) fn mesh_worker_cad_is_step(input: &MeshWorkerInputHandle) -> bool {
    input.0.cad_is_step()
}

pub(super) fn mesh_worker_max_size_mm(input: &MeshWorkerInputHandle) -> f64 {
    input.0.max_size_mm()
}

pub(super) fn mesh_worker_algorithm_3d(input: &MeshWorkerInputHandle) -> io::Result<f64> {
    input.0.algorithm_3d()
}

pub(super) fn mesh_worker_take_surface_points(input: &mut MeshWorkerInputHandle) -> Vec<f64> {
    input.0.take_surface_points()
}

pub(super) fn mesh_worker_take_surface_triangles(input: &mut MeshWorkerInputHandle) -> Vec<u32> {
    input.0.take_surface_triangles()
}

pub(super) fn mesh_worker_write_mesh(
    input: &MeshWorkerInputHandle,
    applied: &bridge::MeshWorkerAppliedSettings,
    node_tags: &[usize],
    points: &[f64],
    tet_nodes: &[usize],
    tri_nodes: &[usize],
    boundary_group_ends: &[usize],
) -> io::Result<()> {
    let surface = match applied.surface {
        bridge::MeshWorkerSurface::Cad => MeshSurfaceStrategy::Cad,
        bridge::MeshWorkerSurface::Remeshed => MeshSurfaceStrategy::Remeshed,
        bridge::MeshWorkerSurface::Preserved => MeshSurfaceStrategy::Preserved,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown mesh surface strategy",
            ));
        }
    };
    input.0.write_mesh(
        (&applied.gmsh_version, applied.algorithm_3d, surface),
        node_tags,
        points,
        tet_nodes,
        tri_nodes,
        boundary_group_ends,
    )
}

pub(super) fn mesh_worker_write_failure(
    input: &MeshWorkerInputHandle,
    detail: &str,
) -> io::Result<()> {
    input.0.write_failure(detail)
}

pub(super) fn volume_mesh_run(
    preflight: Box<VolumeMeshPreflight>,
) -> Box<ProjectOperationCompletion> {
    Box::new(ProjectOperationCompletion {
        completion: Ok(match preflight.0 {
            Ok(request) => request.run(),
            Err(completion) => *completion,
        }),
    })
}

pub(super) fn volume_mesh_abort_preflight(
    preflight: Box<VolumeMeshPreflight>,
    error: &str,
) -> Box<ProjectOperationCompletion> {
    Box::new(ProjectOperationCompletion {
        completion: Ok(match preflight.0 {
            Ok(request) => request.abort(ProjectError::CommandInvalid(error.to_owned())),
            Err(completion) => *completion,
        }),
    })
}

pub(super) fn volume_mesh_abort(
    request: Box<VolumeMeshRequest>,
    error: &str,
) -> Box<ProjectOperationCompletion> {
    Box::new(ProjectOperationCompletion {
        completion: Ok(request
            .0
            .finish(Err(ProjectError::CommandInvalid(error.to_owned())))),
    })
}

pub(super) fn volume_mesh_preview(
    project_path: &str,
    part: &str,
    selected_asset: &str,
) -> io::Result<Box<VolumeMeshPreview>> {
    let project = crate::project::open_published_project(project_path).map_err(io::Error::other)?;
    let (asset, revision) = resolve_volume_mesh(&project, part, selected_asset)?;
    let project_revision = project.persisted_revision().unwrap_or_default();
    let (geometry_ordinal, _) = project.volume_mesh_generation(&asset).unwrap_or_default();
    let reuses_source = project.volume_mesh_reuses_source(&asset);
    let mesh = project
        .read_generated_volume_mesh(&asset)
        .map_err(io::Error::other)?;
    let surface = mesh.indexed_surface().map_err(io::Error::other)?;
    Ok(Box::new(VolumeMeshPreview {
        asset,
        revision,
        project_revision,
        geometry_ordinal,
        reuses_source,
        surface,
    }))
}

pub(super) fn volume_preview_asset(preview: &VolumeMeshPreview) -> &str {
    &preview.asset
}

pub(super) fn volume_preview_revision(preview: &VolumeMeshPreview) -> u64 {
    preview.revision
}

pub(super) fn volume_preview_project_revision(preview: &VolumeMeshPreview) -> u64 {
    preview.project_revision
}

pub(super) fn volume_preview_geometry_ordinal(preview: &VolumeMeshPreview) -> u32 {
    preview.geometry_ordinal
}

pub(super) fn volume_preview_reuses_source(preview: &VolumeMeshPreview) -> bool {
    preview.reuses_source
}

pub(super) fn volume_mesh_geometry_ordinal(service: &ProjectService, asset: &str) -> u32 {
    service
        .service
        .volume_mesh_generation(asset)
        .unwrap_or_default()
        .0
}

pub(super) fn volume_mesh_preserves_surface(service: &ProjectService, asset: &str) -> bool {
    service.service.volume_mesh_preserves_surface(asset)
}

pub(super) fn volume_preview_coordinates(preview: &VolumeMeshPreview) -> &[f64] {
    preview.surface.points.as_flattened()
}

pub(super) fn volume_preview_triangles(preview: &VolumeMeshPreview) -> &[u32] {
    preview.surface.triangles.as_flattened()
}

pub(super) fn project_service_persisted_revision(service: &ProjectService) -> u64 {
    service.service.persisted_revision().unwrap_or_default()
}

/// 在后台打开已发布的工程修订，工作线程不触发待定事务恢复。
fn open_catalog_project(
    project_path: &str,
    persisted_revision: u64,
) -> io::Result<project::ProjectService> {
    let project = crate::project::open_published_project(project_path).map_err(io::Error::other)?;
    if project.persisted_revision() != Some(persisted_revision) {
        return Err(io::Error::other(
            "The project changed on disk. Reopen the project.",
        ));
    }
    Ok(project)
}

pub(super) fn project_volume_mesh_catalog(
    project_path: &str,
    persisted_revision: u64,
) -> io::Result<Vec<bridge::PartVolumeMeshes>> {
    let project = open_catalog_project(project_path, persisted_revision)?;
    Ok(solver::volume_mesh_catalog(&project)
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
                .map(|mesh| {
                    let (geometry_ordinal, size_mm) = project
                        .volume_mesh_generation(&mesh.asset)
                        .unwrap_or_default();
                    bridge::VolumeMeshVersion {
                        reuses_source: project.volume_mesh_reuses_source(&mesh.asset),
                        asset: mesh.asset,
                        revision: mesh.revision,
                        analysis: mesh.analysis,
                        available: mesh.available,
                        has_tetrahedra: mesh.tetrahedra.is_some(),
                        tetrahedra: mesh.tetrahedra.unwrap_or_default(),
                        geometry_ordinal,
                        size_mm,
                    }
                })
                .collect(),
        })
        .collect())
}

pub(super) fn project_part_asset_capabilities(
    project_path: &str,
    persisted_revision: u64,
    active_part: &str,
) -> io::Result<bridge::PartAssetCapabilities> {
    let project = open_catalog_project(project_path, persisted_revision)?;
    Ok(project
        .asset_capabilities(active_part)
        .map_err(io::Error::other)?
        .map(part_capabilities)
        .unwrap_or_default())
}

fn part_capabilities(part: project::AssetCapabilities) -> bridge::PartAssetCapabilities {
    use project::{SourceGeometryCapability, SourceMeshCapability};

    let source_geometry = match part.source_geometry {
        SourceGeometryCapability::None => "none",
        SourceGeometryCapability::PreciseCad => "precise-cad",
        SourceGeometryCapability::PreciseCadWithEmbeddedTriangles => {
            "precise-cad-with-embedded-triangles"
        }
        SourceGeometryCapability::TessellatedCad => "tessellated-cad",
        SourceGeometryCapability::TriangleSurface => "triangle-surface",
    };
    let source_topology = match part.source_mesh {
        SourceMeshCapability::None => "none",
        SourceMeshCapability::Tri3 => "tri3",
        SourceMeshCapability::Tet4SingleRegion => "tet4-single-region",
        SourceMeshCapability::Tet4MultiRegion => "tet4-multi-region",
        SourceMeshCapability::Mixed => "mixed",
        SourceMeshCapability::Other => "other",
    };
    bridge::PartAssetCapabilities {
        part: part.import_id,
        source_asset: part.source_asset_id,
        source_revision: part.source_asset_revision,
        source_geometry: source_geometry.to_owned(),
        source_topology: source_topology.to_owned(),
        has_source_region_count: part.source_region_count.is_some(),
        source_region_count: part.source_region_count.unwrap_or_default(),
        analysis_mesh_type: part.analysis_mesh_type,
        can_select_solid_3d: part.can_select_solid_3d,
        can_generate_volume_mesh: part.can_generate_volume_mesh,
        can_reuse_original_tet: part.can_reuse_original_tet,
        meshes: part
            .analysis_meshes
            .into_iter()
            .map(|mesh| bridge::AnalysisAssetRevision {
                asset: mesh.asset_id,
                revision: mesh.revision,
                original_import: mesh.original_import,
                generated: mesh.generated,
                bound: mesh.bound,
                available: mesh.available,
            })
            .collect(),
        result_fields: part
            .result_fields
            .into_iter()
            .map(|field| bridge::AssetResultField {
                asset: field.source_asset_id,
                revision: field.source_asset_revision,
                frame: field.frame,
                has_time: field.time_s.is_some(),
                time_s: field.time_s.unwrap_or_default(),
                field: crate::indexed_import::field_item(field.field),
            })
            .collect(),
        fill_jobs: part
            .fill_jobs
            .into_iter()
            .map(|job| bridge::AssetFillJob {
                asset: job.asset_id,
                revision: job.mesh_revision,
                directory: job.directory,
                mesh_available: job.mesh_available,
            })
            .collect(),
    }
}

pub(super) fn volume_mesh_bind(project_path: &str, part: &str, asset: &str) -> io::Result<()> {
    let project = crate::project::open_published_project(project_path).map_err(io::Error::other)?;
    let (asset, _) = resolve_volume_mesh(&project, part, asset)?;
    FillMeshPlan::bind(&project, part, &asset).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        project_response::{create_test_project, import_test_stl},
        project_service_finish_operation, project_service_new,
        temp_directory::Fixture,
    };
    use std::error::Error;
    use std::fs;
    use std::path::Path;

    #[test]
    fn volume_mesh_bridge_preserves_published_mesh_after_cancellation_and_failure()
    -> Result<(), Box<dyn Error>> {
        let fixture = Fixture::new()?;
        let source = fixture.root.join("part.stl");
        fs::write(&source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
        let mut service = project_service_new();
        let project = create_test_project(
            &mut service,
            fixture.root.display().to_string(),
            "Volume".into(),
        )?;
        let part = import_test_stl(
            &mut service,
            source.display().to_string(),
            "millimeters".into(),
            false,
        )?;
        let absent = volume_mesh_preview(&project.path, &part.id, "")
            .err()
            .ok_or("preview accepted a part without a volume mesh")?;
        assert_eq!(absent.kind(), io::ErrorKind::NotFound);
        assert!(matches!(
            volume_mesh_begin(&mut service, "unknown part", 2.0),
            Err(ProjectError::ImportRecordMissing(id)) if id == "unknown part"
        ));

        assert!(matches!(
            volume_mesh_begin(&mut service, &part.id, 2.0),
            Err(ProjectError::CommandInvalid(_))
        ));
        let current = service.service.current()?;
        service.service.set_analysis_mesh_type(
            &current.path,
            current.revision,
            &part.id,
            "solid-3d",
        )?;

        let request = volume_mesh_begin(&mut service, &part.id, 2.0)?;
        assert_eq!(
            volume_mesh_source(&request)?,
            [0., 0., 0., 1., 0., 0., 0., 1., 0.]
        );
        let mesh = || panta_mesh::TetMesh {
            nodes: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            tets: vec![panta_mesh::Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]]
                .map(|nodes| panta_mesh::SurfaceTriangle { nodes, group: 0 })
                .into(),
            region_count: 1,
            boundary_group_count: 1,
        };
        let success =
            project_service_finish_operation(&mut service, volume_mesh_finish(request, Ok(mesh())));
        assert!(success.error.code.is_empty(), "{}", success.error.detail);
        let revision = project_service_persisted_revision(&service);
        let active = project_part_asset_capabilities(&project.path, revision, &part.id)?;
        assert_eq!(active.part, part.id);
        assert_eq!(active.source_topology, "tri3");
        assert!(active.can_generate_volume_mesh);
        assert!(active.result_fields.is_empty());
        assert_eq!(active.meshes.len(), 1);
        assert!(active.meshes[0].generated);
        let catalog = project_volume_mesh_catalog(&project.path, revision)?;
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].part, part.id);
        assert!(catalog[0].diagnostic.is_empty());
        assert_eq!(catalog[0].versions.len(), 1);
        let version = &catalog[0].versions[0];
        assert!(version.analysis && version.available && version.has_tetrahedra);
        assert_eq!(version.tetrahedra, 1);
        let preview = volume_mesh_preview(&project.path, &part.id, "")?;
        assert_eq!(preview.asset, version.asset);
        assert_eq!(volume_preview_coordinates(&preview).len(), 4 * 3);
        assert_eq!(volume_preview_triangles(&preview).len(), 4 * 3);

        let request = volume_mesh_begin(&mut service, &part.id, 1.5)?;
        let success =
            project_service_finish_operation(&mut service, volume_mesh_finish(request, Ok(mesh())));
        assert!(success.error.code.is_empty(), "{}", success.error.detail);
        let latest = volume_mesh_preview(&project.path, &part.id, "")?;
        assert_ne!(latest.asset, version.asset);
        volume_mesh_bind(&project.path, &part.id, &version.asset)?;
        assert_eq!(
            volume_mesh_preview(&project.path, &part.id, "")?.asset,
            version.asset
        );
        assert_eq!(
            volume_mesh_preview(&project.path, &part.id, &latest.asset)?.revision,
            latest.revision
        );
        let manifest = fs::read(&project.path)?;

        let request = volume_mesh_begin(&mut service, &part.id, 1.0)?;
        volume_mesh_cancel(&volume_mesh_cancellation(&request));
        assert!(matches!(
            volume_mesh_source(&request),
            Err(ProjectError::VolumeMeshCancelled)
        ));
        let cancelled = project_service_finish_operation(
            &mut service,
            volume_mesh_finish(
                request,
                Err(ProjectError::CommandInvalid(
                    "host stopped producing mesh".to_owned(),
                )),
            ),
        );
        assert_eq!(cancelled.error.code, "project.volume_mesh_cancelled");
        assert!(cancelled.error.detail.is_empty());

        let host_error = "volume mesh generation cancelled";
        let request = volume_mesh_begin(&mut service, &part.id, 1.0)?;
        let failed = project_service_finish_operation(
            &mut service,
            volume_mesh_finish(
                request,
                Err(ProjectError::CommandInvalid(host_error.to_owned())),
            ),
        );
        assert_eq!(failed.error.code, "project.command_invalid");
        assert_eq!(failed.error.detail, host_error);
        assert_eq!(
            volume_mesh_preview(&project.path, &part.id, "")?.asset,
            version.asset
        );
        assert_eq!(fs::read(&project.path)?, manifest);

        let mesh_directory = Path::new(&project.path)
            .parent()
            .ok_or("missing project directory")?
            .join("assets/meshes");
        fs::write(
            mesh_directory.join(format!("{}.pmesh", version.asset)),
            b"corrupt mesh sidecar",
        )?;
        let catalog = project_volume_mesh_catalog(
            &project.path,
            project_service_persisted_revision(&service),
        )?;
        assert!(catalog[0].diagnostic.contains(&version.asset));
        assert_eq!(catalog[0].versions.len(), 2);
        let bound = catalog[0]
            .versions
            .iter()
            .find(|entry| entry.analysis)
            .ok_or("the damaged mesh must still be selected for analysis")?;
        assert_eq!(bound.asset, version.asset);
        assert!(!bound.has_tetrahedra);
        assert!(volume_mesh_preview(&project.path, &part.id, "").is_err());
        assert_eq!(
            volume_mesh_preview(&project.path, &part.id, &latest.asset)?.asset,
            latest.asset
        );
        Ok(())
    }
}
