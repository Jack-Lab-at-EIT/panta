# 202 — OCCT SDK 升级

- 状态：planned
- 阶段：CAE 接入基础维护
- 依赖：[038](038-native-sdk-artifact-production.md)、[204](204-remove-netgen-backend.md)
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-09

## 目标与范围

Panta 移除 Netgen 直接依赖后，在外部 SDK 仓库发布独立的 OCCT 制品并升级 Panta 的 OCCT 8.0.1 基线。8.0.2 是已试验的候选，实施时复核最新可用的稳定版。Gmsh 网格进程继续使用其发行版自带的 OCCT。[OCCT 8.0.2 发布说明](https://github.com/Open-Cascade-SAS/OCCT/releases/tag/V8_0_2)

## 实施与验收

- [ ] 在外部 SDK 仓库退役独立 Netgen 构建与 OCCT/Netgen 配对发布入口，保留旧发布归档供已锁定的版本下载。
- [ ] 在三平台优先验证可用的兼容预编译制品，其余平台从锁定版本的源码构建。验证 CMake 配置重定位与运行库加载，使用新标签发布。
- [ ] 更新 Panta 的平台归档校验值和版本检查。核对旧 `.pbrep` 工程重开，验证 STEP、IGES、单位、装配变换、面身份、缝合修复及重新划分。
- [ ] 在支持平台比对预览和重新划分表现。以可分发样例核对面片完整、边界分组及解析体积。验证出现部署回归时可恢复上一版应用和对应 SDK 锁定。

## 验证计划与结果

从[依赖获取规范](../standards/dependency-acquisition.md)进入，运行受影响的构建、测试、三平台打包和独立评审。Panta 的依赖锁仍为旧基线。

2026-12-09 在 macOS arm64 用本地 OCCT 8.0.2 和 Netgen 6.2.2604 构建替换测试进程加载的动态库。原构建的几何导入和 Netgen 划分测试分别通过 36 项和 9 项。该试验覆盖本机运行时兼容性。替换 SDK 后重新编译、其他平台和发布制品待验。
