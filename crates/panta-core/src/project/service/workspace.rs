//! 工程服务中的文档会话协调。
//!
//! `DocumentWorkspace` 是窗口页签顺序、活动文档和文档状态的唯一所有者。本模块只协调
//! 工作区请求与工程资产激活、取消、网格驻留及缓存释放；调用方继续通过
//! `ProjectService` 的既有方法操作会话，完成回执按工作区记录的激活 attempt 判定是否有效。

use super::ProjectService;
use crate::project::{
    ActivationResultKind, DocumentDiagnostic, WorkspaceActivationRequest, WorkspaceSnapshot,
    activation_error_message_key,
};

impl ProjectService {
    /// 重置运行期页签，并取消其未完成的激活任务。
    pub fn reset_document_workspace(&mut self, welcome_title: &str) {
        let old_documents = self.workspace.snapshot().documents;
        let attempts = self.workspace.reset(welcome_title);
        for attempt in attempts {
            self.cancel_asset_activation(attempt);
        }
        for document in old_documents {
            if document.kind == crate::project::DocumentKind::Import {
                self.release_mesh_document(&document.id);
            }
        }
        self.deactivate_mesh_document();
    }

    /// 返回工作区值快照，并按已导入记录补充同名文档的顺序和数量。
    pub fn document_workspace(&self) -> WorkspaceSnapshot {
        let mut snapshot = self.workspace.snapshot();
        if let Some(state) = &self.current {
            for document in &mut snapshot.documents {
                if document.kind != crate::project::DocumentKind::Import {
                    continue;
                }
                let Some(import_index) = state
                    .imports
                    .iter()
                    .position(|record| record.id == document.id)
                else {
                    continue;
                };
                let display_name = &state.imports[import_index].display_name;
                document.display_count = state
                    .imports
                    .iter()
                    .filter(|record| record.display_name == *display_name)
                    .count() as u64;
                document.display_ordinal = state.imports[..=import_index]
                    .iter()
                    .filter(|record| record.display_name == *display_name)
                    .count() as u64;
            }
        }
        snapshot
    }

    /// 打开或重试已导入文档。需要读取资产时，当前工程服务启动后台激活。
    pub fn open_import_document(&mut self, import_id: &str, title: &str) {
        self.workspace.open_import(import_id, title);
        let request = self.workspace.activation_request(import_id);
        self.apply_workspace_activation_request(request);
    }

    /// 将刚导入且已在缓存中的网格登记为活动文档。
    pub fn publish_import_document(&mut self, import_id: &str, title: &str) {
        if self.workspace.open_ready_import(import_id, title) {
            self.activate_mesh_document(import_id);
            self.sync_workspace_residency();
        }
    }

    /// 请求激活窗口内的文档。未驻留的导入资产由后台读取。
    pub fn activate_workspace_document(&mut self, document_id: &str) {
        let request = self.workspace.activation_request(document_id);
        self.apply_workspace_activation_request(request);
    }

    /// 取消待定激活，保留页签与当前活动文档。
    pub fn cancel_workspace_activation(&mut self, document_id: &str) {
        if let Some(attempt) = self.workspace.activation_attempt(document_id) {
            self.cancel_asset_activation(attempt);
            self.forget_asset_activation(document_id);
            self.resolve_workspace_activation(
                document_id,
                attempt,
                ActivationResultKind::Cancelled,
                DocumentDiagnostic::default(),
            );
        }
    }

    /// 关闭文档、释放其驻留资源，并在活动文档被关闭时处理回退。
    pub fn close_workspace_document(&mut self, document_id: &str) {
        let Some(result) = self.workspace.close(document_id) else {
            return;
        };
        if let Some(attempt) = result.cancel_attempt {
            self.cancel_asset_activation(attempt);
        }
        if result.release_import {
            self.release_mesh_document(document_id);
        }
        if !result.active_changed {
            return;
        }
        if let Some(next) = result.activate_document {
            self.activate_workspace_document(&next);
        } else if let Some(next) = result.load_document {
            self.begin_workspace_activation(&next);
        } else {
            self.deactivate_mesh_document();
        }
        self.sync_workspace_residency();
    }

    /// 按工作区快照中的零基索引重排文档，越界请求由工作区忽略。
    pub fn move_workspace_document(&mut self, from: usize, to: usize) {
        self.workspace.move_document(from, to);
    }

    /// 将缓存驻留信息同步到工作区，状态有变化时返回 `true`。
    pub fn sync_workspace_residency(&mut self) -> bool {
        let resident_ids = self.mesh_cache.resident_ids();
        self.workspace
            .sync_residency(resident_ids.iter().map(String::as_str))
    }

    /// 激活完成由服务校验 attempt 并更新工作区，不让桥接层合并业务状态。
    pub fn resolve_workspace_activation(
        &mut self,
        import_id: &str,
        attempt: u64,
        result: ActivationResultKind,
        diagnostic: DocumentDiagnostic,
    ) -> bool {
        let message_key = if result == ActivationResultKind::Failed {
            activation_error_message_key(&diagnostic.code)
        } else {
            ""
        };
        let changed =
            self.workspace
                .resolve_activation(import_id, attempt, result, message_key, diagnostic);
        if changed && result == ActivationResultKind::Succeeded {
            self.activate_mesh_document(import_id);
        }
        if changed {
            self.sync_workspace_residency();
        }
        changed
    }

    fn apply_workspace_activation_request(&mut self, request: WorkspaceActivationRequest) {
        match request {
            WorkspaceActivationRequest::Ignore => {}
            WorkspaceActivationRequest::ActivateWelcome => {
                self.deactivate_mesh_document();
                self.sync_workspace_residency();
            }
            WorkspaceActivationRequest::ActivateImport(import_id) => {
                if self.activate_mesh_document(&import_id) {
                    self.workspace.set_active(&import_id);
                    self.sync_workspace_residency();
                } else {
                    self.workspace.mark_unloaded(&import_id);
                    let request = self.workspace.activation_request(&import_id);
                    self.apply_workspace_activation_request(request);
                }
            }
            WorkspaceActivationRequest::LoadImport(import_id) => {
                self.begin_workspace_activation(&import_id);
            }
        }
    }

    fn begin_workspace_activation(&mut self, import_id: &str) {
        match self.begin_asset_activation(import_id) {
            Ok(attempt) => {
                self.workspace
                    .set_activation_attempt(import_id, attempt.attempt);
            }
            Err(error) => {
                self.workspace.fail_document(
                    import_id,
                    activation_error_message_key(error.code()),
                    DocumentDiagnostic {
                        code: error.code().to_owned(),
                        category: error.category().to_owned(),
                        detail: error.detail(),
                    },
                );
            }
        }
    }
}
