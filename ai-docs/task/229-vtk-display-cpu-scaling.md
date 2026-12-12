# 229 — 显示缓冲与 VTK SMP 热点验证

- 状态：in-progress
- 阶段：多核性能
- 依赖：[177](177-mesh-display-bridge-boundaries.md)、[186](186-vtk-sdk-upgrade.md)、[218](218-fedora-wayland-desktop.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

量化显示 CPU 准备、VTK 对象构建、上传与真实窗口帧提交，分别衡量缓冲并行和 SMP。

核对固定 VTK SDK 编译后端，试验启动期限制线程。识别使用 SMP 的实际 filter。Panta 的 Fill VTU 路径使用 `vtkDataSetSurfaceFilter` 提取结果表面，可按具体单元类型验证实际使用的 VTK 执行路径。`vtkPolyDataNormals` 当前用于欢迎场景。导入网格在自有循环中填充坐标和法线。若逐面坐标/法线准备仍是热点，在不可变显示准备阶段并行。保留 C++ 场景和窗口所有权，比较额外缓冲和复制成本。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [ ] 记录实际 SMP 后端和线程配置，SDK 同时提供 Sequential 与 STDThread 时对照两者。缺失时记录制品能力。独立测自有缓冲优化。
- [ ] 相同绕序与角法线、单元/拾取映射、字段和值元数据。并发导入、切换、隐藏、关闭均有覆盖。
- [ ] 受影响 native 路径验证 TSan 覆盖，目标窗口平台验证实际 GPU 帧和生命周期。

## 验证计划与结果

待实施。实现变更在对应仓库根目录执行实际存在的受影响检查，按上述场景补行为回归与同机 Release 对照。记录工具链、依赖、命令、样本及限制。性能数据经独立评审后作为启用依据。

2026-12-12 在 Fedora Linux x86_64 用当前 VTK 9.7.2 SDK 运行了 CPU SMP 双线程能力自检，通过。制品已编入 STDThread，默认后端是 Sequential。供给端显式保留两种后端。产品启用与真实 WebGPU 窗口验收由本任务负责。

同日通过 `gh release download sdk-vtk-9.7.2-webgpu` 读取 macOS arm64 和 Windows x86_64 现有制品。归档 SHA-256 与 Panta 的固定值一致，两份 `vtkSMP.h` 均定义 `VTK_SMP_ENABLE_STDTHREAD=1` 和 `VTK_SMP_DEFAULT_IMPLEMENTATION_SEQUENTIAL=1`。这两平台的证据来自制品编译配置，实际执行和帧验收仍待对应宿主。

### 本机 SMP 路径探针（2026-12-12）

Fedora 44 x86_64，AMD Ryzen 7 9700X，固定 Panta VTK 9.7.2 Linux SDK。SDK 的 `vtkSMP.h` 定义已编入 Sequential 与 STDThread，宏默认选择 Sequential。当前 shell 没有 `cmake`，故以 `g++ -std=c++20 -O3` 直接链接 SDK 库运行临时探针。探针构造 50,000 个彼此独立的线性四面体，以 `vtkDataSetSurfaceFilter` 提取表面。每档预热一次后取 6 次中位数，SMP 后端固定 STDThread 并在调用前执行 `vtkSMPTools::Initialize(n)`。进程峰值 RSS 为 58,060 KiB。

| STDThread 配置线程数 | VTK 报告估计线程数 | 中位耗时 | 输出面单元 |
|---:|---:|---:|---:|
| 1 | 1 | 7.314 ms | 200,000 |
| 2 | 2 | 7.044 ms | 200,000 |
| 4 | 4 | 6.502 ms | 200,000 |
| 8 | 8 | 6.468 ms | 200,000 |

这个合成样本从 1 增至 8 线程快约 11.6%，4 到 8 线程几乎没有继续改善。样本输出只核了单元数，尚未逐项对比串并几何、法线、属性、拾取 ID 和边界顺序，因此不能据此更改产品全局 VTK backend。

代码审查确认 Fill VTU 的调用是 `vtkXMLUnstructuredGridReader` 后接 `vtkDataSetSurfaceFilter`，然后由自有串行循环复制点、三角形和结果字段。该 filter 默认会将线性 `vtkUnstructuredGrid` 委托给 `vtkGeometryFilter`。VTK 9.7.2 官方文档指出三维面计数 hash table 是该提取路径的耗时与额外内存热点。直接探针确认 SMP backend 配置生效，但没有采集过滤器实际创建或参与的线程 ID，Fill 资产也未执行同输入真实产品对照。参考 [VTK 9.7 `vtkDataSetSurfaceFilter`](https://vtk.org/doc/nightly/release/9.7/html/classvtkDataSetSurfaceFilter.html)。

探针未计量应用中的坐标和结果字段复制、上传或真实 GPU 帧。产品仍默认为 Sequential，没有新增 backend 初始化、线程限制、显示准备并行或 TSan 覆盖。原验收中的多状态场景、串并语义对照、生命周期、目标窗口及线程数据竞争均待完成。

### Fedora Wayland 窗口基线（2026-12-12）

使用 Fedora 44 GNOME Wayland、Qt 6.12.1 和仓库 debug native 构建执行图形测试。性能基准在运行 `cargo build --locked` 后构建。视口 QtTest 使用已有测试可执行文件，其构建时间早于本轮。宿主有 Radeon RX 9070 和 Radeon 610M，真实桌面下 `/dev/dri/renderD128`、`renderD129` 可用。本次 VTK 日志没有记录最终选择的适配器名称。以下数值来自实际 Wayland 子窗口的 VTK 提交信号，受主机、窗口及调度影响。

- `QT_QPA_PLATFORM=wayland PANTA_TEST_NATIVE_VIEWPORT=1 QT_QUICK_CONTROLS_STYLE=Basic target/native/debug/app/panta_qml_viewport_module_test` 通过 15 项，另有 1 项仅适用于 offscreen 的测试跳过。该组覆盖真实像素读取、窗口重建、隐藏与恢复、最小化及带待处理刷新时析构。程序已退出。
- `QT_QPA_PLATFORM=wayland QSG_RHI_BACKEND=vulkan PANTA_BENCHMARK_PRESENTATION=1 target/native/debug/performance/panta_viewport_gpu_benchmark` 通过 3 项。场景颜色更新到 VTK 提交的 3 × 60 帧，p50 / p95 为 0.600 / 0.614 ms。该数字包含 CPU 场景更新，测量边界为 VTK 帧提交，未等待 GPU 执行完成或显示器呈现。
- 用性能夹具的同一工程在 `PANTA_BENCHMARK_PRESENTATION=1` 下运行 `panta_project_stl_viewport_gpu_benchmark`，10,000 / 20,000 合成 Tri3 各采三次。场景更新到 VTK 提交的 p50 / p95 分别为 4.289 / 4.424 ms 和 7.514 / 7.692 ms。进程峰值 RSS 约 248 MiB，关闭所有文档后的估算网格快照为 0。样本小且是 debug 构建，不用于判断 SMP 提速。
- `cargo performance gpu --presentation --samples 3` 的默认 Qt 后端未能识别硬件设备，聚合命令退出失败。设置 `QSG_RHI_BACKEND=vulkan` 后，Qt 能识别硬件并采得空场景数据，但后续场景未能获得活动窗口而超时，整组仍失败。单独运行上述两个 VTK 用例通过，进程退出后未留下其 benchmark 进程。

当前工具没有可用于 Wayland 原生窗口清单与 ID 绑定的接口，因此这组结果属于自动化窗口和 VTK 提交证据，尚未完成要求绑定实际窗口 ID 的人工或自动交互验收。测试未切换产品 VTK SMP 后端，也未比较 Fill VTU 的字段、拾取或串并结果。原验收保持开放。
