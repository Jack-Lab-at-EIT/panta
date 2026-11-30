# 134 — 注塑模型视口几何转换优化

- 状态：done
- 阶段：CAE 领域模块迁移
- 依赖：[007](007-vtk-quick-viewport.md)、[080](080-qml-viewport-document-tabs.md)、[127](127-rust-qt-boundary-followup.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-11-30 / 2026-11-30

## 范围

对照本地 `vtk-test` 的 `0d7911c`。两边都已采用逐三角面直写法线及粗粒度快照交接，避免 VTK 重复拆点及每帧跨 FFI。fork 新增的主要提速集中在大资产流式读取、显示抽稀和体网格分块。维护者确认 Panta 面向常规注塑零件，本轮聚焦工程首次显示和切换零件时的 CPU 几何转换。

在 VTK 9.7.0 私有适配器中测量并优化 `SurfaceMeshSnapshot → vtkPolyData`。复用现有平面着色语义，检查双精度点位、三角绕序、退化面和有效点 ID。按渲染数据适配改动跳过 HTML 原型。

移植 `vtk-test` 的空场景 mapper 回收和纯几何标量着色开关。用现有 WebGPU 路径在硬件上验证并量测工程网格的显示和换件。相关产品文案统一改为通用操作和工程描述。

## 验收和验证

- 使用相同 Qt/VTK/编译器版本和合成常规规模曲面，测量转换阶段的 p50/p95。
- 扩展已有转换回归覆盖双精度点、三角连接及空网格。运行影响范围内的检查和独立评审。
- 验证模型、欢迎页与空场景切换，包含隐藏期间回收 mapper、恢复欢迎几何及重建窗口。

### CPU 几何转换

在 Apple M4、macOS 27.2.1 arm64、Qt 6.12.1、VTK 9.7.0、LLVM 22.1.7 上，以 `-O3 -DNDEBUG` 单独编译基线 `fb30a8a` 与当前 `surface_mesh.cpp`。输入为边长 100 或 250 的规则四边形网格，每格两面，坐标 `u = column / 2`、`v = row / 2`、`z = 1.2 + 0.0002 * (u² + v²)`。每次测量预热 7 次后取 61 个样本，交替运行基线和优化各两组。计时从 `make_surface_poly_data` 调用到返回。

| 三角面数 | 基线 p50 (ms) | 优化 p50 (ms) | 基线 p95 (ms) | 优化 p95 (ms) |
| --- | ---: | ---: | ---: | ---: |
| 20,000 | 0.379–0.387 | 0.076–0.094 | 0.408–1.110 | 0.091–0.103 |
| 125,000 | 2.293–2.350 | 0.451–0.511 | 2.319–2.435 | 0.494–1.112 |

### GPU 与原生窗口

- `cargo build --locked` 通过。CUA 在真实应用窗口确认欢迎字样和关闭欢迎页后的空视口并退出应用。文件面板未能从 CUA 提交合成工程，工程场景另由原生窗口基准覆盖。
- `QT_QPA_PLATFORM=cocoa PANTA_TEST_NATIVE_VIEWPORT=1 target/native/debug/app/panta_qml_viewport_module_test native_refresh_and_window_lifecycle -v1` 通过，DPR 为 2。覆盖读取三角面 mapper、快照释放、空场景清理、恢复欢迎页与跨窗口重建。
- `PANTA_BENCHMARK_PRESENTATION=1 target/native/debug/performance/panta_project_stl_viewport_gpu_benchmark <合成工程> 5` 通过。真实 Cocoa 窗口经 `VtkViewport` 显示 1 万及 2 万面的 STL，分别采样 5 次换件帧提交，然后关闭全部工程。
- `cargo performance gpu --samples 15` 通过。以 Apple M4 Metal、Debug、合成 STL 工程、可识别硬件适配器和离屏 surface 测量换件。下表从切换工程文档到 VTK 队列完成，包含 CPU 处理和 GPU 等待。

| 三角面数 | 换件 p50 (ms) | 换件 p95 (ms) |
| --- | ---: | ---: |
| 10,000 | 16.035 | 18.992 |
| 20,000 | 18.474 | 21.144 |

`cargo test-plan` 对 C++ 性能辅助头保守回退至完整范围。macOS arm64 上 `cargo verify-changed` 通过变更格式、lint、Rust 测试及 91 项 native/QML CTest。独立评审复核完整实现 diff、CPU 数据等价性以及窗口、空场景和离屏基准的生命周期，未发现需修复项。相关产品名称和变体的仓库文本扫描无命中。
