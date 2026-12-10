use super::model::validate_name;
use super::{
    DocumentState, ProjectCommand, ProjectError, ProjectService, SurfaceMeshCache, temp_directory,
};
use crate::fsm::open_saved_stl::{ActivationCoordinator, ActivationRequest, OUTCOME_CAPACITY};
use panta_file_exchange::import::ImportRecord;
use panta_mesh::SurfaceMesh;
use std::path::PathBuf;
use std::sync::Arc;

fn mesh(triangle_count: usize) -> SurfaceMesh {
    SurfaceMesh {
        corner_normals: Vec::new(),
        triangles: vec![[[0.0; 3]; 3]; triangle_count],
    }
}

#[test]
fn mesh_cache_evicts_the_least_recently_used_inactive_asset() {
    let triangle_bytes = std::mem::size_of::<[[f64; 3]; 3]>();
    let mut service = ProjectService::with_mesh_cache_budget(triangle_bytes * 2);
    service.mesh_cache.insert_active("a".to_owned(), mesh(1));
    service.mesh_cache.insert_active("b".to_owned(), mesh(1));
    assert!(service.mesh_cache.activate("a"));
    service.mesh_cache.insert_active("c".to_owned(), mesh(1));

    let mut residents = service.mesh_cache.resident_ids();
    residents.sort();
    assert_eq!(residents, ["a", "c"]);
    assert_eq!(service.mesh_cache.retained_bytes(), triangle_bytes * 2);
}

#[test]
fn mesh_cache_keeps_one_active_mesh_even_when_it_exceeds_budget() {
    let mut cache = SurfaceMeshCache::with_budget(0);
    cache.insert_active("large".to_owned(), mesh(2));

    assert_eq!(cache.resident_ids(), ["large"]);
    assert_eq!(
        cache.retained_bytes(),
        std::mem::size_of::<[[f64; 3]; 3]>() * 2
    );
    cache.deactivate();
    assert!(cache.resident_ids().is_empty());
}

#[test]
fn open_command_uses_the_project_service_open_flow() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut creator = ProjectService::new();
    let created = creator.create(&fixture.root, "Opened by command")?;
    let mut service = ProjectService::new();

    let opened = service.execute(ProjectCommand::Open {
        path: created.path.clone(),
    })?;

    assert_eq!(opened, created);
    assert_eq!(service.current()?, opened);
    Ok(())
}

#[test]
fn replacing_project_cancels_old_runtime_scope() -> Result<(), Box<dyn std::error::Error>> {
    use crate::runtime::{RuntimeCommitError, RuntimeValue};
    use std::collections::BTreeMap;

    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "First")?;
    let first_context = service.runtime_context().ok_or("runtime context missing")?;
    let first_generation = first_context.generation();
    let first_scope = first_context.capture_task_scope();

    service.create(&fixture.root, "Second")?;

    assert!(first_scope.is_cancelled());
    assert!(
        !service
            .runtime_context()
            .ok_or("replacement runtime context missing")?
            .accepts(&first_scope)
    );
    assert!(
        service
            .runtime_context()
            .ok_or("replacement runtime context missing")?
            .generation()
            > first_generation
    );
    assert_eq!(
        service.commit_runtime_variables(
            &first_scope,
            BTreeMap::from([("stale".to_owned(), RuntimeValue::Integer(1))]),
        ),
        Err(RuntimeCommitError::StaleContext)
    );
    assert!(
        service
            .runtime_context()
            .ok_or("replacement runtime context missing")?
            .variables()
            .is_empty()
    );
    Ok(())
}

#[test]
fn dropping_project_service_cancels_runtime_scopes() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let scope = {
        let mut service = ProjectService::new();
        service.create(&fixture.root, "Closing")?;
        service
            .runtime_context()
            .ok_or("runtime context missing")?
            .capture_task_scope()
    };

    assert!(scope.is_cancelled());
    Ok(())
}

