//! 桌面网格计算的本地单子进程协议。工程服务保留来源修订、写租约与发布权。

use super::compute_budget::{AdmissionError, ComputePermit, budget, resolve_thread_preference};
use super::{PreparedImportVolumeMesh, ProjectError, ProjectOperationCompletion};
use panta_mesh::{
    MeshAsset, MeshAssetRef, TetMesh, decode_mesh_asset_with_digest, encode_mesh_asset_ref,
    prepare_gmsh_closed_surface,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use yuki_platform::{filesystem::create_dir_with_unix_mode, process::spawn_background};

mod cpu;

const PROTOCOL_VERSION: u32 = 5;
const WORKER_ENV: &str = "PANTA_MESH_WORKER_EXECUTABLE";
const REQUEST_FILE: &str = "request.json";
const RECEIPT_FILE: &str = "receipt.json";
const CAD_FILE: &str = "source.cad";
const SURFACE_FILE: &str = "source-surface.pmesh";
const MESH_FILE: &str = "mesh.pmesh";
const STDERR_FILE: &str = "worker.stderr";
const MAX_CONTROL_LENGTH: u64 = 64 * 1024;
const MAX_DIAGNOSTIC_LENGTH: usize = 8 * 1024;
const COMPUTE_TIMEOUT: Duration = Duration::from_hours(2);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(0);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeConfig {
    gmsh_version: String,
    openmp: bool,
    algorithm: Algorithm3d,
    revision: u32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Algorithm3d {
    Delaunay,
}

impl Algorithm3d {
    fn settings(self) -> (&'static str, f64) {
        match self {
            Self::Delaunay => ("delaunay", 1.0),
        }
    }
}

struct Recipe {
    id: String,
    gmsh_version: String,
    openmp: bool,
    algorithm_3d: f64,
}

fn recipe() -> io::Result<&'static Recipe> {
    static RECIPE: OnceLock<Result<Recipe, serde_json::Error>> = OnceLock::new();
    RECIPE
        .get_or_init(|| {
            let config: RecipeConfig =
                serde_json::from_str(include_str!("../../../../native/mesh/gmsh-recipe.json"))?;
            let (algorithm, algorithm_3d) = config.algorithm.settings();
            let id = format!(
                "gmsh-{}-{}-r{}",
                config.gmsh_version, algorithm, config.revision
            );
            Ok(Recipe {
                id,
                gmsh_version: config.gmsh_version,
                openmp: config.openmp,
                algorithm_3d,
            })
        })
        .as_ref()
        .map_err(|error| invalid_data(format!("invalid embedded Gmsh recipe: {error}")))
}

/// 返回桌面可选的最大线程数和自动线程数。
pub fn mesh_thread_limits() -> (u32, u32) {
    cpu::thread_limits(recipe().is_ok_and(|recipe| recipe.openmp))
}

/// 体网格显式覆盖上限以及宿主预设的自动值。
pub fn mesh_volume_thread_limits() -> (u32, u32) {
    let (maximum, _) = mesh_thread_limits();
    let automatic = crate::settings::cpu_thread_preset().gmsh_volume.get();
    (maximum, maximum.min(automatic))
}

/// Gmsh 一次生成请求中，边界离散与体填充的线程额度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MeshThreadAllocation {
    pub(super) boundary: u32,
    pub(super) volume: u32,
}

impl MeshThreadAllocation {
    fn peak(self) -> u32 {
        self.boundary.max(self.volume)
    }
}

/// 按 Preferences 冻结两阶段额度。边界仍尊重 PANTA_MESH_THREADS。
pub(super) fn configured_thread_allocation(
    boundary_preference: u32,
    volume_preference: u32,
) -> io::Result<MeshThreadAllocation> {
    let boundary = cpu::configured_threads(recipe()?.openmp, boundary_preference)?;
    let (maximum, automatic) = mesh_volume_thread_limits();
    Ok(MeshThreadAllocation {
        boundary,
        volume: resolve_thread_preference(volume_preference, maximum, automatic),
    })
}

