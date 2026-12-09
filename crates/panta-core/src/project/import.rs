//! 表面导入的工程事务；预览和解析由对应的文件适配器负责。
use super::import_flow::ImportFlow;
use super::import_states::{EventKind as Event, State};
use super::model::{MeshAssetRef, next_revision};
use super::repository::ImportPublicationAck;
use super::{
    ImportRecord, PreparedImport, ProjectError, ProjectService, StlImportPreview, geometry_import,
    indexed_import, mesh_assets,
};
use panta_file_exchange::import::stl::{ImportOptions, StlImportSession};
use panta_file_exchange::import::{CheckedReadError, ImportError};
use panta_mesh::MeshAssetRef as Payload;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

enum ImportAttachment {
    Geometry(geometry_import::GeometryPayload),
    Indexed(Box<indexed_import::IndexedPayload>),
}

type PreparedSurface = (
    ImportRecord,
    panta_mesh::SurfaceMesh,
    Option<ImportAttachment>,
);

type CommittedImport = (
    super::ProjectState,
    ImportRecord,
    panta_mesh::SurfaceMesh,
    ImportPublicationAck,
);

#[derive(Debug)]
pub(super) struct PendingImport {
    request: u64,
    phase: Arc<ImportFlow>,
    receiver: Receiver<Result<CommittedImport, ProjectError>>,
}

impl PendingImport {
    fn request_cancel(&self) -> bool {
        self.phase.apply(State::Writing, Event::Cancel)
    }
}

impl Drop for PendingImport {
    fn drop(&mut self) {
        self.request_cancel();
    }
}

impl ProjectService {
    /// 提交独立 Rust 调用者准备的几何预览，使用同一个写入通道。
    pub fn begin_geometry_import(
        &mut self,
        preview: geometry_import::PreparedGeometryImport,
        show_import_log: bool,
    ) -> Result<u64, ProjectError> {
        self.ensure_project_writable()?;
        preview.verify_scope(self)?;
        self.queue_import(
            Arc::new(ImportFlow::new(State::Prepared)),
            move |number, phase| {
                let (record, mesh, geometry) =
                    preview
                        .prepare_commit(number, show_import_log, || phase.is(State::Cancelled))?;
                Ok((record, mesh, geometry.map(ImportAttachment::Geometry)))
            },
        )
    }

    pub fn begin_indexed_import(
        &mut self,
        preview: indexed_import::PreparedIndexedImport,
        show_import_log: bool,
        requested_scale: Option<f64>,
    ) -> Result<u64, ProjectError> {
        self.ensure_project_writable()?;
        preview.verify_scope(self)?;
        self.queue_import(
            Arc::new(ImportFlow::new(State::Prepared)),
            move |number, phase| {
                let (record, mesh, indexed) =
                    preview.prepare_commit(number, show_import_log, requested_scale, || {
                        phase.is(State::Cancelled)
                    })?;
                Ok((
                    record,
                    mesh,
                    Some(ImportAttachment::Indexed(Box::new(indexed))),
                ))
            },
        )
    }

    fn queue_import(
        &mut self,
        phase: Arc<ImportFlow>,
        prepare: impl FnOnce(usize, &ImportFlow) -> Result<PreparedSurface, ProjectError>
        + Send
        + 'static,
    ) -> Result<u64, ProjectError> {
        let request = self
            .import_request
            .checked_add(1)
            .ok_or_else(|| ProjectError::CommandInvalid("import request exhausted".to_owned()))?;
        let mut candidate = self
            .current
            .as_ref()
            .ok_or(ProjectError::NoProject)?
            .clone();
        candidate.revision = next_revision(candidate.revision)?;
        candidate.dirty = false;
        if !phase.apply(State::Prepared, Event::Confirm) {
            return Err(ProjectError::CommandInvalid(
                "import preview already consumed".to_owned(),
            ));
        }
        let worker_phase = Arc::clone(&phase);
        let (sender, receiver) = mpsc::channel();
        let submitted = self.execution.writes.submit(move || {
            let outcome = prepare(candidate.imports.len() + 1, &worker_phase).and_then(
                |(record, mesh, attachment)| {
                    commit_surface_import(
                        &mut candidate,
                        record,
                        mesh,
                        attachment,
                        &worker_phase,
                        || Ok(()),
                    )
                },
            );
            if outcome.is_err() {
                if matches!(outcome, Err(ProjectError::ImportRecoveryRequired(_))) {
                    if worker_phase.is(State::Committing) {
                        worker_phase.apply(State::Committing, Event::RecoveryRequired);
                    } else {
                        worker_phase.apply(State::Writing, Event::RecoveryRequired);
                    }
                } else {
                    worker_phase.apply(State::Writing, Event::Fail);
                    worker_phase.apply(State::Committing, Event::Fail);
                }
            }
            if let Err(mpsc::SendError(Ok(_))) = sender.send(outcome) {
                eprintln!("panta: import committed after service teardown");
            }
        });
        if let Err(error) = submitted {
            phase.apply(State::Writing, Event::AdmissionRejected);
            return Err(ProjectError::Io(format!("start import: {error}")));
        }
        self.import_request = request;
        self.pending_import = Some(PendingImport {
            request,
            phase,
            receiver,
        });
        Ok(request)
    }

