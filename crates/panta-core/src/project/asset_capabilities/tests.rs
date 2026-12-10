use super::{SourceGeometryCapability, SourceMeshCapability, source_geometry, source_mesh};
use crate::project::model::MeshAssetRef;
use crate::project::temp_directory;
use crate::project::{
    GridDataset, ImportRecord, NativeImportSource, OutcomeKind, ProjectOperation, ProjectService,
    VtuAssociation, VtuCell, VtuField, VtuTopology,
};
use panta_file_exchange::parser::geometry::GeometryImportInput;
use panta_mesh::{
    FieldAssociation, IndexedCell, IndexedMesh, MeshAsset, SurfaceMesh, SurfaceTriangle, TetMesh,
    Tetrahedron, encode_mesh_asset,
};
use std::fs;

fn finish_import(
    service: &mut ProjectService,
    request: u64,
) -> Result<ImportRecord, Box<dyn std::error::Error>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if let Some(record) = service.finish_import(request)? {
            return Ok(record);
        }
        assert!(std::time::Instant::now() < deadline, "import timed out");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn stored_asset(
    root: &std::path::Path,
    id: &str,
    mesh: MeshAsset,
    geometry: Option<super::super::geometry_import::GeometryAsset>,
) -> Result<MeshAssetRef, Box<dyn std::error::Error>> {
    let (bytes, digest) = encode_mesh_asset(&mesh)?;
    let relative_path = format!("assets/meshes/{id}.pmesh");
    let path = root.join(&relative_path);
    fs::create_dir_all(path.parent().ok_or("missing parent")?)?;
    fs::write(path, bytes)?;
    let kind = match mesh {
        MeshAsset::Surface(_) => "surface",
        MeshAsset::Indexed(_) => "indexed",
        MeshAsset::Volume(_) => "volume",
    };
    Ok(MeshAssetRef {
        id: id.to_owned(),
        revision: 3,
        format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
        kind: kind.to_owned(),
        relative_path,
        digest,
        units: "millimeters".to_owned(),
        source_revision: None,
        step_generation: None,
        volume_import: None,
        geometry,
        indexed_import: None,
    })
}

fn tetra_mesh(second: bool) -> IndexedMesh {
    let mut points = vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let mut cells = vec![IndexedCell::Tetrahedron([0, 1, 2, 3])];
    let mut labels = Vec::new();
    if second {
        points.extend([[10., 0., 0.], [11., 0., 0.], [10., 1., 0.], [10., 0., 1.]]);
        cells.push(IndexedCell::Tetrahedron([4, 5, 6, 7]));
        labels.push(panta_mesh::ScalarField {
            association: FieldAssociation::Cell,
            name: "region_id".to_owned(),
            units: String::new(),
            values: vec![Some(1.), Some(2.)],
        });
    }
    IndexedMesh {
        points,
        cells,
        labels,
    }
}

fn closed_triangle_mesh() -> IndexedMesh {
    let mut mesh = tetra_mesh(false);
    mesh.cells = vec![
        IndexedCell::Triangle([1, 2, 3]),
        IndexedCell::Triangle([0, 3, 2]),
        IndexedCell::Triangle([0, 1, 3]),
        IndexedCell::Triangle([0, 2, 1]),
    ];
    mesh
}

fn import_indexed_grid(
    service: &mut ProjectService,
    source: &std::path::Path,
    topology: IndexedMesh,
) -> Result<ImportRecord, Box<dyn std::error::Error>> {
    fs::write(source, b"native grid fixture")?;
    let scope = service.native_import_scope()?;
    let prepared = NativeImportSource::read(scope, source)?.prepare_xml_grid(GridDataset {
        topology,
        fields: Vec::new(),
        skipped_arrays: Vec::new(),
        time: None,
        millimetres_per_unit: Some(1.),
    })?;
    let request = service.begin_indexed_import(prepared, false, None)?;
    finish_import(service, request)
}

