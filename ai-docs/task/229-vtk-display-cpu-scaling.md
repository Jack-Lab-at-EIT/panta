# 229 — 显示缓冲与 VTK SMP 热点验证

- 状态：planned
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
