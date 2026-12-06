//! 充填任务的后台准备、进程轮询与结果目录。

use super::gate::{fill_directory, load_gate};
use super::{
    FillInputProfile, FillProcessOverrides, FillRunParameters, GateDefinition, SolverAdapter,
    SolverJob, SolverResult, SolverStatus, at_path, finalized_result, invalid, publish_metadata,
    read_metadata, read_result_summary,
};
use crate::project::{ProjectCommand, ProjectService, SOLID_3D_MESH_TYPE};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const INPUT_PROFILE: &str = "fill-input.json";
const JOB_STATE: &str = "job-state.json";
const RECENT_STEP_COUNT: usize = 5;

#[derive(Debug, Clone)]
pub struct ResultFrame {
    pub path: PathBuf,
    pub time_s: f64,
}

/// 当前工程内绑定到零件的不可变体网格资产及其入口。
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FillMeshPlan {
    version: u32,
    pub asset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project_revision: Option<u64>,
}

impl FillMeshPlan {
    pub fn bind(project: &ProjectService, part: &str, asset: &str) -> io::Result<PathBuf> {
        Self::require_solid_3d(project, part)?;
        if project
            .volume_asset_import_id(asset)
            .is_some_and(|owner| owner != part)
        {
            return Err(invalid("The volume mesh belongs to a different part."));
        }
        project
            .read_generated_volume_mesh(asset)
            .map_err(io::Error::other)?;
        let directory = fill_directory(project, part)?;
        let plan = Self {
            version: 2,
            asset: asset.to_owned(),
            project_revision: Some(project.current().map_err(io::Error::other)?.revision),
        };
        let path = directory.join("mesh-plan.json");
        project.publish_project_sidecar(|| publish_metadata(&path, &plan))?;
        Ok(path)
    }

    /// 只有显式选择 Solid 3D 的方案可使用体网格开始分析。
    pub fn for_part(project: &ProjectService, part: &str) -> io::Result<Option<Self>> {
        if project.analysis_mesh_type(part) != Some(SOLID_3D_MESH_TYPE) {
            return Ok(None);
        }
        Self::available_for_part(project, part)
    }

    /// 查询既有体网格，供预览、导出和历史浏览使用。
    /// 手动绑定可覆盖已生成资产。桌面再次生成时，以新的工程修订为准。
    pub fn available_for_part(project: &ProjectService, part: &str) -> io::Result<Option<Self>> {
        let generated = project.generated_volume_for_import(part);
        Self::available_with_generated(project, part, generated)
    }

    pub(super) fn available_with_generated(
        project: &ProjectService,
        part: &str,
        generated: Option<(String, u64)>,
    ) -> io::Result<Option<Self>> {
        let directory = fill_directory(project, part)?;
        let manual = Self::load(&directory)?;
        if manual.as_ref().is_some_and(|plan| {
            project
                .volume_asset_import_id(&plan.asset)
                .is_some_and(|owner| owner != part)
        }) {
            return Err(invalid("The volume mesh belongs to a different part."));
        }
        let Some((asset, revision)) = generated else {
            return Ok(manual);
        };
        let manual_revision = manual.as_ref().and_then(|plan| {
            plan.project_revision
                .or_else(|| project.volume_asset_revision(&plan.asset))
        });
        if manual_revision.is_some_and(|manual| manual >= revision) {
            return Ok(manual);
        }
        Ok(Some(Self {
            version: 2,
            asset,
            project_revision: Some(revision),
        }))
    }

    pub(super) fn require_solid_3d(project: &ProjectService, part: &str) -> io::Result<()> {
        if project.analysis_mesh_type(part) != Some(SOLID_3D_MESH_TYPE) {
            return Err(invalid(
                "Choose Solid 3D in Mesh before starting an analysis.",
            ));
        }
        Ok(())
    }

