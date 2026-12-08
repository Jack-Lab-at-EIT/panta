//! Panta 应用核心（见 architecture/application-and-storage.md）：Rust 拥有
//! 工程、命令与作业的领域模型。任务 023 提供跨平台路径/逻辑资源引用；
//! 任务 057 增加了 `.panta` 主文件，
//! 当前工程清单契约为 schema 5，撤销 / 重做仍按后续任务接入。

mod execution;
mod fsm;
pub mod language;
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
