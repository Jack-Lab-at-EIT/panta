//! 只读 STL 资产激活（073 首个 FSM 消费者；080 视口文档页签的数据源）。
//!
//! 职责分界：`fsm/open-saved-stl.pa` 经生成元数据声明状态图；本文件实现
//! 事件决策（guard）、工作线程、取消与结果相关性。结果只有在工程记录与运
//! 行期会话仍有效时才发布；过期快照在 worker 或 drain 中就地释放，不跨
//! FFI。加载不修改工程 revision / dirty，也不写存储。

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use panta_file_exchange::import::ImportError;
use panta_mesh::{
    IndexedRemeshCapability, MeshAsset, MeshAssetError, SurfaceMesh, decode_mesh_asset_with_digest,
    indexed_remesh_capability, mesh_asset_encoded_len,
};

use super::generated as fsm;

pub(crate) const OUTCOME_CAPACITY: usize = 256;

/// begin 返回的运行期相关性句柄；generation 是会话级计数，非工程 revision。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationAttempt {
    pub attempt: u64,
    pub generation: u64,
}

/// 一次激活请求的工作数据；提交后归 worker 线程所有。
pub(crate) struct ActivationRequest {
    pub project_root: PathBuf,
    pub relative_path: String,
    pub expected_digest: String,
    pub check_legacy_remesh: bool,
}

pub(crate) struct ActivatedRemesh {
    pub relative_path: String,
    pub digest: String,
    pub capability: IndexedRemeshCapability,
}

/// 每个进程内 attempt 至多发布一次的终态结果；`Expired` 无网格负载。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeKind {
    Succeeded,
    Failed,
    Cancelled,
    Expired,
}

/// 穿越所有权的终态结果：`mesh` 由接收方释放，drain 过滤的过期快照就地释放。
/// code / category / detail 仅 Failed 非空；分类由类型化错误映射，不依赖文案。
pub struct Outcome {
    pub attempt: u64,
    pub generation: u64,
    pub import_id: String,
    pub kind: OutcomeKind,
    pub code: String,
    pub category: &'static str,
    pub detail: String,
    pub mesh: Option<SurfaceMesh>,
    pub(crate) legacy_remesh: Option<ActivatedRemesh>,
}

/// 手写事件：携带 payload，穷尽映射到生成的 `EventKind`。
pub(crate) enum Event {
    OpenRequested,
    AssetRead,
    ParseSucceeded {
        mesh: SurfaceMesh,
        legacy_remesh: Option<ActivatedRemesh>,
    },
    Fail {
        code: &'static str,
        category: &'static str,
        detail: String,
    },
    CancelAcknowledged,
    GenerationInvalidated,
}

impl Event {
    fn kind(&self) -> fsm::EventKind {
        match self {
            Self::OpenRequested => fsm::EventKind::OpenRequested,
            Self::AssetRead => fsm::EventKind::AssetRead,
            Self::ParseSucceeded { .. } => fsm::EventKind::ParseSucceeded,
            Self::Fail { .. } => fsm::EventKind::Fail,
            Self::CancelAcknowledged => fsm::EventKind::CancelAcknowledged,
            Self::GenerationInvalidated => fsm::EventKind::GenerationInvalidated,
        }
    }
}

/// guard 上下文：当前一致快照上的纯谓词输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GuardContext {
    record_valid: bool,
    session_current: bool,
}

/// 手写决策结果；guard 为假表示拒绝事件（原状态不变、不执行动作）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Enter(fsm::State),
    GuardRejected,
    Illegal,
}

/// 手写 guard 求值：对生成的 `Guard` 穷尽匹配，不用默认真分支。
fn evaluate(guard: fsm::Guard, context: &GuardContext) -> bool {
    match guard {
        fsm::Guard::RecordValid => context.record_valid,
        fsm::Guard::SessionCurrent => context.session_current,
    }
}

