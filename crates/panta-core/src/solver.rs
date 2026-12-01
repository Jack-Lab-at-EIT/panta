//! 本地求解器进程适配。调用方只交接文件路径和有限的结果元数据。

use serde::Deserialize;
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

mod fill_input;
mod fill_run;
mod gate;
mod mesh_catalog;

pub use fill_input::{FillInputProfile, FillProcessOverrides, FillRunParameters};
pub use fill_run::{
    FillHistoryRun, FillMeshPlan, FillPlanSnapshot, FillProgress, FillRun, FillStage, FillUpdate,
    ResultFrame,
};
pub use gate::{GateDefinition, find_gate_candidates, save_gate};
pub use mesh_catalog::{
    PartVolumeMeshes, VolumeMeshVersion, resolve_volume_mesh, volume_mesh_catalog,
};

fn publish_metadata(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| invalid("Missing metadata directory."))?;
    fs::create_dir_all(directory)?;
    let bytes = serde_json::to_vec(value)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let pending = directory.join(format!("metadata-{}-{stamp}.pending", std::process::id()));
    let mut file = File::create_new(&pending)?;
    let prepared = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = prepared.and_then(|()| fs::rename(&pending, path));
    if result.is_err() {
        let _ = fs::remove_file(pending);
    }
    result
}

/// 已加载的本地求解器描述。可供多个独占作业目录共用。
pub struct SolverAdapter {
    executable: PathBuf,
    summary_schema: String,
}

/// 读取预检或计算后的作业状态。达到迭代上限的终场仍可查看。
#[derive(Debug, PartialEq, Eq)]
pub enum SolverStatus {
    InputChecked,
    Completed,
    CompletedWithWarnings,
    Incomplete,
    Cancelled,
}

/// 进程退出后发布的作业结果。目录及日志由调用方持有。
#[derive(Debug)]
pub struct SolverResult {
    pub job_directory: PathBuf,
    pub status: SolverStatus,
    pub final_frame: Option<PathBuf>,
    pub final_time_s: Option<f64>,
    pub fill_fraction: Option<f64>,
}

/// 独占的求解进程。可查询或停止，丢弃活动句柄时终止并回收进程。
pub struct SolverJob {
    child: Option<Child>,
    operation: Operation,
    job_directory: PathBuf,
    summary_schema: String,
    cancelled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u32,
    executable: PathBuf,
    summary_schema: String,
}

#[derive(Deserialize)]
struct Summary {
    schema: Option<String>,
    status: String,
    completed: bool,
    all_accepted_steps_converged: Option<bool>,
    time_advancement_calls: Option<u64>,
    #[serde(rename = "final")]
    final_state: Option<FinalState>,
}

#[derive(Deserialize)]
struct FinalState {
    time_s: f64,
    geometric_fill_fraction: f64,
}

