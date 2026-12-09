use super::*;
use crate::project::{ProjectService, temp_directory::Fixture};
use crate::solver::{FillMeshPlan, resolve_volume_mesh};

mod packaged;

const TEST_CASE: &str = "PANTA_MESH_WORKER_TEST_CASE";
const CHILD_TEST: &str = "project::mesh_worker::tests::fake_mesh_worker";

fn tetrahedron() -> TetMesh {
    TetMesh {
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
    }
}

#[test]
fn fake_mesh_worker() -> io::Result<()> {
    let Some(case) = std::env::var_os(TEST_CASE) else {
        return Ok(());
    };
    let directory = std::env::current_dir()?;
    let input = MeshWorkerInput::open(directory.clone())?;
    assert_eq!(input.max_size_mm(), 1.25);
    assert!(matches!(input.source(), MeshWorkerSource::Brep(bytes) if bytes == b"frozen"));
    match case.to_str() {
        Some("success") => input.write_mesh(&tetrahedron())?,
        Some("surface") => input.write_failure(true, "surface failed")?,
        Some("nonzero") => {
            input.write_mesh(&tetrahedron())?;
            eprintln!("injected worker diagnostic");
            std::process::exit(7);
        }
        Some("crash") => std::process::abort(),
        Some("corrupt") => {
            input.write_mesh(&tetrahedron())?;
            fs::write(directory.join(MESH_FILE), b"partial candidate")?;
        }
        Some("stale" | "version" | "artifact" | "digest") => {
            input.write_mesh(&tetrahedron())?;
            let path = directory.join(RECEIPT_FILE);
            let mut receipt: Receipt = read_control(&path)?;
            match case.to_str() {
                Some("stale") => receipt.request_id = "another run".to_owned(),
                Some("version") => receipt.version += 1,
                Some("artifact") => {
                    let Outcome::Completed { artifact, .. } = &mut receipt.outcome else {
                        unreachable!();
                    };
                    *artifact = "../other-candidate".to_owned();
                }
                _ => {
                    let Outcome::Completed { digest, .. } = &mut receipt.outcome else {
                        unreachable!();
                    };
                    *digest = "different candidate".to_owned();
                }
            }
            fs::remove_file(&path)?;
            write_control(&path, &receipt)?;
        }
        Some("hang") => {
            eprintln!("worker running");
            loop {
                std::thread::park();
            }
        }
        Some("missing") => {}
        _ => return Err(invalid_data("unknown fake worker case")),
    }
    Ok(())
}

fn staged_request() -> io::Result<Stage> {
    let stage = Stage::create()?;
    write_new(&stage.path.join(BREP_FILE), b"frozen")?;
    Ok(stage)
}

fn fake_command(case: &str) -> io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["--exact", CHILD_TEST, "--nocapture"])
        .env(TEST_CASE, case);
    Ok(command)
}