/// 手写转移决策：状态图运行期的唯一实现，与生成 `TRANSITIONS` 的一致性由
/// `generated_transitions_match_handwritten_decisions` 双向结构测试保证。
fn decide(state: fsm::State, event: fsm::EventKind, guards: &GuardContext) -> Decision {
    match (state, event) {
        (fsm::State::Idle, fsm::EventKind::OpenRequested)
            if evaluate(fsm::Guard::RecordValid, guards) =>
        {
            Decision::Enter(fsm::State::LoadingAsset)
        }
        (fsm::State::Idle, fsm::EventKind::OpenRequested) => Decision::GuardRejected,
        (fsm::State::Idle, fsm::EventKind::Fail) => Decision::Enter(fsm::State::Failed),
        (fsm::State::Idle, fsm::EventKind::CancelAcknowledged) => {
            Decision::Enter(fsm::State::Cancelled)
        }
        (fsm::State::LoadingAsset, fsm::EventKind::AssetRead) => {
            Decision::Enter(fsm::State::Parsing)
        }
        (fsm::State::LoadingAsset, fsm::EventKind::Fail) => Decision::Enter(fsm::State::Failed),
        (fsm::State::LoadingAsset, fsm::EventKind::CancelAcknowledged) => {
            Decision::Enter(fsm::State::Cancelled)
        }
        (fsm::State::LoadingAsset, fsm::EventKind::GenerationInvalidated) => {
            Decision::Enter(fsm::State::Expired)
        }
        (fsm::State::Parsing, fsm::EventKind::ParseSucceeded)
            if evaluate(fsm::Guard::SessionCurrent, guards) =>
        {
            Decision::Enter(fsm::State::Ready)
        }
        (fsm::State::Parsing, fsm::EventKind::ParseSucceeded) => Decision::GuardRejected,
        (fsm::State::Parsing, fsm::EventKind::Fail) => Decision::Enter(fsm::State::Failed),
        (fsm::State::Parsing, fsm::EventKind::CancelAcknowledged) => {
            Decision::Enter(fsm::State::Cancelled)
        }
        (fsm::State::Parsing, fsm::EventKind::GenerationInvalidated) => {
            Decision::Enter(fsm::State::Expired)
        }
        _ => Decision::Illegal,
    }
}

/// dispatch 的终态产出；payload 在未消费时随事件就地释放。
enum DispatchOutcome {
    Entered,
    GuardRejected,
    Illegal,
}

struct AttemptEntry {
    state: fsm::State,
    generation: u64,
    import_id: String,
    cancel_requested: Arc<AtomicBool>,
}

#[derive(Default)]
struct CoordinatorState {
    next_attempt: u64,
    attempts: HashMap<u64, AttemptEntry>,
    outcomes: VecDeque<Outcome>,
}

/// 激活协调器：attempt 状态、取消标志与结果队列的唯一所有者。
/// ProjectService（FFI/GUI 线程）与 worker 线程共享 `Arc<Self>`；所有
/// attempt 状态转移都在入口锁内串行，worker 与工程切换不会交错写状态。
#[derive(Default)]
pub struct ActivationCoordinator {
    state: Mutex<CoordinatorState>,
    generation: Arc<AtomicU64>,
}