impl Summary {
    fn run_status(&self) -> Option<SolverStatus> {
        match (
            self.completed,
            self.status.as_str(),
            self.all_accepted_steps_converged,
        ) {
            (true, "completed", Some(true)) => Some(SolverStatus::Completed),
            (true, "completed_with_iteration_limits", Some(false)) => {
                Some(SolverStatus::CompletedWithWarnings)
            }
            (false, "incomplete" | "short_shot", _) => Some(SolverStatus::Incomplete),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Check,
    Run,
}

impl SolverAdapter {
    /// 加载可信的本地描述。可执行文件名须相对于描述所在目录。
    /// 描述版本无效、文件不可读或二进制缺失时返回错误。
    pub fn load(profile_path: &Path) -> io::Result<Self> {
        let profile_path = std::path::absolute(profile_path)?;
        let profile: Profile = read_metadata(&profile_path, 64 * 1024)?;
        if profile.version != 1 || profile.summary_schema.trim().is_empty() {
            return Err(invalid("无效的本地求解器描述版本或结果 schema"));
        }
        let mut components = profile.executable.components();
        let Some(Component::Normal(executable_name)) = components.next() else {
            return Err(invalid("求解器可执行文件必须与描述文件同目录"));
        };
        if components.next().is_some() {
            return Err(invalid("求解器可执行文件必须与描述文件同目录"));
        }
        let executable = profile_path.with_file_name(executable_name);
        if cfg!(windows)
            && !executable
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            return Err(invalid("Windows 求解器必须是 .exe 程序"));
        }
        require_file(&executable)?;
        Ok(Self {
            executable,
            summary_schema: profile.summary_schema,
        })
    }

    /// 初始化输入，验证未发生时间推进。父目录须存在，作业目录须为新路径。
    /// 此调用阻塞直到子进程结束。失败时保留已经创建的作业日志。
    pub fn check_input(&self, input: &Path, job_directory: &Path) -> io::Result<SolverResult> {
        self.start_check(input, job_directory)?.wait()
    }

    /// 运行已准备好的求解输入。输入路径和相邻网格资产由调用方提供。
    /// 此调用阻塞直到子进程结束。目录规则与 `check_input` 相同。
    pub fn run(&self, input: &Path, job_directory: &Path) -> io::Result<SolverResult> {
        self.start(input, job_directory)?.wait()
    }

    /// 启动预检进程。调用方持有句柄，使用 `poll` 获取非阻塞结果。
    pub fn start_check(&self, input: &Path, job_directory: &Path) -> io::Result<SolverJob> {
        self.spawn(Operation::Check, input, job_directory)
    }

    /// 启动正式求解进程。调用方持有句柄，使用 `poll` 获取非阻塞结果。
    pub fn start(&self, input: &Path, job_directory: &Path) -> io::Result<SolverJob> {
        self.spawn(Operation::Run, input, job_directory)
    }

    fn spawn(
        &self,
        operation: Operation,
        input: &Path,
        job_directory: &Path,
    ) -> io::Result<SolverJob> {
        let input = std::path::absolute(input)?;
        require_file(&input)?;
        let job_directory = std::path::absolute(job_directory)?;
        fs::create_dir(&job_directory)
            .map_err(|error| at_path("无法创建独占作业目录", &job_directory, error))?;
        let output = job_directory.join("results");
        let mut command = Command::new(&self.executable);
        if operation == Operation::Check {
            command.arg("--check-input");
        }
        let child = command
            .arg("--case")
            .arg(input)
            .arg("--output")
            .arg(&output)
            .current_dir(&job_directory)
            .stdin(Stdio::null())
            .stdout(create_log(&job_directory.join("stdout.log"))?)
            .stderr(create_log(&job_directory.join("stderr.log"))?)
            .spawn()
            .map_err(|error| at_path("无法启动求解进程", &self.executable, error))?;
        Ok(SolverJob {
            child: Some(child),
            operation,
            job_directory,
            summary_schema: self.summary_schema.clone(),
            cancelled: false,
        })
    }
}

impl SolverJob {
    /// 非阻塞查询。结果只交付一次，终态之后再次调用返回错误。
    pub fn poll(&mut self) -> io::Result<Option<SolverResult>> {
        let Some(exit) = self.active_child()?.try_wait()? else {
            return Ok(None);
        };
        self.child = None;
        self.finish(exit).map(Some)
    }

    /// 请求终止仍在运行的子进程。输出和日志保留，终态由 `poll` 确认。
    pub fn cancel(&mut self) -> io::Result<()> {
        if self.cancelled {
            return Ok(());
        }
        let child = self.active_child()?;
        if child.try_wait()?.is_none() {
            if let Err(error) = child.kill() {
                if child.try_wait()?.is_none() {
                    return Err(error);
                }
            } else {
                self.cancelled = true;
            }
        }
        Ok(())
    }

    /// 等待子进程结束并获取作业结果。
    pub fn wait(mut self) -> io::Result<SolverResult> {
        let exit = self.active_child()?.wait()?;
        self.child = None;
        self.finish(exit)
    }

    fn active_child(&mut self) -> io::Result<&mut Child> {
        self.child
            .as_mut()
            .ok_or_else(|| io::Error::other("求解进程结果已读取"))
    }

    fn finish(&self, exit: ExitStatus) -> io::Result<SolverResult> {
        if self.cancelled {
            return Ok(SolverResult {
                job_directory: self.job_directory.clone(),
                status: SolverStatus::Cancelled,
                final_frame: None,
                final_time_s: None,
                fill_fraction: None,
            });
        }
        if !(exit.success() || (self.operation == Operation::Run && exit.code() == Some(2))) {
            return Err(process_failed(exit, &self.job_directory));
        }
        let (output, summary) = read_result_summary(&self.job_directory)?;
        self.result(exit, &summary, &output)
    }

