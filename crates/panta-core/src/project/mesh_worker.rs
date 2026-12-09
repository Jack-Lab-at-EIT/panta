//! 桌面网格计算的本地进程协议。工程服务保留来源修订、写租约与发布权。

use super::{PreparedImportVolumeMesh, ProjectError};
use panta_mesh::{
    MeshAsset, MeshAssetRef, SurfaceMesh, TetMesh, decode_mesh_asset,
    decode_mesh_asset_with_digest, encode_mesh_asset_ref,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use yuki_platform::{filesystem::create_dir_with_unix_mode, process::spawn_background};

const PROTOCOL_VERSION: u32 = 1;
const WORKER_ARGUMENT: &str = "--mesh-worker";
const REQUEST_FILE: &str = "request.json";
const RECEIPT_FILE: &str = "receipt.json";
const BREP_FILE: &str = "source.brep";
const SURFACE_FILE: &str = "source.pmesh";
const MESH_FILE: &str = "mesh.pmesh";
const STDERR_FILE: &str = "worker.stderr";
const MAX_CONTROL_LENGTH: u64 = 64 * 1024;
const MAX_DIAGNOSTIC_LENGTH: usize = 8 * 1024;
const COMPUTE_TIMEOUT: Duration = Duration::from_hours(2);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum SourceKind {
    Brep,
    Surface,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u32,
    request_id: String,
    source: SourceKind,
    max_size_mm: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    version: u32,
    request_id: String,
    outcome: Outcome,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum Outcome {
    Completed {
        artifact: String,
        digest: String,
    },
    Failed {
        surface_meshing_failed: bool,
        detail: String,
    },
}

/// 已冻结的毫米制计算输入。B-rep 局部面序号仍由原生适配器解释。
pub enum MeshWorkerSource {
    Brep(Vec<u8>),
    Surface(SurfaceMesh),
}

/// 子进程读取的单次请求与产物目录，无工程路径和写租约。
pub struct MeshWorkerInput {
    directory: PathBuf,
    request: Request,
    source: MeshWorkerSource,
}

impl MeshWorkerInput {
    /// 校验请求版本、运行身份和输入文件，再把计算输入交给本进程的网格器。
    pub fn open(directory: PathBuf) -> io::Result<Self> {
        let request: Request = read_control(&directory.join(REQUEST_FILE))?;
        if request.version != PROTOCOL_VERSION
            || directory.file_name().and_then(|name| name.to_str()) != Some(&request.request_id)
            || !request.max_size_mm.is_finite()
            || request.max_size_mm <= 0.0
        {
            return Err(invalid_data("invalid mesh worker request"));
        }
        let source = match request.source {
            SourceKind::Brep => {
                let bytes = fs::read(directory.join(BREP_FILE))?;
                if bytes.is_empty() {
                    return Err(invalid_data("empty B-rep input"));
                }
                MeshWorkerSource::Brep(bytes)
            }
            SourceKind::Surface => {
                let bytes = fs::read(directory.join(SURFACE_FILE))?;
                let MeshAsset::Surface(mesh) = decode_mesh_asset(&bytes).map_err(invalid_data)?
                else {
                    return Err(invalid_data("expected a surface mesh input"));
                };
                MeshWorkerSource::Surface(mesh)
            }
        };
        Ok(Self {
            directory,
            request,
            source,
        })
    }

    /// 该请求的全局边长，单位为毫米。
    pub fn max_size_mm(&self) -> f64 {
        self.request.max_size_mm
    }

    /// 仅供当前进程计算期间借用的输入。
    pub fn source(&self) -> &MeshWorkerSource {
        &self.source
    }

    /// 先完整写入候选，再写成功回执。文件每次运行只创建一次。
    pub fn write_mesh(&self, mesh: &TetMesh) -> io::Result<()> {
        let (bytes, digest) =
            encode_mesh_asset_ref(MeshAssetRef::Volume(mesh)).map_err(invalid_data)?;
        write_new(&self.directory.join(MESH_FILE), &bytes)?;
        self.write_receipt(Outcome::Completed {
            artifact: MESH_FILE.to_owned(),
            digest,
        })
    }

    /// 写入计算失败终态，保留表面划分失败的专用提示和诊断。
    pub fn write_failure(&self, surface_meshing_failed: bool, detail: &str) -> io::Result<()> {
        self.write_receipt(Outcome::Failed {
            surface_meshing_failed,
            detail: detail[..detail.floor_char_boundary(MAX_DIAGNOSTIC_LENGTH)].to_owned(),
        })
    }

    fn write_receipt(&self, outcome: Outcome) -> io::Result<()> {
        write_control(
            &self.directory.join(RECEIPT_FILE),
            &Receipt {
                version: PROTOCOL_VERSION,
                request_id: self.request.request_id.clone(),
                outcome,
            },
        )
    }
}

/// 后台网格失败及现有 Mesh Tool 的表面划分提示。
#[derive(Debug)]
pub struct MeshWorkerFailure {
    pub error: ProjectError,
    pub surface_meshing_failed: bool,
}

impl From<ProjectError> for MeshWorkerFailure {
    fn from(error: ProjectError) -> Self {
        Self {
            error,
            surface_meshing_failed: false,
        }
    }
}

/// 在后台隔离计算并校验候选。调用方仍须用原请求完成工程发布。
pub fn run(request: &PreparedImportVolumeMesh) -> Result<TetMesh, MeshWorkerFailure> {
    let cancellation = request.cancellation();
    check_cancelled(&cancellation)?;
    let mut stage =
        Stage::create().map_err(|error| failure("prepare mesh worker directory", error))?;
    let source = if let Some(brep) = request.read_brep()? {
        write_new(&stage.path.join(BREP_FILE), &brep)
            .map_err(|error| failure("stage B-rep", error))?;
        SourceKind::Brep
    } else {
        let surface = request.read_surface()?;
        let (bytes, _) = encode_mesh_asset_ref(MeshAssetRef::Surface(&surface))
            .map_err(|error| failure("encode mesh worker surface", error))?;
        write_new(&stage.path.join(SURFACE_FILE), &bytes)
            .map_err(|error| failure("stage mesh worker surface", error))?;
        SourceKind::Surface
    };
    let executable =
        std::env::current_exe().map_err(|error| failure("locate mesh worker executable", error))?;
    let mut command = Command::new(executable);
    command.arg(WORKER_ARGUMENT);
    compute(
        &mut stage,
        source,
        request.max_size_mm(),
        &mut command,
        &cancellation,
        COMPUTE_TIMEOUT,
    )
}

fn compute(
    stage: &mut Stage,
    source: SourceKind,
    max_size_mm: f64,
    command: &mut Command,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<TetMesh, MeshWorkerFailure> {
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source,
        max_size_mm,
    };
    write_control(&stage.path.join(REQUEST_FILE), &request)
        .map_err(|error| failure("write mesh worker request", error))?;
    let stderr_path = stage.path.join(STDERR_FILE);
    let stderr = File::create(&stderr_path)
        .map_err(|error| failure("open mesh worker diagnostics", error))?;
    command
        .current_dir(&stage.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    check_cancelled(cancelled)?;
    let child = spawn_background(command).map_err(|error| failure("launch mesh worker", error))?;
    let status = wait_for_worker(child, stage, cancelled, timeout)?;
    check_cancelled(cancelled)?;
    if !status.success() {
        let diagnostic = last_diagnostic(&stderr_path);
        return Err(failure(
            "mesh worker exited without a successful calculation",
            if diagnostic.is_empty() {
                status.to_string()
            } else {
                format!("{status}\n{diagnostic}")
            },
        ));
    }
    let outcome = read_outcome(&stage.path, &request)
        .map_err(|error| failure("invalid mesh worker result", error));
    check_cancelled(cancelled)?;
    outcome?
}

fn read_outcome(
    directory: &Path,
    request: &Request,
) -> io::Result<Result<TetMesh, MeshWorkerFailure>> {
    let receipt: Receipt = read_control(&directory.join(RECEIPT_FILE))?;
    if receipt.version != request.version || receipt.request_id != request.request_id {
        return Err(invalid_data(
            "mesh worker receipt does not match the request",
        ));
    }
    match receipt.outcome {
        Outcome::Completed { artifact, digest } => {
            if artifact != MESH_FILE {
                return Err(invalid_data("unexpected worker artifact"));
            }
            let bytes = fs::read(directory.join(MESH_FILE))?;
            let (MeshAsset::Volume(mesh), actual_digest) =
                decode_mesh_asset_with_digest(&bytes).map_err(invalid_data)?
            else {
                return Err(invalid_data("expected a volume mesh candidate"));
            };
            if digest != actual_digest {
                return Err(invalid_data("mesh worker candidate digest mismatch"));
            }
            Ok(Ok(mesh))
        }
        Outcome::Failed {
            surface_meshing_failed,
            detail,
        } => Ok(Err(MeshWorkerFailure {
            error: ProjectError::CommandInvalid(detail),
            surface_meshing_failed,
        })),
    }
}

fn wait_for_worker(
    mut child: Child,
    stage: &mut Stage,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<ExitStatus, MeshWorkerFailure> {
    let started = Instant::now();
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => break failure("poll mesh worker", error),
        }
        if cancelled.load(Ordering::Acquire) {
            break ProjectError::VolumeMeshCancelled.into();
        }
        if started.elapsed() >= timeout {
            break failure(
                "mesh worker timed out",
                format!("after {} seconds", timeout.as_secs()),
            );
        }
        std::thread::sleep(POLL_INTERVAL);
    };
    // 终止和自然退出可能交错。若系统拒绝终止仍在运行的进程，由独立线程等待，
    // 避免工程任务及窗口退出无限等待，也避免提前删除子进程仍在使用的目录。
    if let Err(error) = child.kill() {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return Err(outcome);
        }
        let detail = format!("stop mesh worker {}: {error}", child.id());
        stage.defer_cleanup(child);
        return Err(ProjectError::VolumeMeshWorkerReapFailed(detail).into());
    }
    if let Err(error) = child.wait() {
        let detail = format!("reap mesh worker {}: {error}", child.id());
        stage.defer_cleanup(child);
        return Err(ProjectError::VolumeMeshWorkerReapFailed(detail).into());
    }
    Err(outcome)
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), ProjectError> {
    if cancelled.load(Ordering::Acquire) {
        Err(ProjectError::VolumeMeshCancelled)
    } else {
        Ok(())
    }
}

fn failure(phase: &str, detail: impl std::fmt::Display) -> MeshWorkerFailure {
    ProjectError::CommandInvalid(format!("{phase}: {detail}")).into()
}

fn invalid_data(detail: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, detail.to_string())
}