    /// 确认匹配的预览。请求、来源、工程代次和修订均需一致。
    /// 写入队列拒绝时恢复原载荷，接受后只能消费一次。
    pub fn confirm_import_preview(
        &mut self,
        request: u64,
        source: &Path,
        units: &str,
        show_import_log: bool,
        requested_scale: Option<f64>,
    ) -> Result<u64, ProjectError> {
        let preview = self.take_import_preview(request, source)?;
        let options = self.ensure_project_writable().and_then(|()| {
            self.current.as_ref().ok_or(ProjectError::NoProject)?;
            if matches!(&preview.prepared, PreparedImport::Stl(..)) {
                ImportOptions::new(units, show_import_log)
                    .map(Some)
                    .map_err(map_import_error)
            } else {
                Ok(None)
            }
        });
        let stl_options = match options {
            Ok(options) => options,
            Err(error) => {
                self.ready_import = Some(preview);
                return Err(error);
            }
        };
        let flow = preview.flow();
        let source = source.to_owned();
        let ready = Arc::new(Mutex::new(Some(preview)));
        let worker_ready = Arc::clone(&ready);
        let result = self.queue_import(flow, move |number, phase| {
            let prepared = worker_ready
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .ok_or_else(|| ProjectError::Io("import preview unavailable".to_owned()))?
                .prepared;
            let cancelled = || phase.is(State::Cancelled);
            match prepared {
                PreparedImport::Stl(mut session, _) => {
                    let options = stl_options.ok_or_else(|| {
                        ProjectError::CommandInvalid("missing STL import options".to_owned())
                    })?;
                    let (record, mesh) =
                        prepare_stl(&mut session, &source, options, number, phase)?;
                    Ok((record, mesh, None))
                }
                PreparedImport::Geometry(preview) => {
                    let (record, mesh, geometry) =
                        preview.prepare_commit(number, show_import_log, cancelled)?;
                    Ok((record, mesh, geometry.map(ImportAttachment::Geometry)))
                }
                PreparedImport::Indexed(preview) => {
                    let (record, mesh, indexed) = preview.prepare_commit(
                        number,
                        show_import_log,
                        requested_scale,
                        cancelled,
                    )?;
                    Ok((
                        record,
                        mesh,
                        Some(ImportAttachment::Indexed(Box::new(indexed))),
                    ))
                }
            }
        });
        if result.is_err() {
            self.ready_import = ready.lock().unwrap_or_else(PoisonError::into_inner).take();
        }
        result
    }

    /// `None` 表示仍在执行；成功结果发布已提交修订和 Mesh，错误保留旧状态。
    pub fn finish_import(&mut self, request: u64) -> Result<Option<ImportRecord>, ProjectError> {
        let pending = self
            .pending_import
            .as_ref()
            .filter(|pending| pending.request == request)
            .ok_or_else(|| ProjectError::CommandInvalid("no matching import pending".to_owned()))?;
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(None),
            Err(TryRecvError::Disconnected) => {
                Err(ProjectError::Io("import worker disconnected".to_owned()))
            }
        };
        self.pending_import = None;
        if let Err(error @ ProjectError::ImportRecoveryRequired(_)) = &result {
            self.import_recovery_required = true;
            return Err(ProjectError::ImportRecoveryRequired(error.detail()));
        }
        let (state, record, mesh, acknowledgement) = result?;
        self.mesh_cache.insert_active(record.id.clone(), mesh);
        self.current = Some(state);
        self.publish_import_document(&record.id, &record.display_name);
        self.acknowledge_import_publication(acknowledgement);
        Ok(Some(record))
    }

    /// 工作区接收提交后才确认凭据；确认失败保留已发布状态并冻结后续写入。
    pub(super) fn acknowledge_import_publication(&mut self, acknowledgement: ImportPublicationAck) {
        if let Err(error) = acknowledgement.acknowledge() {
            self.import_recovery_required = true;
            eprintln!("panta: {error}");
        }
    }

    /// 取消只在持久恢复凭据发布前的写入阶段受理；进入提交阶段后调用方必须消费结果。
    pub fn cancel_import(&mut self, request: u64) -> bool {
        let Some(pending) = self
            .pending_import
            .as_ref()
            .filter(|pending| pending.request == request)
        else {
            return false;
        };
        if !pending.request_cancel() {
            return false;
        }
        self.pending_import = None;
        true
    }
}

