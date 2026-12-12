use super::*;
use crate::project::{ProjectService, VtuAssociation, VtuCell, temp_directory};
use panta_file_exchange::export::write_pvd_index;
use std::fs;
use std::time::{Duration, Instant};

fn source(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let directory = root.join("collection");
    fs::create_dir_all(&directory)?;
    let mut entries = Vec::new();
    for (index, time_s) in [0.0, 0.125, 1.25].into_iter().enumerate() {
        let file = format!("frame{index}.vtu");
        fs::write(directory.join(&file), [index as u8])?;
        entries.push(Frame { time_s, file });
    }
    let index = directory.join("run.pvd");
    write_pvd_index(&mut fs::File::create(&index)?, &entries)?;
    Ok(index)
}

fn decode(bytes: &[u8]) -> Result<DecodedXmlGrid, ProjectError> {
    let (size, millimetres_per_unit, name, association, values) = match bytes {
        [0] => (
            1.0,
            Some(1.0),
            "fill_fraction",
            VtuAssociation::Point,
            vec![Some(0.0), Some(0.5), Some(1.0), None],
        ),
        [1] => (
            0.1,
            Some(10.0),
            "temperature",
            VtuAssociation::Point,
            vec![Some(290.0), Some(310.0), Some(330.0), Some(350.0)],
        ),
        [2] => (
            1.0,
            None,
            "pressure",
            VtuAssociation::Cell,
            vec![Some(100.0)],
        ),
        _ => {
            return Err(ProjectError::ImportParseFailed(
                "unknown fixture".to_owned(),
            ));
        }
    };
    Ok(DecodedXmlGrid {
        skipped_arrays: Vec::new(),
        dataset: GridDataset {
            topology: IndexedMesh {
                points: vec![[0.; 3], [size, 0., 0.], [0., size, 0.], [0., 0., size]],
                cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
                labels: Vec::new(),
            },
            fields: vec![
                ScalarField {
                    association,
                    name: name.to_owned(),
                    units: if name == "pressure" { "Pa" } else { "" }.to_owned(),
                    values,
                },
                ScalarField {
                    association: VtuAssociation::Point,
                    name: "mesh_nodes".to_owned(),
                    units: String::new(),
                    values: vec![Some(41.0), Some(51.0), Some(3.0), Some(8.0)],
                },
            ],
            skipped_arrays: Vec::new(),
            time: Some(99.0),
            millimetres_per_unit,
        },
        point_id_array: Some("mesh_nodes".to_owned()),
        cell_id_array: None,
    })
}