    fn load(directory: &Path) -> io::Result<Option<Self>> {
        let path = directory.join("mesh-plan.json");
        let state: Self = match super::read_metadata(&path, 64 * 1024) {
            Ok(state) => state,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        state.validate()?;
        Ok(Some(state))
    }

    fn validate(&self) -> io::Result<()> {
        if self.version != 2 || self.asset.is_empty() {
            return Err(invalid("充填网格计划无效"));
        }
        Ok(())
    }
}

/// 从磁盘取得当前零件的方案投影。调用方负责在后台读取并拒绝过期请求。
pub struct FillPlanSnapshot {
    pub asset: String,
    pub mesh_revision: Option<u64>,
    pub mesh_available: bool,
    pub gate: Option<GateDefinition>,
    pub gate_ready: bool,
    pub runtime_available: bool,
}

impl FillPlanSnapshot {
    /// 读取已提交的工程、绑定与浇口信息。运行配置的完整校验在作业准备时执行。
    pub fn load(project_path: &Path, part: &str, solver: &Path) -> io::Result<Self> {
        let project = open_project(project_path)?;
        let asset = FillMeshPlan::for_part(&project, part)?
            .map_or_else(String::new, |binding| binding.asset);
        let mesh_available =
            !asset.is_empty() && project.require_generated_volume_mesh_file(&asset).is_ok();
        let mesh_revision = project.volume_asset_revision(&asset);
        let gate = load_gate(&fill_directory(&project, part)?)?;
        let gate_ready = mesh_available
            && gate
                .as_ref()
                .is_some_and(|gate| gate.matches_mesh(&project, part, &asset));
        Ok(Self {
            asset,
            mesh_revision,
            mesh_available,
            gate,
            gate_ready,
            runtime_available: solver.is_file() && solver.with_file_name(INPUT_PROFILE).is_file(),
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FillStage {
    Preparing,
    Checking,
    Running,
    Validating,
    Finalizing,
    Stopping,
    Cancelled,
    Completed,
    CompletedWithWarnings,
    Incomplete,
    Failed,
}

impl FillStage {
    pub fn is_terminal(self) -> bool {
        match self {
            Self::Preparing
            | Self::Checking
            | Self::Running
            | Self::Validating
            | Self::Finalizing
            | Self::Stopping => false,
            Self::Cancelled
            | Self::Completed
            | Self::CompletedWithWarnings
            | Self::Incomplete
            | Self::Failed => true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FillUpdate {
    pub stage: FillStage,
    /// 终态已从磁盘读取或成功写入，重开工程时应按磁盘重新验证。
    pub archived: bool,
    pub detail: String,
    pub progress: Option<FillProgress>,
    pub parameters: FillRunParameters,
    pub recent_progress: String,
    pub diagnostics: String,
    pub directory: Option<PathBuf>,
    pub frames: Vec<ResultFrame>,
}

/// 从工程运行目录恢复的 Fill 结果及日志。
pub struct FillHistoryRun {
    pub started_ms: i64,
    pub finished_ms: i64,
    pub mesh_revision: Option<u64>,
    pub unavailable_reason: Option<String>,
    pub update: FillUpdate,
}

#[derive(Deserialize)]
struct MeshProvenance {
    asset_id: String,
    mesh_revision: u64,
    source_digest: String,
    #[serde(default)]
    requires_terminal_state: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct JobState {
    stage: FillStage,
    detail: String,
    finished_ms: i64,
}

impl FillHistoryRun {
    /// 从工程包读取指定零件的已结束作业。此操作访问磁盘，桌面应在后台调用。
    /// 工程或历史根目录不可读时返回错误，损坏的单项保留诊断且不发布帧。
    pub fn load(project_path: &Path, part: &str) -> io::Result<Vec<Self>> {
        let project = open_project(project_path)?;
        let Some(record) = project
            .imported_parts()
            .map_err(io::Error::other)?
            .iter()
            .find(|record| record.id == part)
        else {
            return Ok(Vec::new());
        };
        Self::load_from_project(&project, record)
    }

    /// 使用调用方已打开的工程校验已归档作业的来源修订。
    pub(crate) fn load_from_project(
        project: &ProjectService,
        part: &crate::project::ImportRecord,
    ) -> io::Result<Vec<Self>> {
        let part = part.id.as_str();
        let root = fill_directory(project, part)?;
        for parent in root.ancestors().take(3) {
            match fs::symlink_metadata(parent) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(invalid("充填历史目录无效")),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(error),
            }
        }
        let mut runs: Vec<_> = fs::read_dir(root)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| Self::read(project, part, entry.path()))
            .collect();
        runs.sort_by(|left, right| {
            (left.started_ms, &left.update.directory)
                .cmp(&(right.started_ms, &right.update.directory))
        });
        Ok(runs)
    }

    fn read(project: &ProjectService, part: &str, directory: PathBuf) -> Option<Self> {
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("run-"))?;
        let provenance =
            read_metadata::<MeshProvenance>(&directory.join("mesh-provenance.json"), 64 * 1024);
        let mesh_revision = provenance.as_ref().ok().map(|value| value.mesh_revision);
        let job = directory.join("run");
        let state = read_metadata::<JobState>(&directory.join(JOB_STATE), 64 * 1024);
        let terminal = state
            .as_ref()
            .ok()
            .filter(|state| state.stage.is_terminal());
        let detail = terminal.map_or_else(String::new, |state| state.detail.clone());
        let mut stage = terminal.map_or(FillStage::Failed, |state| state.stage);
        let mut finished = terminal.map(|state| state.finished_ms);
        let result = (|| {
            let provenance = provenance?;
            if project
                .volume_asset_import_id(&provenance.asset_id)
                .is_some_and(|owner| owner != part)
                || project.generated_volume_provenance(&provenance.asset_id)
                    != Some((provenance.mesh_revision, provenance.source_digest))
            {
                return Err(invalid(
                    "The archived job does not match this part's mesh provenance.",
                ));
            }
            match state {
                Ok(state) if matches!(state.stage, FillStage::Failed | FillStage::Cancelled) => {
                    return Ok((Vec::new(), None));
                }
                Ok(state) if state.stage.is_terminal() => {}
                Ok(_) => return Err(invalid("The archived job has an invalid terminal state.")),
                // COMPAT(task 146; remove-task 148): 旧目录只有求解摘要，继续恢复可验证的终场。
                Err(error)
                    if error.kind() == io::ErrorKind::NotFound
                        && !provenance.requires_terminal_state => {}
                Err(_) => return Err(invalid("The archived job has no readable terminal state.")),
            }
            let (result_stage, result) = archived_result(&job).map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    invalid("The archived job is missing its result summary or final frame.")
                } else {
                    error
                }
            })?;
            if finished.is_some() && result_stage != stage {
                return Err(invalid(
                    "The archived job state does not match the solver summary.",
                ));
            }
            stage = result_stage;
            if finished.is_none() {
                finished = fs::metadata(job.join("results/run-summary.json"))?
                    .modified()
                    .ok()
                    .and_then(unix_millis);
            }
            project
                .require_generated_volume_mesh_file(&provenance.asset_id)
                .map_err(|_| invalid("The archived job's volume mesh is unavailable."))?;
            let frames = result_frames(&result).map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    invalid("The archived job is missing an indexed result frame.")
                } else {
                    error
                }
            })?;
            if frames.is_empty() {
                return Err(invalid("The archived job has no readable result frames."));
            }
            Ok((frames, result_progress(&result)))
        })();
        let (frames, final_progress, unavailable_reason) = match result {
            Ok((frames, progress)) => (frames, progress, None),
            Err(error) => (Vec::new(), None, Some(error.to_string())),
        };
        let started_ms = name
            .split('-')
            .nth(1)
            .and_then(|stamp| stamp.parse::<u128>().ok())
            .and_then(|stamp| i64::try_from(stamp / 1_000_000).ok())
            .or_else(|| {
                fs::metadata(&directory)
                    .ok()?
                    .created()
                    .ok()
                    .and_then(unix_millis)
            })
            .or(finished)
            .unwrap_or_default();
        let finished_ms = finished.unwrap_or(started_ms).max(started_ms);
        let (recent_progress, diagnostics, last_step) = [job, directory.join("check")]
            .into_iter()
            .find(|path| fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()))
            .map_or_default(|path| run_activity(&path));
        let input = directory.join("input");
        let parameters = if fs::symlink_metadata(&input).is_ok_and(|metadata| metadata.is_dir()) {
            read_metadata(&input.join("case.json"), 4 * 1024 * 1024)
                .map(|case| FillRunParameters::from_case(&case))
                .unwrap_or_default()
        } else {
            FillRunParameters::default()
        };
        Some(Self {
            started_ms,
            finished_ms,
            mesh_revision,
            unavailable_reason,
            update: FillUpdate {
                stage,
                archived: true,
                detail,
                progress: final_progress.or(last_step),
                parameters,
                recent_progress,
                diagnostics,
                directory: Some(directory),
                frames,
            },
        })
    }
}

