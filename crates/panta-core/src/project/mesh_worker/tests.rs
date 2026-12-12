use super::*;
use crate::project::{ProjectService, temp_directory::Fixture};
use crate::solver::{FillMeshPlan, resolve_volume_mesh};
use panta_mesh::SurfaceMesh;

mod packaged;

const TEST_CASE: &str = "PANTA_MESH_WORKER_TEST_CASE";
const CHILD_TEST: &str = "project::mesh_worker::tests::fake_mesh_worker";
const NODE_TAGS: &[usize] = &[1, 2, 3, 4];
const POINTS: &[f64] = &[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.];
const TET_NODES: &[usize] = &[1, 2, 3, 4];
const TRI_NODES: &[usize] = &[2, 3, 4, 1, 4, 3, 1, 2, 4, 1, 3, 2];
const GROUP_ENDS: &[usize] = &[4];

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
    let mut input = MeshWorkerInput::open(directory.clone())?;
    assert_eq!(input.request.max_size_mm, 1.25);
    assert_eq!(input.max_size_mm(), 1.25);
    assert_eq!(
        std::env::var("OMP_THREAD_LIMIT").ok(),
        Some(input.threads().max(input.threads_3d()).to_string())
    );
    let surface = if input.request.source == SourceKind::Surface {
        assert!(input.cad_path().is_empty());
        MeshSurfaceStrategy::Preserved
    } else {
        assert_eq!(input.cad_path(), CAD_FILE);
        MeshSurfaceStrategy::Cad
    };
    let publish = || {
        input.write_mesh(
            (
                &recipe()?.gmsh_version,
                input.algorithm_3d()?,
                surface,
                input.threads(),
                input.threads_3d(),
            ),
            NODE_TAGS,
            POINTS,
            TET_NODES,
            TRI_NODES,
            GROUP_ENDS,
        )
    };
    match case.to_str() {
        Some("request-recipe") => {
            let Err(error) = input.prepare() else {
                return Err(invalid_data("prepared a request for another recipe"));
            };
            input.write_failure(&error.to_string())?;
        }
        Some("success" | "preserved") => publish()?,
        Some(
            "applied-version" | "applied-algorithm" | "applied-threads" | "applied-volume-threads",
        ) => {
            let version = if case == "applied-version" {
                "0.0.0"
            } else {
                &recipe()?.gmsh_version
            };
            let algorithm = if case == "applied-algorithm" {
                input.algorithm_3d()? + 1.0
            } else {
                input.algorithm_3d()?
            };
            let mut allocation = input.request.allocation();
            allocation.boundary += u32::from(case == "applied-threads");
            allocation.volume += u32::from(case == "applied-volume-threads");
            let Err(error) = input.write_mesh(
                (
                    version,
                    algorithm,
                    surface,
                    allocation.boundary,
                    allocation.volume,
                ),
                NODE_TAGS,
                POINTS,
                TET_NODES,
                TRI_NODES,
                GROUP_ENDS,
            ) else {
                return Err(invalid_data("invalid runtime settings produced a mesh"));
            };
            assert!(!directory.join(MESH_FILE).exists());
            input.write_failure(&error.to_string())?;
        }
        Some("surface") => input.write_failure("injected calculation failure")?,
        Some("nonzero") => {
            publish()?;
            eprintln!("injected worker diagnostic");
            std::process::exit(7);
        }
        Some("crash") => std::process::abort(),
        Some("corrupt") => {
            publish()?;
            fs::write(directory.join(MESH_FILE), b"partial candidate")?;
        }
        Some("stale" | "version" | "artifact" | "digest" | "recipe" | "strategy") => {
            publish()?;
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
                Some("recipe" | "strategy") => {
                    let Outcome::Completed { metadata, .. } = &mut receipt.outcome else {
                        unreachable!();
                    };
                    if case == "recipe" {
                        metadata.recipe = "a different recipe".into();
                    } else {
                        metadata.surface = MeshSurfaceStrategy::Preserved;
                    }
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
    write_new(&stage.path.join(CAD_FILE), b"frozen")?;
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
    threads: u32,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<Result<MeshWorkerResult, ProjectError>, io::Error> {
    let mut stage = staged_request()?;
    let path = stage.path.clone();
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source: if case == "preserved" {
            SourceKind::Surface
        } else {
            SourceKind::Brep
        },
        max_size_mm: 1.25,
        threads,
        volume_threads: 1,
        recipe: if case == "request-recipe" {
            "a different recipe".to_owned()
        } else {
            recipe_id(threads)?
        },
        surface_digest: None,
    };
    let result = run_worker(
        &mut stage,
        &request,
        &mut fake_command(case)?,
        cancelled,
        timeout,
    )
    .and_then(|outcome| read_completed_mesh(&stage, outcome, cancelled));
    drop(stage);
    assert!(!path.exists(), "staged inputs or outputs were left behind");
    Ok(result)
}

#[test]
fn volume_thread_override_sets_worker_openmp_limit_and_recipe() -> io::Result<()> {
    if budget().limit() < 2 {
        return Ok(());
    }
    let mut stage = staged_request()?;
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source: SourceKind::Brep,
        max_size_mm: 1.25,
        threads: 1,
        volume_threads: 2,
        recipe: recipe_id_for(MeshThreadAllocation {
            boundary: 1,
            volume: 2,
        })?,
        surface_digest: None,
    };
    let cancelled = AtomicBool::new(false);
    let outcome = run_worker(
        &mut stage,
        &request,
        &mut fake_command("success")?,
        &cancelled,
        Duration::from_secs(10),
    )
    .map_err(io::Error::other)?;
    let result = read_completed_mesh(&stage, outcome, &cancelled).map_err(io::Error::other)?;
    assert_eq!(result.metadata.recipe, format!("{}-v2", recipe_id(1)?));
    Ok(())
}

#[test]
fn threaded_worker_receipt_has_a_distinct_recipe() -> io::Result<()> {
    let stage = staged_request()?;
    let mut request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source: SourceKind::Brep,
        max_size_mm: 1.25,
        threads: 2,
        volume_threads: 1,
        recipe: recipe_id(2)?,
        surface_digest: None,
    };
    write_control(&stage.path.join(REQUEST_FILE), &request)?;
    let mut input = MeshWorkerInput::open(stage.path.clone())?;
    input.prepare()?;
    assert_eq!(input.threads(), 2);
    assert_eq!(input.threads_3d(), 1);
    input.write_mesh(
        (
            &recipe()?.gmsh_version,
            input.algorithm_3d()?,
            MeshSurfaceStrategy::Cad,
            request.threads,
            request.volume_threads,
        ),
        NODE_TAGS,
        POINTS,
        TET_NODES,
        TRI_NODES,
        GROUP_ENDS,
    )?;
    assert!(matches!(
        read_outcome(&stage.path, &request)?,
        Outcome::Completed { .. }
    ));
    request.recipe = recipe_id(1)?;
    assert!(read_outcome(&stage.path, &request).is_err());
    Ok(())
}

