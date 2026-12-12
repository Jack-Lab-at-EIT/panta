//! 工程服务的 CXX 返回值适配；不解析错误文本，不持有另一份工程状态。
use crate::{ProjectService, bridge};
use panta_core::project::ProjectError;

pub(crate) fn diagnostic(code: &str, category: &str, detail: String) -> bridge::ProjectDiagnostic {
    bridge::ProjectDiagnostic {
        code: code.to_owned(),
        category: category.to_owned(),
        detail,
    }
}

impl From<ProjectError> for bridge::ProjectDiagnostic {
    fn from(error: ProjectError) -> Self {
        Self::from(&error)
    }
}

impl From<&ProjectError> for bridge::ProjectDiagnostic {
    fn from(error: &ProjectError) -> Self {
        diagnostic(error.code(), error.category(), error.detail())
    }
}

// 只在此处构造结果，保证成功诊断为空、失败载荷为缺省值。
macro_rules! response_conversion {
    ($response:ty, $value:ty) => {
        impl<E: Into<bridge::ProjectDiagnostic>> From<Result<$value, E>> for $response {
            fn from(result: Result<$value, E>) -> Self {
                match result {
                    Ok(value) => Self {
                        value,
                        ..Self::default()
                    },
                    Err(error) => Self {
                        error: error.into(),
                        ..Self::default()
                    },
                }
            }
        }
    };
}

response_conversion!(bridge::ProjectSnapshotResult, bridge::ProjectSnapshot);
response_conversion!(bridge::ProjectImportsResult, Vec<bridge::ProjectImport>);
response_conversion!(bridge::MaterialDefinitionResult, bridge::MaterialDefinition);
response_conversion!(bridge::ProjectConfirmationResult, bool);
response_conversion!(
    bridge::SurfaceMeshSnapshotResult,
    bridge::SurfaceMeshSnapshot
);
response_conversion!(bridge::ActivationAttemptResult, bridge::ActivationAttempt);
response_conversion!(bridge::ImportRequestResult, u64);

pub(super) fn project_service_execute_response(
    service: &mut ProjectService,
    command: bridge::ProjectCommand,
) -> bridge::ProjectSnapshotResult {
    crate::project_service_execute(service, command).into()
}

pub(super) fn project_service_current_response(
    service: &ProjectService,
) -> bridge::ProjectSnapshotResult {
    crate::project_service_current(service).into()
}

pub(super) fn project_service_imports_response(
    service: &ProjectService,
) -> bridge::ProjectImportsResult {
    crate::project_service_imports(service).into()
}

pub(super) fn project_service_finish_import_preview_response(
    service: &mut ProjectService,
    request: u64,
) -> bridge::ImportPreviewPoll {
    match service.service.finish_import_preview(request) {
        Ok(Some(preview)) => bridge::ImportPreviewPoll {
            ready: true,
            value: crate::native_import::native_import_preview(&preview),
            ..Default::default()
        },
        Ok(None) => bridge::ImportPreviewPoll::default(),
        Err(error) => bridge::ImportPreviewPoll {
            error: error.into(),
            ..Default::default()
        },
    }
}

pub(super) fn project_service_begin_import_preview_response(
    service: &mut ProjectService,
    source: &str,
    backend: cxx::UniquePtr<bridge::FileExchangeBackend>,
    preferred_preview_threads: u32,
) -> bridge::ImportRequestResult {
    crate::native_import::begin_import_preview(service, source, backend, preferred_preview_threads)
}

pub(super) fn project_service_cancel_import_preview_response(
    service: &mut ProjectService,
    request: u64,
) -> bool {
    service.service.cancel_import_preview(request)
}

pub(super) fn project_service_import_preview_ready(service: &ProjectService, request: u64) -> bool {
    service.service.import_preview_ready(request)
}