fn prepare_stl(
    session: &mut StlImportSession,
    source: &Path,
    options: ImportOptions,
    import_number: usize,
    phase: &ImportFlow,
) -> Result<(ImportRecord, panta_mesh::SurfaceMesh), ProjectError> {
    let mut prepared = session
        .prepare_checked(source, || phase.is(State::Cancelled))
        .map_err(|error| match error {
            CheckedReadError::Failed(error) => map_import_error(error),
            CheckedReadError::Cancelled(_) => import_cancelled(),
        })?;
    ensure_import_running(phase)?;
    let record = prepared.record(import_number, options);
    drop(std::mem::take(&mut prepared.bytes));
    prepared.scale_mesh_mm(options).map_err(map_import_error)?;
    Ok((record, prepared.mesh))
}

fn commit_surface_import(
    candidate: &mut super::ProjectState,
    mut record: ImportRecord,
    mesh: panta_mesh::SurfaceMesh,
    attachment: Option<ImportAttachment>,
    phase: &ImportFlow,
    before_publish: impl FnOnce() -> Result<(), ProjectError>,
) -> Result<CommittedImport, ProjectError> {
    let lease = super::repository::WriteLease::acquire(candidate)?;
    let project_root = candidate
        .path
        .parent()
        .ok_or_else(|| ProjectError::Io("project has no package directory".to_owned()))?;
    let payload = match &attachment {
        Some(ImportAttachment::Indexed(indexed)) => Payload::Indexed(indexed.topology()),
        _ => Payload::Surface(&mesh),
    };
    let (mut asset_reference, mut asset) =
        write_import_mesh_asset(project_root, &mut record, payload, Some(phase))?;
    ensure_import_running(phase)?;
    let mut related_publications = match attachment {
        Some(ImportAttachment::Geometry(geometry)) => {
            let (reference, publication) = geometry.publish(project_root, &asset_reference.id)?;
            asset_reference.geometry = Some(reference);
            vec![publication]
        }
        Some(ImportAttachment::Indexed(indexed)) => {
            let (publications, volume) = indexed.publish(
                project_root,
                &mut asset_reference,
                &record,
                candidate.revision,
                || ensure_import_running(phase),
            )?;
            if let Some(volume) = volume {
                candidate.mesh_assets.insert(volume.id.clone(), volume);
            }
            publications
        }
        None => Vec::new(),
    };
    candidate
        .mesh_assets
        .insert(asset_reference.id.clone(), asset_reference);
    candidate.imports.push(record.clone());
    let candidate_files: Vec<_> = std::iter::once(&asset)
        .chain(&related_publications)
        .filter_map(|publication| {
            publication
                .receipt_digest
                .as_ref()
                .map(|digest| (publication.path.clone(), digest.clone()))
        })
        .collect();
    let receipt_path =
        lease.commit_import_with_before_publish(candidate, &record.id, &candidate_files, || {
            if phase.apply(State::Writing, Event::BeginCommit) {
                before_publish()
            } else {
                Err(import_cancelled())
            }
        });
    let receipt_path = match receipt_path {
        Ok(path) => path,
        Err(error) => {
            if matches!(error, ProjectError::ImportRecoveryRequired(_)) {
                asset.committed = true;
                for publication in &mut related_publications {
                    publication.committed = true;
                }
                phase.apply(State::Committing, Event::RecoveryRequired);
            }
            return Err(error);
        }
    };
    asset.committed = true;
    for publication in &mut related_publications {
        publication.committed = true;
    }
    phase.apply(State::Committing, Event::Committed);
    Ok((
        candidate.clone(),
        record,
        mesh,
        ImportPublicationAck::new(receipt_path, lease),
    ))
}

fn write_import_mesh_asset(
    project_root: &Path,
    record: &mut ImportRecord,
    mesh: Payload<'_>,
    phase: Option<&ImportFlow>,
) -> Result<(MeshAssetRef, mesh_assets::MeshAssetPublication), ProjectError> {
    let base_id = record.mesh_asset_id.clone();
    for attempt in 0..32 {
        if let Some(phase) = phase {
            ensure_import_running(phase)?;
        }
        let asset_id = if attempt == 0 {
            base_id.clone()
        } else {
            format!("{base_id}-recovery-{attempt}")
        };
        record.mesh_asset_id = asset_id;
        let mut asset_reference = new_import_asset_ref(record, mesh);
        let asset_path = super::resolve_asset_path(project_root, &asset_reference.relative_path)
            .map_err(|error| ProjectError::ImportAssetWriteFailed(error.to_string()))?;
        let write_result = mesh_assets::write_mesh_asset_or_reuse(&asset_path, mesh)
            .map_err(|error| ProjectError::ImportAssetWriteFailed(error.to_string()))?;
        if let Some((digest, publication)) = write_result {
            asset_reference.digest = digest;
            return Ok((asset_reference, publication));
        }
    }
    record.mesh_asset_id = base_id;
    Err(ProjectError::ImportAssetWriteFailed(
        "mesh asset recovery path limit reached".to_owned(),
    ))
}