#[test]
fn accepts_only_the_successful_matching_candidate() -> io::Result<()> {
    let run =
        |case| compute_with_fixture(case, 1, &AtomicBool::new(false), Duration::from_secs(10));
    let successful = run("success")?.map_err(io::Error::other)?;
    assert_eq!(successful.mesh, tetrahedron());
    assert_eq!(successful.metadata.recipe, recipe_id(1)?);
    assert_eq!(successful.metadata.surface, MeshSurfaceStrategy::Cad);
    let Err(surface) = run("surface")? else {
        return Err(invalid_data("surface failure produced a candidate"));
    };
    assert_eq!(surface.detail(), "injected calculation failure");

    for (case, detail) in [
        ("nonzero", "injected worker diagnostic"),
        ("crash", "exited without a successful calculation"),
        ("missing", "invalid mesh worker result"),
        ("corrupt", "invalid mesh worker result"),
        ("stale", "receipt does not match"),
        ("version", "receipt does not match"),
        ("artifact", "unexpected worker artifact"),
        ("digest", "candidate digest mismatch"),
        ("recipe", "unexpected recipe or surface strategy"),
        ("strategy", "unexpected recipe or surface strategy"),
        (
            "request-recipe",
            "mesh worker request has an incompatible recipe",
        ),
        (
            "applied-version",
            "applied mesh worker recipe does not match",
        ),
        (
            "applied-algorithm",
            "applied mesh worker recipe does not match",
        ),
        (
            "applied-threads",
            "applied mesh worker recipe does not match",
        ),
        (
            "applied-volume-threads",
            "applied mesh worker recipe does not match",
        ),
    ] {
        let Err(failed) = run(case)? else {
            return Err(invalid_data(format!("{case} produced a candidate")));
        };
        assert!(failed.detail().contains(detail), "{case}: {:?}", failed);
    }
    Ok(())
}

