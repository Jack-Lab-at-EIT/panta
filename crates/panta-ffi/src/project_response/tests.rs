use super::*;

pub(crate) fn complete_project_operation(
    service: &mut ProjectService,
    kind: bridge::ProjectOperationKind,
    path: String,
    name: &str,
) -> bridge::ProjectSnapshotResult {
    let request = crate::project_service_begin_operation(
        service,
        bridge::ProjectOperationInput {
            kind,
            path,
            name: name.into(),
            ..bridge::ProjectOperationInput::default()
        },
    );
    crate::project_service_finish_operation(service, crate::project_operation_wait(request))
}

pub(crate) fn create_test_project(
    service: &mut ProjectService,
    path: String,
    name: String,
) -> Result<bridge::ProjectSnapshot, bridge::ProjectDiagnostic> {
    let result =
        complete_project_operation(service, bridge::ProjectOperationKind::Create, path, &name);
    if result.error.code.is_empty() {
        Ok(result.value)
    } else {
        Err(result.error)
    }
}

pub(crate) fn open_test_project(
    service: &mut ProjectService,
    path: String,
) -> Result<bridge::ProjectSnapshot, bridge::ProjectDiagnostic> {
    let result = complete_project_operation(service, bridge::ProjectOperationKind::Open, path, "");
    if result.error.code.is_empty() {
        Ok(result.value)
    } else {
        Err(result.error)
    }
}

#[test]
fn exhausted_revision_crosses_cxx_as_diagnostic_without_changing_the_project()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = crate::temp_directory::Fixture::new()?;
    let mut service = crate::project_service_new();
    let created = complete_project_operation(
        &mut service,
        bridge::ProjectOperationKind::Create,
        fixture.root.display().to_string(),
        "Max",
    );
    assert!(created.error.code.is_empty());
    let path = std::path::PathBuf::from(&created.value.path);
    let mut manifest = String::from_utf8(std::fs::read(&path)?)?;
    let revision_key = manifest
        .find("\"revision\"")
        .ok_or("revision field missing")?;
    let value_start = revision_key
        + manifest[revision_key..]
            .find(':')
            .ok_or("revision field has no value")?
        + 1;
    let value_start = value_start
        + manifest[value_start..]
            .find(|character: char| !character.is_whitespace())
            .ok_or("revision value missing")?;
    let value_end = value_start
        + manifest[value_start..]
            .find(|character: char| !character.is_ascii_digit())
            .ok_or("revision value has no terminator")?;
    manifest.replace_range(value_start..value_end, &u64::MAX.to_string());
    std::fs::write(&path, &manifest)?;
    let opened = complete_project_operation(
        &mut service,
        bridge::ProjectOperationKind::Open,
        path.display().to_string(),
        "",
    );
    assert!(opened.error.code.is_empty());
    let result = project_service_execute_response(
        &mut service,
        bridge::ProjectCommand {
            kind: bridge::ProjectCommandKind::Rename,
            value: "Next".into(),
        },
    );
    assert_eq!(result.error.code, "project.command_invalid");
    assert_eq!(result.error.category, "validation");
    assert_eq!(result.error.detail, "project revision exhausted");
    assert!(result.value.path.is_empty());
    let current = project_service_current_response(&service);
    assert!(current.error.code.is_empty());
    assert_eq!(current.value.name, "Max");
    assert_eq!(current.value.revision, u64::MAX);
    assert!(!current.value.dirty);
    assert_eq!(std::fs::read(&path)?, manifest.as_bytes());
    Ok(())
}

