use super::*;
use crate::project::temp_directory::Fixture;
use crate::solver::{FillMeshPlan, FillPlanSnapshot, save_gate, volume_mesh_catalog};
use panta_mesh::{SurfaceTriangle, Tetrahedron};
use std::cell::Cell;

type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn unit_mesh() -> TetMesh {
    TetMesh {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        tets: vec![Tetrahedron {
            nodes: [0, 1, 2, 3],
            region: 0,
        }],
        boundary: vec![
            SurfaceTriangle {
                nodes: [1, 3, 2],
                group: 0,
            },
            SurfaceTriangle {
                nodes: [0, 2, 3],
                group: 1,
            },
            SurfaceTriangle {
                nodes: [0, 1, 3],
                group: 2,
            },
            SurfaceTriangle {
                nodes: [0, 2, 1],
                group: 3,
            },
        ],
        region_count: 1,
        boundary_group_count: 4,
    }
}

fn commit(
    service: &mut ProjectService,
    request: PreparedStepMesh,
    cancelled: impl Fn() -> bool,
) -> Result<GeneratedStepMesh, ProjectError> {
    service.commit_step_mesh(request, unit_mesh(), 4, vec![2, 1, 3, 0], cancelled)
}

fn import_volume_source(
    service: &mut ProjectService,
    directory: &Path,
) -> Result<(PathBuf, crate::project::ImportRecord), Box<dyn std::error::Error>> {
    let surface = directory.join("volume-source.stl");
    fs::write(
        &surface,
        b"solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid part\n",
    )?;
    let part = service.import_stl(&surface, "inches", false)?;
    let current = service.current()?;
    service.set_analysis_mesh_type(&current.path, current.revision, &part.id, "solid-3d")?;
    fs::remove_file(&surface)?;
    let surface_path = directory
        .join("Cavity")
        .join(service.mesh_asset_path_for_import(&part.id)?);
    Ok((surface_path, part))
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn imported_volume_uses_committed_surface_and_preserves_older_revisions() -> TestResult {
    let temp = Fixture::new()?;
    let mut service = ProjectService::new();
    let path = service.create(&temp.root, "Cavity")?.path;
    let (_, part) = import_volume_source(&mut service, &temp.root)?;

    let prepared = service.begin_import_volume_mesh(&part.id, 2.0)?;
    assert_eq!(prepared.max_size_mm(), 2.0);
    assert_eq!(prepared.read_surface()?.triangles[0][1], [25.4, 0.0, 0.0]);
    assert!(service.save().is_err());
    let mut mesh = unit_mesh();
    mesh.boundary[0].nodes.swap(1, 2);
    let published = service.finish_project_operation(prepared.finish(Ok(mesh)))?;
    let (first_id, first_revision) = service
        .generated_volume_for_import(&part.id)
        .ok_or("missing imported volume")?;
    assert_eq!(published.revision, first_revision);
    assert_eq!(
        service.volume_asset_import_id(&first_id),
        Some(part.id.as_str())
    );
    assert_eq!(
        service.volume_asset_revision(&first_id),
        Some(first_revision)
    );
    assert_eq!(
        service.read_generated_volume_mesh(&first_id)?.boundary[0].nodes,
        [1, 2, 3]
    );
    let provenance = service
        .generated_volume_provenance(&first_id)
        .ok_or("missing provenance")?;
    assert_eq!(provenance.0, first_revision);
    let surface_digest = &service
        .current
        .as_ref()
        .ok_or("missing current project")?
        .mesh_assets[&part.mesh_asset_id]
        .digest;
    assert_eq!(&provenance.1, surface_digest);
    assert!(service.generated_step_meshes()?.is_empty());
    assert!(service.read_generated_step_mesh(&first_id).is_err());
    let binding_path = FillMeshPlan::bind(&service, &part.id, &first_id)?;

    let next = service.begin_import_volume_mesh(&part.id, 1.0)?;
    service.finish_project_operation(next.finish(Ok(unit_mesh())))?;
    service.open(&path)?;
    let (latest_id, latest_revision) = service
        .generated_volume_for_import(&part.id)
        .ok_or("missing latest volume")?;
    assert_ne!(latest_id, first_id);
    assert!(latest_revision > first_revision);
    assert_eq!(
        service.volume_mesh_versions_for_import(&part.id),
        [
            (latest_id.clone(), latest_revision),
            (first_id.clone(), first_revision),
        ]
    );
    assert_eq!(
        FillMeshPlan::for_part(&service, &part.id)?
            .ok_or("explicit binding is missing after generation")?
            .asset,
        first_id
    );
    fs::remove_file(binding_path)?;
    assert_eq!(
        FillMeshPlan::for_part(&service, &part.id)?
            .ok_or("new generation has no default binding")?
            .asset,
        latest_id
    );
    FillMeshPlan::bind(&service, &part.id, &first_id)?;
    assert_eq!(
        FillMeshPlan::for_part(&service, &part.id)?
            .ok_or("explicit binding is missing")?
            .asset,
        first_id
    );
    service.require_generated_volume_mesh_file(&latest_id)?;
    service.require_generated_volume_mesh_file(&first_id)?;
    assert_eq!(
        service.generated_volume_mesh_counts(&latest_id)?,
        panta_mesh::VolumeMeshCounts {
            node_count: 4,
            tet_count: 1,
        }
    );
    assert_eq!(
        service.generated_volume_mesh_counts(&first_id)?,
        panta_mesh::VolumeMeshCounts {
            node_count: 4,
            tet_count: 1,
        }
    );
    assert!(
        service
            .generated_volume_mesh_counts(&part.mesh_asset_id)
            .is_err()
    );
    assert_eq!(service.read_generated_volume_mesh(&first_id)?.tets.len(), 1);
    let (_, other_part) = import_volume_source(&mut service, &temp.root)?;
    assert!(
        service
            .volume_mesh_versions_for_import(&other_part.id)
            .is_empty()
    );
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits compressed mesh sidecars through zstd native FFI"
)]
fn mesh_catalog_keeps_binding_and_count_errors_local_to_the_part() -> TestResult {
    let temp = Fixture::new()?;
    let mut project = ProjectService::new();
    let path = project.create(&temp.root, "Cavity")?.path;
    let (_, part) = import_volume_source(&mut project, &temp.root)?;
    let (_, other) = import_volume_source(&mut project, &temp.root)?;
    let generate = |project: &mut ProjectService| -> TestResult {
        let request = project.begin_import_volume_mesh(&part.id, 1.0)?;
        project.finish_project_operation(request.finish(Ok(unit_mesh())))?;
        Ok(())
    };
    generate(&mut project)?;
    generate(&mut project)?;
    let root = path.parent().ok_or("missing project directory")?;
    let versions = project.volume_mesh_versions_for_import(&part.id);
    let [(bound, _), (older, _)] = versions.as_slice() else {
        return Err("expected two generated revisions".into());
    };
    let sidecar = |asset| root.join("assets/meshes").join(format!("{asset}.pmesh"));
    fs::write(sidecar(older), b"corrupt history")?;
    let catalog = volume_mesh_catalog(&project)?;
    let current = catalog
        .iter()
        .find(|row| row.part == part.id)
        .ok_or("missing part")?;
    assert!(
        current
            .diagnostic
            .as_ref()
            .is_some_and(|error| error.to_string().contains(older))
    );
    assert_eq!(current.versions[0].tetrahedra, Some(1));
    assert_eq!(current.versions[1].tetrahedra, None);
    assert!(!current.versions[1].available && !current.versions[1].analysis);

    fs::write(sidecar(bound), b"corrupt analysis mesh")?;
    let catalog = volume_mesh_catalog(&project)?;
    let current = catalog
        .iter()
        .find(|row| row.part == part.id)
        .ok_or("missing part")?;
    assert!(
        current
            .diagnostic
            .as_ref()
            .is_some_and(|error| error.to_string().contains(bound))
    );
    assert!(!current.versions[0].available && current.versions[0].analysis);
    assert_eq!(current.versions[0].tetrahedra, None);

    let directory = root.join("runs/fill").join(&other.id);
    fs::create_dir_all(&directory)?;
    fs::write(directory.join("mesh-plan.json"), b"invalid plan")?;
    let catalog = volume_mesh_catalog(&project)?;
    let other = catalog
        .iter()
        .find(|row| row.part == other.id)
        .ok_or("missing other part")?;
    assert!(other.diagnostic.is_some());
    assert!(other.versions.is_empty());
    let current = catalog
        .iter()
        .find(|row| row.part == part.id)
        .ok_or("missing part")?;
    assert_eq!(current.versions.len(), 2);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn imported_volume_cancel_and_source_errors_keep_the_previous_binding() -> TestResult {
    use std::sync::atomic::Ordering;

    let temp = Fixture::new()?;
    let mut service = ProjectService::new();
    let path = service.create(&temp.root, "Cavity")?.path;
    let (source, part) = import_volume_source(&mut service, &temp.root)?;
    let first = service.begin_import_volume_mesh(&part.id, 2.0)?;
    service.finish_project_operation(first.finish(Ok(unit_mesh())))?;
    let previous_binding = service.generated_volume_for_import(&part.id);
    assert!(previous_binding.is_some());
    let saved_manifest = fs::read(&path)?;

    let cancelled = service.begin_import_volume_mesh(&part.id, 1.0)?;
    cancelled.cancellation().store(true, Ordering::Release);
    assert!(matches!(
        cancelled.read_surface(),
        Err(ProjectError::VolumeMeshCancelled)
    ));
    let error = service
        .finish_project_operation(cancelled.finish(Ok(unit_mesh())))
        .err()
        .ok_or("the cancelled operation must fail")?;
    assert_eq!(error.code(), "project.volume_mesh_cancelled");
    assert_eq!(error.category(), "state");

    assert!(
        service
            .begin_import_volume_mesh(&part.id, f64::NAN)
            .is_err()
    );
    let failed = service.begin_import_volume_mesh(&part.id, 1.0)?;
    fs::write(source, b"corrupt project sidecar")?;
    let error = failed
        .read_surface()
        .err()
        .ok_or("the saved surface must be checked")?;
    assert!(
        service
            .finish_project_operation(failed.finish(Err(error)))
            .is_err()
    );
    assert_eq!(
        service.generated_volume_for_import(&part.id),
        previous_binding
    );
    assert_eq!(fs::read(&path)?, saved_manifest);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn fill_binding_accepts_only_compatible_volume_assets_in_the_same_project() -> TestResult {
    let temp = Fixture::new()?;
    let surface = temp.root.join("part.stl");
    fs::write(
        &surface,
        b"solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid part\n",
    )?;
    let source = temp.root.join("part.step");
    fs::write(&source, b"volume transaction fixture")?;
    let mut service = ProjectService::new();
    let project = service.create(&temp.root, "Cavity")?.path;
    let part = service.import_stl(&surface, "millimeters", false)?;
    let unsupported = service.import_stl(&surface, "millimeters", false)?;
    let current = service.current()?;
    service.set_analysis_mesh_type(&current.path, current.revision, &part.id, "solid-3d")?;
    let pending = save_gate(&service, &part.id, "", [0.2, 0.2, 0.0], Some(0.5), false)?;
    assert_eq!(pending.area_mm2, 0.0);
    let request = service.prepare_step_mesh(&source, 1.0)?;
    let first = commit(&mut service, request, || false)?;
    let request = service.prepare_step_mesh(&source, 0.5)?;
    let second = commit(&mut service, request, || false)?;
    assert!(FillMeshPlan::bind(&service, &part.id, &part.mesh_asset_id).is_err());
    assert!(FillMeshPlan::bind(&service, &unsupported.id, &first.id).is_err());
    let plan = FillMeshPlan::bind(&service, &part.id, &first.id)?;
    service.open(&project)?;
    assert_eq!(
        FillMeshPlan::for_part(&service, &part.id)?
            .ok_or("missing plan")?
            .asset,
        first.id
    );
    let mut stale = ProjectService::new();
    stale.open(&project)?;
    service.execute(crate::project::ProjectCommand::Rename {
        name: "Updated Cavity".into(),
    })?;
    service.save()?;
    FillMeshPlan::bind(&service, &part.id, &second.id)?;
    assert!(FillMeshPlan::bind(&stale, &part.id, &first.id).is_err());
    let rebound = FillMeshPlan::for_part(&service, &part.id)?.ok_or("missing plan")?;
    assert_eq!(rebound.asset, second.id);
    assert!(service.require_generated_step_mesh_file(&second.id).is_ok());
    let solver = temp.root.join("solver.json");
    let snapshot = FillPlanSnapshot::load(&project, &part.id, &solver)?;
    assert!(snapshot.mesh_available);
    assert!(snapshot.gate.is_some());
    assert!(!snapshot.gate_ready);
    assert!(!snapshot.runtime_available);
    let sidecar = temp
        .root
        .join(format!("Cavity/assets/meshes/{}.pmesh", second.id));
    fs::remove_file(sidecar)?;
    assert!(
        service
            .require_generated_step_mesh_file(&second.id)
            .is_err()
    );
    assert!(!FillPlanSnapshot::load(&project, &part.id, &solver)?.mesh_available);
    assert!(
        save_gate(
            &service,
            &part.id,
            &first.id,
            [0.2, 0.2, 0.0],
            Some(0.5),
            false
        )
        .is_err()
    );
    let old_plan = serde_json::json!({"asset": second.id, "groups": 4, "inlet": 0});
    fs::write(&plan, serde_json::to_vec(&old_plan)?)?;
    assert!(FillMeshPlan::for_part(&service, &part.id).is_err());
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn generated_mesh_reopens_from_frozen_step_and_exports_older_revisions() -> TestResult {
    let temp = Fixture::new()?;
    let source = temp.root.join("part.step");
    fs::write(&source, b"original STEP bytes for transaction fixture")?;
    let mut service = ProjectService::new();
    let path = service.create(&temp.root, "Cavity")?.path;
    let first = service.prepare_step_mesh(&source, 0.8)?;
    let expected = panta_file_exchange::import::source_digest(first.source());
    fs::write(&source, b"changed after the request was created")?;
    let first = commit(&mut service, first, || false)?;
    assert!(
        first.generation.mesher.is_none(),
        "a supplied mesh has no worker recipe"
    );
    let mut competing_service = ProjectService::new();
    competing_service.open(&path)?;
    let stale_on_disk = competing_service.prepare_step_mesh(&source, 0.5)?;
    let second = service.prepare_step_mesh(&source, 0.4)?;
    let second = commit(&mut service, second, || false)?;
    let failure = commit(&mut competing_service, stale_on_disk, || false)
        .err()
        .ok_or("stale disk revision accepted")?;
    assert_eq!(failure.detail(), "project changed on disk");
    assert_ne!(first.id, second.id);
    assert_eq!(first.source_digest, expected);
    assert_ne!(first.source_digest, second.source_digest);
    fs::remove_file(&source)?;
    service.open(&path)?;
    assert_eq!(service.generated_step_meshes()?, [first.clone(), second]);
    let (record, mesh) = service.read_generated_step_mesh(&first.id)?;
    assert_eq!(record, first);
    assert_eq!(
        service.generated_volume_mesh_counts(&first.id)?,
        panta_mesh::VolumeMeshCounts {
            node_count: 4,
            tet_count: 1,
        }
    );
    assert_eq!(mesh.boundary[0].nodes, [1, 2, 3]);
    assert_eq!(record.generation.boundary_group_face_ids, [2, 1, 3, 0]);
    let (_, volume, count) = service.generated_step_mesh_quality(&first.id)?;
    assert_eq!(volume, 1.0 / 6.0);
    assert_eq!(count, 1);

    let output = temp.root.join("inspect.vtu");
    let before = fs::read(&path)?;
    service.export_generated_step_mesh_vtu(&first.id, &output, || false)?;
    let exported = fs::read(&output)?;
    let cancellation_checks = Cell::new(0);
    assert!(
        service
            .export_generated_step_mesh_vtu(&first.id, &output, || {
                cancellation_checks.set(cancellation_checks.get() + 1);
                cancellation_checks.get() > 1
            })
            .is_err()
    );
    let parent_as_file = temp.root.join("blocked");
    fs::write(&parent_as_file, b"existing unrelated file")?;
    assert!(
        service
            .export_generated_step_mesh_vtu(&first.id, &parent_as_file.join("mesh.vtu"), || false)
            .is_err()
    );
    let asset_path = temp
        .root
        .join("Cavity/assets/meshes")
        .join(format!("{}.pmesh", first.id));
    fs::write(asset_path, b"corrupt sidecar")?;
    assert!(service.generated_volume_mesh_counts(&first.id).is_err());
    assert!(
        service
            .export_generated_step_mesh_vtu(&first.id, &output, || false)
            .is_err()
    );
    assert!(
        service
            .export_generated_step_mesh_vtu("unknown", &output, || false)
            .is_err()
    );
    assert_eq!(fs::read(&output)?, exported);
    assert_eq!(fs::read(&path)?, before);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn cancelled_stale_or_invalid_candidates_and_commit_failure_keep_the_existing_asset() -> TestResult
{
    let temp = Fixture::new()?;
    let source = temp.root.join("part.step");
    fs::write(&source, b"transaction fixture")?;
    let mut service = ProjectService::new();
    let path = service.create(&temp.root, "Cavity")?.path;
    let first = service.prepare_step_mesh(&source, 1.0)?;
    let first = commit(&mut service, first, || false)?;
    let before = fs::read(&path)?;
    let stale = service.prepare_step_mesh(&source, 1.0)?;
    service.open(&path)?;
    assert!(commit(&mut service, stale, || false).is_err());
    let mut other = ProjectService::new();
    other.open(&path)?;
    let wrong_service = other.prepare_step_mesh(&source, 1.0)?;
    assert!(commit(&mut service, wrong_service, || false).is_err());

    let cancelled = service.prepare_step_mesh(&source, 1.0)?;
    let checks = Cell::new(0);
    assert!(
        commit(&mut service, cancelled, || {
            checks.set(checks.get() + 1);
            checks.get() > 1
        })
        .is_err()
    );
    assert_eq!(checks.get(), 2);

    assert!(service.prepare_step_mesh(&source, f64::NAN).is_err());
    let invalid = service.prepare_step_mesh(&source, 1.0)?;
    let mut mesh = unit_mesh();
    mesh.boundary.pop();
    assert!(
        service
            .commit_step_mesh(invalid, mesh, 4, vec![2, 1, 3, 0], || false)
            .is_err()
    );

    let staging = path.with_extension("panta.write");
    fs::remove_dir(&staging)?;
    fs::write(&staging, b"block manifest staging")?;
    let failed = service.prepare_step_mesh(&source, 1.0)?;
    assert!(commit(&mut service, failed, || false).is_err());
    assert_eq!(fs::read(&path)?, before);
    assert_eq!(
        service.generated_step_meshes()?,
        std::slice::from_ref(&first)
    );
    assert!(service.read_generated_step_mesh(&first.id).is_ok());
    let root = path.parent().ok_or("missing project root")?;
    assert_eq!(fs::read_dir(root.join("assets/meshes"))?.count(), 1);
    Ok(())
}
