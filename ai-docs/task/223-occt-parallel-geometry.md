# 223 — OCCT 显示三角化与自交检查并行

- 状态：in-progress
- 阶段：多核性能
- 依赖：[192](192-geometry-repair-before-meshing.md)、[202](202-occt-sdk-upgrade.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

分离 STEP 读取/翻译、三角化、自交检查与显示转换时长，再测真实 OCCT 后端的扩展性。

在 `native/geometry` 对照 InParallel 与先配置 SetRunParallel 再执行检查。核对 SDK 实际 OSD/TBB 路径和初始化时机。STEP 翻译先测量。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [ ] 多面复杂件、单大曲面、混合精确/已有三角化和自交输入分别对照 1 与多线程。
- [ ] 共享边、来源面、法线与绕序正确，自交诊断一致。相同 shape 并发、公用缓存、取消/关闭无数据竞争或迟到发布。
- [ ] 记录 CPU/RSS 和 TSan 实际覆盖，依据测量决定启用阈值。

## 验证计划与结果

待实施。实现变更在对应仓库根目录执行实际存在的受影响检查，按上述场景补行为回归与同机 Release 对照。记录工具链、依赖、命令、样本及限制。性能数据经独立评审后作为启用依据。

2026-12-12 在 Fedora Linux x86_64 用当前 OCCT 8.0.2 SDK 运行了 SDK 的 `OSD_ThreadPool` 双线程能力自检，通过。SDK 配方继续使用内建线程支持，Panta 三角化和自交检查的实际线程利用率由本任务测量。

### 本机 OCCT 采样（2026-12-12）

Fedora 44 x86_64，AMD Ryzen 7 9700X，OCCT 8.0.2 Linux SDK。用 SDK 头文件和库以 `g++ -std=c++20 -O3` 编译临时 C++ 探针。当前 shell 没有 `cmake`，因此该探针直接链接 SDK，未调用 Panta 几何导入适配器。形状由 1,000 个分离的 2 × 2 × 2 盒子组成，共 6,000 个面。每个档位重建 shape，预热一次后取 6 个样本的中位数。全探针峰值 RSS 为 224,264 KiB。

| OCCT 路径 | SDK 线程额度 | 中位耗时 | 输出与诊断 |
|---|---:|---:|---|
| `BRepMesh_IncrementalMesh`，`InParallel=false` | 1 | 215.87 ms | 6,000 面，12,000 三角形 |
| 同上，`InParallel=true` | 2 | 143.96 ms | 6,000 面，12,000 三角形 |
| 同上，`InParallel=true` | 4 | 97.06 ms | 6,000 面，12,000 三角形 |
| 同上，`InParallel=true` | 8 | 93.91 ms | 6,000 面，12,000 三角形 |
| `BRepAlgoAPI_Check`，`SetRunParallel=false` | 1 | 638.41 ms | `IsValid=true` |
| 同上，`SetRunParallel=true` | 2 | 599.53 ms | `IsValid=true` |
| 同上，`SetRunParallel=true` | 4 | 620.23 ms | `IsValid=true` |
| 同上，`SetRunParallel=true` | 8 | 568.85 ms | `IsValid=true` |

探针通过 `OSD_ThreadPool::DefaultPool()->SetNbDefaultThreadsToLaunch(n-1)` 配置并行调用额度，OCCT 的 Launcher 将当前调用线程计入总数。测量支持在多面形状上对三角化取得显著收益，并显示自交检查在该输入上的收益较小、随线程数不稳定。当前实现未启用并行；探针没有核对三角形逐项绕序和法线，也没有覆盖单个巨大曲面、已有三角化混合、真实自交和并发调用/缓存。224,264 KiB 是三角化和自交检查共用线程池的整个探针峰值，不能归因到单一路径。

未调用 `STEPControl_Reader`，因此 STEP 翻译与总导入占比仍未知。尚未对 Panta 原生调用增加 `InParallel` 或 `SetRunParallel`，也未跑 TSan。任务的共享边、来源面、法线、绕序与真实 shape 并发验收仍待完成。

### 正式复杂 STEP 对照（2026-12-12）

沿用 [221](221-gmsh-openmp-sdk.md) 的 59 面复杂件 `rounded-pocket-and-bore-block.step`，由 OCCT 8.0.2 正式 Linux SDK 临时探针直接读取 STEP、三角化或运行 `BRepAlgoAPI_Check`。使用 `g++ -std=c++20 -O3` 链接 SDK，当前环境无 CMake，因此未通过 Panta 的 `step_reader.cpp` 或 `geometry_asset.cpp`。每档创建新 reader 和 shape，4 次运行的首轮作为预热，表中为其余 3 轮中位数。STEP 读取和后续操作分别计时。线程数由 `OSD_ThreadPool::DefaultPool()->SetNbDefaultThreadsToLaunch(n-1)` 控制。探针整个进程峰值 RSS 为 51,612 KiB。

| 线程 | STEP 读取 ms | 三角化 ms | 已三角化面 / 三角形 | 自交检查 ms | 检查结果 |
|---:|---:|---:|---:|---:|---|
| 1 | 18.99 | 15.30 | 59 / 3,284 | 21.39 | 有效，0 故障 |
| 2 | 19.27 | 5.80 | 59 / 3,284 | 14.97 | 有效，0 故障 |
| 4 | 19.44 | 5.80 | 59 / 3,284 | 14.76 | 有效，0 故障 |
| 6 | 19.82 | 6.08 | 59 / 3,284 | 14.88 | 有效，0 故障 |

在这个 STEP 上，SDK 三角化从 1 到 2 线程约快 2.6 倍，继续加线程没有进一步收益。自交检查约快 1.45 倍，2 至 6 线程用时接近。STEP 翻译保持约 19 ms，未随后续线程设置变化。候选提示三角化的分面并行对该模型有效。此探针只比较面数、三角形数和检查诊断，没有比较三角形逐项绕序、法线、边界来源，也没有 Panta 调用链并发、缓存竞态或 TSan 覆盖。
