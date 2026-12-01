//! 充填任务的后台准备、进程轮询与结果目录。

use super::gate::{fill_directory, load_gate};
use super::{
    FillInputProfile, FillProcessOverrides, GateDefinition, SolverAdapter, SolverJob, SolverResult,
    SolverStatus, invalid, publish_metadata,
};
use crate::project::{ProjectCommand, ProjectService};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const INPUT_PROFILE: &str = "fill-input.json";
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
        if !project
            .imports()
            .map_err(io::Error::other)?
            .iter()
            .any(|record| record.id == part && record.mesh_type == "solid-3d")
        {
            return Err(invalid("选择当前工程中的 Solid 3D 零件"));
        }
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
        publish_metadata(&directory.join("mesh-plan.json"), &plan)?;
        Ok(directory.join("mesh-plan.json"))
    }

    /// 手动绑定可覆盖已生成资产。桌面再次生成时，以新的项目修订为准。
    pub fn for_part(project: &ProjectService, part: &str) -> io::Result<Option<Self>> {
        let directory = fill_directory(project, part)?;
        let manual = Self::load(&directory)?;
        if manual.as_ref().is_some_and(|plan| {
            project
                .volume_asset_import_id(&plan.asset)
                .is_some_and(|owner| owner != part)
        }) {
            return Err(invalid("The volume mesh belongs to a different part."));
        }
        let Some((asset, revision)) = project.generated_volume_for_import(part) else {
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
        let gate = load_gate(&fill_directory(&project, part)?)?;
        let gate_ready = mesh_available
            && gate
                .as_ref()
                .is_some_and(|gate| gate.matches_mesh(&project, part, &asset));
        Ok(Self {
            asset,
            mesh_available,
            gate,
            gate_ready,
            runtime_available: solver.is_file() && solver.with_file_name(INPUT_PROFILE).is_file(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillStage {
    Preparing,
    Checking,
    Running,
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
            Self::Preparing | Self::Checking | Self::Running | Self::Stopping => false,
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
    pub detail: String,
    pub progress: Option<FillProgress>,
    pub target_fill: Option<f64>,
    pub recent_progress: String,
    pub diagnostics: String,
    pub directory: Option<PathBuf>,
    pub frames: Vec<ResultFrame>,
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
    /// 准入一个后台作业。在读取工程、确认绑定并准备目录之前返回可取消的句柄。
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
            detail: String::new(),
            progress: None,
            target_fill: None,
            recent_progress: String::new(),
            diagnostics: String::new(),
            directory: None,
            frames: Vec::new(),
        }));
        let (worker_cancel, worker_update) = (Arc::clone(&cancel), Arc::clone(&update));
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
                if let Err(error) = run_fill(request, &worker_cancel, &worker_update) {
                    report(&worker_update, FillStage::Failed, &error.to_string());
                }
            })?;
        Ok(Self {
            cancel,
            update,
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

    /// 请求停止。用户界面随后读取实际终态。
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = &self.worker {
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
) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        report(update, FillStage::Cancelled, "");
        return Ok(());
    }
    let FillRequest {
        solver,
        mesh_project,
        mesh_id,
        part,
        process,
    } = request;
    let project = open_project(&mesh_project)?;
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
        report(update, FillStage::Cancelled, "");
        return Ok(());
    }
    let directory = create_run_directory(&root)?;
    update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .directory = Some(directory.clone());
    let (input, target_fill) =
        profile.prepare_gate(&mesh, &patch, &directory.join("input"), process)?;
    update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .target_fill = target_fill;
    fs::write(
        directory.join("mesh-provenance.json"),
        serde_json::to_vec(&serde_json::json!({
            "asset_id": mesh_id, "mesh_revision": mesh_revision,
            "source_digest": source_digest,
            "gate": gate, "inlet_area_mm2": patch.area_mm2, "inlet_face_count": patch.face_indices.len()
        }))?,
    )?;
    drop(mesh);
    if cancel.load(Ordering::Relaxed) {
        report(update, FillStage::Cancelled, "");
        return Ok(());
    }
    report(update, FillStage::Checking, "");
    let check = directory.join("check");
    let checked = watch(adapter.start_check(&input, &check)?, &check, cancel, update)?;
    if checked.status == SolverStatus::Cancelled || cancel.load(Ordering::Relaxed) {
        report(update, FillStage::Cancelled, "");
        return Ok(());
    }
    report(update, FillStage::Running, "");
    let directory = directory.join("run");
    let result = watch(
        adapter.start(&input, &directory)?,
        &directory,
        cancel,
        update,
    )?;
    let state = match result.status {
        SolverStatus::Completed => FillStage::Completed,
        SolverStatus::CompletedWithWarnings => FillStage::CompletedWithWarnings,
        SolverStatus::Incomplete => FillStage::Incomplete,
        SolverStatus::Cancelled => FillStage::Cancelled,
        SolverStatus::InputChecked => return Err(invalid("求解作业返回了预检状态")),
    };
    let frames = result_frames(&result)?;
    let mut current = update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    current.stage = state;
    current.frames = frames;
    if let (Some(time), Some(fraction)) = (result.final_time_s, result.fill_fraction) {
        current.progress = Some(FillProgress {
            time_s: time,
            fill_fraction: fraction,
        });
    }
    Ok(())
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
        let history = read_tail(&directory.join("results/history.jsonl"), 24 * 1024);
        let stderr = read_tail(&directory.join("stderr.log"), 8 * 1024);
        let mut steps = history.lines().rev().filter_map(read_progress).peekable();
        let progress = steps.peek().copied();
        let mut recent = steps
            .take(RECENT_STEP_COUNT)
            .map(|step| step.log_line())
            .collect::<Vec<_>>();
        recent.reverse();
        recent.dedup();
        let mut state = update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if progress.is_some() {
            state.progress = progress;
        }
        state.recent_progress = recent.join("\n");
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

fn read_tail(path: &Path, limit: u64) -> String {
    let result = (|| -> io::Result<String> {
        let mut file = File::open(path)?;
        let start = file.metadata()?.len().saturating_sub(limit);
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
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
    if root.join("initial.vtu").is_file() {
        frames.push(ResultFrame {
            path: root.join("initial.vtu"),
            time_s: 0.0,
        });
    }
    let file = match File::open(&index) {
        Ok(file) => {
            let metadata = fs::symlink_metadata(&index)?;
            if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
                return Err(invalid("结果帧索引无效或过大"));
            }
            Some(file)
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

    #[test]
    fn dropping_fill_requests_cancellation_and_waits_for_worker() {
        let cancel = Arc::new(AtomicBool::new(false));
        let update = Arc::new(Mutex::new(FillUpdate {
            stage: FillStage::Running,
            detail: String::new(),
            progress: None,
            target_fill: None,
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
