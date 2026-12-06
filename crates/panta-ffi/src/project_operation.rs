//! 工程后台请求的独占所有权与 DTO 映射；提交裁决由 core 完成。
use crate::{bridge, project::ProjectService};
use panta_core::project::{ProjectError, ProjectOperation};
use std::path::PathBuf;

pub struct ProjectOperationRequest {
    request: Result<panta_core::project::ProjectOperationRequest, ProjectError>,
}

pub struct ProjectOperationCompletion {
    pub(super) completion: Result<panta_core::project::ProjectOperationCompletion, ProjectError>,
}

pub(super) fn project_service_begin_operation(
    service: &mut ProjectService,
    input: bridge::ProjectOperationInput,
) -> Box<ProjectOperationRequest> {
    let operation = match input.kind {
        bridge::ProjectOperationKind::Create => Ok(ProjectOperation::Create {
            location: PathBuf::from(input.path),
            name: input.name,
        }),
        bridge::ProjectOperationKind::Open => Ok(ProjectOperation::Open {
            path: PathBuf::from(input.path),
        }),
        bridge::ProjectOperationKind::Save => Ok(ProjectOperation::Save),
        bridge::ProjectOperationKind::AnalysisSequence => {
            Ok(ProjectOperation::SetAnalysisSequence {
                expected_path: PathBuf::from(input.path),
                expected_revision: input.revision,
                import_id: input.import_id,
                sequence_id: input.sequence_id,
            })
        }
        bridge::ProjectOperationKind::SetAnalysisMeshType => {
            Ok(ProjectOperation::SetAnalysisMeshType {
                expected_path: PathBuf::from(input.path),
                expected_revision: input.revision,
                import_id: input.import_id,
                mesh_type: input.mesh_type,
            })
        }
        _ => Err(ProjectError::CommandInvalid(
            "unknown project operation".into(),
        )),
    };
    Box::new(ProjectOperationRequest {
        request: operation.and_then(|operation| service.service.begin_project_operation(operation)),
    })
}

pub(super) fn project_operation_accepted(request: &ProjectOperationRequest) -> bool {
    request.request.is_ok()
}

#[expect(clippy::boxed_local, reason = "CXX opaque 请求需要独占移交等待线程")]
pub(super) fn project_operation_wait(
    request: Box<ProjectOperationRequest>,
) -> Box<ProjectOperationCompletion> {
    Box::new(ProjectOperationCompletion {
        completion: request
            .request
            .map(panta_core::project::ProjectOperationRequest::wait),
    })
}