fn compute_with_fixture(
    case: &str,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<Result<TetMesh, MeshWorkerFailure>, io::Error> {
    let mut stage = staged_request()?;
    let path = stage.path.clone();
    let result = compute(
        &mut stage,
        SourceKind::Brep,
        1.25,
        &mut fake_command(case)?,
        cancelled,
        timeout,
    );
    drop(stage);
    assert!(!path.exists(), "staged inputs or outputs were left behind");
    Ok(result)
}

#[test]
fn accepts_only_the_successful_matching_candidate() -> io::Result<()> {
    let run = |case| compute_with_fixture(case, &AtomicBool::new(false), Duration::from_secs(10));
    assert_eq!(
        run("success")?.map_err(|failure| io::Error::other(failure.error))?,
        tetrahedron()
    );
    let Err(surface) = run("surface")? else {
        return Err(invalid_data("surface failure produced a candidate"));
    };
    assert!(surface.surface_meshing_failed);
    assert_eq!(surface.error.detail(), "surface failed");

    for (case, detail) in [
        ("nonzero", "injected worker diagnostic"),
        ("crash", "exited without a successful calculation"),
        ("missing", "invalid mesh worker result"),
        ("corrupt", "invalid mesh worker result"),
        ("stale", "receipt does not match"),
        ("version", "receipt does not match"),
        ("artifact", "unexpected worker artifact"),
        ("digest", "candidate digest mismatch"),
    ] {
        let Err(failed) = run(case)? else {
            return Err(invalid_data(format!("{case} produced a candidate")));
        };
        assert!(
            failed.error.detail().contains(detail),
            "{case}: {:?}",
            failed.error
        );
        assert!(!failed.surface_meshing_failed);
    }
    Ok(())
}

#[test]
fn ends_a_running_worker_on_cancel_or_timeout() -> io::Result<()> {
    let cancelled = AtomicBool::new(false);
    let mut stage = staged_request()?;
    let path = stage.path.clone();
    let diagnostic = path.join(STDERR_FILE);
    std::thread::scope(|scope| -> io::Result<()> {
        scope.spawn(|| {
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(10) {
                if last_diagnostic(&diagnostic).contains("worker running") {
                    cancelled.store(true, Ordering::Release);
                    return;
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        });
        let Err(error) = compute(
            &mut stage,
            SourceKind::Brep,
            1.25,
            &mut fake_command("hang")?,
            &cancelled,
            Duration::from_secs(12),
        ) else {
            return Err(invalid_data("running fixture was not cancelled"));
        };
        assert!(matches!(error.error, ProjectError::VolumeMeshCancelled));
        Ok(())
    })?;
    drop(stage);
    assert!(!path.exists());
    let Err(timeout) =
        compute_with_fixture("hang", &AtomicBool::new(false), Duration::from_millis(150))?
    else {
        return Err(invalid_data("running fixture did not time out"));
    };
    assert!(timeout.error.detail().contains("mesh worker timed out"));
    Ok(())
}

#[test]
fn rejected_worker_outputs_preserve_the_published_mesh_and_analysis_binding()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let mut service = ProjectService::new();
    let path = service.create(&fixture.root, "Cavity")?.path;
    let source = fixture.root.join("part.stl");
    fs::write(&source, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    let part = service.import_stl(&source, "millimeters", false)?;
    let current = service.current()?;
    service.set_analysis_mesh_type(&current.path, current.revision, &part.id, "solid-3d")?;
    let generate = |service: &mut ProjectService, size| -> Result<(), Box<dyn std::error::Error>> {
        let request = service.begin_import_volume_mesh(&part.id, size)?;
        let cancellation = request.cancellation();
        let result = compute_with_fixture("success", &cancellation, Duration::from_secs(10))?
            .map_err(|failure| failure.error);
        let committed = request.finish(result);
        cancellation.store(true, Ordering::Release);
        service.finish_project_operation(committed)?;
        Ok(())
    };
    generate(&mut service, 1.25)?;
    let (bound, _) = service
        .generated_volume_for_import(&part.id)
        .ok_or("missing first worker mesh")?;
    generate(&mut service, 1.25)?;
    FillMeshPlan::bind(&service, &part.id, &bound)?;
    let baseline = fs::read(&path)?;
    let revisions = service.volume_mesh_versions_for_import(&part.id);
    let assets = path
        .parent()
        .ok_or("missing project root")?
        .join("assets/meshes");
    let files = fs::read_dir(&assets)?.count();

    for case in ["crash", "nonzero", "corrupt", "stale"] {
        let request = service.begin_import_volume_mesh(&part.id, 1.25)?;
        let result = compute_with_fixture(case, &request.cancellation(), Duration::from_secs(10))?
            .map_err(|failure| failure.error);
        assert!(
            service
                .finish_project_operation(request.finish(result))
                .is_err(),
            "{case}"
        );
        assert_eq!(fs::read(&path)?, baseline, "{case}");
        assert_eq!(fs::read_dir(&assets)?.count(), files, "{case}");
    }
    let request = service.begin_import_volume_mesh(&part.id, 1.25)?;
    request.cancellation().store(true, Ordering::Release);
    let diagnostic = "worker did not stop";
    let completion = request.finish(Err(ProjectError::VolumeMeshWorkerReapFailed(
        diagnostic.to_owned(),
    )));
    let Err(error) = service.finish_project_operation(completion) else {
        return Err(invalid_data("worker termination failure was accepted").into());
    };
    assert_eq!(error.code(), "project.volume_mesh_worker_reap_failed");
    assert_eq!(error.detail(), diagnostic);
    assert_eq!(fs::read(&path)?, baseline);
    assert_eq!(fs::read_dir(&assets)?.count(), files);
    let mut reopened = ProjectService::new();
    reopened.open(&path)?;
    assert_eq!(resolve_volume_mesh(&reopened, &part.id, "")?.0, bound);
    assert_eq!(
        reopened.volume_mesh_versions_for_import(&part.id),
        revisions
    );
    assert_eq!(
        reopened.read_generated_volume_mesh(&bound)?.tets,
        tetrahedron().tets
    );
    generate(&mut reopened, 1.25)?;
    Ok(())
}