fn wait_for_commit(
    project: &mut ProjectService,
    request: u64,
) -> Result<super::super::ImportRecord, ProjectError> {
    // Miri 解释执行多帧预检与文件操作，超时只用于报告后台任务未完成。
    let deadline = Instant::now() + Duration::from_secs(if cfg!(miri) { 30 } else { 2 });
    loop {
        if let Some(record) = project.finish_import(request)? {
            return Ok(record);
        }
        assert!(Instant::now() < deadline, "PVD import timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn reopens_shared_grid_and_frame_specific_results() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Fixed grid")?;
    let index = source(&fixture.root)?;
    let preview =
        NativeImportSource::read(service.native_import_scope()?, &index)?.prepare_pvd(decode)?;
    assert_eq!(preview.coordinate_scale_mm(), None);
    let request = service.begin_indexed_import(preview, false, Some(1.0))?;
    let record = wait_for_commit(&mut service, request)?;
    drop(service);
    fs::remove_dir_all(index.parent().ok_or("missing collection parent")?)?;

    let mut reopened = ProjectService::new();
    reopened.open(&project.path)?;
    let package = project.path.parent().ok_or("missing project package")?;
    assert_eq!(fs::read_dir(package.join("assets/meshes"))?.count(), 1);
    assert_eq!(fs::read_dir(package.join("assets/results"))?.count(), 3);
    assert_eq!(reopened.imported_vtu_times(&record.id), [0.0, 0.125, 1.25]);
    let capabilities = reopened
        .asset_capabilities(&record.id)?
        .ok_or("asset capabilities missing")?;
    assert_eq!(
        capabilities
            .result_fields
            .iter()
            .map(|field| (field.frame, field.field.name.as_str(), field.time_s))
            .collect::<Vec<_>>(),
        [
            (0, "fill_fraction", Some(0.0)),
            (0, "mesh_nodes", Some(0.0)),
            (1, "temperature", Some(0.125)),
            (1, "mesh_nodes", Some(0.125)),
            (2, "pressure", Some(1.25)),
            (2, "mesh_nodes", Some(1.25)),
        ]
    );
    assert_eq!(
        reopened.imported_vtu_fields(&record.id)[0].name,
        "fill_fraction"
    );
    assert_eq!(
        reopened.imported_vtu_fields_at(&record.id, 1)[0].name,
        "temperature"
    );
    assert_eq!(reopened.imported_vtu_fields_at(&record.id, 1).len(), 2);
    assert_eq!(
        reopened.imported_vtu_fields_at(&record.id, 2)[0].units,
        "Pa"
    );
    let mid = reopened.vtu_display_input_at(&record.id, 1, 0)?.read()?;
    let last = reopened.vtu_display_input_at(&record.id, 2, 0)?.read()?;
    assert!(std::ptr::eq(mid.mesh(), last.mesh()));
    assert_eq!(mid.association, VtuAssociation::Point);
    assert_eq!(mid.range, [290.0, 350.0]);
    assert_eq!(mid.values, [290.0, 330.0, 310.0, 350.0]);
    assert_eq!(last.association, VtuAssociation::Cell);
    assert_eq!(last.range, [100.0; 2]);
    assert_eq!(last.values, [100.0; 4]);
    let (_, middle_dataset) = reopened.read_imported_vtu_dataset_frame(&record.id, true, 1)?;
    assert_eq!(
        middle_dataset
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        ["temperature", "mesh_nodes"]
    );
    assert_eq!(
        middle_dataset.fields[0].values,
        [Some(290.0), Some(310.0), Some(330.0), Some(350.0)]
    );
    assert_eq!(
        middle_dataset.fields[1].values,
        [Some(41.0), Some(51.0), Some(3.0), Some(8.0)]
    );
    let (_, dataset) = reopened.read_imported_vtu_dataset_frame(&record.id, true, 2)?;
    assert_eq!(dataset.time, Some(1.25));
    assert_eq!(dataset.topology.points[1], [1.0, 0.0, 0.0]);
    assert_eq!(dataset.fields[0].values, [Some(100.0)]);
    Ok(())
}

#[test]
fn rejects_geometry_numbering_units_and_stale_sources_without_publication()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Rejected frames")?;
    let manifest = fs::read(&project.path)?;
    let index = source(&fixture.root)?;
    let prepare =
        |service: &ProjectService| NativeImportSource::read(service.native_import_scope()?, &index);

    let invalid = prepare(&service)?.prepare_pvd(|bytes| {
        let mut frame = decode(bytes)?;
        if bytes == [1] {
            frame.dataset.fields[1].values.swap(1, 2);
        }
        Ok(frame)
    });
    assert!(matches!(
        invalid,
        Err(ProjectError::ImportParseFailed(detail))
            if detail.contains("frame1.vtu") && detail.contains("numbering")
    ));
    let invalid = prepare(&service)?.prepare_pvd(|bytes| {
        let mut frame = decode(bytes)?;
        if bytes == [1] {
            frame.dataset.topology.cells[0] = VtuCell::Tetrahedron([0, 2, 1, 3]);
        }
        Ok(frame)
    });
    assert!(matches!(
        invalid,
        Err(ProjectError::ImportParseFailed(detail))
            if detail.contains("frame1.vtu") && detail.contains("connectivity")
    ));
    let preview = prepare(&service)?.prepare_pvd(|bytes| {
        let mut frame = decode(bytes)?;
        if bytes == [1] {
            frame.dataset.topology.points[1][0] = 0.2;
        }
        Ok(frame)
    })?;
    let request = service.begin_indexed_import(preview, false, Some(1.0))?;
    assert!(matches!(
        wait_for_commit(&mut service, request),
        Err(ProjectError::ImportParseFailed(detail))
            if detail.contains("frame1.vtu") && detail.contains("coordinates")
    ));
    let preview = prepare(&service)?.prepare_pvd(decode)?;
    let request = service.begin_indexed_import(preview, false, None)?;
    assert!(matches!(
        wait_for_commit(&mut service, request),
        Err(ProjectError::ImportUnsupportedUnits(detail)) if detail.contains("frame2.vtu")
    ));
    let preview = prepare(&service)?.prepare_pvd(decode)?;
    let last = index.with_file_name("frame2.vtu");
    fs::write(&last, [9])?;
    let request = service.begin_indexed_import(preview, false, Some(1.0))?;
    assert!(matches!(
        wait_for_commit(&mut service, request),
        Err(ProjectError::ImportSourceChanged(detail)) if detail.contains("frame2.vtu")
    ));
    fs::remove_file(&last)?;
    assert!(matches!(
        prepare(&service)?.prepare_pvd(decode),
        Err(ProjectError::ImportFileMissing(detail)) if detail.contains("frame2.vtu")
    ));
    assert!(service.imports()?.is_empty());
    assert_eq!(fs::read(&project.path)?, manifest);
    let package = project.path.parent().ok_or("missing project package")?;
    assert!(
        !package
            .join("assets/meshes/mesh-import-1-r1.pmesh")
            .exists()
    );
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn rolls_back_the_grid_and_earlier_results_on_late_write_failure()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let index = source(&fixture.root)?;
    let mut baseline = ProjectService::new();
    let saved = baseline.create(&fixture.root, "Baseline result paths")?;
    let preview =
        NativeImportSource::read(baseline.native_import_scope()?, &index)?.prepare_pvd(decode)?;
    let request = baseline.begin_indexed_import(preview, false, Some(1.0))?;
    let record = wait_for_commit(&mut baseline, request)?;
    let manifest: serde_json::Value = serde_json::from_slice(&fs::read(&saved.path)?)?;
    let asset = &manifest["mesh_assets"][&record.mesh_asset_id];
    let frames = &asset["indexed_import"]["series"];
    let grid = asset["relative_path"].as_str().ok_or("missing grid path")?;
    let earlier = frames[0]["results"]["relative_path"]
        .as_str()
        .ok_or("missing first result path")?;
    let obstructed = frames[1]["results"]["relative_path"]
        .as_str()
        .ok_or("missing second result path")?;

    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Interrupted publication")?;
    let manifest = fs::read(&project.path)?;
    let package = project.path.parent().ok_or("missing project package")?;
    let obstruction = package.join(obstructed);
    fs::create_dir_all(&obstruction)?;
    let preview =
        NativeImportSource::read(service.native_import_scope()?, &index)?.prepare_pvd(decode)?;
    let request = service.begin_indexed_import(preview, false, Some(1.0))?;
    assert!(matches!(
        wait_for_commit(&mut service, request),
        Err(ProjectError::ImportAssetWriteFailed(_))
    ));
    assert_eq!(fs::read(&project.path)?, manifest);
    assert!(service.imports()?.is_empty());
    assert!(!package.join(grid).exists());
    assert!(!package.join(earlier).exists());
    assert!(obstruction.is_dir());
    Ok(())
}