pub(super) fn project_service_finish_operation(
    service: &mut ProjectService,
    completion: Box<ProjectOperationCompletion>,
) -> bridge::ProjectSnapshotResult {
    completion
        .completion
        .and_then(|completion| service.service.finish_project_operation(completion))
        .map(crate::project::project_snapshot)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn owned_operation_crosses_waiter_and_returns_to_service()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = crate::temp_directory::Fixture::new()?;
        let mut service = crate::project_service_new();
        let request = project_service_begin_operation(
            &mut service,
            bridge::ProjectOperationInput {
                kind: bridge::ProjectOperationKind::Create,
                path: fixture.root.display().to_string(),
                name: "Background".into(),
                ..bridge::ProjectOperationInput::default()
            },
        );
        assert!(project_operation_accepted(&request));
        let completion = std::thread::spawn(move || project_operation_wait(request))
            .join()
            .map_err(|_| "waiter panicked")?;
        let result = project_service_finish_operation(&mut service, completion);
        assert!(result.error.code.is_empty(), "{}", result.error.detail);
        assert_eq!(result.value.name, "Background");
        Ok(())
    }

    #[test]
    fn save_snapshot_and_failed_open_preserve_the_current_project()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = crate::temp_directory::Fixture::new()?;
        let mut service = crate::project_service_new();
        let created = service.service.create(&fixture.root, "Before")?;
        let renamed = crate::project_service_execute(
            &mut service,
            bridge::ProjectCommand {
                kind: bridge::ProjectCommandKind::Rename,
                value: "After".into(),
            },
        )?;
        assert!(renamed.dirty);
        let request = project_service_begin_operation(
            &mut service,
            bridge::ProjectOperationInput {
                kind: bridge::ProjectOperationKind::Save,
                ..bridge::ProjectOperationInput::default()
            },
        );
        assert!(project_operation_accepted(&request));
        let saved = project_service_finish_operation(&mut service, project_operation_wait(request));
        assert!(saved.error.code.is_empty(), "{}", saved.error.detail);
        assert_eq!(saved.value.name, "After");
        assert_eq!(saved.value.revision, renamed.revision);
        assert!(!saved.value.dirty);

        let missing = fixture.root.join("missing.panta");
        let request = project_service_begin_operation(
            &mut service,
            bridge::ProjectOperationInput {
                kind: bridge::ProjectOperationKind::Open,
                path: missing.to_string_lossy().into_owned(),
                ..bridge::ProjectOperationInput::default()
            },
        );
        let failed =
            project_service_finish_operation(&mut service, project_operation_wait(request));
        assert!(!failed.error.code.is_empty());
        assert!(failed.value.path.is_empty());
        assert!(crate::project_service_current(&service)? == saved.value);

        let mut reopened = crate::project_service_new();
        let request = project_service_begin_operation(
            &mut reopened,
            bridge::ProjectOperationInput {
                kind: bridge::ProjectOperationKind::Open,
                path: created.path.to_string_lossy().into_owned(),
                ..bridge::ProjectOperationInput::default()
            },
        );
        let open = project_service_finish_operation(&mut reopened, project_operation_wait(request));
        assert!(open.error.code.is_empty(), "{}", open.error.detail);
        assert!(open.value == saved.value);
        Ok(())
    }

    #[test]
    fn analysis_operations_keep_part_and_revision_identity_across_the_bridge()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = crate::temp_directory::Fixture::new()?;
        let source = fixture.root.join("surface.stl");
        std::fs::write(&source, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
        let mut service = crate::project_service_new();
        service.service.create(&fixture.root, "Analysis")?;
        let part = service.service.import_stl(&source, "millimeters", false)?;
        let before = crate::project_service_current(&service)?;
        let request = project_service_begin_operation(
            &mut service,
            bridge::ProjectOperationInput {
                kind: bridge::ProjectOperationKind::SetAnalysisMeshType,
                path: before.path.clone(),
                revision: before.revision,
                import_id: part.id.clone(),
                mesh_type: "solid-3d".into(),
                ..bridge::ProjectOperationInput::default()
            },
        );
        let mesh = project_service_finish_operation(&mut service, project_operation_wait(request));
        assert!(mesh.error.code.is_empty(), "{}", mesh.error.detail);
        assert_eq!(mesh.value.revision, before.revision + 1);

        let sequence = |revision| bridge::ProjectOperationInput {
            kind: bridge::ProjectOperationKind::AnalysisSequence,
            path: before.path.clone(),
            revision,
            import_id: part.id.clone(),
            sequence_id: "cool".into(),
            ..bridge::ProjectOperationInput::default()
        };
        let request = project_service_begin_operation(&mut service, sequence(before.revision));
        let stale = project_service_finish_operation(&mut service, project_operation_wait(request));
        assert_eq!(stale.error.category, "validation");
        assert!(crate::project_service_current(&service)? == mesh.value);
        let request = project_service_begin_operation(&mut service, sequence(mesh.value.revision));
        let updated =
            project_service_finish_operation(&mut service, project_operation_wait(request));
        assert!(updated.error.code.is_empty(), "{}", updated.error.detail);
        assert_eq!(updated.value.revision, mesh.value.revision + 1);
        let plan = crate::project_service_plan_settings(&service, &part.id);
        assert_eq!(plan.mesh_type, "solid-3d");
        assert_eq!(plan.sequence_id, "cool");
        assert_eq!(plan.import_id, part.id);
        assert_eq!(plan.revision, updated.value.revision);
        Ok(())
    }
}
