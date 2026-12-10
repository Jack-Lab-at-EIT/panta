//! 后台工程命令只准备拥有式结果，服务线程校验请求身份后发布。

use super::model::validate_name;
use super::storage::write_manifest;
use super::{
    PROJECT_FILE_EXTENSION, ProjectError, ProjectService, ProjectSnapshot, ProjectState,
    VolumeMeshMatch, analysis_mesh_type, analysis_sequence,
};
use crate::path::{PathService, RootCategory};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

/// GUI 工程用例；路径检查、清单解析与原子写入全部在后台执行。
#[derive(Debug)]
pub enum ProjectOperation {
    Create {
        location: PathBuf,
        name: String,
    },
    Open {
        path: PathBuf,
    },
    Save,
    SetAnalysisSequence {
        expected_path: PathBuf,
        expected_revision: u64,
        import_id: String,
        sequence_id: String,
    },
    SetAnalysisMeshType {
        expected_path: PathBuf,
        expected_revision: u64,
        import_id: String,
        mesh_type: String,
    },
}

/// 唯一结果接收者；宿主须在独立线程等待，不借用活跃服务。
#[derive(Debug)]
pub struct ProjectOperationRequest {
    identity: Arc<()>,
    receiver: mpsc::Receiver<Result<PreparedOperation, ProjectError>>,
}

/// 后台已完成的候选，不会自动改变当前工程。
#[derive(Debug)]
pub struct ProjectOperationCompletion {
    identity: Arc<()>,
    result: Result<PreparedOperation, ProjectError>,
    volume_mesh_warning: Option<ProjectError>,
}

impl ProjectOperationCompletion {
    pub(super) fn update(identity: Arc<()>, result: Result<ProjectState, ProjectError>) -> Self {
        Self {
            identity,
            result: result.map(PreparedOperation::Update),
            volume_mesh_warning: None,
        }
    }

    pub(super) fn matched_volume(identity: Arc<()>, matched: VolumeMeshMatch) -> Self {
        Self {
            identity,
            result: Ok(PreparedOperation::MatchedVolume(matched)),
            volume_mesh_warning: None,
        }
    }

    pub(super) fn published_volume(
        identity: Arc<()>,
        state: ProjectState,
        asset_id: String,
    ) -> Self {
        Self {
            identity,
            result: Ok(PreparedOperation::PublishedVolume { state, asset_id }),
            volume_mesh_warning: None,
        }
    }

    pub(super) fn with_volume_mesh_warning(mut self, warning: Option<ProjectError>) -> Self {
        self.volume_mesh_warning = warning;
        self
    }

    pub fn volume_mesh_match(&self) -> Option<&VolumeMeshMatch> {
        match self.result.as_ref().ok()? {
            PreparedOperation::MatchedVolume(matched) => Some(matched),
            _ => None,
        }
    }

    pub fn volume_mesh_published(&self) -> Option<(&str, u64)> {
        match self.result.as_ref().ok()? {
            PreparedOperation::PublishedVolume { state, asset_id } => {
                Some((asset_id, state.revision))
            }
            _ => None,
        }
    }

    pub fn volume_mesh_warning(&self) -> Option<&ProjectError> {
        self.volume_mesh_warning.as_ref()
    }
}

impl ProjectOperationRequest {
    pub fn wait(self) -> ProjectOperationCompletion {
        ProjectOperationCompletion {
            identity: self.identity,
            result: self.receiver.recv().unwrap_or_else(|_| {
                Err(ProjectError::Io(
                    "project operation worker disconnected".to_owned(),
                ))
            }),
            volume_mesh_warning: None,
        }
    }
}

#[derive(Debug)]
pub(super) struct PendingProjectOperation {
    pub(super) identity: Arc<()>,
    pub(super) expected: Option<ProjectSnapshot>,
}

#[derive(Debug)]
pub(super) struct PreparedReplacement {
    pub(super) state: ProjectState,
    pub(super) paths: PathService,
    pub(super) recovered_import: Option<Box<super::repository::RecoveredImport>>,
}