pub(super) fn project_service_confirm_import_preview(
    service: &mut ProjectService,
    request: u64,
    source: &str,
    units: &str,
    show_import_log: bool,
    requested_scale: f64,
) -> bridge::ImportRequestResult {
    service
        .service
        .confirm_import_preview(
            request,
            std::path::Path::new(source),
            units,
            show_import_log,
            (requested_scale != 0.0).then_some(requested_scale),
        )
        .into()
}

pub(super) fn project_service_finish_import_response(
    service: &mut ProjectService,
    request: u64,
) -> bridge::ImportPoll {
    match crate::project_service_finish_import(service, request) {
        Ok(Some(record)) => bridge::ImportPoll {
            ready: true,
            value: record,
            ..Default::default()
        },
        Ok(None) => bridge::ImportPoll::default(),
        Err(error) => bridge::ImportPoll {
            ready: true,
            error: error.into(),
            ..Default::default()
        },
    }
}

pub(super) fn project_service_cancel_import(service: &mut ProjectService, request: u64) -> bool {
    service.service.cancel_import(request)
}

pub(super) fn default_material_response() -> bridge::MaterialDefinitionResult {
    crate::default_material().into()
}

pub(super) fn project_service_begin_material_confirmation_response(
    service: &mut ProjectService,
    project_path: &str,
    revision: u64,
    import_id: &str,
    material_id: &str,
) -> bridge::ProjectConfirmationResult {
    crate::project_service_begin_material_confirmation(
        service,
        project_path,
        revision,
        import_id,
        material_id,
    )
    .into()
}

pub(super) fn project_service_finish_material_confirmation_response(
    service: &mut ProjectService,
) -> bridge::ProjectConfirmationResult {
    crate::project_service_finish_material_confirmation(service).into()
}

pub(super) fn project_service_begin_fill_settings_confirmation_response(
    service: &mut ProjectService,
    project_path: &str,
    revision: u64,
    import_id: &str,
    settings: bridge::FillSettings,
) -> bridge::ProjectConfirmationResult {
    crate::project_service_begin_fill_settings_confirmation(
        service,
        project_path,
        revision,
        import_id,
        settings,
    )
    .into()
}

pub(super) fn project_service_finish_fill_settings_confirmation_response(
    service: &mut ProjectService,
) -> bridge::ProjectConfirmationResult {
    crate::project_service_finish_fill_settings_confirmation(service).into()
}

pub(super) fn project_service_begin_gate_location_settings_confirmation_response(
    service: &mut ProjectService,
    project_path: &str,
    revision: u64,
    import_id: &str,
    settings: bridge::GateLocationSettings,
) -> bridge::ProjectConfirmationResult {
    crate::project_service_begin_gate_location_settings_confirmation(
        service,
        project_path,
        revision,
        import_id,
        settings,
    )
    .into()
}

pub(super) fn project_service_finish_gate_location_settings_confirmation_response(
    service: &mut ProjectService,
) -> bridge::ProjectConfirmationResult {
    crate::project_service_finish_gate_location_settings_confirmation(service).into()
}

pub(super) fn project_service_mesh_snapshot_for_import_response(
    service: &ProjectService,
    import_id: &str,
) -> bridge::SurfaceMeshSnapshotResult {
    crate::project_service_mesh_snapshot_for_import(service, import_id).into()
}

pub(super) fn project_service_begin_asset_activation_response(
    service: &mut ProjectService,
    import_id: &str,
) -> bridge::ActivationAttemptResult {
    crate::project_service_begin_asset_activation(service, import_id).into()
}

impl std::fmt::Display for bridge::ProjectDiagnostic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.detail.is_empty() {
            write!(formatter, "{}", self.code)
        } else {
            write!(formatter, "{}: {}", self.code, self.detail)
        }
    }
}

impl std::error::Error for bridge::ProjectDiagnostic {}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
pub(crate) use tests::{
    complete_project_operation, create_test_project, import_test_stl, open_test_project,
    poll_import, preview_test_stl,
};