pub(crate) fn poll_preview(
    service: &mut ProjectService,
    request: u64,
) -> bridge::ImportPreviewPoll {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let result = project_service_finish_import_preview_response(service, request);
        if result.ready || !result.error.code.is_empty() {
            return result;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "bridge preview timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

pub(crate) fn poll_import(service: &mut ProjectService, request: u64) -> bridge::ImportPoll {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let result = project_service_finish_import_response(service, request);
        if result.ready {
            return result;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "bridge import timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

pub(crate) fn preview_test_stl(
    service: &mut ProjectService,
    source: String,
) -> Result<bridge::StlImportPreview, bridge::ProjectDiagnostic> {
    if crate::native_import::file_import_format(&source) != bridge::FileImportFormat::Stl {
        return Err(ProjectError::ImportInvalidFile(source).into());
    }
    let request =
        project_service_begin_import_preview_response(service, &source, cxx::UniquePtr::null(), 0);
    if !request.error.code.is_empty() {
        return Err(request.error);
    }
    let result = poll_preview(service, request.value);
    if result.error.code.is_empty() {
        Ok(result.value.surface)
    } else {
        Err(result.error)
    }
}

pub(crate) fn import_test_stl(
    service: &mut ProjectService,
    source: String,
    units: String,
    show_import_log: bool,
) -> Result<bridge::ProjectImport, bridge::ProjectDiagnostic> {
    let request =
        project_service_begin_stl_import_response(service, source, units, show_import_log);
    if !request.error.code.is_empty() {
        return Err(request.error);
    }
    let result = poll_import(service, request.value);
    if result.error.code.is_empty() {
        Ok(result.value)
    } else {
        Err(result.error)
    }
}

pub(crate) fn project_service_begin_stl_import_response(
    service: &mut ProjectService,
    source: String,
    units: String,
    show_import_log: bool,
) -> bridge::ImportRequestResult {
    let preview =
        project_service_begin_import_preview_response(service, &source, cxx::UniquePtr::null(), 0);
    if !preview.error.code.is_empty() {
        return preview;
    }
    let ready = poll_preview(service, preview.value);
    if !ready.error.code.is_empty() {
        return bridge::ImportRequestResult {
            error: ready.error,
            ..Default::default()
        };
    }
    project_service_confirm_import_preview(
        service,
        preview.value,
        &source,
        &units,
        show_import_log,
        0.0,
    )
}

pub(crate) fn project_service_begin_stl_preview_response(
    service: &mut ProjectService,
    source: String,
) -> bridge::ImportRequestResult {
    project_service_begin_import_preview_response(service, &source, cxx::UniquePtr::null(), 0)
}

fn project_service_finish_stl_preview_response(
    service: &mut ProjectService,
    request: u64,
) -> bridge::ImportPreviewPoll {
    project_service_finish_import_preview_response(service, request)
}

fn project_service_cancel_stl_preview(service: &mut ProjectService, request: u64) -> bool {
    project_service_cancel_import_preview_response(service, request)
}

pub(crate) fn confirm_test_preview(
    service: &mut ProjectService,
    request: u64,
    source: &str,
    units: &str,
    show_import_log: bool,
) -> bridge::ImportRequestResult {
    project_service_confirm_import_preview(service, request, source, units, show_import_log, 0.0)
}

pub(crate) fn begin_test_native_preview(
    service: &mut ProjectService,
    source: &std::path::Path,
    prepare: impl FnOnce(
        panta_core::project::NativeImportScope,
        &std::path::Path,
    ) -> Result<panta_core::project::PreparedImport, ProjectError>
    + Send
    + 'static,
) -> bridge::ImportRequestResult {
    service.service.begin_import_preview(source, prepare).into()
}

#[test]
fn step_snapshot_survives_source_removal_and_exports_through_cxx()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::file_export::{
        export_cancel, export_cancellation_new, export_catalog, export_destination,
        export_is_cancelled, export_prepare,
    };
    use crate::native_import::file_import_format;
    use std::fs;

    let fixture = crate::temp_directory::Fixture::new()?;
    let path = fixture.root.join("part.stp");
    let source_bytes = b"decoded by the native STEP reader";
    fs::write(&path, source_bytes)?;
    let path = path.to_str().ok_or("non-UTF-8 source path")?;
    let mut service = crate::project_service_new();
    let project = service.service.create(&fixture.root, "STEP")?;
    let project_path = project.path.to_str().ok_or("non-UTF-8 project path")?;

    assert!(file_import_format(path) == bridge::FileImportFormat::Geometry);
    assert!(export_catalog(project_path, false)?.is_empty());

    let brep = b"synthetic native geometry";
    let source_path = std::path::Path::new(path);
    let prepared_brep = brep.to_vec();
    let preview_request =
        begin_test_native_preview(&mut service, source_path, move |scope, path| {
            let source = panta_core::project::NativeImportSource::read(scope, path)?;
            let prepared = source.prepare_geometry(panta_core::project::GeometryImportInput {
                mesh: panta_mesh::SurfaceMesh {
                    corner_normals: Vec::new(),
                    triangles: vec![[[0., 0., 0.], [2., 0., 0.], [0., 3., 0.]]],
                },
                layers: Vec::new(),
                brep: prepared_brep,
                embedded_triangle_count: 1,
                can_mesh_solid: true,
                source_units: "millimeters".into(),
            })?;
            Ok(panta_core::project::PreparedImport::Geometry(Box::new(
                prepared,
            )))
        });
    assert!(
        preview_request.error.code.is_empty(),
        "{}",
        preview_request.error.detail
    );
    let preview_poll = poll_preview(&mut service, preview_request.value);
    assert!(
        preview_poll.error.code.is_empty(),
        "{}",
        preview_poll.error.detail
    );
    let preview = preview_poll.value;
    assert_eq!(preview.surface.source_name, "part.stp");
    assert_eq!(preview.surface.triangle_count, 1);
    assert_eq!(preview.surface.size_y, 3.0);
    assert_eq!(preview.source_units, "millimeters");
    assert!(preview.has_embedded_mesh && preview.has_brep);

    let request = project_service_confirm_import_preview(
        &mut service,
        preview_request.value,
        path,
        "millimeters",
        true,
        0.0,
    );
    assert!(request.error.code.is_empty(), "{}", request.error.detail);
    let imported = poll_import(&mut service, request.value);
    assert!(imported.error.code.is_empty(), "{}", imported.error.detail);
    assert_eq!(imported.value.format, "step");
    assert!(imported.value.show_import_log);
    fs::remove_file(path)?;

    let choices = export_catalog(project_path, false)?;
    assert!(choices.iter().any(|row| {
        row.selection.kind == bridge::ExportKind::Surface && row.selection.part == imported.value.id
    }));
    let geometry = choices
        .iter()
        .find(|row| row.selection.kind == bridge::ExportKind::Geometry)
        .ok_or("geometry missing in export catalog")?;
    assert_eq!(geometry.selection.part, imported.value.id);
    assert_eq!(geometry.part_name, imported.value.display_name);
    assert!(geometry.revision > 0);

    let destination = fixture.root.join("output.step");
    let output = destination.to_str().ok_or("non-UTF-8 output path")?;
    let token = export_cancellation_new();
    let target = export_destination(project_path, geometry.selection.kind, output)?;
    let job = export_prepare(project_path, &geometry.selection, target, false, &token)?;
    assert!(!export_is_cancelled(&token));
    export_cancel(&token);
    assert!(export_is_cancelled(&token));
    assert!(
        job.publish(
            &crate::test_native_encoder::TestNativeEncoder::default(),
            || { export_is_cancelled(&token) }
        )
        .is_err()
    );
    assert!(!destination.exists());

    let token = export_cancellation_new();
    let target = export_destination(project_path, geometry.selection.kind, output)?;
    let job = export_prepare(project_path, &geometry.selection, target, false, &token)?;
    let encoder = crate::test_native_encoder::TestNativeEncoder {
        step: Some(&|input| {
            assert_eq!(input, brep);
            Ok(b"converted STEP")
        }),
        ..Default::default()
    };
    job.publish(&encoder, || export_is_cancelled(&token))?;
    assert_eq!(fs::read(&destination)?, b"converted STEP");

    let failing_encoder = crate::test_native_encoder::TestNativeEncoder {
        step: Some(&|_| Err(std::io::Error::other("native conversion failed"))),
        ..Default::default()
    };
    let target = export_destination(project_path, geometry.selection.kind, output)?;
    let job = export_prepare(project_path, &geometry.selection, target, true, &token)?;
    assert!(matches!(
        job.publish(&failing_encoder, || false),
        Err(ProjectError::Io(_))
    ));
    assert_eq!(fs::read(destination)?, b"converted STEP");
    Ok(())
}

#[test]
fn vtu_bridge_keeps_point_and_cell_fields_separate_from_labels()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::indexed_import::{
        prepare_vtu_display, project_service_vtu_display_input, project_service_vtu_fields,
        vtu_display_coordinates, vtu_display_info, vtu_display_triangles, vtu_display_values,
        xml_grid_dataset,
    };
    use std::fs;

    let fixture = crate::temp_directory::Fixture::new()?;
    let path = fixture.root.join("fields.vtu");
    fs::write(&path, b"decoded by the native VTU reader")?;
    let source_path = path.clone();
    let mut service = crate::project_service_new();
    service.service.create(&fixture.root, "VTU")?;
    let data = xml_grid_dataset(bridge::GridImportData {
        coordinates: vec![0., 0., 0., 2., 0., 0., 0., 3., 0., 0., 0., 4.],
        cells: vec![bridge::GridInputCell {
            nodes: [0, 1, 2, 3],
            tetrahedron: true,
        }],
        fields: vec![
            bridge::GridInputScalar {
                name: "region_id".into(),
                units: String::new(),
                values: vec![9.],
                point_data: false,
            },
            bridge::GridInputScalar {
                name: "temperature".into(),
                units: "K".into(),
                values: vec![290., f64::NAN, 310., 300.],
                point_data: true,
            },
            bridge::GridInputScalar {
                name: "pressure".into(),
                units: "Pa".into(),
                values: vec![17.],
                point_data: false,
            },
        ],
        skipped_arrays: vec![bridge::GridSkippedArray {
            name: "velocity".into(),
            point_data: true,
            integer_precision: false,
        }],
        point_id_array: String::new(),
        cell_id_array: String::new(),
        has_coordinate_scale: true,
        coordinate_scale_mm: 2.,
        has_time: true,
        time: 1.25,
    })?;
    let preview_request =
        begin_test_native_preview(&mut service, &source_path, move |scope, path| {
            let source = panta_core::project::NativeImportSource::read(scope, path)?;
            let prepared = source.prepare_xml_grid(data)?;
            Ok(panta_core::project::PreparedImport::Indexed(Box::new(
                prepared,
            )))
        });
    assert!(
        preview_request.error.code.is_empty(),
        "{}",
        preview_request.error.detail
    );
    let preview_poll = poll_preview(&mut service, preview_request.value);
    assert!(
        preview_poll.error.code.is_empty(),
        "{}",
        preview_poll.error.detail
    );
    let preview = preview_poll.value;
    assert_eq!(preview.tetrahedra, 1);
    assert_eq!(preview.surface.triangle_count, 4);
    assert_eq!(preview.fields.len(), 2);
    assert_eq!(preview.skipped_arrays, ["velocity"]);
    assert_eq!(preview.coordinate_scale_mm, 2.);

    let request = project_service_confirm_import_preview(
        &mut service,
        preview_request.value,
        source_path.to_str().ok_or("non-UTF-8 source path")?,
        "",
        false,
        0.0,
    );
    assert!(request.error.code.is_empty(), "{}", request.error.detail);
    let imported = poll_import(&mut service, request.value);
    assert!(imported.error.code.is_empty(), "{}", imported.error.detail);
    assert_eq!(imported.value.size_z, 8.);
    let part = imported.value.id;
    fs::remove_file(source_path)?;
    let fields = project_service_vtu_fields(&service, &part, 0);
    assert_eq!(fields.len(), 2);
    assert_eq!(
        (
            fields[0].name.as_str(),
            fields[0].units.as_str(),
            fields[0].point_data
        ),
        ("temperature", "K", true)
    );
    assert_eq!(
        (
            fields[1].name.as_str(),
            fields[1].units.as_str(),
            fields[1].point_data
        ),
        ("pressure", "Pa", false)
    );

    let temperature_input = project_service_vtu_display_input(&service, &part, 0, 0)?;
    let pressure_input = project_service_vtu_display_input(&service, &part, 0, 1)?;
    assert!(project_service_vtu_display_input(&service, &part, 0, 2).is_err());
    let (temperature, pressure) = std::thread::spawn(move || {
        Ok::<_, panta_core::project::ProjectError>((
            prepare_vtu_display(temperature_input)?,
            prepare_vtu_display(pressure_input)?,
        ))
    })
    .join()
    .map_err(|_| "VTU display worker panicked")??;
    let coordinates = vtu_display_coordinates(&temperature);
    assert_eq!(coordinates.len(), 4 * 3);
    assert_eq!(vtu_display_triangles(&temperature).len(), 4 * 3);
    assert!(std::ptr::eq(
        coordinates,
        vtu_display_coordinates(&pressure)
    ));
    assert_eq!(
        vtu_display_values(&temperature)
            .iter()
            .filter(|value| value.is_nan())
            .count(),
        1
    );
    assert!(!vtu_display_info(&temperature).cell_data);
    assert!(vtu_display_info(&pressure).cell_data);
    assert_eq!(vtu_display_info(&temperature).range, [290., 310.]);
    assert_eq!(vtu_display_values(&pressure), [17.; 4]);
    assert_eq!(vtu_display_info(&pressure).range, [17.; 2]);
    assert_eq!(
        vtu_display_info(&temperature).revision,
        vtu_display_info(&pressure).revision
    );
    Ok(())
}

#[test]
fn confirmed_import_bridge_returns_committed_record() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = crate::temp_directory::Fixture::new()?;
    let source = fixture.root.join("bridge.stl");
    std::fs::write(&source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    let mut service = crate::project_service_new();
    let project = complete_project_operation(
        &mut service,
        bridge::ProjectOperationKind::Create,
        fixture.root.display().to_string(),
        "Bridge",
    );
    assert!(project.error.code.is_empty());
    let preview =
        project_service_begin_stl_preview_response(&mut service, source.display().to_string());
    assert!(preview.error.code.is_empty());
    assert!(poll_preview(&mut service, preview.value).ready);
    let request = project_service_begin_stl_import_response(
        &mut service,
        source.display().to_string(),
        "millimeters".into(),
        false,
    );
    assert!(request.error.code.is_empty());
    let imported = poll_import(&mut service, request.value);
    assert!(imported.error.code.is_empty());
    assert!(imported.ready);
    assert_eq!(imported.value.id, "import-1");
    assert_eq!(imported.value.source_name, "bridge.stl");
    assert_eq!(project_service_current_response(&service).value.revision, 1);
    Ok(())
}

#[test]
fn preview_bridge_distinguishes_pending_success_failure_and_cancelled_requests()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = crate::temp_directory::Fixture::new()?;
    let source = fixture.root.join("preview.stl");
    std::fs::write(&source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    let mut service = crate::project_service_new();
    let project = complete_project_operation(
        &mut service,
        bridge::ProjectOperationKind::Create,
        fixture.root.display().to_string(),
        "Preview",
    );
    assert!(project.error.code.is_empty());
    let request =
        project_service_begin_stl_preview_response(&mut service, source.display().to_string());
    assert_eq!(request.error, bridge::ProjectDiagnostic::default());
    assert!(request.value > 0);
    let result = poll_preview(&mut service, request.value);
    assert!(result.ready);
    assert_eq!(result.error, bridge::ProjectDiagnostic::default());
    assert_eq!(result.value.surface.source_name, "preview.stl");
    assert_eq!(result.value.surface.triangle_count, 1);
    assert!(project_service_cancel_stl_preview(
        &mut service,
        request.value
    ));
    let invalid = project_service_finish_stl_preview_response(&mut service, request.value);
    assert!(!invalid.ready);
    assert_eq!(invalid.error.code, "project.command_invalid");
    assert!(invalid.value.surface.source_name.is_empty());
    let request = project_service_begin_stl_preview_response(
        &mut service,
        fixture.root.join("missing.stl").display().to_string(),
    );
    let failed = poll_preview(&mut service, request.value);
    assert!(!failed.ready);
    assert_eq!(failed.error.code, "project.import_file_missing");
    assert_eq!(failed.error.category, "missing");
    assert!(failed.error.detail.ends_with("missing.stl"));
    assert!(failed.value.surface.source_name.is_empty());
    Ok(())
}

#[test]
fn domain_diagnostics_preserve_codes_categories_and_verbatim_context() {
    let context = "参数: 中文 / C:\\零件.stl";
    let errors = [
        (
            ProjectError::EmptyName,
            "project.empty_name",
            "validation",
            "",
        ),
        (
            ProjectError::InvalidName(context.into()),
            "project.invalid_name",
            "validation",
            context,
        ),
        (
            ProjectError::LocationEmpty,
            "project.location_empty",
            "validation",
            "",
        ),
        (
            ProjectError::LocationNotAbsolute(context.into()),
            "project.location_not_absolute",
            "validation",
            context,
        ),
        (
            ProjectError::LocationCreateFailed(context.into()),
            "project.location_create_failed",
            "io",
            context,
        ),
        (
            ProjectError::FileMissing(context.into()),
            "project.file_missing",
            "missing",
            context,
        ),
        (
            ProjectError::InvalidFile(context.into()),
            "project.invalid_file",
            "format",
            context,
        ),
        (
            ProjectError::AlreadyExists(context.into()),
            "project.already_exists",
            "conflict",
            context,
        ),
        (
            ProjectError::ManifestInvalid(context.into()),
            "project.manifest_invalid",
            "format",
            context,
        ),
        (
            ProjectError::UnsupportedSchema(999),
            "project.unsupported_schema",
            "format",
            "999",
        ),
        (ProjectError::NoProject, "project.no_project", "state", ""),
        (
            ProjectError::CommandInvalid(context.into()),
            "project.command_invalid",
            "validation",
            context,
        ),
        (
            ProjectError::VolumeMeshCancelled,
            "project.volume_mesh_cancelled",
            "state",
            "",
        ),
        (
            ProjectError::ImportFileMissing(context.into()),
            "project.import_file_missing",
            "missing",
            context,
        ),
        (
            ProjectError::ImportInvalidFile(context.into()),
            "project.import_invalid_file",
            "format",
            context,
        ),
        (
            ProjectError::ImportUnsupportedUnits(context.into()),
            "project.import_unsupported_units",
            "format",
            context,
        ),
        (
            ProjectError::ImportParseFailed(context.into()),
            "project.import_parse_failed",
            "format",
            context,
        ),
        (
            ProjectError::ImportSourceChanged(context.into()),
            "project.import_source_changed",
            "conflict",
            context,
        ),
        (
            ProjectError::ImportAssetWriteFailed(context.into()),
            "project.import_asset_write_failed",
            "io",
            context,
        ),
        (
            ProjectError::ImportRecordMissing(context.into()),
            "project.import_record_missing",
            "missing",
            context,
        ),
        (
            ProjectError::Io(context.into()),
            "project.io",
            "io",
            context,
        ),
    ];
    for (error, code, category, detail) in errors {
        let diagnostic = bridge::ProjectDiagnostic::from(error);
        assert_eq!(diagnostic.code, code);
        assert_eq!(diagnostic.category, category);
        assert_eq!(diagnostic.detail, detail);
    }
}

#[test]
fn all_response_shapes_distinguish_failure_from_empty_success() {
    macro_rules! check {
        ($response:ty, $value:ty) => {
            let success = <$response>::from(Ok::<$value, ProjectError>(<$value>::default()));
            assert_eq!(success.error, bridge::ProjectDiagnostic::default());
            let failure = <$response>::from(Err::<$value, _>(ProjectError::NoProject));
            assert_eq!(failure.error.code, "project.no_project");
            assert_eq!(failure.error.category, "state");
            assert!(failure.error.detail.is_empty());
        };
    }
    check!(bridge::ProjectSnapshotResult, bridge::ProjectSnapshot);
    check!(bridge::ProjectImportsResult, Vec<bridge::ProjectImport>);
    check!(bridge::ImportRequestResult, u64);
    check!(bridge::MaterialDefinitionResult, bridge::MaterialDefinition);
    check!(bridge::ProjectConfirmationResult, bool);
    check!(
        bridge::SurfaceMeshSnapshotResult,
        bridge::SurfaceMeshSnapshot
    );
    check!(bridge::ActivationAttemptResult, bridge::ActivationAttempt);
}

#[test]
fn service_responses_reject_requests_without_publishing_placeholder_values() {
    let mut service = crate::project_service_new();
    let result = complete_project_operation(
        &mut service,
        bridge::ProjectOperationKind::Create,
        "relative".into(),
        "Demo",
    );
    assert_eq!(result.error.code, "project.location_not_absolute");
    assert_eq!(result.error.category, "validation");
    assert_eq!(result.error.detail, "relative");
    assert!(result.value.path.is_empty());
    assert_eq!(
        project_service_current_response(&service).error.code,
        "project.no_project"
    );
    assert_eq!(
        complete_project_operation(
            &mut service,
            bridge::ProjectOperationKind::Save,
            String::new(),
            "",
        )
        .error
        .category,
        "state"
    );
    assert_eq!(
        project_service_imports_response(&service).error.code,
        "project.no_project"
    );
    let command = bridge::ProjectCommand {
        kind: bridge::ProjectCommandKind { repr: 99 },
        value: String::new(),
    };
    let result = project_service_execute_response(&mut service, command);
    assert_eq!(result.error.code, "project.command_invalid");
    assert_eq!(result.error.detail, "unknown command");
    assert_eq!(
        project_service_begin_asset_activation_response(&mut service, "import-9")
            .error
            .code,
        "project.no_project"
    );
    assert_eq!(
        project_service_mesh_snapshot_for_import_response(&service, "import-9")
            .error
            .code,
        "project.no_project"
    );
    assert_eq!(
        project_service_finish_material_confirmation_response(&mut service)
            .error
            .code,
        "project.command_invalid"
    );
    let material = default_material_response();
    assert!(material.error.code.is_empty());
    assert!(!material.value.id.is_empty());
}

#[test]
fn confirmation_responses_fail_without_a_project() {
    let mut service = crate::project_service_new();
    let opened = complete_project_operation(
        &mut service,
        bridge::ProjectOperationKind::Open,
        "relative".into(),
        "",
    );
    assert_eq!(opened.error.code, "project.file_missing");
    assert!(opened.value.path.is_empty());

    let sequence_request = crate::project_service_begin_operation(
        &mut service,
        bridge::ProjectOperationInput {
            kind: bridge::ProjectOperationKind::AnalysisSequence,
            path: "/tmp/missing.panta".into(),
            revision: 1,
            import_id: "import-1".into(),
            sequence_id: "fill".into(),
            ..bridge::ProjectOperationInput::default()
        },
    );
    let sequence = crate::project_service_finish_operation(
        &mut service,
        crate::project_operation_wait(sequence_request),
    );
    assert!(!sequence.error.code.is_empty());
    assert!(sequence.value.path.is_empty());

    let material = project_service_begin_material_confirmation_response(
        &mut service,
        "/tmp/missing.panta",
        1,
        "import-1",
        "material-1",
    );
    assert_eq!(material.error.code, "project.no_project");
    assert!(!material.value);

    let fill = bridge::FillSettings {
        mold_temperature_celsius: 40.0,
        melt_temperature_celsius: 240.0,
        flow_rate_cm3_per_second: 20.0,
        switch_over_volume_percent: 98.0,
        fiber_orientation: false,
        crystallization: false,
        holding_profile: Vec::new(),
    };
    let fill_begin = project_service_begin_fill_settings_confirmation_response(
        &mut service,
        "/tmp/missing.panta",
        1,
        "import-1",
        fill,
    );
    assert_eq!(fill_begin.error.code, "project.no_project");
    assert_eq!(
        project_service_finish_fill_settings_confirmation_response(&mut service)
            .error
            .code,
        "project.command_invalid"
    );

    let gate = bridge::GateLocationSettings {
        machine_id: "default".into(),
        machine_source_text: String::new(),
        mold_temperature_celsius: 40.0,
        melt_temperature_celsius: 240.0,
        algorithm_id: "missing-algorithm".into(),
        algorithm_source_text: String::new(),
        number_of_gates: 1,
    };
    let gate_begin = project_service_begin_gate_location_settings_confirmation_response(
        &mut service,
        "/tmp/missing.panta",
        1,
        "import-1",
        gate,
    );
    assert_eq!(gate_begin.error.code, "project.command_invalid");
    assert_eq!(
        project_service_finish_gate_location_settings_confirmation_response(&mut service)
            .error
            .code,
        "project.command_invalid"
    );

    let empty = bridge::ProjectDiagnostic::default();
    assert_eq!(empty.to_string(), "");
    let detailed = diagnostic("project.io", "io", "disk full".into());
    assert_eq!(detailed.to_string(), "project.io: disk full");
}