#[derive(Debug)]
enum PreparedOperation {
    Replace(PreparedReplacement),
    Update(ProjectState),
    PublishedVolume {
        state: ProjectState,
        asset_id: String,
    },
    MatchedVolume(VolumeMeshMatch),
}

impl ProjectService {
    /// 准入失败不冻结工程；已接受写入在宿主销毁后仍由执行通道完成。
    pub fn begin_project_operation(
        &mut self,
        operation: ProjectOperation,
    ) -> Result<ProjectOperationRequest, ProjectError> {
        if matches!(
            &operation,
            ProjectOperation::Open { .. } | ProjectOperation::Create { .. }
        ) {
            self.ensure_project_openable()?;
        } else {
            self.ensure_project_writable()?;
        }
        let state = match operation {
            ProjectOperation::Save
            | ProjectOperation::SetAnalysisSequence { .. }
            | ProjectOperation::SetAnalysisMeshType { .. } => Some(
                self.current
                    .as_ref()
                    .ok_or(ProjectError::NoProject)?
                    .clone(),
            ),
            _ => None,
        };
        let executor = if matches!(operation, ProjectOperation::Open { .. }) {
            &self.execution.reads
        } else {
            &self.execution.writes
        };
        let expected = self.current().ok();
        let legacy_remesh = Arc::clone(&self.legacy_remesh);
        let identity = Arc::new(());
        let (sender, receiver) = mpsc::channel();
        executor
            .submit(move || {
                let result = prepare_operation(operation, state, &legacy_remesh);
                if let Err(mpsc::SendError(Err(error))) = sender.send(result) {
                    eprintln!("panta: project operation failed after service teardown: {error}");
                }
            })
            .map_err(|error| ProjectError::Io(format!("start project operation: {error}")))?;
        self.pending_project = Some(PendingProjectOperation {
            identity: Arc::clone(&identity),
            expected,
        });
        Ok(ProjectOperationRequest { identity, receiver })
    }

    /// 只发布本服务准入的当前候选；外来或旧请求不能解锁其他在途命令。
    pub fn finish_project_operation(
        &mut self,
        completion: ProjectOperationCompletion,
    ) -> Result<ProjectSnapshot, ProjectError> {
        let pending = self
            .pending_project
            .as_ref()
            .filter(|pending| Arc::ptr_eq(&pending.identity, &completion.identity))
            .ok_or_else(|| ProjectError::CommandInvalid("stale project operation".to_owned()))?;
        let expected = pending.expected.clone();
        self.pending_project = None;
        if self.current().ok() != expected {
            return Err(ProjectError::CommandInvalid(
                "project operation target changed".to_owned(),
            ));
        }
        match completion.result? {
            PreparedOperation::Replace(prepared) => self.publish_project_replacement(prepared),
            PreparedOperation::Update(state) | PreparedOperation::PublishedVolume { state, .. } => {
                self.current = Some(state);
                self.snapshot()
            }
            PreparedOperation::MatchedVolume(_) => self.snapshot(),
        }
    }
}

fn prepare_operation(
    operation: ProjectOperation,
    state: Option<ProjectState>,
    legacy_remesh: &analysis_mesh_type::LegacyRemeshCache,
) -> Result<PreparedOperation, ProjectError> {
    match operation {
        ProjectOperation::Create { location, name } => {
            prepare_create(&location, &name).map(PreparedOperation::Replace)
        }
        ProjectOperation::Open { path } => prepare_open(&path).map(PreparedOperation::Replace),
        ProjectOperation::Save => {
            let mut state = state.ok_or(ProjectError::NoProject)?;
            write_manifest(&mut state)?;
            state.dirty = false;
            Ok(PreparedOperation::Update(state))
        }
        ProjectOperation::SetAnalysisSequence {
            expected_path,
            expected_revision,
            import_id,
            sequence_id,
        } => {
            let state = state.ok_or(ProjectError::NoProject)?;
            let candidate = analysis_sequence::prepare_sequence(
                &state,
                &expected_path,
                expected_revision,
                &import_id,
                &sequence_id,
            )?;
            Ok(PreparedOperation::Update(candidate))
        }
        ProjectOperation::SetAnalysisMeshType {
            expected_path,
            expected_revision,
            import_id,
            mesh_type,
        } => analysis_mesh_type::prepare_mesh_type(
            &state.ok_or(ProjectError::NoProject)?,
            legacy_remesh,
            &expected_path,
            expected_revision,
            &import_id,
            &mesh_type,
        )
        .map(PreparedOperation::Update),
    }
}

