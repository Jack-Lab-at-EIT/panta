use super::*;
use crate::execution::Executor;
use crate::project::{GridDataset, NativeImportSource, VtuCell, VtuTopology, temp_directory};
use std::fs;
use std::time::{Duration, Instant};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn prepare_grid(scope: NativeImportScope, source: &Path) -> Result<PreparedImport, ProjectError> {
    let prepared = NativeImportSource::read(scope, source)?.prepare_xml_grid(GridDataset {
        topology: VtuTopology {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
            labels: Vec::new(),
        },
        fields: Vec::new(),
        skipped_arrays: Vec::new(),
        time: None,
        millimetres_per_unit: Some(1.0),
    })?;
    Ok(PreparedImport::Indexed(Box::new(prepared)))
}

fn preview(service: &mut ProjectService, request: u64) -> Result<ImportPreview, ProjectError> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(preview) = service.finish_import_preview(request)? {
            return Ok(preview);
        }
        assert!(Instant::now() < deadline, "preview timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn preview_without_project_stays_read_only_and_expires_when_a_project_opens() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let stl = fixture.root.join("preview.stl");
    let vtu = fixture.root.join("preview.vtu");
    fs::write(&stl, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    fs::write(&vtu, b"native fixture")?;
    let request = service.begin_import_preview(&stl, prepare_grid)?;
    assert!(matches!(
        preview(&mut service, request)?.kind,
        ImportPreviewKind::Stl
    ));
    assert!(matches!(
        service.confirm_import_preview(request, &stl, "millimeters", false, None),
        Err(ProjectError::NoProject)
    ));
    assert!(service.import_preview_ready(request));
    let request = service.begin_import_preview(&vtu, prepare_grid)?;
    assert!(matches!(
        preview(&mut service, request)?.kind,
        ImportPreviewKind::Indexed { tetrahedra: 1, .. }
    ));
    assert!(matches!(
        service.confirm_import_preview(request, &vtu, "", false, None),
        Err(ProjectError::NoProject)
    ));
    service.create(&fixture.root, "New project")?;
    assert!(!service.import_preview_ready(request));
    assert!(service.imports()?.is_empty());
    Ok(())
}

#[test]
fn ready_native_preview_is_bound_to_request_source_and_project() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "First")?;
    let first = fixture.root.join("first.vtu");
    let second = fixture.root.join("second.vtu");
    fs::write(&first, b"first native fixture")?;
    fs::write(&second, b"second native fixture")?;

    let stale = service.begin_import_preview(&first, prepare_grid)?;
    let current = service.begin_import_preview(&second, prepare_grid)?;
    assert!(service.finish_import_preview(stale).is_err());
    assert!(!service.cancel_import_preview(stale));
    let ready = preview(&mut service, current)?;
    assert_eq!(ready.surface.source_name, "second.vtu");
    assert!(matches!(
        ready.kind,
        ImportPreviewKind::Indexed { tetrahedra: 1, .. }
    ));
    assert!(matches!(
        service.confirm_import_preview(current, &first, "", false, None),
        Err(ProjectError::ImportSourceChanged(_))
    ));
    assert!(service.import_preview_ready(current));

    service.execute(crate::project::ProjectCommand::Rename {
        name: "New revision".to_owned(),
    })?;
    assert!(!service.import_preview_ready(current));
    assert!(
        service
            .confirm_import_preview(current, &second, "", false, None)
            .is_err()
    );
    assert!(!service.cancel_import_preview(current));
    let current = service.begin_import_preview(&second, prepare_grid)?;
    preview(&mut service, current)?;

    service.create(&fixture.root, "Second")?;
    assert!(!service.import_preview_ready(current));
    assert!(
        service
            .confirm_import_preview(current, &second, "", false, None)
            .is_err()
    );
    assert!(service.imports()?.is_empty());
    Ok(())
}

#[test]
fn decoder_cannot_publish_a_preview_for_another_source() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Decoded")?;
    let source = fixture.root.join("selected.vtu");
    let other = fixture.root.join("other.vtu");
    fs::write(&other, b"unrelated native fixture")?;
    let request =
        service.begin_import_preview(&source, move |scope, _| prepare_grid(scope, &other))?;
    let error = preview(&mut service, request)
        .err()
        .ok_or("unrelated decoder result entered review")?;
    assert_eq!(error.code(), "project.command_invalid");
    assert!(!service.import_preview_ready(request));
    assert!(service.imports()?.is_empty());
    Ok(())
}

#[test]
fn full_read_executor_rejects_preview_without_leaving_pending_state() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Preview capacity")?;
    let executor = Executor::new("import-preview-capacity", 1, 1);
    let (started, running) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    executor.submit(move || {
        let _ = started.send(());
        let _ = blocked.recv();
    })?;
    running.recv_timeout(Duration::from_secs(2))?;
    service.execution.reads = Arc::clone(&executor);
    let error = service
        .begin_import_preview(&fixture.root.join("queued.vtu"), prepare_grid)
        .err()
        .ok_or("full read executor accepted a preview")?;
    assert_eq!(error.code(), "project.io");
    assert!(service.pending_preview.is_none());
    assert_eq!(service.preview_request, 0);
    release.send(())?;
    executor.close_and_wait();
    Ok(())
}

