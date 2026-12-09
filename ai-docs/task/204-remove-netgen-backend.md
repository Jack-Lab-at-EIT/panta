# 204 — 移除 Netgen 直接依赖

- 状态：in-progress
- 阶段：CAE 接入基础维护
- 依赖：[201](201-gmsh-mesh-backend.md) 的默认后端接入
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-09

## 目标与范围

移除 Panta 对 Netgen 的直接依赖，使用 [Gmsh](201-gmsh-mesh-backend.md) 生成新网格。SDK 仓库的配对制品退役随 [OCCT 升级](202-occt-sdk-upgrade.md)推进。

## 实施与验收

- [ ] 核对桌面、命令行、精确几何、闭合 STL、同参复用与取消路径均可用。确认历史网格和结果在没有 Netgen 运行库的环境中仍可打开、显示和分析。
- [x] 移除 Netgen 适配、构建依赖、部署与运行库检查，以及仅面向 Netgen 的例外清理与测试配置。[Netgen 销毁 workaround](079-remove-netgen-mesh-cleanup-workaround.md)随适配层移除。
- [ ] 验证三平台应用包不安装或动态加载独立 Netgen 运行库，并记录 Gmsh 官方制品报告的内置功能。确认旧锁定版本的制品仍可下载，并把 SDK 清理交给 OCCT 升级任务。

## 验证计划与结果

以替代前后的同一组夹具和历史工程做对照，运行受影响验证与三平台安装包检查。已移除 Netgen native adapter 及 CXX 网格 DTO、SDK 声明、部署路径、测试目标和 sanitizer 例外。SDK 仓库已合并 Netgen 构建清理，Panta 的制品锁定与验证由 [202](202-occt-sdk-upgrade.md)跟踪。

macOS arm64 正式配对 SDK 的 Panta Release 包通过 worker 冒烟。安装树与 worker 的动态依赖中无独立 Netgen 运行库，桌面程序的动态依赖中无 Gmsh。Linux 和 Windows 的 Panta 安装包及历史工程待复验。
