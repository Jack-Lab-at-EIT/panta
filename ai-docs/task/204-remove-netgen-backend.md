# 204 — 移除 Netgen 直接依赖

- 状态：planned
- 阶段：CAE 接入基础维护
- 依赖：[201](201-gmsh-mesh-backend.md) 的完整替代验收
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-09

## 目标与范围

Gmsh 通过替代验收后，移除 Panta 的 Netgen 调用和直接依赖。SDK 仓库的配对制品退役随 [OCCT 升级](202-occt-sdk-upgrade.md)推进。Gmsh 官方制品可包含内置 Netgen 模块，使用 [Gmsh 接入](201-gmsh-mesh-backend.md)确定的算法和优化参数。

## 实施与验收

- [ ] 以 Gmsh 验收报告为开工条件，核对桌面、命令行、精确几何、闭合 STL、同参复用与取消路径均可用。确认历史网格和结果在没有 Netgen 运行库的环境中仍可打开、显示和分析。
- [ ] 移除 Netgen 适配、构建依赖、部署与运行库检查，以及仅面向 Netgen 的例外清理与测试配置。过渡期继续消费配套 SDK 当前锁定的 OCCT 归档。若 [Netgen 销毁 workaround 清理](079-remove-netgen-mesh-cleanup-workaround.md)仍待处理，随适配层移除同步更新任务和索引。
- [ ] 验证三平台应用包不安装或动态加载独立 Netgen 运行库，并记录 Gmsh 官方制品报告的内置功能。确认旧锁定版本的制品仍可下载，并把 SDK 清理交给 OCCT 升级任务。

## 验证计划与结果

以替代前后的同一组夹具和历史工程做对照，运行受影响验证与三平台安装包检查。Gmsh 通过验收前保留现有 Netgen 路径。
