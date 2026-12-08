//! 文件导入的只读阶段。工程服务持有请求、作用域和准备完成的载荷。

use super::import_flow::ImportFlow;
use super::import_states::{EventKind as Event, State};
use super::{
    ImportFormat, MeshResultField, NativeImportScope, PreparedGeometryImport,
    PreparedIndexedImport, ProjectError, ProjectService, StlImportPreview, import,
};
use panta_file_exchange::import::{CheckedReadError, stl::StlImportSession};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// 后台预览的载荷。显示摘要可以复制，载荷仅在写入准入后转移。
pub enum PreparedImport {
    Stl(StlImportSession, StlImportPreview),
    Geometry(Box<PreparedGeometryImport>),
    Indexed(Box<PreparedIndexedImport>),
}

#[derive(Debug)]
pub struct ImportPreview {
    pub surface: StlImportPreview,
    pub kind: ImportPreviewKind,
}

#[derive(Debug)]
pub enum ImportPreviewKind {
    Stl,
    Geometry {
        has_brep: bool,
        has_embedded_mesh: bool,
        source_units: String,
    },
    Indexed {
        coordinate_scale_mm: Option<f64>,
        tetrahedra: usize,
        fields: Vec<MeshResultField>,
        skipped_arrays: Vec<String>,
    },
}

impl PreparedImport {
    fn matches_preview(&self, identity: &PreviewIdentity) -> bool {
        match self {
            Self::Stl(session, _) => session.has_preview_for(&identity.source),
            Self::Geometry(preview) => preview.matches_preview(&identity.scope, &identity.source),
            Self::Indexed(preview) => {
                preview.source.snapshot.path == identity.source
                    && preview.source.scope.same_request(&identity.scope)
            }
        }
    }

    fn summary(&self) -> ImportPreview {
        let (surface, kind) = match self {
            Self::Stl(_, preview) => (preview.clone(), ImportPreviewKind::Stl),
            Self::Geometry(preview) => (
                StlImportPreview::from_summary(preview.name().to_owned(), *preview.summary()),
                ImportPreviewKind::Geometry {
                    has_brep: preview.has_brep(),
                    has_embedded_mesh: preview.has_embedded_mesh(),
                    source_units: preview.source_units().to_owned(),
                },
            ),
            Self::Indexed(preview) => (
                StlImportPreview::from_summary(preview.name().to_owned(), preview.summary()),
                ImportPreviewKind::Indexed {
                    coordinate_scale_mm: preview.coordinate_scale_mm(),
                    tetrahedra: preview.tetrahedra(),
                    fields: preview.fields().collect(),
                    skipped_arrays: preview.skipped_arrays().to_vec(),
                },
            ),
        };
        ImportPreview { surface, kind }
    }
}

#[derive(Debug)]
struct PreviewIdentity {
    request: u64,
    source: PathBuf,
    scope: NativeImportScope,
    flow: Arc<ImportFlow>,
}

pub(super) struct ReadyPreview {
    identity: PreviewIdentity,
    pub(super) prepared: PreparedImport,
}

impl ReadyPreview {
    pub(super) fn flow(&self) -> Arc<ImportFlow> {
        Arc::clone(&self.identity.flow)
    }
}

impl std::fmt::Debug for ReadyPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadyPreview")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub(super) struct PendingPreview {
    identity: PreviewIdentity,
    receiver: Receiver<Result<PreparedImport, ProjectError>>,
}

impl ProjectService {
    /// 用同一读取执行器预检来源，也可在尚无工程时调用。原生解码器在读取线程调用，
    /// 仅能交回使用本次作用域和来源准备的载荷。
    pub fn begin_import_preview(
        &mut self,
        source: &Path,
        prepare_native: impl FnOnce(NativeImportScope, &Path) -> Result<PreparedImport, ProjectError>
        + Send
        + 'static,
    ) -> Result<u64, ProjectError> {
        let scope = self.import_preview_scope()?;
        let request = self
            .preview_request
            .checked_add(1)
            .ok_or_else(|| ProjectError::CommandInvalid("preview request exhausted".to_owned()))?;
        self.clear_import_preview();
        let flow = Arc::new(ImportFlow::new(State::Idle));
        flow.apply(State::Idle, Event::PreviewRequested);
        let identity = PreviewIdentity {
            request,
            source: source.to_owned(),
            scope,
            flow,
        };
        let worker_scope = identity.scope.clone();
        let source = identity.source.clone();
        let (sender, receiver) = mpsc::channel();
        self.execution
            .reads
            .submit(move || {
                let cancellation = worker_scope.cancellation();
                if cancellation.is_cancelled() {
                    return;
                }
                let result = match ImportFormat::detect(&source).map_err(import::map_import_error) {
                    Ok(ImportFormat::Stl) => {
                        let mut session = StlImportSession::default();
                        match session.preview_checked(&source, || cancellation.is_cancelled()) {
                            Ok(preview) => Ok(PreparedImport::Stl(session, preview)),
                            Err(CheckedReadError::Failed(error)) => {
                                Err(import::map_import_error(error))
                            }
                            Err(CheckedReadError::Cancelled(_)) => return,
                        }
                    }
                    Ok(_) => prepare_native(worker_scope, &source),
                    Err(error) => Err(error),
                };
                // 取消后由 worker 释放未交付的载荷，服务不等待 native 解码退出。
                if !cancellation.is_cancelled() {
                    let _ = sender.send(result);
                }
            })
            .map_err(|error| ProjectError::Io(format!("start import preview: {error}")))?;
        self.preview_request = request;
        self.pending_preview = Some(PendingPreview { identity, receiver });
        Ok(request)
    }