fn archived_result(job: &Path) -> io::Result<(FillStage, SolverResult)> {
    if !fs::symlink_metadata(job)?.is_dir() {
        return Err(invalid("充填作业结果目录无效"));
    }
    let (output, summary) = read_result_summary(job)?;
    let status = summary
        .run_status()
        .filter(|_| {
            summary
                .schema
                .as_ref()
                .is_some_and(|schema| !schema.is_empty())
        })
        .ok_or_else(|| invalid("充填作业没有有效的终态摘要"))?;
    Ok((
        terminal_stage(&status)?,
        finalized_result(job, &output, &summary, status)?,
    ))
}

fn unix_millis(time: SystemTime) -> Option<i64> {
    i64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

fn result_progress(result: &SolverResult) -> Option<FillProgress> {
    result
        .final_time_s
        .zip(result.fill_fraction)
        .map(|(time_s, fill_fraction)| FillProgress {
            time_s,
            fill_fraction,
        })
}

/// 上一个已接受步或终场的模拟时间与几何填充比。
#[derive(Debug, Clone, Copy)]
pub struct FillProgress {
    pub time_s: f64,
    pub fill_fraction: f64,
}

impl FillProgress {
    pub fn log_line(&self) -> String {
        format!("{:.3} s · {:.1}%", self.time_s, self.fill_fraction * 100.0)
    }
}

pub struct FillRun {
    cancel: Arc<AtomicBool>,
    update: Arc<Mutex<FillUpdate>>,
    validation: Sender<Result<(), String>>,
    worker: Option<thread::JoinHandle<()>>,
}

struct FillRequest {
    solver: PathBuf,
    mesh_project: PathBuf,
    mesh_id: String,
    part: String,
    process: Option<FillProcessOverrides>,
}

impl FillRun {
    /// 准入一个后台作业，返回持有工作线程的可取消句柄。
    /// 线程启动失败时返回错误，工程或输入错误随后通过快照返回。丢弃句柄会请求停止并等待回收。
    pub fn start(
        solver: PathBuf,
        mesh_project: PathBuf,
        part: String,
        mesh_id: String,
        process: Option<FillProcessOverrides>,
    ) -> io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let update = Arc::new(Mutex::new(FillUpdate {
            stage: FillStage::Preparing,
            archived: false,
            detail: String::new(),
            progress: None,
            parameters: FillRunParameters::default(),
            recent_progress: String::new(),
            diagnostics: String::new(),
            directory: None,
            frames: Vec::new(),
        }));
        let (worker_cancel, worker_update) = (Arc::clone(&cancel), Arc::clone(&update));
        let (validation, validation_receiver) = mpsc::channel();
        let request = FillRequest {
            solver,
            mesh_project,
            mesh_id,
            part,
            process,
        };
        let worker = thread::Builder::new()
            .name("panta-fill".to_owned())
            .spawn(move || {
                let outcome =
                    run_fill(request, &worker_cancel, &worker_update, validation_receiver);
                finish_run(&worker_update, &worker_cancel, outcome);
            })?;
        Ok(Self {
            cancel,
            update,
            validation,
            worker: Some(worker),
        })
    }

    /// 返回当前投影。日志大小有上限，终态保留结果目录。
    pub fn snapshot(&self) -> FillUpdate {
        self.update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 请求停止并返回是否已受理。终态开始持久化后返回 `false`，受理后的实际状态由快照给出。
    pub fn cancel(&self) -> bool {
        let state = self
            .update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.stage == FillStage::Finalizing || state.stage.is_terminal() {
            return false;
        }
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
        true
    }

    /// 桌面读取终场后，在 `FillStage::Validating` 提交一次校验结论。
    /// `Err` 携带可显示的诊断。作业线程执行终态写入，已受理的停止请求优先。
    pub fn complete_validation(&self, outcome: Result<(), String>) {
        if self.validation.send(outcome).is_ok()
            && let Some(worker) = &self.worker
        {
            worker.thread().unpark();
        }
    }
}

impl Drop for FillRun {
    fn drop(&mut self) {
        self.cancel();
        // 应用退出前，后台必须完成终止和回收子进程。
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn open_project(path: &Path) -> io::Result<ProjectService> {
    let mut project = ProjectService::new();
    project
        .execute(ProjectCommand::Open {
            path: std::path::absolute(path)?,
        })
        .map_err(io::Error::other)?;
    Ok(project)
}

fn create_run_directory(root: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let process = std::process::id();
    for attempt in 0..32 {
        let directory = root.join(format!("run-{process}-{stamp}-{attempt}"));
        match fs::create_dir(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Cannot reserve an exclusive Fill run directory.",
    ))
}

fn run_fill(
    request: FillRequest,
    cancel: &AtomicBool,
    update: &Mutex<FillUpdate>,
    validation: Receiver<Result<(), String>>,
) -> io::Result<FillStage> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(FillStage::Cancelled);
    }
    let FillRequest {
        solver,
        mesh_project,
        mesh_id,
        part,
        process,
    } = request;
    let project = open_project(&mesh_project)?;
    FillMeshPlan::require_solid_3d(&project, &part)?;
    if !FillMeshPlan::for_part(&project, &part)?.is_some_and(|binding| binding.asset == mesh_id) {
        return Err(invalid(
            "The volume mesh binding changed. Start analysis again.",
        ));
    }
    let root = fill_directory(&project, &part)?;
    let gate = load_gate(&root)?
        .filter(|gate| gate.matches_mesh(&project, &part, &mesh_id))
        .ok_or_else(|| invalid("A verified gate is required for the current mesh."))?;
    let adapter = SolverAdapter::load(&solver)?;
    let profile = FillInputProfile::load(&solver.with_file_name(INPUT_PROFILE))?;
    let mesh = project
        .read_generated_volume_mesh(&mesh_id)
        .map_err(io::Error::other)?;
    let (mesh_revision, source_digest) = project
        .generated_volume_provenance(&mesh_id)
        .ok_or_else(|| invalid("The volume mesh has no source revision."))?;
    let patch = gate.patch(&mesh)?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(FillStage::Cancelled);
    }
    let directory = create_run_directory(&root)?;
    publish_metadata(
        &directory.join("mesh-provenance.json"),
        &serde_json::json!({
            "asset_id": mesh_id, "mesh_revision": mesh_revision,
            "source_digest": source_digest, "requires_terminal_state": true,
            "gate": gate, "inlet_area_mm2": patch.area_mm2, "inlet_face_count": patch.face_indices.len()
        }),
    )?;
    update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .directory = Some(directory.clone());
    let (input, parameters) =
        profile.prepare_gate(&mesh, &patch, &directory.join("input"), process)?;
    update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .parameters = parameters;
    drop(mesh);
    if cancel.load(Ordering::Relaxed) {
        return Ok(FillStage::Cancelled);
    }
    report(update, FillStage::Checking, "");
    let check = directory.join("check");
    let checked = watch(adapter.start_check(&input, &check)?, &check, cancel, update)?;
    if checked.status == SolverStatus::Cancelled || cancel.load(Ordering::Relaxed) {
        return Ok(FillStage::Cancelled);
    }
    report(update, FillStage::Running, "");
    let directory = directory.join("run");
    let result = watch(
        adapter.start(&input, &directory)?,
        &directory,
        cancel,
        update,
    )?;
    let state = terminal_stage(&result.status)?;
    let frames = result_frames(&result)?;
    let needs_validation = !frames.is_empty();
    let mut current = update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    current.frames = frames;
    if let Some(progress) = result_progress(&result) {
        current.progress = Some(progress);
    }
    if needs_validation {
        current.stage = FillStage::Validating;
        drop(current);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(FillStage::Cancelled);
            }
            match validation.try_recv() {
                Ok(outcome) => outcome.map_err(invalid)?,
                Err(TryRecvError::Disconnected) => return Ok(FillStage::Cancelled),
                Err(TryRecvError::Empty) => {
                    thread::park();
                    continue;
                }
            }
            break;
        }
    }
    Ok(state)
}