#[test]
fn activating_resident_mesh_keeps_the_selected_asset_resident() {
    let triangle_bytes = std::mem::size_of::<[[f64; 3]; 3]>();
    let mut service = ProjectService::with_mesh_cache_budget(triangle_bytes * 3);
    service.mesh_cache.insert_active("a".to_owned(), mesh(1));
    service.mesh_cache.insert_active("b".to_owned(), mesh(1));

    assert!(service.activate_mesh_document("a"));
    service.mesh_cache.insert_active("c".to_owned(), mesh(2));

    assert!(service.mesh_for_import("a").is_some());
    assert!(service.mesh_for_import("b").is_none());
    assert!(service.mesh_for_import("c").is_some());
}

#[test]
fn activating_missing_mesh_keeps_the_current_mesh_unchanged() {
    let mut service = ProjectService::new();
    service
        .mesh_cache
        .insert_active("resident".to_owned(), mesh(1));

    assert!(!service.activate_mesh_document("missing"));
    assert_eq!(
        service
            .mesh_for_import("resident")
            .map(|mesh| mesh.triangles.len()),
        Some(1)
    );
    assert_eq!(service.resident_mesh_ids(), ["resident"]);
}

#[test]
fn closing_mesh_document_releases_runtime_data_without_touching_imports() {
    let mut service = ProjectService::new();
    service
        .mesh_cache
        .insert_active("import-1".to_owned(), mesh(1));
    service.activation_attempts.insert("import-1".to_owned(), 7);

    service.release_mesh_document("import-1");

    assert!(service.mesh_for_import("import-1").is_none());
    assert!(service.resident_mesh_ids().is_empty());
    assert!(!service.is_current_activation_attempt("import-1", 7));
}

#[test]
fn superseded_activation_cannot_replace_or_finish_the_current_mesh() {
    let mut service = ProjectService::new();
    service.activation_attempts.insert("import-1".to_owned(), 2);

    assert!(!service.cache_activation_result("import-1", 1, mesh(1)));
    service.finish_asset_activation("import-1", 1);
    assert!(service.mesh_for_import("import-1").is_none());
    assert!(service.is_current_activation_attempt("import-1", 2));

    assert!(service.cache_activation_result("import-1", 2, mesh(2)));
    assert_eq!(
        service
            .mesh_for_import("import-1")
            .map(|mesh| mesh.triangles.len()),
        Some(2)
    );
    assert!(!service.is_current_activation_attempt("import-1", 2));
}

#[test]
fn activation_admission_failure_is_mapped_without_recording_an_attempt()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Activation backlog")?;
    let state = service
        .current
        .as_mut()
        .ok_or("created project state missing")?;
    state.imports.push(ImportRecord {
        record_version: super::IMPORT_RECORD_VERSION,
        parser_version: 1,
        id: "import-overflow".to_owned(),
        display_name: "part".to_owned(),
        source_name: "part.stl".to_owned(),
        source_path: String::new(),
        source_digest: None,
        source_size_bytes: 0,
        source_modified_unix_ms: None,
        mesh_asset_id: "mesh-overflow".to_owned(),
        format: "stl".to_owned(),
        mesh_type: "midplane".to_owned(),
        units: "millimeters".to_owned(),
        show_import_log: false,
        triangle_count: 1,
        dimensions: [1.0, 1.0, 0.0],
        geometry_layers: Default::default(),
    });
    state.mesh_assets.insert(
        "mesh-overflow".to_owned(),
        super::model::MeshAssetRef {
            id: "mesh-overflow".to_owned(),
            revision: 1,
            format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
            kind: "surface".to_owned(),
            relative_path: "assets/meshes/overflow.pmesh".to_owned(),
            digest: "sha256:test".to_owned(),
            units: "millimeters".to_owned(),
            source_revision: None,
            step_generation: None,
            volume_import: None,
            geometry: None,
            indexed_import: None,
        },
    );

    let coordinator = Arc::new(ActivationCoordinator::default());
    for index in 0..OUTCOME_CAPACITY {
        let import_id = format!("queued-{index}");
        assert!(
            coordinator
                .begin_with(
                    &import_id,
                    ActivationRequest {
                        project_root: PathBuf::from("unused-project"),
                        relative_path: "unused.pmesh".to_owned(),
                        expected_digest: "sha256:test".to_owned(),
                        check_legacy_remesh: false,
                    },
                    |_, _, _, _| Ok(()),
                )
                .is_ok(),
            "coordinator rejected before reaching its configured capacity"
        );
    }
    service.activation = coordinator;

    // 元数据投影和准入不探测文件系统；路径校验只由已准入 worker 执行。
    std::fs::remove_dir_all(fixture.root.join("Activation backlog"))?;
    assert_eq!(
        service.mesh_asset_path_for_import("import-overflow")?,
        "assets/meshes/overflow.pmesh"
    );

    let error = service
        .begin_asset_activation("import-overflow")
        .err()
        .ok_or("full activation coordinator unexpectedly admitted a request")?;

    assert!(matches!(
        error,
        ProjectError::CommandInvalid(detail) if detail == "asset activation backlog full"
    ));
    assert!(service.activation_attempts.is_empty());
    Ok(())
}