    /// 仅消费对应的读取回执。成功后保留载荷，只把显示摘要交给调用方。
    pub fn finish_import_preview(
        &mut self,
        request: u64,
    ) -> Result<Option<ImportPreview>, ProjectError> {
        let pending = self
            .pending_preview
            .as_ref()
            .filter(|pending| pending.identity.request == request)
            .ok_or_else(|| {
                ProjectError::CommandInvalid("no matching import preview pending".to_owned())
            })?;
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(None),
            Err(TryRecvError::Disconnected) => Err(ProjectError::Io(
                "import preview worker disconnected".to_owned(),
            )),
        };
        let pending = self.pending_preview.take().ok_or_else(|| {
            ProjectError::CommandInvalid("no matching import preview pending".to_owned())
        })?;
        let prepared = pending
            .identity
            .scope
            .verify(self)
            .and(result)
            .and_then(|prepared| {
                if prepared.matches_preview(&pending.identity) {
                    Ok(prepared)
                } else {
                    Err(ProjectError::CommandInvalid(
                        "preview reply does not match import source".to_owned(),
                    ))
                }
            });
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                pending.identity.flow.apply(State::Previewing, Event::Fail);
                return Err(error);
            }
        };
        pending
            .identity
            .flow
            .apply(State::Previewing, Event::PreviewReady);
        let summary = prepared.summary();
        self.ready_import = Some(ReadyPreview {
            identity: pending.identity,
            prepared,
        });
        Ok(Some(summary))
    }

    pub fn import_preview_ready(&self, request: u64) -> bool {
        self.ready_import.as_ref().is_some_and(|ready| {
            ready.identity.request == request
                && ready.identity.flow.is(State::Prepared)
                && ready.identity.scope.verify(self).is_ok()
        })
    }

    /// 取消匹配的读取或预览。待确认载荷不会逃逸给调用方。
    pub fn cancel_import_preview(&mut self, request: u64) -> bool {
        if self
            .pending_preview
            .as_ref()
            .is_some_and(|pending| pending.identity.request == request)
            || self
                .ready_import
                .as_ref()
                .is_some_and(|ready| ready.identity.request == request)
        {
            self.clear_import_preview();
            return true;
        }
        false
    }

    pub(super) fn take_import_preview(
        &mut self,
        request: u64,
        source: &Path,
    ) -> Result<ReadyPreview, ProjectError> {
        let ready = self
            .ready_import
            .take_if(|ready| ready.identity.request == request)
            .ok_or_else(|| {
                ProjectError::CommandInvalid("no matching import preview ready".to_owned())
            })?;
        if let Err(error) = ready.identity.scope.verify(self) {
            ready.identity.flow.apply(State::Prepared, Event::Cancel);
            return Err(error);
        }
        if ready.identity.source != source {
            self.ready_import = Some(ready);
            return Err(ProjectError::ImportSourceChanged(
                source.display().to_string(),
            ));
        }
        Ok(ready)
    }

    pub(super) fn clear_import_preview(&mut self) {
        if let Some(pending) = self.pending_preview.take() {
            pending
                .identity
                .flow
                .apply(State::Previewing, Event::Cancel);
            pending.identity.scope.cancellation().cancel();
        }
        if let Some(ready) = self.ready_import.take() {
            ready.identity.flow.apply(State::Prepared, Event::Cancel);
        }
        self.import_session.clear();
    }
}

#[cfg(test)]
mod tests;
