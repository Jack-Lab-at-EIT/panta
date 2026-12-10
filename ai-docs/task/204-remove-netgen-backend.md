# 204 — 移除 Netgen 直接依赖

- 状态：done
- 阶段：CAE 接入基础维护
- 依赖：[201](201-gmsh-mesh-backend.md) 的默认后端接入
- 优先级：T0
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-11

## 目标与范围

移除 Panta 对 Netgen 的直接依赖，使用 [Gmsh](201-gmsh-mesh-backend.md) 生成新网格。SDK 仓库的配对制品退役随 [OCCT 升级](202-occt-sdk-upgrade.md)推进。

## 实施与验收

- [x] 核对桌面、命令行、精确几何、闭合 STL、同参复用与取消。macOS 验证已有 Netgen 网格和结果的读取、显示、导出与分析绑定。
- [x] 移除 Netgen 适配、构建依赖、部署与运行库检查，以及仅面向 Netgen 的例外清理与测试配置。[Netgen 销毁 workaround](079-remove-netgen-mesh-cleanup-workaround.md)随适配层移除。
- [x] 核对三平台应用包的安装文件和二进制依赖，确认独立 Netgen 库未随包安装或链接。Gmsh 官方 SDK 的内置选项已记录，旧版归档仍可下载。

## 验证计划与结果

以替代前后的同一组夹具和历史工程做对照，运行受影响验证与三平台安装包检查。已移除 Netgen native adapter 及 CXX 网格 DTO、SDK 声明、部署路径、测试目标和 sanitizer 例外。SDK 仓库已合并 Netgen 构建清理，Panta 的制品锁定与验证由 [202](202-occt-sdk-upgrade.md)跟踪。

macOS arm64 正式配对 SDK 的 Panta Release 包通过 worker 冒烟。安装树与 worker 的动态依赖中无独立 Netgen 运行库，桌面程序的动态依赖中无 Gmsh。

### 交付收尾

- [PR #161](https://github.com/Jack-Lab-at-EIT/panta/pull/161) 移除了 Panta 的 Netgen 生产代码、构建和发行入口。官方 Gmsh SDK 的 Netgen 构建选项与正式配对 SDK 的裁剪结果见 [201](201-gmsh-mesh-backend.md)。旧版三平台 Netgen / OCCT 归档可下载且匹配原锁定摘要，详见 [202](202-occt-sdk-upgrade.md)。
- 2026-12-11 在 macOS arm64 用迁移前的 Netgen 6.2.2604 安装包生成合成盒体的 `mesh-step-r1`。当前 Gmsh 安装包打开副本，读取相同质量统计并导出 VTU，生成新修订后仍能读取原网格。
- 当前桌面重开迁移前的两个合成工程。旧分析网格显示 222 个四面体，重划后显式绑定保持有效。历史 Fill 的修订 3、4 均能显示压力场并导出第 2 帧。定向 CTest 持续覆盖桌面与 CLI 生成、同参复用、取消及历史结果。Linux、Windows 整套旧工程的窗口验收由 [207](207-legacy-project-package-validation.md) 承接。
- 使用 `llvm-readobj --needed-libs --coff-imports` 和安装树文件名核对 macOS、Linux、Windows 制品，分别检查 159、192、165 个二进制文件。三组制品均使用 OCCT 8.0.2 与 Gmsh 4.15.2，独立 Netgen 文件和依赖检查通过。`panta-mesh-worker` 链接 Gmsh，桌面程序保持独立。Linux 和 Windows 制品来自 [main 安装包复验](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48604153717)，自动化防回归由 [207](207-legacy-project-package-validation.md) 承接。
