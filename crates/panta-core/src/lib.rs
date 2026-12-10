//! Panta 应用核心，负责工程、命令与作业的领域模型。工程清单与资产的存储边界
//! 见 `ai-docs/architecture/application-and-storage.md`。

mod execution;
mod fsm;
pub mod language;
mod metadata;
pub mod path;
pub mod project;
pub mod runtime;
pub mod settings;
pub mod solver;
pub mod theme;

/// 宿主事件循环退出、工程服务销毁后，等待已准入的写入和仍在运行的原生解码。
/// 关闭进程级执行通道，只能在宿主关闭阶段调用，不能在后台 worker 内等待自己。
pub fn finish_background_work() {
    execution::writes().close_and_wait();
    execution::reads().close_and_wait();
}