#[test]
fn reopening_project_cancels_preview_even_when_decoder_cannot_stop_yet() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "First session")?;
    let source = fixture.root.join("first.vtu");
    let (started, running) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    let (finished, cancelled) = mpsc::channel();
    let request = service.begin_import_preview(&source, move |scope, _| {
        let _ = started.send(());
        let _ = blocked.recv();
        let _ = finished.send(scope.cancellation().is_cancelled());
        Err(ProjectError::ImportParseFailed("late result".to_owned()))
    })?;
    running.recv_timeout(Duration::from_secs(2))?;

    service.create(&fixture.root, "Second session")?;
    assert!(service.finish_import_preview(request).is_err());
    release.send(())?;
    assert!(cancelled.recv_timeout(Duration::from_secs(2))?);
    assert!(!service.import_preview_ready(request));
    assert!(service.imports()?.is_empty());
    Ok(())
}

#[test]
#[cfg_attr(miri, ignore = "writes an indexed sidecar through zstd native FFI")]
fn native_confirmation_retries_after_admission_rejection_and_publishes_once() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Retry")?;
    let source = fixture.root.join("part.vtu");
    fs::write(&source, b"native fixture")?;
    let ticket = service.begin_import_preview(&source, prepare_grid)?;
    preview(&mut service, ticket)?;

    let executor = Executor::new("import-native-capacity", 1, 1);
    let (started, running) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    executor.submit(move || {
        let _ = started.send(());
        let _ = blocked.recv();
    })?;
    running.recv_timeout(Duration::from_secs(2))?;
    service.execution.writes = Arc::clone(&executor);
    assert_eq!(
        service
            .confirm_import_preview(ticket, &source, "", false, None)
            .err()
            .ok_or("queue accepted")?
            .code(),
        "project.io"
    );
    assert!(service.import_preview_ready(ticket));
    assert!(service.imports()?.is_empty());
    release.send(())?;

    let deadline = Instant::now() + Duration::from_secs(2);
    let write = loop {
        match service.confirm_import_preview(ticket, &source, "", false, None) {
            Ok(request) => break request,
            Err(error) if error.code() == "project.io" && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(error.into()),
        }
    };
    assert!(!service.import_preview_ready(ticket));
    assert!(
        service
            .confirm_import_preview(ticket, &source, "", false, None)
            .is_err()
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    let record = loop {
        if let Some(record) = service.finish_import(write)? {
            break record;
        }
        assert!(Instant::now() < deadline, "confirmation timed out");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(service.imports()?, std::slice::from_ref(&record));
    assert!(
        service
            .document_workspace()
            .documents
            .iter()
            .any(|document| document.id == record.id)
    );
    assert!(service.finish_import(write).is_err());
    executor.close_and_wait();
    Ok(())
}

#[test]
fn edited_source_fails_confirmation_and_invalidates_ticket() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Edited")?;
    let before = fs::read(&project.path)?;
    let source = fixture.root.join("part.vtu");
    fs::write(&source, b"native fixture")?;
    let ticket = service.begin_import_preview(&source, prepare_grid)?;
    preview(&mut service, ticket)?;
    fs::write(&source, b"changed data")?;
    let write = service.confirm_import_preview(ticket, &source, "", false, None)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let error = loop {
        match service.finish_import(write) {
            Err(error) => break error,
            Ok(None) => assert!(Instant::now() < deadline, "confirmation timed out"),
            Ok(Some(_)) => return Err("changed source was published".into()),
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(error.code(), "project.import_source_changed");
    assert!(!service.import_preview_ready(ticket));
    assert_eq!(fs::read(project.path)?, before);
    assert!(service.imports()?.is_empty());
    Ok(())
}

#[test]
fn old_decoder_finishing_last_cannot_replace_the_new_preview() -> TestResult {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Overlapping previews")?;
    let executor = Executor::new("import-preview-order", 2, 3);
    service.execution.reads = Arc::clone(&executor);
    let old = fixture.root.join("old.vtu");
    let new = fixture.root.join("new.vtu");
    fs::write(&new, b"new native fixture")?;
    let (started, running) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    let stale = service.begin_import_preview(&old, move |_, _| {
        let _ = started.send(());
        let _ = blocked.recv();
        Err(ProjectError::ImportParseFailed(
            "old decoder finished last".to_owned(),
        ))
    })?;
    running.recv_timeout(Duration::from_secs(2))?;
    let current = service.begin_import_preview(&new, prepare_grid)?;
    assert_eq!(
        preview(&mut service, current)?.surface.source_name,
        "new.vtu"
    );
    release.send(())?;
    executor.close_and_wait();
    assert!(service.finish_import_preview(stale).is_err());
    assert!(service.import_preview_ready(current));
    Ok(())
}