    fn result(
        &self,
        exit: ExitStatus,
        summary: &Summary,
        output: &Path,
    ) -> io::Result<SolverResult> {
        let schema = summary.schema.as_deref();
        if (self.operation == Operation::Run || schema.is_some())
            && schema != Some(self.summary_schema.as_str())
        {
            return Err(invalid("求解结果 schema 与本地描述不符"));
        }
        let status = match (
            self.operation,
            exit.code(),
            summary.completed,
            summary.status.as_str(),
        ) {
            (Operation::Check, Some(0), false, "input_initialized")
                if summary.time_advancement_calls == Some(0) =>
            {
                SolverStatus::InputChecked
            }
            (Operation::Run, _, false, "failed") => {
                return Err(process_failed(exit, &self.job_directory));
            }
            (Operation::Run, code, ..) => summary
                .run_status()
                .filter(|status| match status {
                    SolverStatus::Completed | SolverStatus::CompletedWithWarnings => {
                        code == Some(0)
                    }
                    SolverStatus::Incomplete => code == Some(2),
                    _ => false,
                })
                .ok_or_else(|| invalid("求解退出状态和摘要不一致"))?,
            _ => return Err(invalid("求解退出状态和摘要不一致")),
        };
        finalized_result(&self.job_directory, output, summary, status)
    }
}

fn read_result_summary(job_directory: &Path) -> io::Result<(PathBuf, Summary)> {
    let output = job_directory.join("results");
    let output_metadata = fs::symlink_metadata(&output)
        .map_err(|error| at_path("无法读取求解输出目录", &output, error))?;
    if !output_metadata.is_dir() {
        return Err(invalid("求解输出必须是作业内的实际目录"));
    }
    let summary = read_metadata(&output.join("run-summary.json"), 4 * 1024 * 1024)?;
    Ok((output, summary))
}

fn finalized_result(
    job_directory: &Path,
    output: &Path,
    summary: &Summary,
    status: SolverStatus,
) -> io::Result<SolverResult> {
    let (final_frame, final_time_s, fill_fraction) = if status == SolverStatus::InputChecked {
        (None, None, None)
    } else {
        let state = summary
            .final_state
            .as_ref()
            .filter(|state| {
                state.time_s >= 0.0 && (0.0..=1.0).contains(&state.geometric_fill_fraction)
            })
            .ok_or_else(|| invalid("求解摘要缺少有效的终场时间或填充率"))?;
        let final_frame = output.join("final.vtu");
        match require_file(&final_frame) {
            Ok(()) => (
                Some(final_frame),
                Some(state.time_s),
                Some(state.geometric_fill_fraction),
            ),
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    && status == SolverStatus::Incomplete =>
            {
                (
                    None,
                    Some(state.time_s),
                    Some(state.geometric_fill_fraction),
                )
            }
            Err(error) => return Err(error),
        }
    };
    Ok(SolverResult {
        job_directory: job_directory.to_path_buf(),
        status,
        final_frame,
        final_time_s,
        fill_fraction,
    })
}

impl Drop for SolverJob {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn require_file(path: &Path) -> io::Result<()> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| at_path("无法读取文件", path, error))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(invalid(format!("需要非空的普通文件：{}", path.display())));
    }
    Ok(())
}

fn create_log(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| at_path("无法创建求解日志", path, error))
}

fn read_metadata<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> io::Result<T> {
    require_file(path)?;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|error| at_path("无法读取求解元数据", path, error))?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!(
            "求解元数据超出大小限制：{}",
            path.display()
        )));
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| invalid(format!("求解元数据无效：{}：{error}", path.display())))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn at_path(operation: &str, path: &Path, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{operation}：{}：{error}", path.display()),
    )
}

fn process_failed(status: ExitStatus, job_directory: &Path) -> io::Error {
    io::Error::other(format!(
        "求解进程失败（{status}），日志：{}",
        job_directory.join("stderr.log").display()
    ))
}
