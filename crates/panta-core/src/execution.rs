//! 工程后台执行通道；执行器原语由 yuki-platform 提供。
use std::io;
use std::sync::{Arc, OnceLock};

/// Panta 对共享执行器的 Arc 句柄。
///
/// 准入、容量记账、worker 生命周期和 panic 回执由 yuki-platform 管理；此薄包装保留
/// 产品调用点的共享句柄形式。读取和写入仍分别使用产品定义的进程级容量。
pub(crate) struct Executor {
    inner: yuki_platform::execution::Executor,
}

impl std::fmt::Debug for Executor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(formatter)
    }
}

impl Executor {
    /// 创建测试或产品通道。参数由调用方提供的固定配置决定；无效配置是程序错误。
    pub(crate) fn new(name: &'static str, workers: usize, capacity: usize) -> Arc<Self> {
        let inner = match yuki_platform::execution::Executor::new(name, workers, capacity) {
            Ok(executor) => executor,
            Err(error) => panic!("invalid Panta executor configuration: {error}"),
        };
        Arc::new(Self { inner })
    }

    pub(crate) fn submit(&self, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
        self.inner.submit(work)
    }

    pub(crate) fn submit_reported(
        &self,
        work: impl FnOnce() + Send + 'static,
        failed: impl FnOnce() + Send + 'static,
    ) -> io::Result<()> {
        self.inner.submit_reported(work, failed)
    }

    /// 仅用于宿主事件循环退出后的收尾；禁止在本通道 worker 中等待自己。
    pub(crate) fn close_and_wait(&self) {
        if let Err(error) = self.inner.close_and_wait() {
            eprintln!("Panta executor shutdown failed: {error}");
        }
    }
}

// 读取最多两个解析快照并行；独立写入通道避免读取占满后阻塞提交收尾。
// 容量是初始准入策略，109 记录代表性负载测量，不能据此承诺单文件内存上限。
pub(crate) fn reads() -> Arc<Executor> {
    static EXECUTOR: OnceLock<Arc<Executor>> = OnceLock::new();
    Arc::clone(EXECUTOR.get_or_init(|| Executor::new("panta-read", 2, 64)))
}

pub(crate) fn writes() -> Arc<Executor> {
    static EXECUTOR: OnceLock<Arc<Executor>> = OnceLock::new();
    Arc::clone(EXECUTOR.get_or_init(|| Executor::new("panta-write", 1, 32)))
}

/// 工程会话的执行通道；生产默认共享进程级容量，测试可注入独立通道。
#[derive(Debug)]
pub(crate) struct ProjectExecution {
    pub(crate) reads: Arc<Executor>,
    pub(crate) writes: Arc<Executor>,
}

impl Default for ProjectExecution {
    fn default() -> Self {
        Self {
            reads: reads(),
            writes: writes(),
        }
    }
}
