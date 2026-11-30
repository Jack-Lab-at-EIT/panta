# 134 — 注塑模型视口几何转换优化

- 状态：done
- 阶段：CAE 领域模块迁移
- 依赖：[007](007-vtk-quick-viewport.md)、[080](080-qml-viewport-document-tabs.md)、[127](127-rust-qt-boundary-followup.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-11-30 / 2026-11-30

## 范围

对照本地 `vtk-test` 的 `0d7911c`。两边都已采用逐三角面直写法线及粗粒度快照交接，避免 VTK 重复拆点及每帧跨 FFI。Panta 面向常规注塑零件，本轮聚焦工程首次显示和切换零件时的 CPU 几何转换。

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

## 后续移植记录

2026-11-30 对照 `vtk-test` 的 `0d7911c` 登记。批量几何转换、空场景回收、纯几何关闭标量着色已在本任务完成。STEP 网格事务、质量统计、体网格检查导出和任意平面截面已分别交付 [135](135-step-volume-mesh-for-molding.md)、[137](137-tetrahedral-mesh-quality.md)、[138](138-vtu-mesh-inspection-export.md) 和 [139](139-tetrahedral-plane-section.md)。

| Panta 任务 | 可复用的 fork 实现 | 推进方式 |
| --- | --- | --- |
| [140 驻留网格切片](140-resident-mesh-section-scheduling.md) | 022 的截面请求合并、后台取消和旧结果丢弃 | 先复用现有执行器和截面内核，测代表件的延迟、内存和 I/O |
| [141 网格命令后台化](141-background-step-mesh-operations.md) | 016/022/023 的任务进度、后台诊断、导出与生成 | 复用现有事务，以阶段进度和安全取消为首期范围 |
| [142 拾取与质量定位](142-mesh-picking-and-quality-location.md) | 017 的 CPU 射线求交和 015 的快照诊断 | 先用已有 STEP 面映射与质量编号核对浇口候选面及异常单元 |
| [143 标量结果显示与播放](143-fixed-mesh-scalar-result-playback.md) | 029/033 的字段语义、截面插值和时序色域 | 真实求解结果契约明确后先验证一帧，播放和 GPU 专项另报代价 |

常规优化按上述任务自行推进。涉及自定义 GPU 路径、新的磁盘数据格式或大规模驻留策略、Netgen 全局取消机制等高成本方案，先向维护者汇报实际瓶颈、预计收益、实现与长期维护代价、跨平台验证以及保守方案。对代表件拆分测量 CPU、I/O 和 GPU 后再决定实施范围，避免用超大合成文件的结果推断常规零件收益。浇口及薄壁局部加密是另一个需量测的候选，依据 [137](137-tetrahedral-mesh-quality.md) 的全局尺寸对比和真实求解器分辨率要求评估，fork 023 未实现局部尺寸控制。

### 其余差异与取舍

Panta 首期面向常规注塑零件，使用单型腔、线性四面体和常驻的网格修订。下面的编号是 `vtk-test` 的任务编号。

| fork 的能力 | Panta 当前取舍与原因 |
| --- | --- |
| 006 的 STL 拓扑诊断与 007 的修复规划 | Panta 的 [123 STL 预检](123-rust-cli-stl-inspection.md) 已共享解析和基础错误诊断。出现实际 STL 前处理需求时，可增补开边、非流形边等检查。修复仍是 fork 规划，涉及改变几何或拓扑，还需定义容差、来源追溯与失败回退。 |
| 010、032 的通用网格或 CFD 格式导入 | VTU/VTP/旧版 VTK、OBJ/PLY、OpenFOAM 和 CGNS 有各自的连接、字段及时间步语义。按真实交换文件选做单个格式，避免先维护整套导入和跨工具往返测试。当前工程输入是 STL 或用于生成四面体的 STEP，VTU 供检查导出。 |
| 030、031 的混合单元和多面体 | 六面体、棱柱、金字塔和多面体扩展会影响单元校验、质量统计、切片、存储和求解器契约。只有真实输入或求解器明确需要的单元类型才另行评估。 |
| 021、024 的保留半空间与切口显示 | [139](139-tetrahedral-plane-section.md) 已交付带来源编号的真实截面。[140](140-resident-mesh-section-scheduling.md) 恢复时验证单平面的视图剖切、移动和保留侧翻转。三维结果的切面填充由 [143](143-fixed-mesh-scalar-result-playback.md) 按实际字段与后端评估代价。 |
| 020 的逐文件网格动画、033 的 `.pvd` 集合导入 | 逐文件序列允许每帧换几何并需要解析和预取，`.pvd` 集合增加多文件引用与拓扑一致性校验。注塑首期选择固定网格上的字段时间步，按 [143](143-fixed-mesh-scalar-result-playback.md) 复用字段、时间和色域语义。 |
| 013 的多格式导出与视口 PNG、017 的预设视角与测距 | VTU 已覆盖网格核对。截图需要额外的 GPU 像素读回和实机验收，其他导出按明确的对接或报告需求评估。Panta 已有 [视口导航](064-vtk-navigation-and-orientation.md)，拾取核心归 [142](142-mesh-picking-and-quality-location.md)。测距和更多视角作为使用场景明确后的显示工具。 |
| 034–040 的界面重制、041 的 SDK 生产及注释模块 | 保持 Panta 自己的界面和工作流。SDK 生产沿用 [038 的独立供给流程](038-native-sdk-artifact-production.md)。如后续色标确需额外 VTK 模块，单独评估 SDK、打包和多平台验收。 |