fn finish_run(update: &Mutex<FillUpdate>, cancel: &AtomicBool, outcome: io::Result<FillStage>) {
    let mut current = update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut stage, mut detail) = if cancel.load(Ordering::Relaxed) {
        (FillStage::Cancelled, String::new())
    } else {
        outcome.map_or_else(
            |error| (FillStage::Failed, error.to_string()),
            |stage| (stage, String::new()),
        )
    };
    if let Some(directory) = current.directory.clone() {
        current.stage = FillStage::Finalizing;
        drop(current);
        let path = directory.join(JOB_STATE);
        let recorded = publish_metadata(
            &path,
            &JobState {
                stage,
                detail: detail.clone(),
                finished_ms: unix_millis(SystemTime::now()).unwrap_or_default(),
            },
        );
        current = update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        current.archived = recorded.is_ok();
        if let Err(error) = recorded {
            stage = FillStage::Failed;
            if !detail.is_empty() {
                detail.push('\n');
            }
            detail.push_str(&at_path("无法保存充填作业终态", &path, error).to_string());
        }
    }
    current.stage = stage;
    current.detail = detail;
    if matches!(stage, FillStage::Failed | FillStage::Cancelled) {
        current.frames.clear();
    }
}

fn terminal_stage(status: &SolverStatus) -> io::Result<FillStage> {
    Ok(match status {
        SolverStatus::Completed => FillStage::Completed,
        SolverStatus::CompletedWithWarnings => FillStage::CompletedWithWarnings,
        SolverStatus::Incomplete => FillStage::Incomplete,
        SolverStatus::Cancelled => FillStage::Cancelled,
        SolverStatus::InputChecked => return Err(invalid("求解作业返回了预检状态")),
    })
}

