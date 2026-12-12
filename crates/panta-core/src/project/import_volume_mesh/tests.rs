use super::*;
use crate::project::temp_directory::Fixture;
use crate::project::{GridDataset, NativeImportSource, ProjectCommand, SOLID_3D_MESH_TYPE};
use crate::solver::{FillMeshPlan, FillPlanSnapshot, save_gate, volume_mesh_catalog};
use panta_mesh::{IndexedCell, IndexedMesh, SurfaceTriangle, Tetrahedron};
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

const SIZE_MM: f64 = 1.5;
const WAIT: Duration = Duration::from_secs(10);

fn seeded_project(fixture: &Fixture) -> Result<(ProjectService, PathBuf, String), Box<dyn Error>> {
    let mut service = ProjectService::new();
    let path = service.create(&fixture.root, "Remesh")?.path;
    let source = fixture.root.join("part.stl");
    fs::write(&source, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    let part = service.import_stl(&source, "millimeters", false)?.id;
    let current = service.current()?;
    service.set_analysis_mesh_type(&path, current.revision, &part, SOLID_3D_MESH_TYPE)?;
    Ok((service, path, part))
}

fn computed() -> Result<MeshWorkerResult, Box<dyn Error>> {
    Ok(MeshWorkerResult {
        mesh: TetMesh {
            nodes: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            tets: vec![Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]]
                .map(|nodes| SurfaceTriangle { nodes, group: 0 })
                .into(),
            region_count: 1,
            boundary_group_count: 1,
        },
        metadata: MeshWorkerMetadata {
            recipe: recipe_id_for(configured_thread_allocation(0, 0)?)?,
            surface: MeshSurfaceStrategy::Remeshed,
        },
    })
}

fn publish_with_lease(
    candidate: ProjectState,
    lease: &WriteLease,
    part: &str,
    size_mm: f64,
) -> Result<(ProjectState, String), Box<dyn Error>> {
    let mut input = VolumeGenerationInput::new(
        &candidate,
        part,
        0,
        size_mm,
        configured_thread_allocation(0, 0)?,
    )?;
    let result = computed()?;
    input.generation.surface_strategy = Some(result.metadata.surface);
    Ok(mesh_assets::publish_encoded_volume(
        candidate,
        mesh_assets::encode_generated_volume(result.mesh)?,
        VolumeOrigin::Import {
            digest: input.source_digest,
            generation: input.generation,
        },
        lease,
        || Ok(()),
    )?)
}

fn repeat_match(
    service: &mut ProjectService,
    part: &str,
    size: f64,
) -> Result<VolumeMeshMatch, Box<dyn Error>> {
    let Err(completion) = service
        .begin_import_volume_mesh(part, size)?
        .check_existing()
    else {
        return Err("mesh should already exist".into());
    };
    let matched = completion
        .volume_mesh_match()
        .ok_or("missing match")?
        .clone();
    service.finish_project_operation(*completion)?;
    Ok(matched)
}

fn bound_asset(service: &ProjectService, part: &str) -> Result<String, Box<dyn Error>> {
    let binding = FillMeshPlan::for_part(service, part)?.ok_or("missing current binding")?;
    Ok(binding.asset)
}