#[test]
#[cfg_attr(
    miri,
    ignore = "publishes compressed mesh sidecars through zstd native FFI"
)]
fn source_mesh_capability_uses_actual_cells_and_regions() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let root = &fixture.root;
    let triangle = SurfaceMesh {
        corner_normals: Vec::new(),
        triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
    };
    let tri3 = stored_asset(root, "tri3", MeshAsset::Surface(triangle), None)?;
    assert_eq!(source_mesh(root, &tri3)?.kind, SourceMeshCapability::Tri3);

    let indexed_tri3 = stored_asset(
        root,
        "indexed-tri3",
        MeshAsset::Indexed(IndexedMesh {
            points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            cells: vec![IndexedCell::Triangle([0, 1, 2])],
            labels: Vec::new(),
        }),
        None,
    )?;
    let indexed_tri3 = source_mesh(root, &indexed_tri3)?;
    assert_eq!(indexed_tri3.kind, SourceMeshCapability::Tri3);
    assert_eq!(indexed_tri3.region_count, None);

    let single = stored_asset(root, "single", MeshAsset::Indexed(tetra_mesh(false)), None)?;
    let single = source_mesh(root, &single)?;
    assert_eq!(single.kind, SourceMeshCapability::Tet4SingleRegion);
    assert_eq!(single.region_count, Some(1));

    let multi = stored_asset(root, "multi", MeshAsset::Indexed(tetra_mesh(true)), None)?;
    assert_eq!(
        source_mesh(root, &multi)?.kind,
        SourceMeshCapability::Tet4MultiRegion
    );
    let mut mixed_topology = tetra_mesh(false);
    mixed_topology.cells.extend([
        IndexedCell::Triangle([1, 2, 3]),
        IndexedCell::Triangle([0, 3, 2]),
        IndexedCell::Triangle([0, 1, 3]),
        IndexedCell::Triangle([0, 2, 1]),
    ]);
    let mixed = stored_asset(root, "mixed", MeshAsset::Indexed(mixed_topology), None)?;
    let mixed = source_mesh(root, &mixed)?;
    assert_eq!(mixed.kind, SourceMeshCapability::Mixed);
    assert_eq!(mixed.region_count, Some(1));

    let mut mixed_multi = tetra_mesh(true);
    mixed_multi.labels[0].values.extend([Some(0.); 8]);
    mixed_multi.cells.extend([
        IndexedCell::Triangle([1, 2, 3]),
        IndexedCell::Triangle([0, 3, 2]),
        IndexedCell::Triangle([0, 1, 3]),
        IndexedCell::Triangle([0, 2, 1]),
        IndexedCell::Triangle([5, 6, 7]),
        IndexedCell::Triangle([4, 7, 6]),
        IndexedCell::Triangle([4, 5, 7]),
        IndexedCell::Triangle([4, 6, 5]),
    ]);
    let mixed_multi = stored_asset(root, "mixed-multi", MeshAsset::Indexed(mixed_multi), None)?;
    let mixed_multi = source_mesh(root, &mixed_multi)?;
    assert_eq!(mixed_multi.kind, SourceMeshCapability::Mixed);
    assert_eq!(mixed_multi.region_count, Some(2));

    let embedded = stored_asset(
        root,
        "cad-embedded",
        MeshAsset::Surface(SurfaceMesh {
            corner_normals: Vec::new(),
            triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
        }),
        Some(geometry_asset(1)),
    )?;
    assert_eq!(
        source_geometry("step", &embedded),
        SourceGeometryCapability::PreciseCadWithEmbeddedTriangles
    );
    assert_eq!(
        source_mesh(root, &embedded)?.kind,
        SourceMeshCapability::Tri3
    );

    let precise = stored_asset(
        root,
        "cad-precise",
        MeshAsset::Surface(SurfaceMesh {
            corner_normals: Vec::new(),
            triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
        }),
        Some(geometry_asset(0)),
    )?;
    assert_eq!(
        source_geometry("step", &precise),
        SourceGeometryCapability::PreciseCad
    );
    assert_eq!(
        source_mesh(root, &precise)?.kind,
        SourceMeshCapability::None
    );

    let tessellated = stored_asset(
        root,
        "cad-tessellated",
        MeshAsset::Surface(SurfaceMesh {
            corner_normals: Vec::new(),
            triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
        }),
        None,
    )?;
    assert_eq!(
        source_geometry("step", &tessellated),
        SourceGeometryCapability::TessellatedCad
    );
    assert_eq!(
        source_geometry("stl", &tessellated),
        SourceGeometryCapability::TriangleSurface
    );
    Ok(())
}

fn geometry_asset(embedded_triangle_count: u64) -> super::super::geometry_import::GeometryAsset {
    super::super::geometry_import::GeometryAsset {
        id: "geometry-test".to_owned(),
        format_version: 1,
        relative_path: "assets/geometry/test.pbrep".to_owned(),
        digest: format!("sha256:{}", "a".repeat(64)),
        embedded_triangle_count,
    }
}

