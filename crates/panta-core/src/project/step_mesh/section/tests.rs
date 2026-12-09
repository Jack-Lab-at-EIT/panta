use super::*;
use crate::project::step_mesh::{GeneratedStepMesh, tests::unit_mesh};
use crate::project::temp_directory::Fixture;
use std::fs;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn create_asset(
    service: &mut ProjectService,
    temp: &Fixture,
    name: &str,
    length: f64,
) -> TestResult<(GeneratedStepMesh, PathBuf)> {
    let project = service.create(&temp.root, name)?;
    let source = temp.root.join("part.step");
    fs::write(&source, b"STEP fixture for resident tetrahedra")?;
    let prepared = service.prepare_step_mesh(&source, 1.0)?;
    let mut mesh = unit_mesh();
    for point in &mut mesh.nodes {
        *point = point.map(|coordinate| coordinate * length);
    }
    let asset = service.commit_step_mesh(prepared, mesh, 4, vec![0, 1, 2, 3], || false)?;
    Ok((asset, project.path))
}

fn wait_for_section(service: &mut ProjectService) -> TestResult<StepMeshSectionCompletion> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(completion) = service.poll_generated_step_mesh_section() {
            return Ok(completion);
        }
        if Instant::now() >= deadline {
            return Err("background section did not complete".into());
        }
        sleep(Duration::from_millis(1));
    }
}

fn block_read_worker(service: &ProjectService) -> TestResult<mpsc::Sender<()>> {
    let (started, ready) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    service.execution.reads.submit(move || {
        let _ = started.send(());
        let _ = gate.recv();
    })?;
    ready.recv_timeout(Duration::from_secs(5))?;
    Ok(release)
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits and reads a compressed mesh sidecar through zstd native FFI"
)]
fn rapid_requests_publish_only_the_latest_plane_and_read_the_asset_once() -> TestResult {
    let temp = Fixture::new()?;
    let mut service = ProjectService::new();
    service.execution.reads = Executor::new("resident-section-test", 1, 3);
    let (asset, project) = create_asset(&mut service, &temp, "Cavity", 1.0)?;
    let manifest = fs::read(&project)?;
    let source = service.generated_step_mesh_source(&asset.id)?;
    let mesh = source.read()?;

    let release = block_read_worker(&service)?;
    let first = service.request_generated_step_mesh_section(&asset.id, [0.0, 0.0, 1.0], 0.2)?;
    assert!(service.poll_generated_step_mesh_section().is_none());
    let latest = service.request_generated_step_mesh_section(&asset.id, [1.0, 1.0, 0.0], 0.5)?;
    assert!(latest > first);
    assert!(service.poll_generated_step_mesh_section().is_none());
    let (finished, loaded) = mpsc::channel();
    service.execution.reads.submit(move || {
        let _ = finished.send(());
    })?;
    release.send(())?;
    loaded.recv_timeout(Duration::from_secs(5))?;
    // 首次加载已结束，最新平面尚未启动。接下来的计算只能使用已读快照。
    fs::remove_file(source.root.join(source.relative_path))?;
    let completion = wait_for_section(&mut service)?;
    assert_eq!(completion.request, latest);
    assert_eq!(completion.mesh_asset_id, asset.id);
    assert_eq!(completion.mesh_revision, asset.revision);
    assert_eq!(
        completion.section?,
        section_tet_mesh(&mesh, [1.0, 1.0, 0.0], 0.5, || false)?
    );

    let axis = [0.0, 0.0, 1.0];
    service.request_generated_step_mesh_section(&asset.id, axis, 0.75)?;
    assert_eq!(
        wait_for_section(&mut service)?.section?,
        section_tet_mesh(&mesh, axis, 0.75, || false)?
    );
    assert_eq!(fs::read(&project)?, manifest);

    let resident = service
        .step_mesh_sections
        .selected
        .as_ref()
        .and_then(|selected| selected.snapshot.as_ref())
        .map(Arc::downgrade)
        .ok_or("missing resident snapshot")?;
    let release = block_read_worker(&service)?;
    service.request_generated_step_mesh_section(&asset.id, axis, 0.5)?;
    assert!(service.poll_generated_step_mesh_section().is_none());
    let (finished, released) = mpsc::channel();
    service.execution.reads.submit(move || {
        let _ = finished.send(());
    })?;
    service.release_generated_step_mesh_section();
    release.send(())?;
    released.recv_timeout(Duration::from_secs(5))?;
    assert!(resident.upgrade().is_none(), "released view held the grid");

    let new = service.request_generated_step_mesh_section(&asset.id, axis, 0.75)?;
    let failure = wait_for_section(&mut service)?;
    assert_eq!(failure.request, new);
    assert!(failure.section.is_err());
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits and reads a compressed mesh sidecar through zstd native FFI"
)]
fn switching_projects_discards_even_an_in_flight_request_with_the_same_asset_id() -> TestResult {
    let temp = Fixture::new()?;
    let mut service = ProjectService::new();
    service.execution.reads = Executor::new("switch-section-test", 1, 2);
    let mut next = ProjectService::new();
    let (b, project_b) = create_asset(&mut next, &temp, "CavityB", 2.0)?;
    let (a, _) = create_asset(&mut service, &temp, "CavityA", 1.0)?;
    assert_eq!((&a.id, a.revision), (&b.id, b.revision));
    let axis = [0.0, 0.0, 1.0];

    let release = block_read_worker(&service)?;
    let old = service.request_generated_step_mesh_section(&a.id, axis, 0.5)?;
    assert!(service.poll_generated_step_mesh_section().is_none());
    service.open(&project_b)?;
    let fresh = service.request_generated_step_mesh_section(&b.id, axis, 0.5)?;
    assert!(fresh > old);
    release.send(())?;

    let completion = wait_for_section(&mut service)?;
    assert_eq!(completion.request, fresh);
    let (_, expected_mesh) = service.read_generated_step_mesh(&b.id)?;
    assert_eq!(
        completion.section?,
        section_tet_mesh(&expected_mesh, axis, 0.5, || false)?
    );
    Ok(())
}

#[test]
fn rejected_submission_notifies_the_current_request_and_clears_the_pending_slot() -> TestResult {
    let executor = Executor::new("closed-section-test", 1, 1);
    executor.close_and_wait();
    let mut sections = StepMeshSections {
        last_request: 3,
        selected: Some(SelectedMesh {
            selection: 1,
            source: Arc::new(StepMeshSource {
                root: PathBuf::new(),
                relative_path: String::new(),
                digest: String::new(),
                record: GeneratedStepMesh {
                    id: "mesh-step-r1".to_owned(),
                    revision: 1,
                    source_digest: String::new(),
                    generation: super::super::StepGeneration {
                        source_name: "part.step".to_owned(),
                        source_size_bytes: 1,
                        max_length_mm: 1.0,
                        source_face_count: 4,
                        boundary_group_face_ids: vec![0, 1, 2, 3],
                        mesher: None,
                    },
                },
            }),
            snapshot: Some(Arc::new(unit_mesh())),
        }),
        pending: Some(SectionRequest {
            id: 3,
            normal: [0.0, 1.0, 0.0],
            fraction: 0.5,
        }),
        running: None,
    };
    let failure = sections.poll(&executor).ok_or("missing admission error")?;
    assert_eq!(failure.request, 3);
    assert!(matches!(failure.section, Err(ProjectError::Io(_))));
    assert!(sections.poll(&executor).is_none());
    assert!(
        sections
            .selected
            .and_then(|selected| selected.snapshot)
            .is_some()
    );
    Ok(())
}
