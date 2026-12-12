# 231 — yuki-kit 共享执行器与工具路径性能

- 状态：in-progress
- 阶段：多核性能
- 依赖：[217](217-yuki-kit-toolchain-consumers.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

与 Panta 的 CAE 内核分开度量共享执行器、制品供给和编译数据库。实际共性热点由 [External / 非本仓库] yuki-kit 持有。

用锁定的 `2a104d8` 对照 kit 既有基准，先验证短任务和空闲间隔下的启动/调度成本，再验证真实消费者。只有实测需要时评估 worker 短暂复用或改善临界区。下载与提取作为独立工具负载。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。另见[共享库评审](219-cpu-parallelism-review.md#yuki-kit-只读复核)。

## 验收标准

- [ ] 覆盖突发与稀疏队列、1/2/4/8 worker、多生产者及真实 Panta 调用。记录线程创建数、吞吐、队列 p50/p95、RSS、空闲 CPU 和关闭延迟。
- [ ] 若调整执行器，保留总在途准入、启动失败回滚、panic 回执、关闭排空和 worker 自等待保护。以两个实际消费者的测量支撑新公共抽象。
- [ ] 分开比较冷下载、缓存命中、SHA-256、解包和发布。单资产摘要保持标准 SHA-256，同一目标树的覆盖顺序与原子发布保持一致。仅在独立归档和明确资源预算下试验并发下载。

## 验证计划与结果

待实施。实现变更在对应仓库根目录执行实际存在的受影响检查，按上述场景补行为回归与同机 Release 对照。记录工具链、依赖、命令、样本及限制。性能数据经独立评审后作为启用依据。

2026-12-12，yuki-kit 已在 `b6f6eaa` 合并短时空闲 worker 复用，三平台默认与全 feature 测试及 Linux Miri 通过。Linux Release 短作业基准和 Panta 预检对照见 kit 任务 012。工具安装仍需冷缓存阶段测量，Panta 的依赖升级待实施。 [kit PR](https://github.com/Jack-Lab-at-EIT/yuki-kit/pull/5) · [kit CI](https://github.com/Jack-Lab-at-EIT/yuki-kit/actions/runs/48974192279)