fn ensure_import_running(phase: &ImportFlow) -> Result<(), ProjectError> {
    if phase.is(State::Writing) {
        Ok(())
    } else {
        Err(import_cancelled())
    }
}

pub(super) fn import_cancelled() -> ProjectError {
    ProjectError::CommandInvalid("import cancelled".to_owned())
}

impl ProjectService {
    /// 校验来源快照并将 Mesh sidecar 与导入记录提交到当前工程。
    /// 返回成功前先写入清单，重新打开工程时无需依赖后续显式保存即可恢复。
    pub fn import_stl(
        &mut self,
        source: &Path,
        units: &str,
        show_import_log: bool,
    ) -> Result<ImportRecord, ProjectError> {
        self.ensure_project_writable()?;
        if self.pending_preview.is_some() {
            return Err(ProjectError::CommandInvalid(
                "STL preview pending".to_owned(),
            ));
        }
        if self.current.is_none() {
            return Err(ProjectError::NoProject);
        }
        let options = ImportOptions::new(units, show_import_log).map_err(map_import_error)?;
        let import_number = self
            .current
            .as_ref()
            .ok_or(ProjectError::NoProject)?
            .imports
            .len()
            + 1;
        let revision = next_revision(
            self.current
                .as_ref()
                .ok_or(ProjectError::NoProject)?
                .revision,
        )?;
        let mut candidate = self
            .current
            .as_ref()
            .ok_or(ProjectError::NoProject)?
            .clone();
        candidate.revision = revision;
        candidate.dirty = false;
        let phase = ImportFlow::new(State::Writing);
        let (record, mesh) = prepare_stl(
            &mut self.import_session,
            source,
            options,
            import_number,
            &phase,
        )?;
        let committed =
            commit_surface_import(&mut candidate, record, mesh, None, &phase, || Ok(()));
        let (candidate, record, mesh, acknowledgement) = match committed {
            Ok(value) => value,
            Err(error @ ProjectError::ImportRecoveryRequired(_)) => {
                self.import_recovery_required = true;
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        self.current = Some(candidate);
        self.mesh_cache.insert_active(record.id.clone(), mesh);
        self.acknowledge_import_publication(acknowledgement);
        Ok(record)
    }

    /// 同步领域入口，供无 GUI 的调用方使用；Qt 使用后台 begin / finish 入口。
    pub fn inspect_stl(&mut self, source: &Path) -> Result<StlImportPreview, ProjectError> {
        self.clear_import_preview();
        self.import_session
            .preview(source)
            .map_err(map_import_error)
    }
}

fn new_import_asset_ref(record: &ImportRecord, mesh: Payload<'_>) -> MeshAssetRef {
    MeshAssetRef {
        id: record.mesh_asset_id.clone(),
        revision: 1,
        format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
        kind: match mesh {
            Payload::Surface(_) => "surface",
            Payload::Indexed(_) => "indexed",
            Payload::Volume(_) => "volume",
        }
        .to_owned(),
        relative_path: format!("assets/meshes/{}-r1.pmesh", record.mesh_asset_id),
        digest: String::new(),
        units: "millimeters".to_owned(),
        source_revision: record.source_digest.clone(),
        step_generation: None,
        volume_import: None,
        geometry: None,
        indexed_import: None,
    }
}

pub(super) fn map_import_error(error: ImportError) -> ProjectError {
    match error {
        ImportError::Missing(path) => ProjectError::ImportFileMissing(path),
        ImportError::UnsupportedFormat(path) => ProjectError::ImportInvalidFile(path),
        ImportError::Read(detail) | ImportError::Decode(detail) => {
            ProjectError::ImportParseFailed(detail)
        }
        ImportError::Parse(detail) => ProjectError::ImportParseFailed(detail.to_string()),
        ImportError::SourceChanged(path) => ProjectError::ImportSourceChanged(path),
        ImportError::UnsupportedUnits(units) => ProjectError::ImportUnsupportedUnits(units),
        ImportError::CoordinateOverflow => {
            ProjectError::ImportParseFailed("millimeter coordinate overflow".to_owned())
        }
    }
}

#[cfg(test)]
mod tests;