fn report(update: &Mutex<FillUpdate>, stage: FillStage, detail: &str) {
    let mut state = update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.stage = stage;
    state.detail = detail.to_owned();
}

fn watch(
    mut job: SolverJob,
    directory: &Path,
    cancel: &AtomicBool,
    update: &Mutex<FillUpdate>,
) -> io::Result<SolverResult> {
    loop {
        let terminal = job.poll();
        let (recent, stderr, progress) = run_activity(directory);
        let mut state = update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if progress.is_some() {
            state.progress = progress;
        }
        state.recent_progress = recent;
        state.diagnostics = stderr;
        drop(state);
        if let Some(result) = terminal? {
            return Ok(result);
        }
        if cancel.load(Ordering::Relaxed) {
            report(update, FillStage::Stopping, "");
            job.cancel()?;
        }
        thread::park_timeout(Duration::from_millis(120));
    }
}

fn run_activity(directory: &Path) -> (String, String, Option<FillProgress>) {
    let results = directory.join("results");
    let history = if fs::symlink_metadata(&results).is_ok_and(|metadata| metadata.is_dir()) {
        read_tail(&results.join("history.jsonl"), 24 * 1024)
    } else {
        String::new()
    };
    let mut steps = history.lines().rev().filter_map(read_progress).peekable();
    let progress = steps.peek().copied();
    let mut recent = steps
        .take(RECENT_STEP_COUNT)
        .map(|step| step.log_line())
        .collect::<Vec<_>>();
    recent.reverse();
    recent.dedup();
    let stderr = read_tail(&directory.join("stderr.log"), 8 * 1024);
    (recent.join("\n"), stderr, progress)
}