#[test]
#[cfg_attr(miri, ignore = "publishes compressed indexed and result sidecars")]
fn capability_fields_and_original_tet_binding_survive_reopen()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Asset capabilities")?;
    let source = fixture.root.join("part.vtu");
    fs::write(&source, b"decoder supplies this indexed fixture")?;
    let prepared = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_xml_grid(GridDataset {
            topology: VtuTopology {
                points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
                labels: Vec::new(),
            },
            fields: vec![VtuField {
                association: VtuAssociation::Cell,
                name: "pressure".to_owned(),
                units: "Pa".to_owned(),
                values: vec![Some(125.)],
            }],
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: Some(1.),
        })?;
    let request = service.begin_indexed_import(prepared, false, None)?;
    let record = finish_import(&mut service, request)?;
    let before = service
        .asset_capabilities(&record.id)?
        .ok_or("capabilities missing")?;
    assert_eq!(before.source_mesh, SourceMeshCapability::Tet4SingleRegion);
    assert_eq!(before.source_region_count, Some(1));
    assert!(before.can_reuse_original_tet);
    assert!(before.can_generate_volume_mesh);
    assert_eq!(before.result_fields.len(), 1);
    assert_eq!(
        before.result_fields[0].source_asset_id,
        before.source_asset_id
    );
    assert_eq!(
        before.result_fields[0].source_asset_revision,
        before.source_asset_revision
    );
    assert_eq!(before.result_fields[0].field.name, "pressure");
    assert_eq!(before.analysis_meshes.len(), 1);
    assert!(before.analysis_meshes[0].original_import);
    assert_eq!(
        before.analysis_meshes[0].asset_id,
        service
            .generated_volume_for_import(&record.id)
            .ok_or("original tet alias missing")?
            .0
    );

    drop(service);
    let mut reopened = ProjectService::new();
    reopened.open(&project.path)?;
    let after = reopened
        .asset_capabilities(&record.id)?
        .ok_or("reopened capabilities missing")?;
    assert_eq!(before.source_asset_id, after.source_asset_id);
    assert_eq!(before.source_asset_revision, after.source_asset_revision);
    assert_eq!(before.source_mesh, after.source_mesh);
    assert_eq!(before.source_region_count, after.source_region_count);
    assert_eq!(before.result_fields, after.result_fields);
    assert_eq!(before.analysis_meshes, after.analysis_meshes);
    assert!(after.can_reuse_original_tet);
    assert!(after.can_generate_volume_mesh);
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "publishes compressed mesh sidecars")]
fn legacy_indexed_sources_gain_remesh_capability_only_when_read()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Legacy indexed remesh")?;
    let source = fixture.root.join("closed.vtu");
    let record = import_indexed_grid(&mut service, &source, closed_triangle_mesh())?;
    let unopened_source = fixture.root.join("unopened.vtu");
    let unopened = import_indexed_grid(&mut service, &unopened_source, closed_triangle_mesh())?;
    let mut manifest: serde_json::Value = serde_json::from_slice(&fs::read(&project.path)?)?;
    for part in [&record, &unopened] {
        let indexed = manifest["mesh_assets"][&part.mesh_asset_id]["indexed_import"]
            .as_object_mut()
            .ok_or("missing indexed import")?;
        assert_eq!(indexed.remove("remesh"), Some("eligible".into()));
    }
    let legacy_manifest = serde_json::to_vec(&manifest)?;
    fs::write(&project.path, &legacy_manifest)?;
    fs::remove_file(&source)?;
    fs::remove_file(&unopened_source)?;

    let opened = service.open(&project.path)?;
    let blocked_reason = |service: &ProjectService, id: &str| {
        service
            .plan_settings(id)
            .map(|plan| plan.volume_mesh_blocked_reason)
            .ok_or("missing legacy plan")
    };
    assert_eq!(
        blocked_reason(&service, &record.id)?,
        Some("indexed-unverified")
    );
    assert_eq!(
        blocked_reason(&service, &unopened.id)?,
        Some("indexed-unverified")
    );

    service.open_import_document(&record.id, &record.display_name);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let outcomes = service.drain_asset_activations();
        if let Some(outcome) = outcomes
            .iter()
            .find(|outcome| outcome.import_id == record.id)
        {
            assert!(outcome.kind == OutcomeKind::Succeeded, "{}", outcome.detail);
            break;
        }
        assert!(std::time::Instant::now() < deadline, "activation timed out");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let plan = service.plan_settings(&record.id).ok_or("missing plan")?;
    assert!(plan.can_select_solid_3d && plan.can_generate_volume_mesh);
    assert_eq!(plan.volume_mesh_blocked_reason, None);
    let capabilities = service
        .asset_capabilities(&record.id)?
        .ok_or("missing capability")?;
    assert_eq!(
        capabilities.can_generate_volume_mesh,
        plan.can_generate_volume_mesh
    );
    assert!(!capabilities.can_reuse_original_tet);
    assert_eq!(
        blocked_reason(&service, &unopened.id)?,
        Some("indexed-unverified")
    );
    assert_eq!(fs::read(&project.path)?, legacy_manifest);

    let mut published = ProjectService::new();
    published.open_published(&project.path)?;
    assert_eq!(
        blocked_reason(&published, &record.id)?,
        Some("indexed-unverified")
    );
    let preview = published
        .asset_capabilities(&record.id)?
        .ok_or("missing published capability")?;
    assert!(preview.can_select_solid_3d && preview.can_generate_volume_mesh);
    assert_eq!(
        blocked_reason(&published, &record.id)?,
        preview.volume_mesh_blocked_reason
    );
    assert_eq!(
        blocked_reason(&published, &unopened.id)?,
        Some("indexed-unverified")
    );
    assert_eq!(fs::read(&project.path)?, legacy_manifest);

    let indexed_path = project.path.parent().ok_or("missing project root")?.join(
        manifest["mesh_assets"][&record.mesh_asset_id]["relative_path"]
            .as_str()
            .ok_or("missing indexed path")?,
    );
    let hidden_path = indexed_path.with_extension("hidden");
    fs::rename(&indexed_path, &hidden_path)?;
    let selection = service.begin_project_operation(ProjectOperation::SetAnalysisMeshType {
        expected_path: opened.path,
        expected_revision: opened.revision,
        import_id: record.id.clone(),
        mesh_type: "solid-3d".to_owned(),
    })?;
    let confirmation = service.finish_project_operation(selection.wait());
    fs::rename(&hidden_path, &indexed_path)?;
    let confirmed = confirmation?;
    let request = service.begin_import_volume_mesh(&record.id, 1.0)?;
    let mut expected = unit_tet_mesh();
    panta_mesh::orient_cavity_boundary(&mut expected)?;
    service.finish_project_operation(request.finish(Ok(expected.clone())))?;
    let (mesh, revision) = service
        .generated_volume_for_import(&record.id)
        .ok_or("missing generated grid")?;
    assert!(revision > confirmed.revision);
    let reopened = service.open(&project.path)?;
    assert_eq!(service.read_generated_volume_mesh(&mesh)?, expected);
    assert_eq!(
        blocked_reason(&service, &unopened.id)?,
        Some("indexed-unverified")
    );
    service.set_analysis_mesh_type(&reopened.path, reopened.revision, &unopened.id, "solid-3d")?;
    assert_eq!(blocked_reason(&service, &unopened.id)?, None);
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "publishes compressed mesh sidecars")]
fn labeled_indexed_tet_keeps_direct_reuse_when_remeshing_is_blocked()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Indexed boundary labels")?;
    let mut topology = tetra_mesh(false);
    topology.cells.extend(closed_triangle_mesh().cells);
    topology.labels.push(panta_mesh::ScalarField {
        association: FieldAssociation::Cell,
        name: "boundary_group_id".to_owned(),
        units: String::new(),
        values: vec![None, Some(7.), Some(7.), Some(9.), Some(9.)],
    });
    let record = import_indexed_grid(&mut service, &fixture.root.join("labeled.vtu"), topology)?;
    let snapshot = service.open(&project.path)?;
    let plan = service.plan_settings(&record.id).ok_or("missing plan")?;
    assert!(plan.can_select_solid_3d && !plan.can_generate_volume_mesh);
    assert_eq!(
        plan.volume_mesh_blocked_reason,
        Some("indexed-boundary-labels")
    );
    let capabilities = service
        .asset_capabilities(&record.id)?
        .ok_or("missing capability")?;
    assert!(capabilities.can_reuse_original_tet);
    let original = &capabilities.analysis_meshes[0];
    assert!(original.original_import && original.available);
    assert_eq!(
        service
            .read_generated_volume_mesh(&original.asset_id)?
            .boundary_group_count,
        2
    );
    service.set_analysis_mesh_type(&snapshot.path, snapshot.revision, &record.id, "solid-3d")?;
    assert!(matches!(
        service.begin_import_volume_mesh(&record.id, 1.0),
        Err(error) if error.to_string().contains("boundary labels")
    ));
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "publishes compressed geometry and indexed mesh assets")]
fn equivalent_cad_and_distinct_grid_capabilities_survive_reopen()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Source capabilities")?;
    let mut snapshots = Vec::new();
    for (name, embedded, expected_geometry, expected_mesh) in [
        (
            "exact.step",
            0,
            SourceGeometryCapability::PreciseCad,
            SourceMeshCapability::None,
        ),
        (
            "exact.iges",
            0,
            SourceGeometryCapability::PreciseCad,
            SourceMeshCapability::None,
        ),
        (
            "embedded.step",
            1,
            SourceGeometryCapability::PreciseCadWithEmbeddedTriangles,
            SourceMeshCapability::Tri3,
        ),
    ] {
        let source = fixture.root.join(name);
        fs::write(&source, b"native geometry fixture")?;
        let scope = service.native_import_scope()?;
        let prepared =
            NativeImportSource::read(scope, &source)?.prepare_geometry(GeometryImportInput {
                mesh: SurfaceMesh {
                    corner_normals: Vec::new(),
                    triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
                },
                layers: Vec::new(),
                brep: b"native geometry payload".to_vec(),
                embedded_triangle_count: embedded,
                can_mesh_solid: true,
                source_units: "millimeters".to_owned(),
            })?;
        let request = service.begin_geometry_import(prepared, false)?;
        let record = finish_import(&mut service, request)?;
        let snapshot = service
            .asset_capabilities(&record.id)?
            .ok_or("missing CAD capabilities")?;
        assert_eq!(snapshot.source_geometry, expected_geometry);
        assert_eq!(snapshot.source_mesh, expected_mesh);
        assert!(snapshot.can_generate_volume_mesh);
        assert!(!snapshot.can_reuse_original_tet);
        snapshots.push(snapshot);
    }
    let mut nonmanifold = closed_triangle_mesh();
    nonmanifold.points.push([1., 1., 0.]);
    nonmanifold.cells.push(IndexedCell::Triangle([0, 1, 4]));
    for (name, topology, expected_mesh, regions, blocked_reason) in [
        (
            "surface.vtp",
            IndexedMesh {
                points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                cells: vec![IndexedCell::Triangle([0, 1, 2])],
                labels: Vec::new(),
            },
            SourceMeshCapability::Tri3,
            None,
            "indexed-open-surface",
        ),
        (
            "nonmanifold.vtu",
            nonmanifold,
            SourceMeshCapability::Tri3,
            None,
            "indexed-nonmanifold-surface",
        ),
        (
            "regions.vtu",
            tetra_mesh(true),
            SourceMeshCapability::Tet4MultiRegion,
            Some(2),
            "indexed-multiple-regions",
        ),
    ] {
        let source = fixture.root.join(name);
        let record = import_indexed_grid(&mut service, &source, topology)?;
        let snapshot = service
            .asset_capabilities(&record.id)?
            .ok_or("missing grid capabilities")?;
        assert_eq!(snapshot.source_mesh, expected_mesh);
        assert_eq!(snapshot.source_region_count, regions);
        assert!(!snapshot.can_generate_volume_mesh && !snapshot.can_reuse_original_tet);
        assert_eq!(snapshot.volume_mesh_blocked_reason, Some(blocked_reason));
        let plan = service
            .plan_settings(&record.id)
            .ok_or("missing grid plan")?;
        assert_eq!(plan.volume_mesh_blocked_reason, Some(blocked_reason));
        snapshots.push(snapshot);
    }
    service.open(&project.path)?;
    for snapshot in snapshots {
        assert_eq!(
            service.asset_capabilities(&snapshot.import_id)?,
            Some(snapshot)
        );
    }
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "publishes compressed mesh sidecars through zstd native FFI"
)]
fn generated_mesh_revisions_remain_distinct_and_newest_is_bound()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Generated revisions")?;
    let source = fixture.root.join("part.stl");
    fs::write(
        &source,
        b"solid part\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid part\n",
    )?;
    let record = service.import_stl(&source, "millimeters", false)?;
    let current = service.current()?;
    service.set_analysis_mesh_type(&current.path, current.revision, &record.id, "solid-3d")?;
    for size in [2.0, 1.0] {
        let prepared = service.begin_import_volume_mesh(&record.id, size)?;
        service.finish_project_operation(prepared.finish(Ok(unit_tet_mesh())))?;
    }
    let revisions = service.volume_mesh_versions_for_import(&record.id);
    let (latest_id, latest_revision) = revisions.first().ok_or("newest mesh missing")?;
    let (_, previous_revision) = revisions.get(1).ok_or("older mesh missing")?;
    let (_, latest_digest) = service
        .generated_volume_provenance(latest_id)
        .ok_or("latest provenance missing")?;
    let (previous_id, previous_digest) = service
        .generated_volume_provenance(&revisions[1].0)
        .ok_or("older provenance missing")?;
    assert_eq!(previous_id, *previous_revision);
    let package_root = service
        .current()?
        .path
        .parent()
        .ok_or("project package root missing")?
        .to_path_buf();
    let archive_root = package_root.join("runs/fill").join(&record.id);
    write_failed_archive(
        &archive_root,
        "run-failed-1",
        latest_id,
        *latest_revision,
        &latest_digest,
        "failed",
    )?;
    write_failed_archive(
        &archive_root,
        "run-cancelled-2",
        latest_id,
        *latest_revision,
        &latest_digest,
        "cancelled",
    )?;
    write_failed_archive(
        &archive_root,
        "run-incomplete-3",
        latest_id,
        *latest_revision,
        &latest_digest,
        "incomplete",
    )?;
    let results = archive_root.join("run-incomplete-3/run/results");
    fs::create_dir_all(&results)?;
    fs::write(
        results.join("run-summary.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "example.result.v1",
            "status": "short_shot",
            "completed": false,
            "all_accepted_steps_converged": true,
            "final": {"time_s": 1.5, "geometric_fill_fraction": 0.75},
        }))?,
    )?;
    write_failed_archive(
        &archive_root,
        "run-damaged-6",
        latest_id,
        *latest_revision,
        &latest_digest,
        "completed",
    )?;
    fs::write(
        archive_root.join("run-damaged-6/mesh-provenance.json"),
        b"damaged provenance",
    )?;
    write_failed_archive(
        &archive_root,
        "run-damaged-terminal-11",
        latest_id,
        *latest_revision,
        &latest_digest,
        "completed",
    )?;
    fs::write(
        archive_root.join("run-damaged-terminal-11/job-state.json"),
        b"damaged terminal state",
    )?;
    let legacy_without_summary = archive_root.join("run-legacy-without-summary-12");
    fs::create_dir_all(legacy_without_summary.join("run/results"))?;
    fs::write(
        legacy_without_summary.join("mesh-provenance.json"),
        serde_json::to_vec(&serde_json::json!({
            "asset_id": latest_id,
            "mesh_revision": latest_revision,
            "source_digest": latest_digest,
        }))?,
    )?;
    for (directory, provenance) in [
        ("run-damaged-no-state-7", Some(&b"damaged provenance"[..])),
        ("run-missing-no-state-9", None),
    ] {
        let run = archive_root.join(directory);
        let run_results = run.join("run/results");
        fs::create_dir_all(&run_results)?;
        if let Some(provenance) = provenance {
            fs::write(run.join("mesh-provenance.json"), provenance)?;
        }
        fs::copy(
            results.join("run-summary.json"),
            run_results.join("run-summary.json"),
        )?;
    }
    fs::create_dir_all(archive_root.join("run-empty-registration-10"))?;
    write_failed_archive(
        &archive_root,
        "run-pending-7",
        latest_id,
        *latest_revision,
        &latest_digest,
        "failed",
    )?;
    fs::remove_file(archive_root.join("run-pending-7/job-state.json"))?;
    let pending_results = archive_root.join("run-pending-7/run/results");
    fs::create_dir_all(&pending_results)?;
    fs::copy(
        results.join("run-summary.json"),
        pending_results.join("run-summary.json"),
    )?;
    fs::create_dir_all(archive_root.join("run-damaged-pending-8"))?;
    fs::write(
        archive_root.join("run-damaged-pending-8/mesh-provenance.json"),
        b"damaged pending provenance",
    )?;
    write_failed_archive(
        &archive_root,
        "run-wrong-mesh-4",
        &revisions[1].0,
        *latest_revision,
        &previous_digest,
        "failed",
    )?;
    let other_source = fixture.root.join("other-part.stl");
    fs::write(
        &other_source,
        b"solid other\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 2 0 0\nvertex 0 2 0\nendloop\nendfacet\nendsolid other\n",
    )?;
    let other_record = service.import_stl(&other_source, "millimeters", false)?;
    let current = service.current()?;
    service.set_analysis_mesh_type(
        &current.path,
        current.revision,
        &other_record.id,
        "solid-3d",
    )?;
    let prepared = service.begin_import_volume_mesh(&other_record.id, 1.0)?;
    service.finish_project_operation(prepared.finish(Ok(unit_tet_mesh())))?;
    let (other_mesh, other_revision) = service
        .generated_volume_for_import(&other_record.id)
        .ok_or("other volume mesh missing")?;
    let (_, other_digest) = service
        .generated_volume_provenance(&other_mesh)
        .ok_or("other provenance missing")?;
    write_failed_archive(
        &archive_root,
        "run-wrong-owner-5",
        &other_mesh,
        other_revision,
        &other_digest,
        "failed",
    )?;
    let capabilities = service
        .asset_capabilities(&record.id)?
        .ok_or("capabilities missing")?;
    assert!(capabilities.can_generate_volume_mesh);
    assert_eq!(capabilities.analysis_meshes.len(), 2);
    assert!(capabilities.analysis_meshes[0].revision > capabilities.analysis_meshes[1].revision);
    assert!(capabilities.analysis_meshes[0].bound);
    assert!(capabilities.analysis_meshes[0].available);
    assert!(
        capabilities
            .analysis_meshes
            .iter()
            .all(|mesh| mesh.generated)
    );
    assert_ne!(
        (
            &capabilities.analysis_meshes[0].asset_id,
            capabilities.analysis_meshes[0].revision
        ),
        (
            &capabilities.analysis_meshes[1].asset_id,
            capabilities.analysis_meshes[1].revision
        )
    );
    assert_eq!(capabilities.fill_jobs.len(), 3);
    assert!(capabilities.fill_jobs.iter().all(|job| {
        job.asset_id == *latest_id
            && job.mesh_revision == *latest_revision
            && job.mesh_available
            && std::path::Path::new(&job.directory).starts_with(&archive_root)
    }));
    let incomplete = capabilities
        .fill_jobs
        .iter()
        .find(|job| std::path::Path::new(&job.directory).ends_with("run-incomplete-3"))
        .ok_or("incomplete archive identity was lost")?;
    assert!(incomplete.mesh_available);
    let mut reopened = ProjectService::new();
    reopened.open(&current.path)?;
    let reopened_capabilities = reopened
        .asset_capabilities(&record.id)?
        .ok_or("reopened capabilities missing")?;
    assert_eq!(capabilities, reopened_capabilities);
    let history = crate::solver::FillHistoryRun::load(&current.path, &record.id)?;
    let incomplete = history
        .iter()
        .find(|run| {
            run.update
                .directory
                .as_ref()
                .is_some_and(|path| path.ends_with("run-incomplete-3"))
        })
        .ok_or("incomplete archive history was lost")?;
    assert_eq!(
        incomplete.update.stage,
        crate::solver::FillStage::Incomplete
    );
    assert!(incomplete.update.frames.is_empty());
    assert!(
        incomplete
            .unavailable_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("no readable result frames"))
    );
    let missing_summary = history
        .iter()
        .find(|run| run.update.directory.as_deref() == Some(legacy_without_summary.as_path()))
        .ok_or("history dropped the legacy job without a summary")?;
    assert_eq!(
        missing_summary.unavailable_reason.as_deref(),
        Some("The archived job is missing its result summary or final frame.")
    );
    for (directory, expected_stage) in [
        ("run-wrong-owner-5", None),
        ("run-damaged-6", None),
        (
            "run-damaged-terminal-11",
            Some(crate::solver::FillStage::Failed),
        ),
        (
            "run-damaged-no-state-7",
            Some(crate::solver::FillStage::Failed),
        ),
        (
            "run-missing-no-state-9",
            Some(crate::solver::FillStage::Failed),
        ),
    ] {
        let run = history
            .iter()
            .find(|run| {
                run.update
                    .directory
                    .as_ref()
                    .is_some_and(|path| path.ends_with(directory))
            })
            .ok_or_else(|| format!("history dropped the diagnostic for {directory}"))?;
        assert!(run.update.frames.is_empty());
        assert!(run.unavailable_reason.is_some());
        if let Some(expected_stage) = expected_stage {
            assert_eq!(run.update.stage, expected_stage);
        }
    }
    for directory in [
        "run-pending-7",
        "run-damaged-pending-8",
        "run-empty-registration-10",
    ] {
        assert!(!history.iter().any(|run| {
            run.update
                .directory
                .as_ref()
                .is_some_and(|path| path.ends_with(directory))
        }));
    }
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "uses native compression for project mesh sidecars")]
fn unreadable_volume_remains_identified_but_unavailable_in_capabilities()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let (service, part, asset_id) = project_with_analysis_volume(&fixture.root)?;
    let state = service.current.as_ref().ok_or("project missing")?;
    let root = state.path.parent().ok_or("package directory missing")?;
    let (revision, digest) = service
        .generated_volume_provenance(&asset_id)
        .ok_or("volume provenance missing")?;
    let asset = state.mesh_assets.get(&asset_id).ok_or("volume missing")?;
    let volume_file = root.join(&asset.relative_path);
    let original_bytes = fs::read(&volume_file)?;
    let archive_root = root.join("runs/fill").join(&part.id);
    write_failed_archive(
        &archive_root,
        "run-failed-a",
        &asset_id,
        revision,
        &digest,
        "failed",
    )?;
    write_failed_archive(
        &archive_root,
        "run-cancelled-b",
        &asset_id,
        revision,
        &digest,
        "cancelled",
    )?;

    let check = |expected| -> Result<(), Box<dyn std::error::Error>> {
        let capabilities = service
            .asset_capabilities(&part.id)?
            .ok_or("capabilities missing")?;
        let mesh = capabilities
            .analysis_meshes
            .iter()
            .find(|mesh| mesh.asset_id == asset_id && mesh.revision == revision)
            .ok_or("volume identity disappeared")?;
        assert_eq!(mesh.available, expected);
        assert!(mesh.bound);
        assert_eq!(capabilities.fill_jobs.len(), 2);
        for job in &capabilities.fill_jobs {
            assert_eq!(job.asset_id, asset_id);
            assert_eq!(job.mesh_revision, revision);
            assert_eq!(job.mesh_available, expected);
        }
        Ok(())
    };
    check(true)?;

    // 替换为另一份可解码的体网格，文件存在且格式正确，只有完整校验才能验证其归属。
    let mut other_mesh = unit_tet_mesh();
    other_mesh.nodes[1][0] = 2.0;
    let (valid_unrelated_mesh, _) = encode_mesh_asset(&MeshAsset::Volume(other_mesh))?;
    for bytes in [b"not a mesh".as_slice(), valid_unrelated_mesh.as_slice()] {
        fs::write(&volume_file, bytes)?;
        assert!(service.read_generated_volume_mesh(&asset_id).is_err());
        check(false)?;
    }
    fs::remove_file(&volume_file)?;
    check(false)?;
    fs::write(&volume_file, original_bytes)?;
    check(true)?;
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "uses native compression for project mesh sidecars")]
fn legacy_fill_identity_survives_missing_final_frame() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let (service, part, asset_id) = project_with_analysis_volume(&fixture.root)?;
    let project = service.current()?.path;
    let root = project.parent().ok_or("package directory missing")?;
    let (revision, digest) = service
        .generated_volume_provenance(&asset_id)
        .ok_or("volume provenance missing")?;
    let legacy_job = root.join("runs/fill").join(&part.id).join("run-legacy");
    let results = legacy_job.join("run/results");
    fs::create_dir_all(&results)?;
    fs::write(
        legacy_job.join("mesh-provenance.json"),
        serde_json::to_vec(&serde_json::json!({
            "asset_id": asset_id,
            "mesh_revision": revision,
            "source_digest": digest,
        }))?,
    )?;
    let summary = results.join("run-summary.json");
    let mut completed = serde_json::json!({
        "schema": "example.result.v1",
        "status": "completed",
        "completed": true,
        "all_accepted_steps_converged": true,
        "final": {"time_s": 1.5, "geometric_fill_fraction": 1.0},
    });
    fs::write(&summary, serde_json::to_vec(&completed)?)?;

    let capabilities = service
        .asset_capabilities(&part.id)?
        .ok_or("capabilities missing")?;
    let [job] = capabilities.fill_jobs.as_slice() else {
        return Err("missing validated legacy job identity".into());
    };
    assert_eq!(job.asset_id, asset_id);
    assert_eq!(job.mesh_revision, revision);
    assert_eq!(std::path::Path::new(&job.directory), legacy_job);
    assert!(job.mesh_available);
    let history = crate::solver::FillHistoryRun::load(&project, &part.id)?;
    let [run] = history.as_slice() else {
        return Err("missing legacy history diagnostic".into());
    };
    assert!(run.update.frames.is_empty());
    assert_eq!(
        run.unavailable_reason.as_deref(),
        Some("The archived job is missing its result summary or final frame.")
    );

    #[cfg(unix)]
    {
        let outside_run = fixture.root.join("outside-run");
        fs::create_dir_all(outside_run.join("results"))?;
        fs::copy(&summary, outside_run.join("results/run-summary.json"))?;
        let linked_job = legacy_job.with_file_name("run-linked-legacy");
        fs::create_dir(&linked_job)?;
        fs::copy(
            legacy_job.join("mesh-provenance.json"),
            linked_job.join("mesh-provenance.json"),
        )?;
        std::os::unix::fs::symlink(outside_run, linked_job.join("run"))?;
    }

    completed["final"]["geometric_fill_fraction"] = serde_json::json!(2.0);
    fs::write(&summary, serde_json::to_vec(&completed)?)?;
    let invalid_summary = service
        .asset_capabilities(&part.id)?
        .ok_or("capabilities missing")?;
    assert!(invalid_summary.fill_jobs.is_empty());
    Ok(())
}