impl std::fmt::Debug for ActivationCoordinator {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 不展开 attempt 与结果队列（含网格负载），只暴露会话代次。
        formatter
            .debug_struct("ActivationCoordinator")
            .field("generation", &self.generation.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl ActivationCoordinator {
    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CoordinatorState> {
        // 锁中毒只可能来自 panic 传播；恢复内层数据继续串行语义。
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 提交一次激活。同会话同记录的在飞 attempt 直接复用（去重）；
    /// `record-valid` guard 已由调用方查证记录存在，仍经决策函数进入
    /// `LoadingAsset`。worker 启动失败走声明的 `spawn-failed` 边。
    pub(crate) fn begin(
        self: &Arc<Self>,
        import_id: &str,
        request: ActivationRequest,
        executor: Arc<crate::execution::Executor>,
    ) -> Result<ActivationAttempt, &'static str> {
        self.begin_with(
            import_id,
            request,
            move |coordinator, attempt, request, cancelled| {
                spawn_activation_worker(executor, coordinator, attempt, request, cancelled)
            },
        )
    }

    /// begin 的可注入入口：spawner 可替换以覆盖 worker 启动失败。
    pub(crate) fn begin_with(
        self: &Arc<Self>,
        import_id: &str,
        request: ActivationRequest,
        spawn: impl FnOnce(Arc<Self>, u64, ActivationRequest, Arc<AtomicBool>) -> std::io::Result<()>,
    ) -> Result<ActivationAttempt, &'static str> {
        let mut state = self.lock();
        let generation = self.generation.load(Ordering::SeqCst);
        let existing = state.attempts.iter().find_map(|(attempt, entry)| {
            (entry.generation == generation && entry.import_id == import_id).then_some(*attempt)
        });
        if let Some(attempt) = existing {
            return Ok(ActivationAttempt {
                attempt,
                generation,
            });
        }
        if state.attempts.len() + state.outcomes.len() >= OUTCOME_CAPACITY {
            return Err("asset activation backlog full");
        }
        state.next_attempt = state
            .next_attempt
            .checked_add(1)
            .ok_or("activation attempt exhausted")?;
        let attempt = state.next_attempt;
        let cancel_requested = Arc::new(AtomicBool::new(false));
        state.attempts.insert(
            attempt,
            AttemptEntry {
                state: fsm::INITIAL_STATE,
                generation,
                import_id: import_id.to_owned(),
                cancel_requested: Arc::clone(&cancel_requested),
            },
        );
        // 提交边界已确认记录存在：record_valid 恒真，GuardRejected/Illegal
        // 在契约内不可达；兜底收敛为启动失败终态，不留悬挂 attempt。
        if let Some(detail) = match dispatch(
            &mut state,
            &self.generation,
            attempt,
            Event::OpenRequested,
            true,
        ) {
            DispatchOutcome::Entered => None,
            DispatchOutcome::GuardRejected => Some("open request rejected at admission".to_owned()),
            DispatchOutcome::Illegal => Some("attempt vanished after admission".to_owned()),
        } {
            dispatch_admission_failure(&mut state, &self.generation, attempt, detail);
        }
        if let Err(error) = spawn(Arc::clone(self), attempt, request, cancel_requested) {
            dispatch_admission_failure(&mut state, &self.generation, attempt, error.to_string());
        }
        Ok(ActivationAttempt {
            attempt,
            generation,
        })
    }

    /// 请求取消：只置位标志；`Cancelled` 终态由 worker 在安全检查点确认。
    pub(crate) fn cancel(&self, attempt: u64) -> bool {
        let state = self.lock();
        match state.attempts.get(&attempt) {
            Some(entry) => {
                entry.cancel_requested.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    /// 推进会话代次并使所有旧代次在飞 attempt 失效（create/open 调用）。
    pub(crate) fn advance_generation(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let mut state = self.lock();
        let stale: Vec<u64> = state
            .attempts
            .iter()
            .filter(|(_, entry)| entry.generation != generation)
            .map(|(attempt, _)| *attempt)
            .collect();
        for attempt in stale {
            if let Some(entry) = state.attempts.get(&attempt) {
                entry.cancel_requested.store(true, Ordering::SeqCst);
            }
            dispatch(
                &mut state,
                &self.generation,
                attempt,
                Event::GenerationInvalidated,
                false,
            );
        }
        state
            .outcomes
            .retain(|outcome| outcome.generation == generation);
        generation
    }

    /// 取出当前代次的终态结果；旧代次残留结果（含快照）就地释放，不跨 FFI。
    pub(crate) fn drain(&self) -> Vec<Outcome> {
        let generation = self.generation.load(Ordering::SeqCst);
        let mut state = self.lock();
        let mut results = Vec::new();
        for outcome in state.outcomes.drain(..) {
            if outcome.generation == generation {
                results.push(outcome);
            }
        }
        results
    }

    /// worker 完成事件入口：guard 在锁内按当前代次求值。
    pub(crate) fn complete(&self, attempt: u64, event: Event) {
        let mut state = self.lock();
        dispatch(&mut state, &self.generation, attempt, event, false);
    }
}

/// 准入或 worker 启动失败的兜底终态：走声明的 `spawn-failed` 边发布一次
/// `Failed` 结果，调用方据此把对应页签置为失败态。
fn dispatch_admission_failure(
    state: &mut CoordinatorState,
    generation: &AtomicU64,
    attempt: u64,
    detail: String,
) {
    dispatch(
        state,
        generation,
        attempt,
        Event::Fail {
            code: "project.activation_spawn_failed",
            category: "resource",
            detail,
        },
        false,
    );
}

/// 单次事件的状态转移与终态发布；事件 payload 在未消费分支自动释放。
fn dispatch(
    state: &mut CoordinatorState,
    generation: &AtomicU64,
    attempt: u64,
    event: Event,
    record_valid: bool,
) -> DispatchOutcome {
    let Some(entry) = state.attempts.get(&attempt) else {
        return DispatchOutcome::Illegal;
    };
    let guards = GuardContext {
        record_valid,
        session_current: generation.load(Ordering::SeqCst) == entry.generation,
    };
    let decision = decide(entry.state, event.kind(), &guards);
    match decision {
        Decision::Enter(next) => {
            if let Some(entry) = state.attempts.get_mut(&attempt) {
                entry.state = next;
            }
            if fsm::TERMINAL_STATES.contains(&next)
                && let Some(entry) = state.attempts.remove(&attempt)
            {
                state
                    .outcomes
                    .push_back(outcome_for(&entry, next, attempt, event));
            }
            DispatchOutcome::Entered
        }
        Decision::GuardRejected => DispatchOutcome::GuardRejected,
        Decision::Illegal => DispatchOutcome::Illegal,
    }
}

fn outcome_for(entry: &AttemptEntry, state: fsm::State, attempt: u64, event: Event) -> Outcome {
    let mut outcome = Outcome {
        attempt,
        generation: entry.generation,
        import_id: entry.import_id.clone(),
        kind: OutcomeKind::Expired,
        code: String::new(),
        category: "",
        detail: String::new(),
        mesh: None,
        legacy_remesh: None,
    };
    match (state, event) {
        (
            fsm::State::Ready,
            Event::ParseSucceeded {
                mesh,
                legacy_remesh,
            },
        ) => {
            outcome.kind = OutcomeKind::Succeeded;
            outcome.mesh = Some(mesh);
            outcome.legacy_remesh = legacy_remesh;
        }
        (
            fsm::State::Failed,
            Event::Fail {
                code,
                category,
                detail,
            },
        ) => {
            outcome.kind = OutcomeKind::Failed;
            outcome.code = code.to_owned();
            outcome.category = category;
            outcome.detail = detail;
        }
        (fsm::State::Cancelled, _) => outcome.kind = OutcomeKind::Cancelled,
        (fsm::State::Expired, _) => outcome.kind = OutcomeKind::Expired,
        // decide() 保证终态只由配对事件进入；其余组合不可达。
        _ => unreachable!("terminal state reached with mismatched event"),
    }
    outcome
}

/// worker 入口：分块读取（可取消）→ 校验 / 解码（完成边界检查会话代次）。
/// GUI 线程永不 join 本线程；终止只经由状态图终态发布结果。
fn run_attempt(
    coordinator: Arc<ActivationCoordinator>,
    attempt: u64,
    request: ActivationRequest,
    cancel_requested: Arc<AtomicBool>,
) {
    let cancelled = || cancel_requested.load(Ordering::SeqCst);
    if cancelled() {
        coordinator.complete(attempt, Event::CancelAcknowledged);
        return;
    }
    let asset_path =
        match crate::project::resolve_asset_path(&request.project_root, &request.relative_path) {
            Ok(path) => path,
            Err(error) => {
                coordinator.complete(
                    attempt,
                    Event::Fail {
                        code: error.code(),
                        category: error.category(),
                        detail: error.detail(),
                    },
                );
                return;
            }
        };
    let bytes = match read_mesh_bytes(&asset_path, cancelled) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            coordinator.complete(attempt, Event::CancelAcknowledged);
            return;
        }
        Err(error) => {
            let (code, category, detail) = activation_failure(&error);
            coordinator.complete(
                attempt,
                Event::Fail {
                    code,
                    category,
                    detail,
                },
            );
            return;
        }
    };
    coordinator.complete(attempt, Event::AssetRead);
    if cancelled() {
        coordinator.complete(attempt, Event::CancelAcknowledged);
        return;
    }
    let mesh = decode_mesh_asset_with_digest(&bytes).and_then(|(asset, digest)| {
        if digest != request.expected_digest {
            return Err(MeshAssetError::ChecksumMismatch);
        }
        match asset {
            MeshAsset::Indexed(indexed) if request.check_legacy_remesh => {
                let mesh = indexed.surface().map_err(|_| MeshAssetError::InvalidMesh)?;
                let capability = indexed_remesh_capability(&indexed, Some(&mesh));
                let qualification = ActivatedRemesh {
                    relative_path: request.relative_path,
                    digest,
                    capability,
                };
                Ok((mesh, Some(qualification)))
            }
            asset => asset.into_surface().map(|mesh| (mesh, None)),
        }
    });
    match mesh {
        Ok((mesh, legacy_remesh)) => {
            if cancelled() {
                coordinator.complete(attempt, Event::CancelAcknowledged);
            } else {
                coordinator.complete(
                    attempt,
                    Event::ParseSucceeded {
                        mesh,
                        legacy_remesh,
                    },
                );
            }
        }
        Err(MeshAssetError::UnsupportedKind(_)) => {
            coordinator.complete(
                attempt,
                Event::Fail {
                    code: "project.asset_unsupported_format",
                    category: "format",
                    detail: asset_path.display().to_string(),
                },
            );
        }
        Err(error) => coordinator.complete(
            attempt,
            Event::Fail {
                code: "project.asset_parse_failed",
                category: "format",
                detail: error.to_string(),
            },
        ),
    }
}

/// 先验证头部与声明长度，再分块读取并响应关闭 / 取消；格式不设单文件大小上限。
fn read_mesh_bytes(
    path: &std::path::Path,
    cancelled: impl Fn() -> bool,
) -> Result<Option<Vec<u8>>, ImportError> {
    let mut file = File::open(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ImportError::Missing(path.display().to_string())
        } else {
            ImportError::Read(format!("{}: {error}", path.display()))
        }
    })?;
    let file_len = file
        .metadata()
        .map_err(|error| ImportError::Read(format!("{}: {error}", path.display())))?
        .len();
    let mut header = [0_u8; 56];
    file.read_exact(&mut header)
        .map_err(|error| ImportError::UnsupportedFormat(format!("{}: {error}", path.display())))?;
    let expected = mesh_asset_encoded_len(&header)
        .map_err(|error| ImportError::UnsupportedFormat(format!("{}: {error}", path.display())))?;
    let expected_u64 = u64::try_from(expected)
        .map_err(|_| ImportError::UnsupportedFormat(path.display().to_string()))?;
    if expected_u64 != file_len {
        return Err(ImportError::UnsupportedFormat(format!(
            "{}: sidecar length does not match its header",
            path.display()
        )));
    }
    if cancelled() {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(expected).map_err(|error| {
        ImportError::Read(format!("{}: allocation failed: {error}", path.display()))
    })?;
    bytes.extend_from_slice(&header);
    let mut remaining = expected - header.len();
    let mut chunk = [0_u8; 256 * 1024];
    while remaining > 0 {
        if cancelled() {
            return Ok(None);
        }
        let capacity = remaining.min(chunk.len());
        let read = file
            .read(&mut chunk[..capacity])
            .map_err(|error| ImportError::Read(format!("{}: {error}", path.display())))?;
        if read == 0 {
            return Err(ImportError::Read(format!(
                "{}: sidecar ended before its declared size",
                path.display()
            )));
        }
        bytes.extend_from_slice(&chunk[..read]);
        remaining -= read;
    }
    let mut trailing = [0_u8; 1];
    if file
        .read(&mut trailing)
        .map_err(|error| ImportError::Read(format!("{}: {error}", path.display())))?
        != 0
    {
        return Err(ImportError::Read(format!(
            "{}: sidecar grew while being read",
            path.display()
        )));
    }
    Ok(Some(bytes))
}

/// 共享读取通道限制并发；准入失败仍走已有 spawn-failed 状态边。
fn spawn_activation_worker(
    executor: Arc<crate::execution::Executor>,
    coordinator: Arc<ActivationCoordinator>,
    attempt: u64,
    request: ActivationRequest,
    cancel_requested: Arc<AtomicBool>,
) -> std::io::Result<()> {
    let failed = Arc::clone(&coordinator);
    executor.submit_reported(
        move || run_attempt(coordinator, attempt, request, cancel_requested),
        move || worker_panicked(&failed, attempt),
    )
}

fn worker_panicked(coordinator: &ActivationCoordinator, attempt: u64) {
    coordinator.complete(
        attempt,
        Event::Fail {
            code: "project.activation_worker_failed",
            category: "internal",
            detail: "asset activation worker panicked".to_owned(),
        },
    );
}

fn activation_failure(error: &ImportError) -> (&'static str, &'static str, String) {
    match error {
        ImportError::Missing(path) => ("project.asset_missing", "missing", path.clone()),
        ImportError::UnsupportedFormat(path) => {
            ("project.asset_unsupported_format", "format", path.clone())
        }
        ImportError::Read(detail) => ("project.asset_read_failed", "io", detail.clone()),
        ImportError::Parse(error) => ("project.asset_parse_failed", "format", error.to_string()),
        ImportError::Decode(detail) => ("project.asset_parse_failed", "format", detail.clone()),
        ImportError::SourceChanged(path) => {
            ("project.asset_source_changed", "conflict", path.clone())
        }
        ImportError::UnsupportedUnits(units) => {
            ("project.import_unsupported_units", "format", units.clone())
        }
        ImportError::CoordinateOverflow => (
            "project.asset_coordinate_overflow",
            "format",
            "millimeter coordinate overflow".to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests;