#[test]
#[cfg_attr(
    miri,
    ignore = "imports compressed STL sidecars through zstd native FFI"
)]
fn verified_repeat_skips_computation_and_uses_the_latest_readable_revision()
-> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let (mut service, path, part) = seeded_project(&fixture)?;
    let completion = service
        .begin_import_volume_mesh(&part, SIZE_MM)?
        .finish_computed(Ok(computed()?));
    let (first, first_revision) = completion
        .volume_mesh_published()
        .ok_or("first mesh missing")?;
    let first = first.to_owned();
    service.finish_project_operation(completion)?;
    // 模拟查重前已发布的同参资产，验证按可读取修订倒序选择。
    let state = service.current.as_ref().ok_or("project missing")?.clone();
    let lease = WriteLease::acquire(&state)?;
    let (state, later) = publish_with_lease(state, &lease, &part, SIZE_MM)?;
    drop(lease);
    let current = configured_thread_allocation(0, 0)?;
    let other_threads = if current.boundary == 1 { 2 } else { 1 };
    let other_profile = VolumeGenerationInput::new(
        &state,
        &part,
        0,
        SIZE_MM,
        MeshThreadAllocation {
            boundary: other_threads,
            ..current
        },
    )?;
    assert!(
        other_profile
            .verify_candidates(&state, || Ok(()))?
            .matched
            .is_none()
    );
    let later_path = resolve_asset_path(
        mesh_assets::project_root(&state)?,
        &state.mesh_assets[&later].relative_path,
    )?;
    let first_path = resolve_asset_path(
        mesh_assets::project_root(&state)?,
        &state.mesh_assets[&first].relative_path,
    )?;
    let mut reopened = ProjectService::new();
    reopened.open(&path)?;
    assert_eq!(
        reopened
            .verify_matching_volume_mesh(&part, 0, SIZE_MM)?
            .ok_or("newer match missing")?
            .asset_id,
        later
    );

    let mut damaged = fs::read(&later_path)?;
    *damaged.last_mut().ok_or("empty generated mesh")? ^= 1;
    fs::write(&later_path, damaged)?;
    let manifest = fs::read(&path)?;
    let before = reopened.current()?;
    let request = reopened.begin_import_volume_mesh(&part, 1.50_f64)?;
    let Err(completion) = request.check_existing() else {
        return Err("verified historical mesh entered generation".into());
    };
    let matched = completion
        .volume_mesh_match()
        .ok_or("verified historical mesh was not reused")?;
    assert_eq!(
        (matched.asset_id.as_str(), matched.asset_revision),
        (first.as_str(), first_revision)
    );
    assert!(completion.volume_mesh_warning().is_some());
    assert_eq!(reopened.finish_project_operation(*completion)?, before);
    assert_eq!(fs::read(&path)?, manifest);

    fs::remove_file(first_path)?;
    assert!(
        reopened
            .verify_matching_volume_mesh(&part, 0, SIZE_MM)
            .is_err()
    );
    let request = reopened
        .begin_import_volume_mesh(&part, SIZE_MM)?
        .check_existing()
        .map_err(|_| "damaged candidates should not be reused")?;
    let completion = request.0.finish_computed(Ok(computed()?));
    assert!(completion.volume_mesh_warning().is_some());
    reopened.finish_project_operation(completion)?;
    let repaired = reopened
        .verify_matching_volume_mesh(&part, 0, SIZE_MM)?
        .ok_or("new valid revision missing")?;
    assert_ne!(repaired.asset_id, first);
    assert_ne!(repaired.asset_id, later);
    assert_eq!(reopened.volume_mesh_versions_for_import(&part).len(), 3);
    for size in [1.501, 1.504] {
        assert!(
            reopened
                .verify_matching_volume_mesh(&part, 0, size)?
                .is_none()
        );
        let request = reopened.begin_import_volume_mesh(&part, size)?;
        reopened.finish_project_operation(request.finish_computed(Ok(computed()?)))?;
    }
    let first_rounded = reopened
        .verify_matching_volume_mesh(&part, 0, 1.501)?
        .ok_or("1.501 mm revision missing")?;
    let second_rounded = reopened
        .verify_matching_volume_mesh(&part, 0, 1.504)?
        .ok_or("1.504 mm revision missing")?;
    assert_ne!(first_rounded.asset_id, second_rounded.asset_id);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "imports compressed STL sidecars through zstd native FFI"
)]
fn waiting_publisher_reuses_the_winner_and_keeps_unsaved_changes() -> Result<(), Box<dyn Error>> {
    for dirty in [false, true] {
        let fixture = Fixture::new()?;
        let (first, path, part) = seeded_project(&fixture)?;
        let mut second = ProjectService::new();
        second.open(&path)?;
        if dirty {
            second.execute(ProjectCommand::Rename {
                name: "Unsaved".to_owned(),
            })?;
        }
        let before = second.current()?;
        let state = first
            .current
            .as_ref()
            .ok_or("first project missing")?
            .clone();
        let baseline_revision = state.revision;
        let mesh_path = mesh_assets::project_root(&state)?.join("assets/meshes");
        let baseline_files = fs::read_dir(&mesh_path)?.count();
        let lease = WriteLease::acquire(&state)?;
        let request = second.begin_import_volume_mesh(&part, SIZE_MM)?;
        let MeshWorkerResult { mesh, metadata } = computed()?;
        let (asset, completed) = std::thread::scope(|scope| -> Result<_, Box<dyn Error>> {
            let (waiting, wait_observed) = mpsc::channel();
            let (advance, retry) = mpsc::channel();
            let cancelled = request.cancellation();
            let completion = scope.spawn(move || {
                request.finish_result_with_wait(Ok((mesh, Some(metadata))), || {
                    if waiting.send(()).is_err() || retry.recv_timeout(WAIT).is_err() {
                        cancelled.store(true, Ordering::Release);
                    }
                })
            });
            wait_observed.recv_timeout(WAIT)?;
            let (_, asset) = publish_with_lease(state, &lease, &part, SIZE_MM)?;
            drop(lease);
            advance.send(())?;
            Ok((
                asset,
                completion.join().map_err(|_| "second publisher panicked")?,
            ))
        })?;

        let matched = completed
            .volume_mesh_match()
            .ok_or("winner was not reused")?
            .clone();
        assert_eq!(matched.asset_id, asset);
        assert_eq!(matched.asset_revision, baseline_revision + 1);
        assert_eq!(matched.project_revision, baseline_revision + 1);
        assert_eq!(second.finish_project_operation(completed)?, before);
        assert_eq!(fs::read_dir(mesh_path)?.count(), baseline_files + 1);
        let mut reopened = ProjectService::new();
        reopened.open(&path)?;
        assert_eq!(
            reopened.volume_mesh_versions_for_import(&part),
            [(asset, baseline_revision + 1)]
        );
        if dirty {
            assert!(second.synchronize_volume_mesh_match(&matched).is_err());
            assert_eq!(second.current()?, before);
        } else {
            second.synchronize_volume_mesh_match(&matched)?;
            assert_eq!(second.current()?, reopened.current()?);
        }
    }
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "imports compressed STL sidecars through zstd native FFI"
)]
fn cancelling_while_another_writer_holds_the_lease_leaves_no_candidate()
-> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let (first, path, part) = seeded_project(&fixture)?;
    let state = first.current.as_ref().ok_or("first project missing")?;
    let mesh_path = mesh_assets::project_root(state)?.join("assets/meshes");
    let baseline_files = fs::read_dir(&mesh_path)?.count();
    let lease = WriteLease::acquire(state)?;
    let manifest = fs::read(path)?;
    let mut second = ProjectService::new();
    second.open_published(&state.path)?;
    let before = second.current()?;
    let request = second.begin_import_volume_mesh(&part, SIZE_MM)?;
    let cancelled = request.cancellation();
    let MeshWorkerResult { mesh, metadata } = computed()?;
    let completion = request.finish_result_with_wait(Ok((mesh, Some(metadata))), || {
        cancelled.store(true, Ordering::Release);
    });
    assert!(matches!(
        second.finish_project_operation(completion),
        Err(ProjectError::VolumeMeshCancelled)
    ));
    assert_eq!(second.current()?, before);
    assert_eq!(fs::read(&state.path)?, manifest);
    assert_eq!(fs::read_dir(mesh_path)?.count(), baseline_files);
    drop(lease);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "imports compressed STL sidecars through zstd native FFI"
)]
fn revision_conflict_with_different_parameters_rejects_the_candidate() -> Result<(), Box<dyn Error>>
{
    let fixture = Fixture::new()?;
    let (mut first, path, part) = seeded_project(&fixture)?;
    let mut second = ProjectService::new();
    second.open(&path)?;
    let stale = second.begin_import_volume_mesh(&part, 1.504)?;
    let before = second.current()?;
    let accepted = first.begin_import_volume_mesh(&part, 1.501)?;
    first.finish_project_operation(accepted.finish_computed(Ok(computed()?)))?;
    let manifest = fs::read(&path)?;
    let mesh_path = path
        .parent()
        .ok_or("project root missing")?
        .join("assets/meshes");
    let files = fs::read_dir(&mesh_path)?.count();
    let completion = stale.finish_computed(Ok(computed()?));
    assert!(completion.volume_mesh_match().is_none());
    let Err(error) = second.finish_project_operation(completion) else {
        return Err("stale candidate accepted".into());
    };
    assert_eq!(error.detail(), "project changed on disk");
    assert_eq!(second.current()?, before);
    assert_eq!(fs::read(&path)?, manifest);
    assert_eq!(fs::read_dir(mesh_path)?.count(), files);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "imports compressed STL sidecars through zstd native FFI"
)]
fn revision_conflict_with_updated_source_rejects_the_candidate() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let (mut first, path, part) = seeded_project(&fixture)?;
    let mut second = ProjectService::new();
    second.open(&path)?;
    let stale = second.begin_import_volume_mesh(&part, SIZE_MM)?;
    let before = second.current()?;

    let mut state = first.current.take().ok_or("first project missing")?;
    let lease = WriteLease::acquire(&state)?;
    let source = state.import_record(&part)?.mesh_asset_id.clone();
    state.revision = next_revision(state.revision)?;
    state
        .mesh_assets
        .get_mut(&source)
        .ok_or("source mesh missing")?
        .revision = state.revision;
    lease.commit(&mut state)?;
    drop(lease);
    let lease = WriteLease::acquire(&state)?;
    let (_, latest) = publish_with_lease(state, &lease, &part, SIZE_MM)?;
    drop(lease);

    let manifest = fs::read(&path)?;
    let completion = stale.finish_computed(Ok(computed()?));
    assert!(completion.volume_mesh_match().is_none());
    let Err(error) = second.finish_project_operation(completion) else {
        return Err("stale candidate accepted".into());
    };
    assert_eq!(error.detail(), "project changed on disk");
    assert_eq!(second.current()?, before);
    assert_eq!(fs::read(&path)?, manifest);
    let Err(completion) = second
        .begin_import_volume_mesh(&part, SIZE_MM)?
        .check_existing()
    else {
        return Err("source changed before generation but preflight accepted it".into());
    };
    let Err(error) = second.finish_project_operation(*completion) else {
        return Err("stale source passed preflight".into());
    };
    assert!(error.detail().contains("source changed on disk"));
    assert_eq!(second.current()?, before);
    let mut updated = ProjectService::new();
    updated.open(&path)?;
    let matched = updated
        .verify_matching_volume_mesh(&part, 0, SIZE_MM)?
        .ok_or("updated source match missing")?;
    assert_eq!(matched.asset_id, latest);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "imports compressed STL sidecars through zstd native FFI"
)]
fn jumping_keeps_an_older_generated_default_or_rejects_an_unknown_target()
-> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let (mut first, path, part) = seeded_project(&fixture)?;
    let initial = first.begin_import_volume_mesh(&part, SIZE_MM)?;
    first.finish_project_operation(initial.finish_computed(Ok(computed()?)))?;
    let initial = bound_asset(&first, &part)?;

    let mut second = ProjectService::new();
    second.open(&path)?;
    let before = second.current()?;
    let next = first.begin_import_volume_mesh(&part, 2.0)?;
    first.finish_project_operation(next.finish_computed(Ok(computed()?)))?;
    let next = bound_asset(&first, &part)?;
    assert_ne!(initial, next);

    let locally_known = repeat_match(&mut second, &part, SIZE_MM)?;
    assert_eq!(locally_known.asset_id, initial);
    second.synchronize_volume_mesh_match(&locally_known)?;
    assert_eq!(second.current()?, before);
    assert_eq!(bound_asset(&second, &part)?, initial);

    let external = repeat_match(&mut second, &part, 2.0)?;
    assert_eq!(external.asset_id, next);
    let Err(error) = second.synchronize_volume_mesh_match(&external) else {
        return Err("unknown target changed the current analysis binding".into());
    };
    assert!(
        error
            .detail()
            .contains("change the current analysis binding")
    );
    assert_eq!(second.current()?, before);

    FillMeshPlan::bind(&first, &part, &initial)?;
    second.synchronize_volume_mesh_match(&external)?;
    assert_eq!(second.current()?, first.current()?);
    assert_eq!(bound_asset(&second, &part)?, initial);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits compressed mesh sidecars through zstd native FFI"
)]
fn corrupt_binding_sidecar_does_not_adopt_an_unknown_mesh_match() -> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let (mut first, path, part) = seeded_project(&fixture)?;
    let initial = first.begin_import_volume_mesh(&part, SIZE_MM)?;
    first.finish_project_operation(initial.finish_computed(Ok(computed()?)))?;
    let initial = bound_asset(&first, &part)?;
    FillMeshPlan::bind(&first, &part, &initial)?;

    let mut second = ProjectService::new();
    second.open(&path)?;
    let before = second.current()?;
    let next = first.begin_import_volume_mesh(&part, 2.0)?;
    first.finish_project_operation(next.finish_computed(Ok(computed()?)))?;
    let matched = repeat_match(&mut second, &part, 2.0)?;
    assert_ne!(matched.asset_id, initial);

    let sidecar = path
        .parent()
        .ok_or("missing project package directory")?
        .join("runs")
        .join("fill")
        .join(&part)
        .join("mesh-plan.json");
    fs::write(&sidecar, b"corrupt binding")?;
    let Err(error) = second.synchronize_volume_mesh_match(&matched) else {
        return Err("an unknown match must not replace an unverifiable local binding".into());
    };
    assert!(error.detail().contains("reopening the project"));
    assert!(error.detail().contains("mesh-plan.json"));
    assert_eq!(second.current()?, before);
    assert!(second.read_generated_volume_mesh(&initial).is_ok());
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "publishes a compressed indexed mesh sidecar through zstd native FFI"
)]
fn additive_match_preserves_legacy_capability_and_imported_analysis_gate()
-> Result<(), Box<dyn Error>> {
    let fixture = Fixture::new()?;
    let mut first = ProjectService::new();
    let path = first.create(&fixture.root, "Legacy")?.path;
    let source = fixture.root.join("part.vtu");
    fs::write(&source, b"native grid fixture")?;
    let prepared = NativeImportSource::read(first.native_import_scope()?, &source)?
        .prepare_xml_grid(GridDataset {
            topology: IndexedMesh {
                points: computed()?.mesh.nodes,
                cells: vec![IndexedCell::Tetrahedron([0, 1, 2, 3])],
                labels: Vec::new(),
            },
            fields: Vec::new(),
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: Some(1.),
        })?;
    let import = first.begin_indexed_import(prepared, false, None)?;
    let deadline = Instant::now() + WAIT;
    let record = loop {
        if let Some(record) = first.finish_import(import)? {
            break record;
        }
        assert!(Instant::now() < deadline, "indexed import timed out");
        std::thread::sleep(Duration::from_millis(1));
    };
    first.set_analysis_mesh_type(
        &path,
        first.current()?.revision,
        &record.id,
        SOLID_3D_MESH_TYPE,
    )?;
    let mut historical = first.current.take().ok_or("first project missing")?;
    let source = historical
        .mesh_assets
        .get_mut(&record.mesh_asset_id)
        .ok_or("source missing")?;
    source
        .indexed_import
        .as_mut()
        .ok_or("indexed source missing")?
        .remesh = None;
    let lease = WriteLease::acquire(&historical)?;
    lease.commit(&mut historical)?;
    drop(lease);

    let mut second = ProjectService::new();
    second.open(&path)?;
    let original = bound_asset(&second, &record.id)?;
    assert!(second.volume_mesh_reuses_source(&original));
    let solver = fixture.root.join("unused-solver");
    let gate = save_gate(&second, &record.id, &original, [0.2, 0.2, 0.0], None, false)?;
    assert!(gate.area_mm2 > 0.0);
    let fill_before = FillPlanSnapshot::load(&path, &record.id, &solver)?;
    assert!(fill_before.gate_ready);
    let request = second.begin_import_volume_mesh(&record.id, SIZE_MM)?;
    assert!(
        second
            .plan_settings(&record.id)
            .ok_or("missing plan")?
            .can_generate_volume_mesh
    );
    let lease = WriteLease::acquire(&historical)?;
    let (_, latest) = publish_with_lease(historical, &lease, &record.id, SIZE_MM)?;
    drop(lease);
    let manifest = fs::read(&path)?;
    let completion = request.finish_computed(Ok(computed()?));
    let matched = completion
        .volume_mesh_match()
        .ok_or("match missing")?
        .clone();
    assert_eq!(matched.asset_id, latest);
    second.finish_project_operation(completion)?;
    second.synchronize_volume_mesh_match(&matched)?;
    assert!(
        second
            .plan_settings(&record.id)
            .ok_or("missing plan")?
            .can_generate_volume_mesh
    );
    let synchronized = second
        .current
        .as_ref()
        .ok_or("synchronized project missing")?;
    let source = synchronized
        .mesh_assets
        .get(&record.mesh_asset_id)
        .ok_or("source missing")?;
    assert_eq!(
        source
            .indexed_import
            .as_ref()
            .and_then(|indexed| indexed.remesh),
        None,
    );
    assert_eq!(fs::read(path)?, manifest);
    assert_eq!(bound_asset(&second, &record.id)?, original);
    let rows = volume_mesh_catalog(&second)?;
    assert_eq!(
        rows[0]
            .versions
            .iter()
            .find(|mesh| mesh.analysis)
            .ok_or("missing analysis row")?
            .asset,
        original
    );
    let fill_after = FillPlanSnapshot::load(&synchronized.path, &record.id, &solver)?;
    assert_eq!(fill_after.asset, original);
    assert_eq!(fill_after.mesh_revision, fill_before.mesh_revision);
    assert!(fill_after.gate_ready);
    assert_eq!(
        fill_after.gate.ok_or("missing gate")?.center_mm,
        gate.center_mm
    );
    FillMeshPlan::bind(&second, &record.id, &latest)?;
    let rebound = FillPlanSnapshot::load(&second.current()?.path, &record.id, &solver)?;
    assert_eq!(rebound.asset, latest);
    assert!(!rebound.gate_ready);
    Ok(())
}
