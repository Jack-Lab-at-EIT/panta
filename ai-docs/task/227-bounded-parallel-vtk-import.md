# 227 — PVTU 有界并行解码

- 状态：planned
- 阶段：多核性能
- 依赖：[170](170-parallel-vtk-import.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

降低大 PVTU 的读入时长，保留声明顺序和严格校验。

涉及 `panta-core`、`panta-file-exchange`、`native/vtk-io`。每个在途块独立 reader，先核实实际 SDK 下 reader 实例和全局设施的线程安全。以块数、解码字节与工作额度限制在途数据，声明顺序合并。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [ ] 串并结果的节点/单元/场顺序、全局 ID、ghost 和冲突诊断一致，重复块及坏块路径覆盖。共享入口的 PVTP 路径同时回归顺序、ghost、取消与错误处理。
- [ ] 块失败、来源替换或取消可回收资源，保持源校验和原子发布。报告读取、解码、合并各耗时及 RSS。
- [ ] 1/2/4/8 worker 在小块、多块和大块不均匀场景有数据，记录 VTK/TSan 可覆盖范围。

## 验证计划与结果

待实施。实现变更在对应仓库根目录执行实际存在的受影响检查，按上述场景补行为回归与同机 Release 对照。记录工具链、依赖、命令、样本及限制。性能数据经独立评审后作为启用依据。
