use super::{Event, ImportFlow, PendingImport, State, map_import_error};
use crate::execution::Executor;
use crate::project::repository::has_import_recovery_receipt;
use crate::project::temp_directory;
use crate::project::{ProjectError, ProjectService};
use panta_file_exchange::import::ImportError;
use panta_file_exchange::parser::stl::StlError;
use std::fs;
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn write_triangle(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::write(path, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    Ok(())
}

fn begin_stl_preview(
    service: &mut ProjectService,
    source: &std::path::Path,
) -> Result<u64, crate::project::ProjectError> {
    service.begin_import_preview(source, |_, _| panic!("STL must use the Rust decoder"))
}

fn finish_preview(
    service: &mut ProjectService,
    request: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while service.finish_import_preview(request)?.is_none() {
        assert!(std::time::Instant::now() < deadline, "preview timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

fn finish_import(
    service: &mut ProjectService,
    request: u64,
) -> Result<super::ImportRecord, Box<dyn std::error::Error>> {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(record) = service.finish_import(request)? {
            return Ok(record);
        }
        assert!(std::time::Instant::now() < deadline, "import timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn block_executor(
    executor: &Executor,
) -> Result<(mpsc::Sender<()>, mpsc::Receiver<()>), Box<dyn std::error::Error>> {
    let (started, ready) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    executor.submit(move || {
        let _ = started.send(());
        let _ = gate.recv();
    })?;
    ready.recv_timeout(Duration::from_secs(2))?;
    Ok((release, ready))
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn reopen_validates_indexed_assets_independently_of_source_format()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::project::{
        GridDataset, NativeImportSource, ProjectError, VtuAssociation, VtuCell, VtuField,
        VtuTopology,
    };

    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Indexed import")?;
    let source = fixture.root.join("part.vtu");
    fs::write(&source, b"decoded separately by a native reader")?;
    let prepared = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_xml_grid(GridDataset {
            topology: VtuTopology {
                points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
                labels: Vec::new(),
            },
            fields: vec![
                VtuField {
                    association: VtuAssociation::Cell,
                    name: "pressure".to_owned(),
                    units: "Pa".to_owned(),
                    values: vec![Some(125.0)],
                },
                VtuField {
                    association: VtuAssociation::Point,
                    name: "temperature".to_owned(),
                    units: "K".to_owned(),
                    values: vec![Some(10.0), Some(20.0), None, Some(40.0)],
                },
                VtuField {
                    association: VtuAssociation::Cell,
                    name: "missing".to_owned(),
                    units: String::new(),
                    values: vec![None],
                },
            ],
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: Some(1.0),
        })?;
    let request = service.begin_indexed_import(prepared, false, None)?;
    let record = finish_import(&mut service, request)?;
    assert!(!crate::project::repository::has_import_recovery_receipt(
        &project.path
    )?);
    drop(service);
    fs::remove_file(source)?;

    // 模拟另一个解析器发布相同的工程载荷，只替换来源追溯字段。
    let mut manifest: serde_json::Value = serde_json::from_slice(&fs::read(&project.path)?)?;
    assert_eq!(
        manifest["mesh_assets"][&record.mesh_asset_id]["kind"],
        "indexed"
    );
    manifest["imports"][0]["format"] = serde_json::json!("vtk");
    manifest["imports"][0]["source_name"] = serde_json::json!("part.vtk");
    fs::write(&project.path, serde_json::to_vec(&manifest)?)?;

    let mut reopened = ProjectService::new();
    reopened.open(&project.path)?;
    let attempt = reopened.begin_asset_activation(&record.id)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let outcome = loop {
        if let Some(outcome) = reopened.drain_asset_activations().into_iter().next() {
            break outcome;
        }
        assert!(std::time::Instant::now() < deadline, "activation timed out");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(outcome.attempt, attempt.attempt);
    assert_eq!(
        outcome.kind,
        crate::fsm::open_saved_stl::OutcomeKind::Succeeded
    );
    assert_eq!(
        outcome
            .mesh
            .ok_or("missing activated mesh")?
            .triangles
            .len(),
        4
    );
    let (volume, _) = reopened
        .generated_volume_for_import(&record.id)
        .ok_or("missing volume alias")?;
    assert_eq!(
        reopened.generated_volume_mesh_counts(&volume)?,
        panta_mesh::VolumeMeshCounts {
            node_count: 4,
            tet_count: 1,
        }
    );
    assert_eq!(
        reopened.read_generated_volume_mesh(&volume)?.tets[0].nodes,
        [0, 1, 2, 3]
    );
    let pressure = reopened.read_imported_vtu_display(&record.id, 0)?;
    let temperature = reopened.read_imported_vtu_display(&record.id, 1)?;
    assert_eq!(pressure.range, [125.0; 2]);
    assert_eq!(pressure.association, VtuAssociation::Cell);
    assert_eq!(pressure.values, [125.0; 4]);
    assert_eq!(temperature.association, VtuAssociation::Point);
    assert_eq!(temperature.range, [10.0, 40.0]);
    assert!(std::ptr::eq(pressure.mesh(), temperature.mesh()));
    for (point, value) in temperature
        .mesh()
        .points
        .iter()
        .zip(temperature.values.iter().copied())
    {
        match *point {
            [0.0, 0.0, 0.0] => assert_eq!(value, 10.0),
            [1.0, 0.0, 0.0] => assert_eq!(value, 20.0),
            [0.0, 1.0, 0.0] => assert!(value.is_nan()),
            [0.0, 0.0, 1.0] => assert_eq!(value, 40.0),
            _ => panic!("unexpected VTU vertex {point:?}"),
        }
    }
    assert!(matches!(
        reopened.read_imported_vtu_display(&record.id, 2),
        Err(ProjectError::CommandInvalid(_))
    ));
    assert!(matches!(
        reopened.read_imported_vtu_display(&record.id, 3),
        Err(ProjectError::ManifestInvalid(_))
    ));
    reopened.open(&project.path)?;
    let new_session = reopened.read_imported_vtu_display(&record.id, 0)?;
    assert_eq!(pressure.mesh(), new_session.mesh());
    assert!(!std::ptr::eq(pressure.mesh(), new_session.mesh()));

    manifest["mesh_assets"][&record.mesh_asset_id]["indexed_import"] = serde_json::Value::Null;
    fs::write(&project.path, serde_json::to_vec(&manifest)?)?;
    assert!(matches!(
        ProjectService::new().open(&project.path),
        Err(ProjectError::ManifestInvalid(_))
    ));
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn vtu_display_range_excludes_unused_points_but_checks_their_values()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::project::{
        GridDataset, NativeImportSource, ProjectError, VtuAssociation, VtuCell, VtuField,
        VtuTopology,
    };
    use std::io::{Seek, SeekFrom, Write};

    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Display range")?;
    let source = fixture.root.join("part.vtu");
    fs::write(&source, b"decoded separately by a native reader")?;
    let preview = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_xml_grid(GridDataset {
            topology: VtuTopology {
                points: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.], [1000.; 3]],
                cells: vec![VtuCell::Triangle([1, 2, 0])],
                labels: Vec::new(),
            },
            fields: vec![VtuField {
                association: VtuAssociation::Point,
                name: "temperature".into(),
                units: "K".into(),
                values: vec![Some(-10.0), None, Some(7.0), Some(1.0e100)],
            }],
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: Some(1.0),
        })?;
    let request = service.begin_indexed_import(preview, false, None)?;
    let record = finish_import(&mut service, request)?;
    let display = service.read_imported_vtu_display(&record.id, 0)?;
    assert_eq!(display.range, [-10.0, 7.0]);
    assert!(display.values[0].is_nan());
    assert_eq!(display.values[1..], [7.0, -10.0]);

    let results = project
        .path
        .parent()
        .ok_or("missing project parent")?
        .join("assets/results");
    let entry = fs::read_dir(results)?
        .next()
        .ok_or("missing result asset")??;
    let mut file = fs::OpenOptions::new().write(true).open(entry.path())?;
    // 末尾元组对应未显示的点，使用非规范的 NaN 检查对该元组的解码校验。
    file.seek(SeekFrom::End(-8))?;
    file.write_all(&0x7ff8_0000_0000_0001_u64.to_le_bytes())?;
    drop(file);
    assert!(matches!(
        service.read_imported_vtu_display(&record.id, 0),
        Err(ProjectError::ManifestInvalid(message)) if message == "invalid mesh result field value"
    ));
    Ok(())
}

#[test]
fn vtu_scaled_bounds_overflow_preserves_project() -> Result<(), Box<dyn std::error::Error>> {
    use crate::project::{GridDataset, NativeImportSource, ProjectError, VtuCell, VtuTopology};

    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "VTU bounds")?;
    let manifest = fs::read(&project.path)?;
    let source = fixture.root.join("bounds.vtu");
    fs::write(&source, b"decoded separately by a native reader")?;
    // 两个面各自有效。坐标换算后每个点仍有限，这时只有整体范围会溢出。
    let points = [-5e307, 5e307]
        .into_iter()
        .flat_map(|x| [[x, 0.0, 0.0], [x, 1.0, 0.0], [x, 0.0, 1.0]])
        .collect();
    let preview = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_xml_grid(GridDataset {
            topology: VtuTopology {
                points,
                cells: vec![VtuCell::Triangle([0, 1, 2]), VtuCell::Triangle([3, 4, 5])],
                labels: Vec::new(),
            },
            fields: Vec::new(),
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: Some(2.0),
        })?;
    assert_eq!(preview.summary().dimensions, [1e308, 1., 1.]);
    let request = service.begin_indexed_import(preview, false, None)?;
    assert!(
        finish_import(&mut service, request).is_err_and(|error| matches!(
            error.downcast_ref::<ProjectError>(),
            Some(ProjectError::ImportUnsupportedUnits(_))
        )),
        "preview may succeed in source units, but import must reject its overflowing scale"
    );
    assert_eq!(service.current()?.revision, project.revision);
    assert_eq!(fs::read(&project.path)?, manifest);
    let mut reopened = ProjectService::new();
    assert_eq!(reopened.open(&project.path)?.revision, project.revision);
    assert!(reopened.imports()?.is_empty());
    Ok(())
}

#[test]
fn import_failures_map_to_stable_project_diagnostics() {
    let cases = [
        (
            ImportError::Missing("part.stl".into()),
            "project.import_file_missing",
            "missing",
            "part.stl",
        ),
        (
            ImportError::UnsupportedFormat("part.step".into()),
            "project.import_invalid_file",
            "format",
            "part.step",
        ),
        (
            ImportError::Read("disk full".into()),
            "project.import_parse_failed",
            "format",
            "disk full",
        ),
        (
            ImportError::Parse(StlError::InvalidData),
            "project.import_parse_failed",
            "format",
            "InvalidData",
        ),
        (
            ImportError::SourceChanged("part.stl".into()),
            "project.import_source_changed",
            "conflict",
            "part.stl",
        ),
        (
            ImportError::UnsupportedUnits("yards".into()),
            "project.import_unsupported_units",
            "format",
            "yards",
        ),
        (
            ImportError::CoordinateOverflow,
            "project.import_parse_failed",
            "format",
            "millimeter coordinate overflow",
        ),
    ];

    for (error, code, category, detail) in cases {
        let mapped = map_import_error(error);
        assert_eq!(mapped.code(), code);
        assert_eq!(mapped.category(), category);
        assert_eq!(mapped.detail(), detail);
    }
}

#[test]
fn import_preview_failure_has_its_own_display_diagnostic() {
    let error = ProjectError::ImportPreviewFailed("face 3: failed after 2 attempts".into());

    assert_eq!(error.code(), "project.import_preview_failed");
    assert_eq!(error.category(), "display");
    assert_eq!(error.detail(), "face 3: failed after 2 attempts");
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn async_import_publishes_only_after_atomic_manifest_commit()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("part.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Async")?;
    let manifest = fs::read(&project.path)?;
    let preview = begin_stl_preview(&mut service, &source)?;
    finish_preview(&mut service, preview)?;
    let executor = Executor::new("import-commit-test", 1, 2);
    let (release, _) = block_executor(&executor)?;
    service.execution.writes = Arc::clone(&executor);

    let request = service.confirm_import_preview(preview, &source, "millimeters", false, None)?;
    assert_eq!(fs::read(&project.path)?, manifest);
    assert!(service.imports()?.is_empty());
    assert_eq!(service.current()?.revision, 0);
    assert!(service.resident_mesh_ids().is_empty());
    assert!(
        service
            .execute(crate::project::ProjectCommand::Rename {
                name: "Blocked".into(),
            })
            .is_err()
    );

    release.send(())?;
    let record = finish_import(&mut service, request)?;
    assert_eq!(record.id, "import-1");
    assert_eq!(service.current()?.revision, 1);
    assert_eq!(service.imports()?, vec![record.clone()]);
    assert!(service.mesh_for_import(&record.id).is_some());
    let asset_path = service
        .current
        .as_ref()
        .and_then(|state| state.mesh_assets.get(&record.mesh_asset_id))
        .map(|asset| asset.relative_path.clone())
        .ok_or("mesh asset index entry missing")?;
    assert!(fixture.root.join("Async").join(asset_path).is_file());
    assert!(!fixture.root.join("Async/assets/imports").exists());

    let mut reopened = ProjectService::new();
    reopened.open(&project.path)?;
    assert_eq!(reopened.imports()?, vec![record]);
    executor.close_and_wait();
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn imported_mesh_does_not_depend_on_source_file_after_commit()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("external-part.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Portable mesh")?;
    let record = service.import_stl(&source, "millimeters", false)?;
    assert!(!crate::project::repository::has_import_recovery_receipt(
        &project.path
    )?);
    let sidecar_path = service
        .current
        .as_ref()
        .and_then(|state| state.mesh_assets.get(&record.mesh_asset_id))
        .map(|asset| asset.relative_path.clone())
        .ok_or("mesh asset index entry missing")?;
    let sidecar = fixture.root.join("Portable mesh").join(sidecar_path);
    assert!(sidecar.is_file());
    assert!(!fixture.root.join("Portable mesh/assets/imports").exists());

    fs::remove_file(&source)?;
    let mut reopened = ProjectService::new();
    reopened.open(&project.path)?;
    let attempt = reopened.begin_asset_activation(&record.id)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let outcomes = reopened.drain_asset_activations();
        if let Some(outcome) = outcomes.into_iter().next() {
            assert_eq!(outcome.attempt, attempt.attempt);
            assert_eq!(
                outcome.kind,
                crate::fsm::open_saved_stl::OutcomeKind::Succeeded
            );
            assert_eq!(
                outcome
                    .mesh
                    .ok_or("activated sidecar has no mesh")?
                    .triangles
                    .len(),
                1
            );
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "sidecar activation timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn corrupt_mesh_sidecar_fails_activation_without_publishing_a_mesh()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("part.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Corrupt sidecar")?;
    let record = service.import_stl(&source, "millimeters", false)?;
    let asset_path = service
        .current
        .as_ref()
        .and_then(|state| state.mesh_assets.get(&record.mesh_asset_id))
        .map(|asset| {
            fixture
                .root
                .join("Corrupt sidecar")
                .join(&asset.relative_path)
        })
        .ok_or("mesh asset index entry missing")?;
    drop(service);

    let mut bytes = fs::read(&asset_path)?;
    *bytes.last_mut().ok_or("mesh sidecar is empty")? ^= 1;
    fs::write(&asset_path, bytes)?;

    let mut reopened = ProjectService::new();
    reopened.open(&project.path)?;
    let attempt = reopened.begin_asset_activation(&record.id)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let outcomes = reopened.drain_asset_activations();
        if let Some(outcome) = outcomes.into_iter().next() {
            assert_eq!(outcome.attempt, attempt.attempt);
            assert_eq!(
                outcome.kind,
                crate::fsm::open_saved_stl::OutcomeKind::Failed
            );
            assert_eq!(outcome.code, "project.asset_parse_failed");
            assert!(outcome.mesh.is_none());
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "corrupt sidecar activation timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

#[test]
fn queued_async_import_can_be_cancelled_without_asset_or_manifest_changes()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("part.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Cancel")?;
    let manifest = fs::read(&project.path)?;
    let preview = begin_stl_preview(&mut service, &source)?;
    finish_preview(&mut service, preview)?;
    let executor = Executor::new("import-cancel-test", 1, 2);
    let (release, _) = block_executor(&executor)?;
    service.execution.writes = Arc::clone(&executor);

    let request = service.confirm_import_preview(preview, &source, "millimeters", false, None)?;
    assert!(service.cancel_import(request));
    assert!(service.finish_import(request).is_err());
    release.send(())?;
    executor.close_and_wait();
    assert_eq!(fs::read(&project.path)?, manifest);
    assert!(
        !fixture
            .root
            .join("Cancel/assets/imports/0001-part.stl")
            .exists()
    );
    assert!(
        !fixture
            .root
            .join("Cancel/assets/meshes/import-1-r1.pmesh")
            .exists()
    );
    assert!(service.imports()?.is_empty());
    assert!(service.resident_mesh_ids().is_empty());
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn late_cancel_rejects_and_delivers_manifest_outcome() -> Result<(), Box<dyn std::error::Error>> {
    use crate::project::ProjectError;
    use panta_file_exchange::import::stl::{ImportOptions, StlImportSession};

    for fail_replace in [false, true] {
        let fixture = temp_directory::Fixture::new()?;
        let source = fixture.root.join("part.stl");
        write_triangle(&source)?;
        let mut service = ProjectService::new();
        let project = service.create(&fixture.root, "Commit gate")?;
        let before = fs::read(&project.path)?;
        let mut candidate = service.current.clone().ok_or("missing project")?;
        candidate.revision += 1;
        let phase = Arc::new(ImportFlow::new(State::Writing));
        let worker_phase = Arc::clone(&phase);
        let (at_gate, gated) = mpsc::channel();
        let (release, waiting) = mpsc::channel();
        let (sender, receiver) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let prepared = (|| {
                let mut session = StlImportSession::default();
                session.preview(&source).map_err(map_import_error)?;
                let options = ImportOptions::new("millimeters", false).map_err(map_import_error)?;
                super::prepare_stl(&mut session, &source, options, 1, &worker_phase)
            })();
            let outcome = prepared.and_then(|(record, mesh)| {
                super::commit_surface_import(
                    &mut candidate,
                    record,
                    mesh,
                    None,
                    &worker_phase,
                    || {
                        at_gate
                            .send(())
                            .map_err(|error| ProjectError::Io(error.to_string()))?;
                        waiting
                            .recv()
                            .map_err(|error| ProjectError::Io(error.to_string()))?;
                        if fail_replace {
                            return Err(ProjectError::Io(
                                "fixture rejected replacement".to_owned(),
                            ));
                        }
                        Ok(())
                    },
                )
            });
            if outcome.is_err() {
                worker_phase.apply(State::Committing, Event::Fail);
            }
            let _ = sender.send(outcome);
        });
        service.pending_import = Some(PendingImport {
            request: 1,
            phase,
            receiver,
        });
        gated.recv_timeout(Duration::from_secs(2))?;
        assert!(!service.cancel_import(1));
        assert!(service.finish_import(1)?.is_none());
        assert!(!has_import_recovery_receipt(&project.path)?);
        assert_eq!(fs::read(&project.path)?, before);
        release.send(())?;
        worker.join().map_err(|_| "commit fixture panicked")?;

        if fail_replace {
            assert_eq!(
                service
                    .finish_import(1)
                    .err()
                    .ok_or("fixture committed")?
                    .code(),
                "project.io"
            );
            assert!(service.imports()?.is_empty());
            assert_eq!(fs::read(&project.path)?, before);
        } else {
            assert!(has_import_recovery_receipt(&project.path)?);
            let record = service.finish_import(1)?.ok_or("commit receipt absent")?;
            assert_eq!(service.imports()?, std::slice::from_ref(&record));
            assert_eq!(service.document_workspace().active_document_id, record.id);
        }
        assert!(!has_import_recovery_receipt(&project.path)?);
        assert!(service.finish_import(1).is_err());
    }
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn recovered_import_receipt_survives_dropped_preparation_then_opens_once()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::project::repository::WriteLease;

    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("recover.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Recover import")?;
    let old_manifest = fs::read(&project.path)?;
    let old_state = service
        .current
        .as_ref()
        .ok_or("old project state missing")?
        .clone();
    let record = service.import_stl(&source, "millimeters", false)?;
    let mut candidate = service
        .current
        .as_ref()
        .ok_or("candidate project state missing")?
        .clone();
    candidate.persisted_revision = old_state.persisted_revision;
    fs::write(&project.path, old_manifest)?;

    let lease = WriteLease::acquire(&old_state)?;
    let error = lease
        .commit_import_with_hooks(
            &mut candidate,
            &record.id,
            &[],
            || Ok(()),
            |from, to| {
                fs::rename(from, to)?;
                Err(std::io::Error::other("rename reported after publication"))
            },
            |_path| Err(std::io::Error::other("manifest observation unavailable")),
        )
        .err()
        .ok_or("unknown publication outcome unexpectedly succeeded")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    drop(lease);

    let prepared = crate::project::command_job::prepare_open(&project.path)?;
    drop(prepared);
    assert!(crate::project::repository::has_import_recovery_receipt(
        &project.path
    )?);

    let mut reopened = ProjectService::new();
    let prepared = crate::project::command_job::prepare_open(&project.path)?;
    let receipt = project.path.with_extension("panta.import-recovery.json");
    let held_receipt = receipt.with_extension("held");
    fs::rename(&receipt, &held_receipt)?;
    fs::create_dir(&receipt)?;
    reopened.publish_project_replacement(prepared)?;
    assert!(
        reopened
            .document_workspace()
            .documents
            .iter()
            .any(|document| document.id == record.id)
    );
    assert!(reopened.import_recovery_required);
    assert!(matches!(
        reopened.save(),
        Err(ProjectError::ImportRecoveryRequired(_))
    ));
    fs::remove_dir(&receipt)?;
    fs::rename(held_receipt, &receipt)?;

    reopened.open(&project.path)?;
    assert!(!reopened.import_recovery_required);
    let documents = reopened.workspace.snapshot().documents;
    assert_eq!(
        documents
            .iter()
            .filter(|document| document.id == record.id)
            .count(),
        1
    );
    assert!(!crate::project::repository::has_import_recovery_receipt(
        &project.path
    )?);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn unconsumed_success_keeps_receipt_until_explicit_reopen() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("unconsumed.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Unconsumed import")?;
    let mut observer = ProjectService::new();
    observer.open(&project.path)?;

    let executor = Executor::new("unconsumed-import-test", 1, 1);
    service.execution.writes = Arc::clone(&executor);
    let preview = begin_stl_preview(&mut service, &source)?;
    finish_preview(&mut service, preview)?;
    let request = service.confirm_import_preview(preview, &source, "millimeters", false, None)?;

    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let manifest: serde_json::Value = serde_json::from_slice(&fs::read(&project.path)?)?;
        if manifest["imports"]
            .as_array()
            .is_some_and(|imports| !imports.is_empty())
            && crate::project::repository::has_import_recovery_receipt(&project.path)?
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "import was not published"
        );
        std::thread::sleep(Duration::from_millis(1));
    }

    drop(service);
    executor.close_and_wait();
    assert!(crate::project::repository::has_import_recovery_receipt(
        &project.path
    )?);
    assert_eq!(
        observer
            .save()
            .err()
            .ok_or("second service wrote during recovery")?
            .code(),
        "project.import_recovery_required"
    );

    observer.open(&project.path)?;
    let documents = observer.workspace.snapshot().documents;
    assert_eq!(
        documents
            .iter()
            .filter(|document| document.id == "import-1")
            .count(),
        1
    );
    assert!(!crate::project::repository::has_import_recovery_receipt(
        &project.path
    )?);
    assert!(request > 0);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn rejected_import_admission_restores_preview_for_retry() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let source = fixture.root.join("part.stl");
    write_triangle(&source)?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Retry")?;
    let preview = begin_stl_preview(&mut service, &source)?;
    finish_preview(&mut service, preview)?;
    let executor = Executor::new("import-admission-test", 1, 1);
    let (release, _) = block_executor(&executor)?;
    service.execution.writes = Arc::clone(&executor);

    assert!(
        service
            .confirm_import_preview(preview, &source, "millimeters", false, None)
            .is_err()
    );
    assert!(service.import_preview_ready(preview));
    release.send(())?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let request = loop {
        match service.confirm_import_preview(preview, &source, "millimeters", false, None) {
            Ok(request) => break request,
            Err(error) if error.detail().contains("background capacity exhausted") => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "executor did not drain"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(error.into()),
        }
    };
    finish_import(&mut service, request)?;
    executor.close_and_wait();
    assert_eq!(service.imports()?.len(), 1);
    Ok(())
}