fn read_tail(path: &Path, limit: u64) -> String {
    let result = (|| -> io::Result<String> {
        if !fs::symlink_metadata(path)?.is_file() {
            return Ok(String::new());
        }
        let mut file = File::open(path)?;
        let start = file.metadata()?.len().saturating_sub(limit);
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy_owned(bytes))
    })();
    result.unwrap_or_default()
}

fn read_progress(line: &str) -> Option<FillProgress> {
    let entry: serde_json::Value = serde_json::from_str(line).ok()?;
    if entry["accepted"].as_bool()? {
        let fields = &entry["physical_fields"];
        return Some(FillProgress {
            time_s: fields["time_s"].as_f64()?,
            fill_fraction: fields["geometric_fill_fraction"].as_f64()?,
        });
    }
    None
}

#[derive(Deserialize)]
struct IndexedFrame {
    file: PathBuf,
    time_s: f64,
}

fn result_frames(result: &SolverResult) -> io::Result<Vec<ResultFrame>> {
    let Some(final_frame) = &result.final_frame else {
        return Ok(Vec::new());
    };
    let final_time = result.final_time_s.ok_or_else(|| invalid("缺少终场时间"))?;
    let root = result.job_directory.join("results");
    let index = root.join("frames.jsonl");
    let mut frames = Vec::new();
    if fs::symlink_metadata(root.join("initial.vtu")).is_ok_and(|metadata| metadata.is_file()) {
        frames.push(ResultFrame {
            path: root.join("initial.vtu"),
            time_s: 0.0,
        });
    }
    let file = match fs::symlink_metadata(&index) {
        Ok(metadata) => {
            if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
                return Err(invalid("结果帧索引无效或过大"));
            }
            Some(File::open(&index)?)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if let Some(file) = file {
        let mut contents = String::new();
        file.take(4 * 1024 * 1024 + 1)
            .read_to_string(&mut contents)?;
        if contents.len() > 4 * 1024 * 1024 {
            return Err(invalid("结果帧索引过大"));
        }
        for line in contents.lines() {
            let item: IndexedFrame = serde_json::from_str(line).map_err(invalid_frame)?;
            let mut components = item.file.components();
            if !matches!(components.next(), Some(Component::Normal(_)))
                || components.next().is_some()
                || item
                    .file
                    .extension()
                    .is_none_or(|extension| extension != "vtu")
                || item.time_s < frames.last().map_or(0.0, |previous| previous.time_s)
                || item.time_s > final_time
            {
                return Err(invalid("结果帧索引路径或时间无效"));
            }
            let path = root.join(item.file);
            super::require_file(&path)?;
            frames.push(ResultFrame {
                path,
                time_s: item.time_s,
            });
        }
    }
    frames.push(ResultFrame {
        path: final_frame.clone(),
        time_s: final_time,
    });
    Ok(frames)
}

fn invalid_frame(error: serde_json::Error) -> io::Error {
    invalid(format!("结果帧索引格式无效：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{GridDataset, NativeImportSource, VtuCell, VtuTopology, temp_directory};

    #[test]
    fn log_tail_replaces_utf8_fragments_at_the_read_boundary()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let log = fixture.root.join("solver.log");
        fs::write(&log, "skip界\nok")?;
        assert_eq!(read_tail(&log, 10), "skip界\nok");
        assert_eq!(read_tail(&log, 5), "��\nok");
        Ok(())
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "publishes compressed mesh assets and starts a background worker"
    )]
    fn imported_volume_is_browsable_before_explicit_analysis_selection()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mut project = ProjectService::new();
        let created = project.create(&fixture.root, "Mesh selection")?;
        let source = fixture.root.join("mesh.vtu");
        fs::write(&source, b"native reader supplies the decoded fixture")?;
        let prepared = NativeImportSource::read(project.native_import_scope()?, &source)?
            .prepare_vtu(GridDataset {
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
        let request = project.begin_vtu_import(prepared, false, None)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let imported = loop {
            if let Some(imported) = project.finish_stl_import(request)? {
                break imported;
            }
            assert!(std::time::Instant::now() < deadline, "VTU import timed out");
            thread::sleep(Duration::from_millis(1));
        };
        fs::remove_file(source)?;
        assert!(FillMeshPlan::for_part(&project, &imported.id)?.is_none());
        let available = FillMeshPlan::available_for_part(&project, &imported.id)?
            .ok_or("imported volume is missing")?;
        assert_eq!(
            super::super::resolve_volume_mesh(&project, &imported.id, "")?.0,
            available.asset
        );
        let catalog = super::super::volume_mesh_catalog(&project)?;
        assert_eq!(catalog[0].versions[0].tetrahedra, Some(1));
        assert!(!catalog[0].versions[0].analysis);
        let choices = project.export_choices(false)?;
        assert!(
            choices
                .iter()
                .any(|row| row.key == available.asset && !row.analysis)
        );
        assert!(FillMeshPlan::bind(&project, &imported.id, &available.asset).is_err());
        assert!(
            super::super::save_gate(&project, &imported.id, "", [0.0; 3], None, false).is_err()
        );
        assert!(
            super::super::find_gate_candidates(&project, &imported.id, &available.asset).is_err()
        );

        let run = FillRun::start(
            fixture.root.join("solver.json"),
            created.path.clone(),
            imported.id.clone(),
            available.asset.clone(),
            None,
        )?;
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let rejected = loop {
            let update = run.snapshot();
            if update.stage.is_terminal() {
                break update;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "analysis rejection timed out"
            );
            thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(rejected.stage, FillStage::Failed);
        assert!(
            rejected.detail.contains("Choose Solid 3D"),
            "{}",
            rejected.detail
        );
        assert!(rejected.directory.is_none());
        drop(run);

        let current = project.current()?;
        project.set_analysis_mesh_type(
            &current.path,
            current.revision,
            &imported.id,
            "solid-3d",
        )?;
        assert_eq!(
            FillMeshPlan::for_part(&project, &imported.id)?
                .ok_or("missing analysis mesh")?
                .asset,
            available.asset
        );
        assert!(super::super::volume_mesh_catalog(&project)?[0].versions[0].analysis);
        let choices = project.export_choices(false)?;
        assert!(
            choices
                .iter()
                .any(|row| row.key == available.asset && row.analysis)
        );
        let mut reopened = ProjectService::new();
        reopened.open(&created.path)?;
        assert_eq!(
            FillMeshPlan::for_part(&reopened, &imported.id)?
                .ok_or("missing reopened analysis mesh")?
                .asset,
            available.asset
        );
        Ok(())
    }

    #[test]
    fn dropping_fill_requests_cancellation_and_waits_for_worker() {
        let cancel = Arc::new(AtomicBool::new(false));
        let update = Arc::new(Mutex::new(FillUpdate {
            stage: FillStage::Running,
            archived: false,
            detail: String::new(),
            progress: None,
            parameters: FillRunParameters::default(),
            recent_progress: String::new(),
            diagnostics: String::new(),
            directory: None,
            frames: Vec::new(),
        }));
        let (worker_cancel, worker_update) = (Arc::clone(&cancel), Arc::clone(&update));
        let worker = thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !worker_cancel.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
                thread::park_timeout(Duration::from_millis(20));
            }
            thread::sleep(Duration::from_millis(20));
            report(&worker_update, FillStage::Cancelled, "");
        });
        drop(FillRun {
            cancel: Arc::clone(&cancel),
            update: Arc::clone(&update),
            validation: mpsc::channel().0,
            worker: Some(worker),
        });
        assert!(cancel.load(Ordering::Relaxed));
        assert_eq!(
            update
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .stage,
            FillStage::Cancelled
        );
    }
}