fn prepare_paths(root: &Path) -> Result<PathService, ProjectError> {
    let mut paths = PathService::new();
    paths
        .set_root(RootCategory::Project, root)
        .map_err(|error| ProjectError::Io(error.to_string()))?;
    Ok(paths)
}

pub(super) fn prepare_create(
    location: &Path,
    name: &str,
) -> Result<PreparedReplacement, ProjectError> {
    validate_name(name)?;
    if location.is_empty() {
        return Err(ProjectError::LocationEmpty);
    }
    if !location.is_absolute() {
        return Err(ProjectError::LocationNotAbsolute(
            location.display().to_string(),
        ));
    }
    if !location.exists() {
        fs::create_dir_all(location).map_err(|error| {
            ProjectError::LocationCreateFailed(format!("{}: {error}", location.display()))
        })?;
    }
    if !location.is_dir() {
        return Err(ProjectError::LocationCreateFailed(
            location.display().to_string(),
        ));
    }

    let project_root = location.join(name);
    if project_root.exists() {
        return Err(ProjectError::AlreadyExists(
            project_root.display().to_string(),
        ));
    }
    fs::create_dir(&project_root)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", project_root.display())))?;

    let project_path = project_root.join(format!("{name}.{PROJECT_FILE_EXTENSION}"));

    let mut state = ProjectState {
        path: project_path,
        name: name.to_owned(),
        revision: 0,
        persisted_revision: None,
        dirty: false,
        imports: Vec::new(),
        mesh_assets: BTreeMap::new(),
        geometry_repairs: BTreeMap::new(),
        analysis_sequences: BTreeMap::new(),
        analysis_mesh_types: BTreeMap::new(),
        materials: BTreeMap::new(),
        fill_settings: BTreeMap::new(),
        gate_location_settings: BTreeMap::new(),
    };
    let prepared = (|| {
        let paths = prepare_paths(&project_root)?;
        write_manifest(&mut state)?;
        Ok(paths)
    })();
    let paths = match prepared {
        Ok(paths) => paths,
        Err(error) => {
            if let Some(project_root) = state.path.parent() {
                let _ = fs::remove_dir_all(project_root);
            }
            return Err(error);
        }
    };
    Ok(PreparedReplacement {
        state,
        paths,
        recovered_import: None,
    })
}

pub(super) fn prepare_open(path: &Path) -> Result<PreparedReplacement, ProjectError> {
    prepare_open_inner(path, true)
}

pub(super) fn prepare_open_published(path: &Path) -> Result<PreparedReplacement, ProjectError> {
    prepare_open_inner(path, false)
}

fn prepare_open_inner(path: &Path, reconcile: bool) -> Result<PreparedReplacement, ProjectError> {
    if !path.is_absolute() {
        return Err(ProjectError::FileMissing(path.display().to_string()));
    }
    if !path.is_file() {
        if super::repository::has_import_recovery_receipt(path)? {
            return Err(ProjectError::ImportRecoveryRequired(
                path.display().to_string(),
            ));
        }
        return Err(ProjectError::FileMissing(path.display().to_string()));
    }
    let is_panta_file = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(PROJECT_FILE_EXTENSION));
    if !is_panta_file {
        return Err(ProjectError::InvalidFile(path.display().to_string()));
    }
    let (state, recovered_import) = if reconcile {
        let (state, recovered) = super::repository::recover_import_for_open(path)?;
        (state, recovered.map(Box::new))
    } else {
        (super::repository::read_published_project(path)?, None)
    };
    let project_root = path
        .parent()
        .ok_or_else(|| ProjectError::Io("project has no package directory".to_owned()))?;
    let paths = prepare_paths(project_root)?;
    Ok(PreparedReplacement {
        state,
        paths,
        recovered_import,
    })
}

#[cfg(test)]
mod tests;