fn project_with_analysis_volume(
    root: &std::path::Path,
) -> Result<(ProjectService, ImportRecord, String), Box<dyn std::error::Error>> {
    let mut service = ProjectService::new();
    service.create(root, "Volume capability")?;
    let source = root.join("part.stl");
    fs::write(&source, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    let part = service.import_stl(&source, "millimeters", false)?;
    let current = service.current()?;
    service.set_analysis_mesh_type(&current.path, current.revision, &part.id, "solid-3d")?;
    let prepared = service.begin_import_volume_mesh(&part.id, 1.0)?;
    service.finish_project_operation(prepared.finish(Ok(unit_tet_mesh())))?;
    let (asset_id, _) = service
        .generated_volume_for_import(&part.id)
        .ok_or("volume mesh missing")?;
    Ok((service, part, asset_id))
}

fn write_failed_archive(
    root: &std::path::Path,
    directory: &str,
    asset_id: &str,
    mesh_revision: u64,
    source_digest: &str,
    stage: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = root.join(directory);
    fs::create_dir_all(&path)?;
    fs::write(
        path.join("mesh-provenance.json"),
        serde_json::to_vec(&serde_json::json!({
            "asset_id": asset_id,
            "mesh_revision": mesh_revision,
            "source_digest": source_digest,
            "requires_terminal_state": true,
        }))?,
    )?;
    fs::write(
        path.join("job-state.json"),
        serde_json::to_vec(&serde_json::json!({
            "stage": stage,
            "detail": "",
            "finished_ms": 1,
        }))?,
    )?;
    Ok(())
}

fn unit_tet_mesh() -> TetMesh {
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
