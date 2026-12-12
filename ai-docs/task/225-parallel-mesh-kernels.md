# 225 — 截面与四面体质量计算并行

- 状态：in-progress
- 阶段：多核性能
- 依赖：[139](139-tetrahedral-plane-section.md)、[157](157-mesh-quality-and-asset-performance.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

对 `panta-mesh` 截面和四面体质量的可独立循环验证受控分块。

局部计算、依据原顺序归并。Rayon 仅在实测受益时接入。复用 [140](140-resident-mesh-section-scheduling.md) 已落地的无窗口 Rust 后台入口，并实测串行合并、精确分位与内存带宽的上限。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [ ] 比较小网格和百万 Tet4 的延迟、扩展性与额外内存。
- [ ] 串并结果保留公共面归属、点和三角形编号、首个错误、极值首索引和精确分位定义，覆盖共面和退化输入。
- [ ] 通过现有 CLI 和 Rust 后台入口验证截面与质量定位，因新请求或关闭取消的任务无迟到发布。截面真实窗口验收随 140 恢复。

## 验证计划与结果

### 候选评估（2026-12-12）

- 调用路径：质量统计由 `panta-core::project::step_mesh::generated_step_mesh_quality` 调用；截面由该模块的导出路径和 `step_mesh/section.rs` 的常驻后台任务调用。`panta-cli` 不直接调用这两个 `panta-mesh` 函数。
- 确定性约束已按当前实现核对：截面按输入 Tet 顺序写入点和三角形 ID，按排序后的点 ID 去重三角形并保留首个来源；缺节点和非有限三角形错误按遍历顺序返回。取消检查当前在每 256 个 Tet 及结束处执行。质量错误按首个坏 Tet 返回，严格比较保留首次极值索引；p05/p50/p95 使用 `floor((N - 1) × p)` 的精确秩选择。已有单元测试覆盖公共面、点/边相切、输入无效及精确秩小样本；当前未修改这些契约。
- 基线：本机 x86_64 AMD Ryzen 7 9700X（8 核 / 16 线程），Rust Release 临时 harness 依赖本地 `panta-mesh`，离线构建。10k 个断开 Tet4 的质量 p50 为 1.22 ms，全部切中的截面为 3.19 ms；1M 个断开 Tet4 质量 p50 为 124.93 ms、截面 723.12 ms；1M 个共享相同四节点 Tet4 质量 p50 为 116.73 ms、截面 163.17 ms。截面两种大输入分别体现输出多和重复面去重成本，均为合成负载，不代表真实网格分布。
- 质量候选：临时 harness 以固定连续块用 `std::thread::scope` 计算逐 Tet 指标，按块号拼回输入顺序，再串行执行同一定义的精确分位选择。1M Tet4 的 p50：1/2/4/8 个 worker 分别为 105.33 / 56.88 / 33.64 / 31.41 ms。此微基准只证明指标循环有并行收益；没有实现生产错误传播和取消语义，也没有对峰值 RSS 与多任务重叠做验收。
- 决策：暂不提交生产并行实现。截面需要保留 `PointKey` 并增加稳定的跨块点/三角形归并；质量虽有明确计算收益，但 `panta-mesh` API 没有线程预算入口，按每次调用临时创建线程会绕过 CPU 预算并在并发工程操作时过量订阅。按[多核计算设计](../modules/cpu-parallelism.md)，应先由 Panta 编排层提供受控预算/执行器，再把预算接入两条路径。当前实现及语义保持不变，验收项仍未完成。
- 可复测命令：从仓库根目录执行 `cargo build --offline --release --manifest-path /tmp/panta-task225-bench/Cargo.toml`；样本运行使用 `flock /tmp/panta-quick-wins-perf.lock /tmp/panta-task225-bench/target/release/panta-task225-bench`。临时 harness 位于 `/tmp/panta-task225-bench`，不是仓库文件。构建不占用性能采样锁；本次无生产代码变更，未运行 Rust 测试。