#[test]
fn surface_preparation_failure_writes_a_specific_failure_receipt() -> io::Result<()> {
    let stage = Stage::create()?;
    let surface = SurfaceMesh {
        corner_normals: Vec::new(),
        triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
    };
    let (bytes, digest) =
        panta_mesh::encode_mesh_asset_ref(MeshAssetRef::Surface(&surface)).map_err(invalid_data)?;
    write_new(&stage.path.join(SURFACE_FILE), &bytes)?;
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source: SourceKind::Surface,
        max_size_mm: 1.25,
        threads: 1,
        volume_threads: 1,
        recipe: recipe_id(1)?,
        surface_digest: Some(digest),
    };
    write_control(&stage.path.join(REQUEST_FILE), &request)?;

    let mut input = MeshWorkerInput::open(stage.path.clone())?;
    let error = match input.prepare() {
        Ok(()) => return Err(invalid_data("open triangle was accepted")),
        Err(error) => error,
    };
    input.write_failure(&error.to_string())?;
    assert!(error.to_string().contains("closed"), "{error}");
    let receipt: Receipt = read_control(&stage.path.join(RECEIPT_FILE))?;
    assert_eq!(receipt.request_id, request.request_id);
    let Outcome::Failed { detail } = receipt.outcome else {
        return Err(invalid_data(
            "surface preparation failure was not receipted",
        ));
    };
    assert!(detail.contains("closed"), "{detail}");

    let mismatch = Stage::create()?;
    write_new(&mismatch.path.join(SURFACE_FILE), &bytes)?;
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: mismatch.id.clone(),
        source: SourceKind::Surface,
        max_size_mm: 1.25,
        threads: 1,
        volume_threads: 1,
        recipe: recipe_id(1)?,
        surface_digest: Some("wrong digest".to_owned()),
    };
    write_control(&mismatch.path.join(REQUEST_FILE), &request)?;
    let mut input = MeshWorkerInput::open(mismatch.path.clone())?;
    let Err(error) = input.prepare() else {
        return Err(invalid_data(
            "mismatched staged surface digest was accepted",
        ));
    };
    input.write_failure(&error.to_string())?;
    assert!(error.to_string().contains("digest mismatch"), "{error}");
    let receipt: Receipt = read_control(&mismatch.path.join(RECEIPT_FILE))?;
    let Outcome::Failed { detail } = receipt.outcome else {
        return Err(invalid_data("surface digest failure was not receipted"));
    };
    assert!(detail.contains("digest mismatch"), "{detail}");
    Ok(())
}

#[test]
fn ends_a_running_worker_on_cancel_or_timeout() -> io::Result<()> {
    cancel_running_worker()?;
    let Err(timeout) = compute_with_fixture(
        "hang",
        1,
        &AtomicBool::new(false),
        Duration::from_millis(150),
    )?
    else {
        return Err(invalid_data("running fixture did not time out"));
    };
    assert!(timeout.detail().contains("mesh worker timed out"));
    Ok(())
}

fn cancel_running_worker() -> io::Result<()> {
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
        let request = Request {
            version: PROTOCOL_VERSION,
            request_id: stage.id.clone(),
            source: SourceKind::Brep,
            max_size_mm: 1.25,
            threads: 1,
            volume_threads: 1,
            recipe: recipe_id(1)?,
            surface_digest: None,
        };
        let Err(error) = run_worker(
            &mut stage,
            &request,
            &mut fake_command("hang")?,
            &cancelled,
            Duration::from_secs(12),
        ) else {
            return Err(invalid_data("running fixture was not cancelled"));
        };
        assert!(matches!(error, ProjectError::VolumeMeshCancelled));
        Ok(())
    })?;
    drop(stage);
    assert!(!path.exists());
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
        let result = compute_with_fixture(
            "preserved",
            request.allocation().boundary,
            &cancellation,
            Duration::from_secs(10),
        )?;
        let committed = request.finish_computed(result);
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

    for case in ["crash", "nonzero", "corrupt", "stale", "recipe", "strategy"] {
        let request = service.begin_import_volume_mesh(&part.id, 1.25)?;
        let result = compute_with_fixture(
            case,
            request.allocation().boundary,
            &request.cancellation(),
            Duration::from_secs(10),
        )?;
        assert!(
            service
                .finish_project_operation(request.finish_computed(result))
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
    assert!(reopened.volume_mesh_preserves_surface(&bound));
    assert_eq!(
        reopened.matching_import_volume_mesh(&part.id, 0, 1.25),
        revisions.first().cloned()
    );
    generate(&mut reopened, 1.25)?;
    drop(reopened);

    // 未知历史配方仍可读取和绑定，但必须经当前 worker 重新生成才能复用同参网格。
    let mut legacy: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
    for asset in legacy["mesh_assets"]
        .as_object_mut()
        .ok_or("missing mesh assets")?
        .values_mut()
    {
        if let Some(origin) = asset
            .get_mut("volume_import")
            .and_then(serde_json::Value::as_object_mut)
        {
            origin.insert("mesher".to_owned(), "gmsh-unknown-historical-recipe".into());
        }
    }
    fs::write(&path, serde_json::to_vec(&legacy)?)?;
    let mut historical = ProjectService::new();
    historical.open(&path)?;
    assert_eq!(resolve_volume_mesh(&historical, &part.id, "")?.0, bound);
    assert!(historical.read_generated_volume_mesh(&bound).is_ok());
    assert!(historical.volume_mesh_preserves_surface(&bound));
    assert!(
        historical
            .matching_import_volume_mesh(&part.id, 0, 1.25)
            .is_none()
    );
    Ok(())
}