#[test]
fn workspace_display_ordinals_include_closed_import_records()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Duplicate names")?;
    let state = service
        .current
        .as_mut()
        .ok_or("created project state missing")?;
    for id in ["import-1", "import-2"] {
        state.imports.push(ImportRecord {
            record_version: super::IMPORT_RECORD_VERSION,
            parser_version: super::STL_IMPORT_PARSER_VERSION,
            id: id.to_owned(),
            display_name: "model_a".to_owned(),
            source_name: "model_a.stl".to_owned(),
            source_path: String::new(),
            source_digest: None,
            source_size_bytes: 0,
            source_modified_unix_ms: None,
            mesh_asset_id: format!("mesh-{id}"),
            format: "stl".to_owned(),
            mesh_type: super::SOLID_3D_MESH_TYPE.to_owned(),
            units: "millimeters".to_owned(),
            show_import_log: false,
            triangle_count: 0,
            dimensions: [0.0; 3],
            geometry_layers: Default::default(),
        });
    }
    assert!(service.workspace.open_import("import-2", "model_a"));

    let snapshot = service.document_workspace();
    let document = snapshot
        .documents
        .iter()
        .find(|document| document.id == "import-2")
        .ok_or("open import missing from workspace snapshot")?;
    assert_eq!(document.display_ordinal, 2);
    assert_eq!(document.display_count, 2);
    Ok(())
}

#[test]
fn opening_saved_import_starts_a_loading_attempt() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Open saved import")?;
    let state = service
        .current
        .as_mut()
        .ok_or("created project state missing")?;
    state.imports.push(ImportRecord {
        record_version: super::IMPORT_RECORD_VERSION,
        parser_version: super::STL_IMPORT_PARSER_VERSION,
        id: "saved-import".to_owned(),
        display_name: "part".to_owned(),
        source_name: "part.stl".to_owned(),
        source_path: String::new(),
        source_digest: None,
        source_size_bytes: 0,
        source_modified_unix_ms: None,
        mesh_asset_id: "mesh-saved-import".to_owned(),
        format: "stl".to_owned(),
        mesh_type: super::SOLID_3D_MESH_TYPE.to_owned(),
        units: "millimeters".to_owned(),
        show_import_log: false,
        triangle_count: 1,
        dimensions: [1.0, 1.0, 0.0],
        geometry_layers: Default::default(),
    });
    state.mesh_assets.insert(
        "mesh-saved-import".to_owned(),
        super::model::MeshAssetRef {
            id: "mesh-saved-import".to_owned(),
            revision: 1,
            format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
            kind: "surface".to_owned(),
            relative_path: "assets/meshes/missing.pmesh".to_owned(),
            digest: "sha256:test".to_owned(),
            units: "millimeters".to_owned(),
            source_revision: None,
            step_generation: None,
            volume_import: None,
            geometry: None,
            indexed_import: None,
        },
    );

    service.open_import_document("saved-import", "part");

    assert!(service.activation_attempts.contains_key("saved-import"));
    let loading = service.document_workspace();
    let document = loading
        .documents
        .into_iter()
        .find(|document| document.id == "saved-import")
        .ok_or("opened import missing from workspace")?;
    assert_eq!(document.state, DocumentState::Loading);
    service.cancel_workspace_activation("saved-import");
    let cancelled = service.document_workspace();
    assert!(!service.activation_attempts.contains_key("saved-import"));
    assert_eq!(cancelled.active_document_id, loading.active_document_id);
    assert!(cancelled.documents.iter().any(|document| {
        document.id == "saved-import" && document.state == DocumentState::Unloaded
    }));
    Ok(())
}

