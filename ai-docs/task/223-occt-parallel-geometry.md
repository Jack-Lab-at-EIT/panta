# 223 — OCCT 显示三角化与自交检查并行

- 状态：planned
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
