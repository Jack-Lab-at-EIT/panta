# Rust 应用命令层

[架构总览](README.md) · [分层规则](../standards/layering.md) · [任务 118](../task/118-layering-lint-and-command-boundaries.md) · [任务 121](../task/121-rust-gui-cli-command-layer.md) · [任务 122](../task/122-rust-cli-project-create.md) · [任务 123](../task/123-rust-cli-stl-inspection.md) · [任务 124](../task/124-rust-cli-stl-import.md)

## 当前状态

Rust 应用服务位于 `panta-core`，例如 `ProjectService` 编排工程状态和网格激活。GUI 通过 `panta-ffi`/CXX 将请求转到 Rust，再由 C++ ViewModel 提供 Qt 属性、信号及异步调度。CLI 的工程检查使用 Qt 无关的 `ProjectCommand::Open` 与 `ProjectService::execute`；GUI 打开工程走 `begin_project_operation(ProjectOperation::Open)` 异步入口，再由同一服务执行读取与校验。两端共享领域实现，但不共用同步调度入口。

`ProjectService` 的文档协调模块负责页签命令和工作区投影，复用服务的资产激活和驻留机制。工程 repository 管理 `.panta` 清单的读取、版本校验、运行态转换和原子提交。工程命令负责准备候选会话及其路径上下文，并在服务线程发布。[任务 187](../task/187-platform-crate-boundaries.md)

`panta-dslc` 是 `.pa` parser/formatter 的命令行工具；`panta-launcher` 负责启动 native app 与打包。`panta-cli` 提供窄应用操作：`project inspect <path>` 读取工程摘要和已导入资产来源，`project create <parent> <name>` 创建工程，`stl inspect <path>` 只读预检 STL，`stl import <project> <path>` 将 STL 导入现有工程；它不负责启动 GUI。工程检查与 GUI 打开共用清单读取和 schema 校验；create 与 GUI 共用 `ProjectService::create` 及名称、路径和覆盖保护规则；STL 检查与 GUI 导入预检共用 `ProjectService::inspect_stl` 和 Rust 解析诊断；CLI 导入调用同步 `ProjectService::import_stl`，与 GUI 后台入口共用 Rust 导入提交实现、选项校验和 sidecar 事务。构建脚本与 CLI 共用 `panta-dsl-core` 函数不等同于应用命令复用。

## 目标职责

```text
GUI 参数 → Qt ViewModel / Bridge ─┐
                                 ├→ Rust 应用命令/查询 → 领域服务 → 结果 / 错误
CLI 参数 → Rust CLI adapter ─────┘
```

- 应用命令定义可执行的用户意图；查询定义只读结果。输入、结果与错误使用 Qt 无关的 Rust 类型。
- Rust 应用入口负责业务校验与编排，调用既有领域服务。领域不依赖 UI、命令行、Qt 或 CXX。
- FFI 只转换 DTO、错误与句柄并转发；Bridge/ViewModel 只做 Qt 生命周期、属性/信号和线程适配。
- CLI 解析参数、调用同一 Rust 入口并呈现结果；不得另行复制业务校验和流程。
- 不预先搭建命令总线或插件系统。优先让应用命令表达用户意图，由真实消费者决定后续接口扩展。

[桌面 Agent](../modules/agent/application.md) 是该边界的候选消费者。先复用工程服务提供有类型的只读查询，待有具体写入用例时再收敛对应的应用入口与校验。

## 命令选择

CLI 工程检查使用隔离的 `ProjectService` 实例读取 `.panta` 文件并输出工程摘要；GUI 打开则进入带请求身份和后台执行的活动工程流程。两条路径复用清单读取与 schema 校验。工程创建共用 `ProjectService::create` 的名称、路径和冲突规则。STL 导入先运行 `inspect_stl`；超过 2 GiB 时仅显示非阻断提醒，再由同步 CLI `import_stl` 复核源字节并复用已解析 Mesh 提交，GUI 使用后台 begin/finish 入口。两端共享 Rust 导入事务实现。导入只将 Mesh sidecar 与来源快照写入工程；之后可删除或移动来源 STL。参数错误返回非零退出码，领域错误保留稳定 `ProjectError` code。

开发时可运行 `cargo run -p panta-cli -- project inspect <工程文件.panta>` 检查工程及资产、`cargo run -p panta-cli -- project create <父目录> <工程名>` 创建工程、`cargo run -p panta-cli -- stl inspect <文件.stl>` 查看只读预检摘要，或 `cargo run -p panta-cli -- stl import <工程文件.panta> <文件.stl> [--units <unit>]` 导入 STL。导入单位默认为毫米，分析网格类型在导入后于桌面端选择。STL 预检报告来源坐标下的尺寸与面片数。新增跨 GUI/CLI 的用户操作时，先定义 Qt 无关输入/输出和错误，再由 FFI 与 CLI 各自做薄适配。

无窗口 `mesh export-vtu` 和 `mesh section-vtu` 继续读取指定的 STEP 网格资产。通用的 `panta export` 与桌面共用 Rust 入口和 native 转换接口，按资产身份和修订选择数据。结果导出进一步指定导入结果或历史作业及帧。格式写出与输出发布的职责见[导出任务 163](../task/163-geometry-mesh-and-result-export.md)。