#[test]
fn background_workspace_activation_failure_uses_saved_asset_message()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.execution.reads = crate::execution::Executor::new("asset-path-test", 1, 1);
    service.create(&fixture.root, "Invalid saved asset")?;
    let state = service
        .current
        .as_mut()
        .ok_or("created project state missing")?;
    state.imports.push(ImportRecord {
        record_version: super::IMPORT_RECORD_VERSION,
        parser_version: super::STL_IMPORT_PARSER_VERSION,
        id: "invalid-saved-import".to_owned(),
        display_name: "part".to_owned(),
        source_name: "part.stl".to_owned(),
        source_path: String::new(),
        source_digest: None,
        source_size_bytes: 0,
        source_modified_unix_ms: None,
        mesh_asset_id: "mesh-invalid-saved-import".to_owned(),
        format: "stl".to_owned(),
        mesh_type: super::SOLID_3D_MESH_TYPE.to_owned(),
        units: "millimeters".to_owned(),
        show_import_log: false,
        triangle_count: 1,
        dimensions: [1.0, 1.0, 0.0],
        geometry_layers: Default::default(),
    });
    state.mesh_assets.insert(
        "mesh-invalid-saved-import".to_owned(),
        super::model::MeshAssetRef {
            id: "mesh-invalid-saved-import".to_owned(),
            revision: 1,
            format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
            kind: "surface".to_owned(),
            relative_path: "../outside.pmesh".to_owned(),
            digest: "sha256:test".to_owned(),
            units: "millimeters".to_owned(),
            source_revision: None,
            step_generation: None,
            volume_import: None,
            geometry: None,
            indexed_import: None,
        },
    );

    service.open_import_document("invalid-saved-import", "part");
    service.execution.reads.close_and_wait();
    let outcomes = service.drain_asset_activations();
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].kind, super::OutcomeKind::Failed);
    assert_eq!(outcomes[0].code, "project.manifest_invalid");

    let document = service
        .document_workspace()
        .documents
        .into_iter()
        .find(|document| document.id == "invalid-saved-import")
        .ok_or("opened import missing from workspace")?;
    assert_eq!(document.state, DocumentState::Failed);
    assert_eq!(document.diagnostic.code, "project.manifest_invalid");
    assert_eq!(
        document.message_key,
        "The saved mesh asset could not be opened."
    );
    Ok(())
}

#[test]
fn deactivating_over_budget_mesh_updates_workspace_residency() {
    let mut service = ProjectService::with_mesh_cache_budget(0);
    service.reset_document_workspace("Welcome");
    assert!(service.workspace.open_ready_import("large", "large"));
    service
        .mesh_cache
        .insert_active("large".to_owned(), mesh(1));
    service.sync_workspace_residency();
    assert_eq!(
        service.document_workspace().documents[1].state,
        DocumentState::Ready
    );

    service.activate_workspace_document("welcome");

    assert_eq!(
        service.document_workspace().documents[1].state,
        DocumentState::Unloaded
    );
}

#[test]
fn project_name_rules_accept_unicode_and_reject_platform_reserved_stems() {
    assert!(validate_name("模拟件.v1").is_ok());
    assert!(matches!(
        validate_name("COM1.log"),
        Err(ProjectError::InvalidName(_))
    ));
    assert!(matches!(
        validate_name("name. "),
        Err(ProjectError::InvalidName(_))
    ));
}