#[test]
#[cfg(unix)]
fn rejects_frame_symlink_outside_the_collection() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Source boundary")?;
    let index = source(&fixture.root)?;
    let outside = fixture.root.join("outside.vtu");
    fs::write(&outside, [2])?;
    let link = index.with_file_name("frame2.vtu");
    fs::remove_file(&link)?;
    std::os::unix::fs::symlink(outside, &link)?;
    let preview =
        NativeImportSource::read(service.native_import_scope()?, &index)?.prepare_pvd(decode);
    assert!(matches!(
        preview,
        Err(ProjectError::ImportInvalidFile(detail)) if detail.contains("frame2.vtu")
    ));
    assert!(service.imports()?.is_empty());
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn repeated_coordinates_share_storage_only_with_the_same_units()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Repeated points")?;
    let index = source(&fixture.root)?;
    let preview =
        NativeImportSource::read(service.native_import_scope()?, &index)?.prepare_pvd(|bytes| {
            match bytes {
                [1] => decode(&[0]),
                _ => decode(bytes),
            }
        })?;
    let series = preview.series.as_ref().ok_or("missing series preview")?;
    assert!(series.next[0].points.is_none());
    assert!(series.next[1].points.is_some());
    assert!(series.requires_coordinate_scale());
    assert!(
        series.next[0]
            .validate_coordinates(&preview.data.topology, None, || true)
            .is_err()
    );
    let request = service.begin_indexed_import(preview, false, Some(1.0))?;
    let record = wait_for_commit(&mut service, request)?;
    assert_eq!(service.imported_vtu_times(&record.id), [0.0, 0.125, 1.25]);
    let fields = service.imported_vtu_fields_at(&record.id, 1);
    assert_eq!(fields[0].name, "fill_fraction");
    Ok(())
}
