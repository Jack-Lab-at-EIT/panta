# 架构总览

[任务索引](../task-index.md) · [重要模块说明](../modules/README.md) · [技术规范](../standards/README.md)

## 主题导航

| 主题 | 文档 | 范围 |
|---|---|---|
| Rust crate 与 C++ 重库边界 | [crate 命名与分层](../standards/layering.md#rust-crate-命名与提取)、[重库适配边界](native-domain-boundaries.md) | 可提取库、产品模块与 native 适配 |
| 目录与模块归属 | [目录规划](repository-layout.md) | 本仓库 |
| Rust 应用命令层 | [GUI / CLI 共享命令设计](command-layer.md) | 当前 GUI / CLI 边界与后续扩展 |
| 桌面 Agent | [Agent 模块设计](../modules/agent/README.md) | 规划中的只读结果查询、模型接入与操作边界 |
| Cargo/CMake、运行与部署 | [构建与开发](build-and-development.md) | 本仓库 |
| 桌面主进程、网格子进程、外部求解器与命令行 | [Panta 进程与生命周期](processes.md) | 当前运行入口、数据交接与退出 |
| QML、ViewModel 与交互 | [界面与桥接](ui-and-bridge.md) | 本仓库 |
| 导入模型、网格修订与结果 | [零件工作区 UI/UX 设计](imported-model-workspace.md) | 规划 |
| STEP、拓扑与 OCCT | [几何模型](geometry.md) | 本仓库 |
| 外部格式的解析、导入与导出 | [File Exchange 文件交换](file-exchange.md) | 当前支持范围与模块边界 |
| CAE 多核计算 | [CPU 并行设计](../modules/cpu-parallelism.md) | 规划中的计算预算、线程所有权和复现约束 |
| Solid 3D 与 Dual Domain、Mesh IR、Gmsh、资产修订与旁置存储 | [网格](mesh.md) | 本仓库；持久化与按需加载见 [088](../task/088-mesh-asset-sidecar-storage.md) |
| VTK、视口与字段 | [可视化](visualization.md) | 本仓库 |
| Rust、工程与持久化 | [应用平台与存储](application-and-storage.md) | 本仓库 |
| FSM DSL 与 Rust 状态机 | [FSM 编译期声明与事务设计](../modules/fsm.md) | 本仓库；后续规划 |
| 材料、Study 与 Python | [分析配置与自动化](study-and-automation.md) | 本仓库 |
| 进程、事件与数据交换 | [求解器接入](solver-integration.md) | 本仓库客户端 |
| 物理求解引擎 | [[External / 非本仓库] MoldSolver](external-moldsolver.md) | 外部仓库 |
| 共享 schema 与协议 | [[External / 非本仓库] Mold Protocol](external-mold-protocol.md) | 候选外部仓库 |
| 交付阶段与验收 | [里程碑与验证](milestones-and-validation.md) | 本仓库 |

## 当前实现与目标边界

在 STEP 四面体网格路径中，OCCT 适配器读取几何，独立 Gmsh 进程生成网格，Rust 工程服务提交网格资产及其修订。可用命令见[CLI 使用指南](../../cli.md)，平台验收和实施进度见[任务索引](../task-index.md)，后续目标见[里程碑](milestones-and-validation.md)。

## 分层和依赖方向

```text
QML → C++ ViewModel → CXX → Rust 应用服务 / 领域模型
                              ↓ 自有后端接口
                          CXX → C++ adapter → OCCT
Rust 资产 / 显示快照 → CXX → C++ RenderScene / ViewportBackend → VTK
Rust Solver Client → 进程协议 → [External] MoldSolver
```

这是目标职责；现有 native STEP 摘要、Mesh IR 与 Rust 服务的接入状态见 [重库适配与 Rust 领域模块](native-domain-boundaries.md)。Rust 拥有业务、数据与编排，C++ 适配器实际调用重库并封装其类型 / 异常 / 生命周期。VTK 后端还负责窗口、输入与逐帧显示，不为每帧形成 QML → C++ → Rust → C++ → VTK 的往返。

`yuki-platform` 统一 Rust 的宿主识别、文件、进程、崩溃记录和系统 SDK 原语。
`panta-ffi` 以应用标识装配崩溃日志并将安全入口映射到 CXX。`panta-core`
保持领域模型职责和无手写 `unsafe`。VTK 文件交换与结果表面提取由无 Qt / WebGPU 的
`panta_vtk_io` 适配器承担；视口窗口、输入和渲染生命周期由
`panta_visualization` 的 VTK 后端承担。两层的 C++ 公共接口均不向 Rust 或 QML
暴露 VTK 类型。当前 `App.qml` 已创建 `CaeViewport`，但 Linux 当前锁定 Wayland，纯 X11 需要单独制品变体；模块加载/类型创建测试仍保留，供
构建和边界回归使用。旧 QQuickVTKItem、Qt OpenGL 场景图依赖和失效 SDK 引用已从代码与消费配置删除，不保留双路径。

## 技术基线

技术选型、版本验证状态和责任任务集中维护在 [技术基线](../standards/baseline.md)，编码与库使用规则见 [规范索引](../standards/README.md)。Rust/C++ 桥接由任务 006 开始验证 [CXX](../standards/cxx.md) 的最小双向路径；进程级崩溃入口由任务 047 经 `panta-ffi` 接入，VTK 版本与线程/图形后端证据由任务 007 和 [VTK 规范](../standards/vtk.md)维护。架构文档只说明模块职责与交互，不另维护一份版本表。

## 外部边界

[求解器客户端](solver-integration.md) 属于本仓库；[MoldSolver](external-moldsolver.md) 的 FEM/FVM/DG、物理模型和 CPU/CUDA 后端不属于本仓库。[Mold Protocol](external-mold-protocol.md) 是可选的共享契约仓库，尚未确定独立创建。远程和云端求解只作为接口扩展方向，不列入 V1 已承诺能力。