#[cfg(test)]
pub(super) fn recipe_id(threads: u32) -> io::Result<String> {
    recipe_id_for(MeshThreadAllocation {
        boundary: threads,
        volume: 1,
    })
}

pub(super) fn recipe_id_for(allocation: MeshThreadAllocation) -> io::Result<String> {
    let recipe = recipe()?;
    let mut id = if allocation.boundary == 1 {
        recipe.id.clone()
    } else {
        format!("{}-t{}", recipe.id, allocation.boundary)
    };
    // 单线程体网格沿用 r2 身份，显式改档产生独立的网格配方。
    if allocation.volume > 1 {
        use std::fmt::Write as _;
        let _ = write!(id, "-v{}", allocation.volume);
    }
    Ok(id)
}

/// 计算实际采用的表面处理方式，存入已发布网格的来源记录。
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MeshSurfaceStrategy {
    Cad,
    Remeshed,
    Preserved,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MeshWorkerMetadata {
    pub(super) recipe: String,
    pub(super) surface: MeshSurfaceStrategy,
}

/// 监督器核对配方、表面策略和候选摘要后返回的网格。
pub(super) struct MeshWorkerResult {
    pub(super) mesh: TetMesh,
    pub(super) metadata: MeshWorkerMetadata,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum SourceKind {
    Brep,
    Step,
    Surface,
}

impl SourceKind {
    fn accepts_surface_strategy(self, strategy: MeshSurfaceStrategy) -> bool {
        (self == Self::Surface) == (strategy != MeshSurfaceStrategy::Cad)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u32,
    request_id: String,
    source: SourceKind,
    max_size_mm: f64,
    threads: u32,
    volume_threads: u32,
    recipe: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    surface_digest: Option<String>,
}

impl Request {
    fn allocation(&self) -> MeshThreadAllocation {
        MeshThreadAllocation {
            boundary: self.threads,
            volume: self.volume_threads,
        }
    }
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
        metadata: MeshWorkerMetadata,
    },
    Failed {
        detail: String,
    },
}

/// 子进程读取的单次请求与产物目录，无工程路径和写租约。
pub struct MeshWorkerInput {
    directory: PathBuf,
    request: Request,
    surface_points: Vec<f64>,
    surface_triangles: Vec<u32>,
}

impl MeshWorkerInput {
    /// 校验请求版本和运行身份；几何文件由 C++ 适配层按路径流式读取。
    pub fn open(directory: PathBuf) -> io::Result<Self> {
        let request: Request = read_control(&directory.join(REQUEST_FILE))?;
        if request.version != PROTOCOL_VERSION
            || directory.file_name().and_then(|name| name.to_str()) != Some(&request.request_id)
            || !request.max_size_mm.is_finite()
            || request.max_size_mm <= 0.0
            || request.threads == 0
            || request.threads > i32::MAX as u32
            || request.volume_threads == 0
            || request.volume_threads > i32::MAX as u32
        {
            return Err(invalid_data("invalid mesh worker request"));
        }
        Ok(Self {
            directory,
            request,
            surface_points: Vec::new(),
            surface_triangles: Vec::new(),
        })
    }

    /// 验证冻结输入并准备离散表面数组；调用方负责把错误写入失败回执。
    pub fn prepare(&mut self) -> io::Result<()> {
        if self.request.recipe != recipe_id_for(self.request.allocation())? {
            return Err(invalid_data(
                "mesh worker request has an incompatible recipe",
            ));
        }
        let prepared = (|| {
            if self.request.source == SourceKind::Surface {
                let bytes = fs::read(self.directory.join(SURFACE_FILE))?;
                let (asset, digest) =
                    decode_mesh_asset_with_digest(&bytes).map_err(invalid_data)?;
                if self.request.surface_digest.as_deref() != Some(digest.as_str()) {
                    return Err(invalid_data("staged surface asset digest mismatch"));
                }
                prepare_gmsh_closed_surface(&asset).map_err(invalid_data)
            } else if !self.directory.join(CAD_FILE).is_file() {
                Err(invalid_data("missing frozen CAD input"))
            } else {
                Ok((Vec::new(), Vec::new()))
            }
        })();
        (self.surface_points, self.surface_triangles) = prepared?;
        Ok(())
    }

    pub fn cad_path(&self) -> &str {
        if self.request.source == SourceKind::Surface {
            ""
        } else {
            CAD_FILE
        }
    }

    pub fn cad_is_step(&self) -> bool {
        self.request.source == SourceKind::Step
    }

    pub fn max_size_mm(&self) -> f64 {
        self.request.max_size_mm
    }

    /// 父进程在请求中冻结的 1D/2D 线程上限。
    pub fn threads(&self) -> u32 {
        self.request.allocation().boundary
    }

    /// 体网格阶段配置的上限，可与请求的边界额度不同。
    pub fn threads_3d(&self) -> u32 {
        self.request.allocation().volume
    }

    pub fn algorithm_3d(&self) -> io::Result<f64> {
        Ok(recipe()?.algorithm_3d)
    }

    /// 把暂存的毫米制 xyz 坐标交给 native 导入阶段。
    pub fn take_surface_points(&mut self) -> Vec<f64> {
        std::mem::take(&mut self.surface_points)
    }

    /// 把暂存的零起三角形节点索引交给 native 导入阶段。
    pub fn take_surface_triangles(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.surface_triangles)
    }

    /// 完整写入候选后提交带身份和摘要的成功回执。
    /// `applied` 依次为 SDK 版本、3D 算法号、表面策略、边界额度和体网格额度。
    ///
    /// # Errors
    /// 实际配置与冻结请求不符、网格无效或暂存目录写入失败时返回诊断。
    pub fn write_mesh(
        &self,
        applied: (&str, f64, MeshSurfaceStrategy, u32, u32),
        node_tags: &[usize],
        points: &[f64],
        tet_nodes: &[usize],
        tri_nodes: &[usize],
        boundary_group_ends: &[usize],
    ) -> io::Result<()> {
        let (gmsh_version, algorithm_3d, surface, boundary_threads, volume_threads) = applied;
        let allocation = MeshThreadAllocation {
            boundary: boundary_threads,
            volume: volume_threads,
        };
        let recipe = recipe()?;
        if gmsh_version != recipe.gmsh_version
            || algorithm_3d != recipe.algorithm_3d
            || allocation != self.request.allocation()
            || !self.request.source.accepts_surface_strategy(surface)
        {
            return Err(invalid_data(
                "applied mesh worker recipe does not match the request",
            ));
        }
        let mesh = panta_mesh::decode_gmsh_api_tet4(
            node_tags,
            points,
            tet_nodes,
            tri_nodes,
            boundary_group_ends,
        )
        .map_err(invalid_data)?;
        let (bytes, digest) =
            encode_mesh_asset_ref(MeshAssetRef::Volume(&mesh)).map_err(invalid_data)?;
        write_new(&self.directory.join(MESH_FILE), &bytes)?;
        self.write_receipt(Outcome::Completed {
            artifact: MESH_FILE.to_owned(),
            digest,
            metadata: MeshWorkerMetadata {
                recipe: recipe_id_for(allocation)?,
                surface,
            },
        })
    }

    /// 写入计算失败终态和诊断。
    pub fn write_failure(&self, detail: &str) -> io::Result<()> {
        self.write_receipt(Outcome::Failed {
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

/// 执行查重后仍需生成的请求，使用原请求发布结果。
pub(super) fn run_checked_import(request: PreparedImportVolumeMesh) -> ProjectOperationCompletion {
    let outcome = compute_import(&request);
    request.finish_computed(outcome)
}

fn compute_import(request: &PreparedImportVolumeMesh) -> Result<MeshWorkerResult, ProjectError> {
    let cancelled = request.cancellation();
    check_cancelled(&cancelled)?;
    let stage = Stage::create().map_err(|error| failure("prepare mesh worker directory", error))?;
    let (source, surface_digest) = if let Some(brep) = request.read_brep()? {
        write_new(&stage.path.join(CAD_FILE), &brep)
            .map_err(|error| failure("stage CAD geometry", error))?;
        (SourceKind::Brep, None)
    } else {
        let digest = request
            .stage_surface(&stage.path.join(SURFACE_FILE))
            .map_err(|error| failure("stage surface asset", error))?;
        (SourceKind::Surface, Some(digest))
    };
    compute(
        stage,
        source,
        surface_digest,
        request.max_size_mm(),
        request.allocation(),
        &cancelled,
    )
}

/// CLI 与桌面精确几何共用单进程监督和候选验证。
pub(super) fn run_step(
    bytes: &[u8],
    max_size_mm: f64,
    preference: u32,
    volume_preference: u32,
) -> Result<MeshWorkerResult, ProjectError> {
    let stage = Stage::create().map_err(|error| failure("prepare mesh worker directory", error))?;
    write_new(&stage.path.join(CAD_FILE), bytes).map_err(|error| failure("stage STEP", error))?;
    compute(
        stage,
        SourceKind::Step,
        None,
        max_size_mm,
        configured_thread_allocation(preference, volume_preference)
            .map_err(|error| failure("configure mesh worker", error))?,
        &AtomicBool::new(false),
    )
}

fn compute(
    mut stage: Stage,
    source: SourceKind,
    surface_digest: Option<String>,
    max_size_mm: f64,
    allocation: MeshThreadAllocation,
    cancelled: &AtomicBool,
) -> Result<MeshWorkerResult, ProjectError> {
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source,
        max_size_mm,
        threads: allocation.boundary,
        volume_threads: allocation.volume,
        recipe: recipe_id_for(allocation)
            .map_err(|error| failure("read mesh worker recipe", error))?,
        surface_digest,
    };
    let executable = resolve_worker_executable()?;
    let mut command = Command::new(executable);
    let outcome = run_worker(
        &mut stage,
        &request,
        &mut command,
        cancelled,
        COMPUTE_TIMEOUT,
    )?;
    read_completed_mesh(&stage, outcome, cancelled)
}

fn resolve_worker_executable() -> Result<PathBuf, ProjectError> {
    if let Some(path) = std::env::var_os(WORKER_ENV).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(failure(WORKER_ENV, "override must be an absolute path"));
        }
        return Ok(path);
    }
    let executable =
        std::env::current_exe().map_err(|error| failure("locate mesh worker executable", error))?;
    let worker_name = yuki_platform::host::executable_name("panta-mesh-worker");
    executable
        .parent()
        .map(|directory| directory.join(worker_name))
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            failure(
                "locate mesh worker executable",
                "colocated worker not found",
            )
        })
}

