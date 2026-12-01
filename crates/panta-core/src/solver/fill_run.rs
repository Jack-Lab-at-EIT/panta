//! 充填任务的后台准备、进程轮询与结果目录。

use super::{
    FillInputProfile, FillProcessOverrides, GateDefinition, SolverAdapter, SolverJob, SolverResult,
    SolverStatus, invalid, load_gate, publish_metadata,
};
use crate::project::{ProjectCommand, ProjectService};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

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
        let directory = super::gate::gate_directory(project, part)?;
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
        let directory = super::gate::gate_directory(project, part)?;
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

#[derive(Debug, Clone)]
pub struct FillUpdate {
    pub stage: String,
    pub detail: String,
    pub log: String,
    pub frames: Vec<ResultFrame>,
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
    gate: GateDefinition,
    part: String,
    directory: PathBuf,
    process: Option<FillProcessOverrides>,
}

impl FillRun {
    /// 从已提交的网格准备并运行作业。作业目录应存在，子目录由本任务独占。
    pub fn start(
        solver: PathBuf,
        mesh_project: PathBuf,
        mesh_id: String,
        directory: PathBuf,
        process: Option<FillProcessOverrides>,
    ) -> io::Result<Self> {
        let gate_directory = directory
            .parent()
            .ok_or_else(|| invalid("Missing gate directory."))?;
        let part = gate_directory
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("Missing imported part ID."))?
            .to_owned();
        let gate = load_gate(gate_directory)?
            .filter(|gate| gate.maps_to(&mesh_id))
            .ok_or_else(|| invalid("A verified gate is required for the current mesh."))?;
        let cancel = Arc::new(AtomicBool::new(false));
        let update = Arc::new(Mutex::new(FillUpdate {
            stage: "preparing".to_owned(),
            detail: String::new(),
            log: String::new(),
            frames: Vec::new(),
        }));
        let (worker_cancel, worker_update) = (Arc::clone(&cancel), Arc::clone(&update));
        let request = FillRequest {
            solver,
            mesh_project,
            mesh_id,
            gate,
            part,
            directory,
            process,
        };
        let worker = thread::Builder::new()
            .name("panta-fill".to_owned())
            .spawn(move || {
                if let Err(error) = run_fill(request, &worker_cancel, &worker_update) {
                    report(&worker_update, "failed", &error.to_string());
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

fn run_fill(
    request: FillRequest,
    cancel: &AtomicBool,
    update: &Mutex<FillUpdate>,
) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        report(update, "cancelled", "");
        return Ok(());
    }
    let FillRequest {
        solver,
        mesh_project,
        mesh_id,
        gate,
        part,
        directory,
        process,
    } = request;
    let adapter = SolverAdapter::load(&solver)?;
    let profile = FillInputProfile::load(&solver.with_file_name("fill-input.json"))?;
    let mut project = ProjectService::new();
    project
        .execute(ProjectCommand::Open { path: mesh_project })
        .map_err(io::Error::other)?;
    let mesh = project
        .read_generated_volume_mesh(&mesh_id)
        .map_err(io::Error::other)?;
    let (mesh_revision, source_digest) = project
        .generated_volume_provenance(&mesh_id)
        .ok_or_else(|| invalid("The volume mesh has no source revision."))?;
    let patch = gate.patch(&project, &part, &mesh_id, &mesh)?;
    if cancel.load(Ordering::Relaxed) {
        report(update, "cancelled", "");
        return Ok(());
    }
    let input = profile.prepare_gate(&mesh, &patch, &directory.join("input"), process)?;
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
        report(update, "cancelled", "");
        return Ok(());
    }
    report(update, "checking", "");
    let check = directory.join("check");
    let checked = watch(adapter.start_check(&input, &check)?, &check, cancel, update)?;
    if checked.status == SolverStatus::Cancelled || cancel.load(Ordering::Relaxed) {
        report(update, "cancelled", "");
        return Ok(());
    }
    report(update, "running", "");
    let directory = directory.join("run");
    let result = watch(
        adapter.start(&input, &directory)?,
        &directory,
        cancel,
        update,
    )?;
    let state = match result.status {
        SolverStatus::Completed => "completed",
        SolverStatus::CompletedWithWarnings => "completed_with_warnings",
        SolverStatus::Incomplete => "incomplete",
        SolverStatus::Cancelled => "cancelled",
        SolverStatus::InputChecked => return Err(invalid("求解作业返回了预检状态")),
    };
    let frames = result_frames(&result)?;
    let mut current = update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    current.stage = state.to_owned();
    current.frames = frames;
    if let (Some(time), Some(fraction)) = (result.final_time_s, result.fill_fraction) {
        current.detail = format!("{time:.3} s · {:.1}%", fraction * 100.0);
    }
    Ok(())
}

fn report(update: &Mutex<FillUpdate>, stage: &str, detail: &str) {
    let mut state = update
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.stage = stage.to_owned();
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
        let mut state = update
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(progress) = history.lines().rev().find_map(read_progress) {
            state.detail = progress;
        }
        state.log = history
            .lines()
            .filter_map(read_progress)
            .collect::<Vec<_>>()
            .join("\n");
        if !stderr.is_empty() {
            state.log.push('\n');
            state.log.push_str(&stderr);
        }
        drop(state);
        if let Some(result) = terminal? {
            return Ok(result);
        }
        if cancel.load(Ordering::Relaxed) {
            report(update, "stopping", "");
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

fn read_progress(line: &str) -> Option<String> {
    let entry: serde_json::Value = serde_json::from_str(line).ok()?;
    if entry["accepted"].as_bool()? {
        let fields = &entry["physical_fields"];
        let time = fields["time_s"].as_f64()?;
        let fill = fields["geometric_fill_fraction"].as_f64()?;
        return Some(format!("{time:.3} s · {:.1}%", fill * 100.0));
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
            stage: "running".to_owned(),
            detail: String::new(),
            log: String::new(),
            frames: Vec::new(),
        }));
        let (worker_cancel, worker_update) = (Arc::clone(&cancel), Arc::clone(&update));
        let worker = thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !worker_cancel.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
                thread::park_timeout(Duration::from_millis(20));
            }
            thread::sleep(Duration::from_millis(20));
            report(&worker_update, "cancelled", "");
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
            "cancelled"
        );
    }
}
