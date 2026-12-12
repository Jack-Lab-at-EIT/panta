# 225 — 截面与四面体质量计算并行

- 状态：planned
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

待实施。实现变更在对应仓库根目录执行实际存在的受影响检查，按上述场景补行为回归与同机 Release 对照。记录工具链、依赖、命令、样本及限制。性能数据经独立评审后作为启用依据。