fn last_diagnostic(path: &Path) -> String {
    let read = || -> io::Result<String> {
        let mut file = File::open(path)?;
        let offset = file
            .metadata()?
            .len()
            .saturating_sub(MAX_DIAGNOSTIC_LENGTH as u64);
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(MAX_DIAGNOSTIC_LENGTH as u64)
            .read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
    };
    read().unwrap_or_default()
}

fn read_control<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_CONTROL_LENGTH + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CONTROL_LENGTH {
        return Err(invalid_data(
            "mesh worker control message exceeds size limit",
        ));
    }
    serde_json::from_slice(&bytes).map_err(invalid_data)
}

fn write_control(path: &Path, message: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(message).map_err(invalid_data)?;
    write_new(path, &bytes)
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}

struct Stage {
    id: String,
    path: PathBuf,
    cleanup: bool,
}

impl Stage {
    fn create() -> io::Result<Self> {
        let root = std::path::absolute(std::env::temp_dir())?;
        let pid = std::process::id();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        for _ in 0..32 {
            let number = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
            let id = format!("panta-mesh-{pid}-{stamp}-{number}");
            let path = root.join(&id);
            match create_dir_with_unix_mode(&path, 0o700) {
                Ok(()) => {
                    return Ok(Self {
                        id,
                        path,
                        cleanup: true,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "mesh worker directory collision limit reached",
        ))
    }

    fn defer_cleanup(&mut self, mut child: Child) {
        self.cleanup = false;
        let path = self.path.clone();
        if let Err(error) = std::thread::Builder::new().spawn(move || match child.wait() {
            Ok(_) => remove_stage(&path),
            Err(error) => eprintln!("panta mesh worker: cannot reap {}: {error}", child.id()),
        }) {
            eprintln!("panta mesh worker: cannot schedule reaping: {error}");
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.cleanup {
            remove_stage(&self.path);
        }
    }
}

fn remove_stage(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        eprintln!(
            "panta mesh worker: cannot remove {}: {error}",
            path.display()
        );
    }
}

#[cfg(all(test, not(miri)))]
mod tests;