fn read_completed_mesh(
    stage: &Stage,
    outcome: Outcome,
    cancelled: &AtomicBool,
) -> Result<MeshWorkerResult, ProjectError> {
    check_cancelled(cancelled)?;
    let result = match outcome {
        Outcome::Completed {
            artifact,
            digest,
            metadata,
        } => read_candidate(&stage.path, &artifact, &digest)
            .map(|mesh| MeshWorkerResult { mesh, metadata })
            .map_err(|error| failure("invalid mesh worker result", error)),
        Outcome::Failed { detail } => Err(ProjectError::CommandInvalid(detail)),
    };
    check_cancelled(cancelled)?;
    result
}

fn run_worker(
    stage: &mut Stage,
    request: &Request,
    command: &mut Command,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<Outcome, ProjectError> {
    write_control(&stage.path.join(REQUEST_FILE), request)
        .map_err(|error| failure("write mesh worker request", error))?;
    let peak_threads = request.allocation().peak();
    stage.cpu = Some(
        budget()
            .reserve(peak_threads, peak_threads, || {
                cancelled.load(Ordering::Acquire)
            })
            .map_err(|error| match error {
                AdmissionError::Cancelled => ProjectError::VolumeMeshCancelled,
                AdmissionError::InvalidThreads => {
                    failure("mesh worker CPU budget", "invalid thread limit")
                }
                AdmissionError::Disabled => failure(
                    "mesh worker CPU budget",
                    "a previous worker could not be reaped",
                ),
            })?,
    );
    let threads = peak_threads.to_string();
    command
        .env("OMP_NUM_THREADS", &threads)
        .env("OMP_THREAD_LIMIT", &threads)
        .env("OMP_DYNAMIC", "FALSE")
        .env("OMP_MAX_ACTIVE_LEVELS", "1");
    run_process(stage, command, cancelled, timeout)?;
    read_outcome(&stage.path, request).map_err(|error| failure("invalid mesh worker result", error))
}

fn run_process(
    stage: &mut Stage,
    command: &mut Command,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<(), ProjectError> {
    let stderr_path = stage.path.join(STDERR_FILE);
    let stderr = File::create(&stderr_path)
        .map_err(|error| failure("open mesh worker diagnostics", error))?;
    command
        .current_dir(&stage.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr);
    check_cancelled(cancelled)?;
    if timeout.is_zero() {
        return Err(failure("mesh worker timed out", "before launch"));
    }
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
    Ok(())
}

fn read_outcome(directory: &Path, request: &Request) -> io::Result<Outcome> {
    let receipt: Receipt = read_control(&directory.join(RECEIPT_FILE))?;
    if receipt.version != request.version || receipt.request_id != request.request_id {
        return Err(invalid_data(
            "mesh worker receipt does not match the request",
        ));
    }
    if let Outcome::Completed { metadata, .. } = &receipt.outcome
        && (metadata.recipe != request.recipe
            || !request.source.accepts_surface_strategy(metadata.surface))
    {
        return Err(invalid_data(
            "mesh worker result has an unexpected recipe or surface strategy",
        ));
    }
    Ok(receipt.outcome)
}

fn read_candidate(directory: &Path, artifact: &str, digest: &str) -> io::Result<TetMesh> {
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
    Ok(mesh)
}

fn wait_for_worker(
    mut child: Child,
    stage: &mut Stage,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<ExitStatus, ProjectError> {
    let started = Instant::now();
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => break failure("poll mesh worker", error),
        }
        if cancelled.load(Ordering::Acquire) {
            break ProjectError::VolumeMeshCancelled;
        }
        if started.elapsed() >= timeout {
            break failure(
                "mesh worker timed out",
                format!("after {} seconds", timeout.as_secs()),
            );
        }
        std::thread::sleep(POLL_INTERVAL);
    };
    if let Err(error) = child.kill() {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return Err(outcome);
        }
        let detail = format!("stop mesh worker {}: {error}", child.id());
        stage.defer_cleanup(child);
        return Err(ProjectError::VolumeMeshWorkerReapFailed(detail));
    }
    if let Err(error) = child.wait() {
        let detail = format!("reap mesh worker {}: {error}", child.id());
        stage.defer_cleanup(child);
        return Err(ProjectError::VolumeMeshWorkerReapFailed(detail));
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

fn failure(phase: &str, detail: impl std::fmt::Display) -> ProjectError {
    ProjectError::CommandInvalid(format!("{phase}: {detail}"))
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
    cpu: Option<ComputePermit<'static>>,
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
                        cpu: None,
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
        let threads = self.cpu.take().map(ComputePermit::transfer_to_reaper);
        if let Err(error) = std::thread::Builder::new().spawn(move || match child.wait() {
            Ok(_) => {
                if let Some(threads) = threads {
                    budget().release(threads);
                }
                remove_stage(&path);
            }
            Err(error) => {
                budget().disable();
                eprintln!("panta mesh worker: cannot reap {}: {error}", child.id());
            }
        }) {
            budget().disable();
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
