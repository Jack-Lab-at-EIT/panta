# 224 — 结果拓扑缓存与字段切换

- 状态：in-progress
- 阶段：多核性能
- 依赖：[162](162-result-history-across-mesh-revisions.md)、[164](164-indexed-pmesh-vtu.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

降低百万级网格字段和时间切换的耗时，先量出实际缓存命中路径。

复用 `panta-core` 会话缓存和 `panta-mesh` 投影，定位一次性拓扑、字段 I/O、值映射与上下游场景更新。基准支持时改善热点缓存或重复 miss。仅对仍占显著时间的独立字段投影或统计尝试分块。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [ ] 对照首次、命中、超预算、交替资产、旧修订与长播放的延迟、峰值 RSS 及缓存持有量。
- [ ] 保留点场/单元场、缺失值、时间轴、拾取及修订绑定，重复请求和关闭后没有迟到显示。
- [ ] 报告 Rust 快照与真实窗口分别完成的时间，覆盖相同拓扑下字段更新及跨修订路径。

## 验证计划与结果

### 原有单条缓存与 Release 基准（2026-12-12）

- `ProjectService` 的 imported VTU display cache 按完整 `MeshAssetRef` 修订键缓存一份 `IndexedSurfaceProjection`，默认上限 96 MiB。命中时只克隆 `Arc`；miss 在锁外读取及构造。容量超预算的投影仍交给当前请求使用，但不驻留。缓存关闭随会话 `Arc` 生命周期结束。
- 同 topology 的字段数组从 sidecar 单独校验、读取后映射为缓存投影中的点/单元显示次序并计算有限值范围。这些读取、哈希和映射尚未并行。它们不能由下面只调用 `panta-mesh` 的微基准代表。
- AMD Ryzen 7 9700X、Fedora 44、Rust 1.100.0、release。临时 harness 合成 2,000 和 500,000 个 Indexed Tri3，测投影重建、同投影字段映射和两者连续调用各七次（预热一次，记录中位数）。500,000 Tri3 的源几何与连接数组约 22.0 MB，投影驻留估算 20.0 MiB，进程峰值 RSS 83.8 MiB。投影构建 p50 7.68 ms，字段映射 1.24 ms，重建加字段映射 7.38 ms。2,000 Tri3 分别为 0.01 ms 以下的计时精度、字段映射小于 0.01 ms，构建加映射 0.01 ms。由此可见此输入中字段切换的重复拓扑投影约占可见纯 Rust 开销的大头；96 MiB 上限意味着更大表面不会留下缓存，交替资产会互相淘汰。
- 基准命令：`cargo build --offline --release --manifest-path /tmp/task226-bench/Cargo.toml --bin projection-cache`，随后 `flock /tmp/panta-quick-wins-perf.lock /usr/bin/time -f 'max_rss_kib=%M' /tmp/task226-bench/target/release/projection-cache`。生成器、完整样本数和日志位于本机 `/tmp/task226-bench`、`target/quick-wins-tmp/task224-projection.log`。夹具是均匀合成三角形网格，没有 VTU/工程文件读取、显示场绘制或 GPU 帧时间，数据只度量 `panta-mesh` 投影路径。
- 已有测试检查共享投影下点/单元场值及范围、同 Series 不同帧复用同一 mesh 指针、缓存预算淘汰与活动 pin。`ProjectViewModelExternalSyncTest.FillResultColormapFollowsTheSelectedField` 检查结果字段切换的显示路径。父任务本轮 L2 中相关用例及 PVD 跨修订结果归档用例通过。性能验收还缺小预算失配、超预算未缓存的端到端对照、交替资产/旧修订/长播放的延迟和 RSS、关闭后迟到请求、窗口 GPU 帧实测，以及真实首次/命中拆分，因此任务保持进行中。

### 多投影 LRU（2026-12-12）

- 会话显示缓存现在可以同时保留多个拓扑投影，其合计持有容量受原 96 MiB 上限约束。命中会提升为最近使用项，空间不足时从最久未使用项开始淘汰。读取和投影构建都在互斥锁外完成；并发 miss 重新检查缓存并返回唯一驻留结果。超预算投影仍返回本次调用，且不会驱逐其他条目。
- 现有 `IndexedSurfaceProjection::allocated_bytes` 与 `fit_in_budget` 提供驻留缓冲估值及扩容余量回收。工程资产身份仍逐字段比较 `MeshAssetRef`，包括修订、路径和摘要。
- 新单测覆盖 A/B/A 命中、完整身份修订隔离、超预算不清空热项、LRU 淘汰，以及相同 key 并发发布只返回一个 canonical `Arc`。`cargo test --locked -p panta-core --lib indexed_import::vtu_display_cache_tests -- --nocapture` 四项通过。缓存端到端的长序列命中率、峰值 RSS、结果发布取消和真实窗口验收仍待测。

拓扑缓存键由当前工程会话中的资产 ID、修订、载荷摘要和相对路径组成。帧元数据不进入拓扑缓存，仍按各自的结果引用校验。驻留预算同时计入投影缓冲和键的持有成本。

两个 15 帧、每帧 15 万 Tri3 的 PVD 样本通过实际工程事务生成结果 sidecar 后重开。VTU 解码阶段用合成数据注入，计时仅覆盖产品已有 sidecar 的 Rust 请求和快照。基线 `b676164` 与本分支轮换各启动三次。单资产播放中位约 1.13 ms，跨资产随机交替的 60 次读取从 p50 / p95 11.60 / 12.97 ms 降至 1.08 / 1.12 ms。第一次读取每个资产仍约 13–16 ms。结果断言覆盖逐帧值和三角形计数。全进程 RSS 中位从 286.0 降至 152.4 MiB，包含同时接入的任务 228 共享坐标优化，不能归因于缓存。真实窗口的帧提交和 GPU 测量仍留在本任务。

最终构建后定向 CTest 通过，覆盖并行 VTK 结果重开、PVD 选帧重开、跨修订导出及结果字段切换。

### 原生视口结果帧行为检查（2026-12-12）

Fedora 44 GNOME Wayland 上运行已有 `panta_qml_viewport_module_test native_preserves_camera_commands_across_result_frames`，设置 `QT_QPA_PLATFORM=wayland`、`PANTA_TEST_NATIVE_VIEWPORT=1` 和 `QT_QUICK_CONTROLS_STYLE=Basic`。3 项通过，无跳过；测试程序已退出。该用例在真实 VTK 子窗口中将一个合成三角形的点标量更新三次，等待 `frameSubmitted`，并检查同一几何下相机操作及替换几何后的交互状态。`/usr/bin/time` 记录整个测试进程 1.10 s，峰值 RSS 约 233 MiB。这个总时间包括窗口创建、相机动画与退出，不能用作单次字段切换延迟。

现有 `vtu_field_performance` 只计 Rust 快照，`project_stl_viewport_gpu_benchmark` 计 STL 文档切换到 VTK 提交。PVD 工程的字段／帧切换以及跨网格修订请求没有连接到现有真实窗口计时入口。上述视口用例使用本轮前已构建的测试程序，模拟快照并无真实 PVD 资产。当前工具也无法枚举并绑定 Wayland 窗口 ID。真实工程字段／帧切换到帧提交的端到端 p50/p95、跨修订计时和按实际窗口 ID 的交互验收仍未完成。
