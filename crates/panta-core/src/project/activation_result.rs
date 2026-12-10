//! 激活终态、缓存提交和工作区收尾属于应用服务，语言边界只适配结果。

use super::{
    ActivationResultKind, DocumentDiagnostic, Outcome, OutcomeKind, ProjectError, ProjectService,
};
use panta_file_exchange::parser::geometry::GeometryLayer;
use panta_mesh::SurfaceMesh;
use std::sync::Arc;

/// 已由应用服务完成缓存与工作区收尾的终态；网格仅共享不可变所有权。
pub struct CompletedActivation {
    pub attempt: u64,
    pub generation: u64,
    pub import_id: String,
    pub kind: OutcomeKind,
    pub code: String,
    pub category: &'static str,
    pub detail: String,
    pub mesh: Option<Arc<SurfaceMesh>>,
}

/// 已激活来源的共享几何及显示属性，关联取得快照时的工程修订。
pub struct ImportSurfaceDisplay {
    pub mesh: Arc<SurfaceMesh>,
    pub layers: Arc<[GeometryLayer]>,
    pub project_revision: u64,
    pub mesh_edges_available: bool,
}

impl ProjectService {
    pub(super) fn complete_asset_activation(
        &mut self,
        mut outcome: Outcome,
    ) -> CompletedActivation {
        let mut mesh = None;
        if !self.is_current_activation_attempt(&outcome.import_id, outcome.attempt) {
            outcome.kind = OutcomeKind::Expired;
            outcome.code.clear();
            outcome.category = "";
            outcome.detail.clear();
        } else if outcome.kind == OutcomeKind::Succeeded {
            if let Some(value) = outcome.mesh.take() {
                if let Some(qualification) = outcome.legacy_remesh.take()
                    && let Some(state) = &self.current
                    && let Ok(record) = state.import_record(&outcome.import_id)
                    && let Ok(asset) = state.import_source(record)
                {
                    self.legacy_remesh.cache_activation(asset, qualification);
                }
                self.cache_activation_result(&outcome.import_id, outcome.attempt, value);
                mesh = self.mesh_cache.snapshot(&outcome.import_id);
            } else {
                outcome.kind = OutcomeKind::Failed;
                outcome.code = "project.mesh_missing".to_owned();
                outcome.category = "state";
                outcome.detail = outcome.import_id.clone();
            }
        }
        self.finish_asset_activation(&outcome.import_id, outcome.attempt);
        let result = match outcome.kind {
            OutcomeKind::Succeeded => ActivationResultKind::Succeeded,
            OutcomeKind::Failed => ActivationResultKind::Failed,
            OutcomeKind::Cancelled => ActivationResultKind::Cancelled,
            OutcomeKind::Expired => ActivationResultKind::Expired,
        };
        self.resolve_workspace_activation(
            &outcome.import_id,
            outcome.attempt,
            result,
            DocumentDiagnostic {
                code: outcome.code.clone(),
                category: outcome.category.to_owned(),
                detail: outcome.detail.clone(),
            },
        );
        CompletedActivation {
            attempt: outcome.attempt,
            generation: outcome.generation,
            import_id: outcome.import_id,
            kind: outcome.kind,
            code: outcome.code,
            category: outcome.category,
            detail: outcome.detail,
            mesh,
        }
    }

    /// 捕获当前导入来源的显示输入，继续共享驻留网格与来源图层。
    pub fn import_surface_display(
        &self,
        import_id: &str,
    ) -> Result<Option<ImportSurfaceDisplay>, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let record = state.import_record(import_id)?;
        let source = state.import_source(record)?;
        Ok(self
            .mesh_snapshot_for_import(import_id)
            .map(|mesh| ImportSurfaceDisplay {
                mesh,
                layers: Arc::clone(&record.geometry_layers),
                project_revision: state.revision,
                // 精确 CAD 的显示表面可能混合源面片与曲面剖分，整面边线不能代表来源网格。
                mesh_edges_available: source.geometry.is_none(),
            }))
    }

    /// 捕获驻留网格的不可变所有权；调用只增加引用，格式转换可在宿主后台执行。
    pub fn mesh_snapshot_for_import(&self, import_id: &str) -> Option<Arc<SurfaceMesh>> {
        self.mesh_cache.snapshot(import_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(attempt: u64, kind: OutcomeKind) -> Outcome {
        Outcome {
            attempt,
            generation: 0,
            import_id: "part".into(),
            kind,
            code: String::new(),
            category: "",
            detail: String::new(),
            mesh: Some(SurfaceMesh {
                corner_normals: Vec::new(),
                triangles: vec![[[0.0; 3]; 3]],
            }),
            legacy_remesh: None,
        }
    }

    #[test]
    fn stale_outcome_cannot_publish_or_finish_a_newer_attempt() {
        let mut service = ProjectService::new();
        service.activation_attempts.insert("part".into(), 2);
        let result = service.complete_asset_activation(outcome(1, OutcomeKind::Succeeded));
        assert_eq!(result.kind, OutcomeKind::Expired);
        assert!(result.mesh.is_none());
        assert!(service.mesh_for_import("part").is_none());
        assert!(service.is_current_activation_attempt("part", 2));
    }

    #[test]
    fn service_completes_cache_and_workspace_without_a_language_adapter() {
        let mut service = ProjectService::new();
        service.workspace.open_import("part", "Part");
        service.workspace.activation_request("part");
        service.workspace.set_activation_attempt("part", 2);
        service.activation_attempts.insert("part".into(), 2);
        let result = service.complete_asset_activation(outcome(2, OutcomeKind::Succeeded));
        assert_eq!(result.kind, OutcomeKind::Succeeded);
        assert!(result.mesh.is_some());
        assert!(service.activation_attempts.is_empty());
        assert_eq!(service.document_workspace().active_document_id, "part");
        let owned = service.mesh_snapshot_for_import("part");
        service.close_workspace_document("part");
        assert!(service.mesh_for_import("part").is_none());
        assert_eq!(owned.as_ref().map(|mesh| mesh.triangles.len()), Some(1));
    }

    #[test]
    fn missing_mesh_marks_workspace_failed_and_clears_attempt() {
        let mut service = ProjectService::new();
        service.workspace.open_import("part", "Part");
        service.workspace.activation_request("part");
        service.workspace.set_activation_attempt("part", 2);
        service.activation_attempts.insert("part".into(), 2);
        let mut input = outcome(2, OutcomeKind::Succeeded);
        input.mesh = None;
        let result = service.complete_asset_activation(input);
        assert_eq!(result.kind, OutcomeKind::Failed);
        assert_eq!(result.code, "project.mesh_missing");
        assert!(service.activation_attempts.is_empty());
        assert_eq!(
            service.document_workspace().documents[1].state,
            super::super::DocumentState::Failed
        );
    }
}
