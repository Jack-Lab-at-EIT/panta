# 221 — Gmsh OpenMP 制品与 worker 线程限制

- 状态：in-progress
- 阶段：多核性能
- 依赖：[199](199-mesh-generation-worker-process.md)、[201](201-gmsh-mesh-backend.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

用 Panta worker 测量相同 Delaunay 配方的 OpenMP 收益。

[External / 非本仓库] sdk-packaging 交付与 OCCT ABI 配对的 OpenMP/HXT SDK，核实实际编译探测、运行库链接、许可证、加载路径、冷安装和制品哈希。同上游版本的新制品使用可与旧制品并存的发布标识，更新 Panta manifest 与 package.md 对应制品链接。Worker 使用显式全局和阶段线程上限，记录生效配置。继续使用 Delaunay。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

第一批 Panta 侧复用桌面和 CLI 共用的 worker 入口。通过启动环境 `PANTA_MESH_THREADS` 选择正整数线程上限。按 [220](220-cpu-budget-and-baselines.md#复杂-step-的产品入口对照) 采用单作业自动上限 6，受进程可用 CPU 减 1（至少 1）的总预算约束。Rust 在发布前校验 worker 实际配置的全局与阶段上限。超过 1 时要求运行库声明 OpenMP 能力，串行 SDK 返回清晰错误。请求版本递增。单线程继承历史配方身份，多线程用配方后缀区分上限且沿用现有工程 schema。消费同版本新版发行时同步更新 `openmp`，保持 Delaunay 选项和单线程配方。纯逻辑和 CLI 验证入口，本批无需 QML 原型。

桌面线程数设置作为同一任务的后续交互。Settings → General → Preferences 提供 Auto 和可用范围内的显式线程数。仅对新发起的网格任务生效，保存与取消沿用现有设置事务。先在[设置 HTML 原型](../../prototypes/shell/application-menu/settings-dialog.html)确认，再迁移 QML 和设置持久化。

原型已用 Firefox 检查布局，并在真实浏览器中验证编辑、切页保留草稿、保存、重开、取消及恢复 Auto。用户已确认迁移。桌面偏好保存在线程预算之外，构造请求时冻结实际上限。显式启动环境覆盖桌面偏好，跨机器读取偏好时按当前预算限制实际值。

Delaunay 采用分阶段线程限制。1D 与 2D 维持请求额度，全局及 3D 上限设为 1，1D/2D 的显式上限优先于全局值。网格配方修订递增以隔离新旧生成行为。

## 验收标准

- [ ] Linux、macOS、Windows 制品分别验证 OpenMP 真正启用、运行库随产物正确解析、现有配对 OCCT ABI 与 worker 冒烟通过。
- [ ] 每个对照点使用新工程或确认实际调用 worker 的入口，避免重用已有网格。复测原制品与新制品的 1 线程，再测 OpenMP 1/2/4/8 线程。分别报告 1D/2D/3D 和完整导入、转换及发布。
- [ ] 定义同参重用键与配方版本规则，让已发布历史网格可读，复用回执反映原产物身份。验证 STEP 和离散表面路径、局部尺寸、边界、取消、worker 失败及保留上一有效修订。
- [ ] 确认桌面设置原型后，验证显式线程数及恢复 Auto 跨重启保存、Cancel 撤销草稿、新任务生效和运行中任务配置稳定。

## 验证计划与结果

Panta worker 已实现线程配置、准入和校验。三平台 SDK 已正式发布，当前 Panta 固定该配对发行。Linux 安装包已验证，macOS 和 Windows 的 Panta 安装包验收仍待执行。

### 外部 SDK 进展

- 2026-12-12：本地 sdk-packaging 分支 `perf/gmsh-openmp` 为三平台配置 OpenMP，计划配对发布标识为 `sdk-occt-gmsh-8.0.2-4.15.2-openmp.1`。Linux 使用系统 `libgomp.so.1`。macOS 和 Windows 打包来自固定源码的 LLVM 21.1.8 OpenMP runtime。Windows 以 ClangCL 生产 Gmsh，保留与 MSVC OCCT 的 C++ ABI。SDK 生产可在 Panta 计算预算任务之前独立验证。
- Fedora Linux x86_64、GCC 16.2.1、CMake 4.4.3，基于 Panta 已缓存的配对 OCCT 8.0.2，使用固定 Gmsh 源码和 SDK 配方构建 Release。打包并重新解压到另一目录后，ELF 检出 `libgomp.so.1` 与 `$ORIGIN`，CAD/Delaunay、CAD/HXT 和离散表面自检通过，日志记录第二个 OpenMP 线程。该数据用于本机 SDK 能力验证。Ubuntu SDK CI、macOS、Windows、正式制品哈希与 Panta worker 基准仍待验。
- 候选 SDK 通过独立评审。提交 `e05080e` 已推送至 sdk-packaging 的 `perf/gmsh-openmp`，触发三平台且关闭发布。 [SDK CI](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48962315410)
- 同一 Fedora 环境，临时在 `LD_LIBRARY_PATH` 前置候选归档的重定位库目录，运行 Panta 已构建的 Debug `App.MeshCommands` CTest，1/1 通过。现有 worker 仍使用原配方和默认线程策略。此检查覆盖候选 SDK 的本地消费路径，正式制品固定值及多线程产品基准待验。

### Linux 候选 SDK 性能对照

同一 Fedora x86_64 主机（Ryzen 7 9700X，8 核 / 16 线程），以候选 Release 共享库驱动 Gmsh C++ API。固定 100×60×40 盒体，沿高度方向切出四个半径 5 的通孔，轴心取 x=25/75、y=15/45。无倒圆角，最小和最大网格尺寸均为 1.5。按 1D、2D、3D 依次调用 `generate`，各阶段取三个独立进程的墙钟中位数。几何构造、结果转换和工程发布在计时之外。

| 3D 算法 | 线程 | 2D，s | 3D，s | Tet4 范围 |
|---|---:|---:|---:|---:|
| Delaunay | 1 | 0.2010 | 2.464 | 310,232 |
| Delaunay | 2 | 0.1096 | 2.464 | 310,232 |
| Delaunay | 4 | 0.0570 | 2.418 | 310,232 |
| Delaunay | 8 | 0.0438 | 2.440 | 309,858–310,235 |
| HXT | 1 | 0.2007 | 0.266 | 271,260 |
| HXT | 2 | 0.1062 | 0.204 | 271,453 |
| HXT | 4 | 0.0554 | 0.153 | 269,920–270,405 |
| HXT | 8 | 0.0467 | 0.149 | 269,996–270,625 |

1D 均不足 1.1 ms。在此输入中，同配方 Delaunay 的 2D 吞吐随线程增长，3D 耗时相近。HXT 的 3D 在 1 线程下已明显更短，4 至 8 线程的差距较小。算法稳健性和质量验收见 [222](222-gmsh-hxt-evaluation.md)。

### Panta worker 运行验证

- Fedora Linux x86_64，运行 `cargo build --locked` 后，用已构建的原生 CLI 对 10×20×30 mm 的盒体 STEP 设置最大边长 2 mm。现有串行制品下显式请求 2 线程，返回缺少 OpenMP 的诊断，工程清单 SHA-256 保持一致。
- 临时用 `LD_LIBRARY_PATH` 加载本地 OpenMP 候选，再以相同输入和 2 线程运行 `panta mesh generate`，提交配方 `gmsh-4.15.2-delaunay-r1-t2`。随后用串行制品和显式 1 线程生成 `gmsh-4.15.2-delaunay-r1`。两项资产均可用 `panta mesh list` 读取。候选路径验证独立于正式 SDK 固定值。
- 测试覆盖单线程与 OpenMP 默认策略、加权准入、等待取消、线程配置回执及不同线程上限的同参复用隔离。

- Linux `cargo verify-changed` 的格式、Clippy、native 静态检查、分层和 Rust 测试通过。CTest 为 157/159，Gmsh 窄环查重和 `App.MeshCommands` 通过。其余两个失败为 [218](218-fedora-wayland-desktop.md) 已在相同基线复现的 QML 工具栏 0.5–1 像素偏差。Panta Rust、native 分领域和最终独立评审通过。

### SDK 正式交付

- 首轮 macOS 和 Ubuntu 通过。Windows 的 LLVM 运行库构建生成了 `libomp.dll` 与 `libomp.dll.lib`，上游安装步骤尝试读取未生成的 `libomp.lib`。修复直接安装同次链接产物，并在配对构建前验证运行库安装。工作分支的重复试跑已取消。 [首次 CI](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48962315410)
- SDK PR 已 squash 合并到 `main` 的 `e40a13f`。首轮正式 CD 的 macOS 和 Ubuntu 构建及重定位自检通过。Windows 通过 OpenMP 探测后，Gmsh 编译因覆盖 CMake 平台默认参数、丢失 `WIN32` 宏而失败，发布步骤跳过。 [SDK PR #4](https://github.com/Jack-Lab-at-EIT/sdk-packaging/pull/4) · [首轮正式 CD](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48966716130)
- SDK 修复用 CMake 的语言初始化参数追加 OpenMP 头路径，保留工具链默认参数。本地 Windows 目标 C/C++ 对象验证了带空格的头路径、平台宏和 LLVM OpenMP 调用。修复已合并到 `main` 的 `59ae40b`，重启正式 CD。 [SDK PR #5](https://github.com/Jack-Lab-at-EIT/sdk-packaging/pull/5) · [第二轮正式 CD](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48970356311)
- 第二轮正式 CD 的 Ubuntu、macOS 和 Windows 构建与配对归档重定位自检全数通过。Release 已发布，核对目标为 `59ae40b`，含三平台的 Gmsh／OCCT 归档、完整对应源码及配方归档，共 18 项含 SHA-256。 [正式 SDK 制品](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-occt-gmsh-8.0.2-4.15.2-openmp.1)

### 正式制品接入与桌面设置

- Panta 锁定 `openmp.1` 的三平台配对归档，逐项核对 Release API 和发布校验文件。Linux 本地实际下载的两个归档也独立计算并校验 SHA-256。macOS 和 Windows 的交付脚本检查包内 LLVM OpenMP 运行库及许可证。Ubuntu 宿主依赖清单包含 `libgomp1`。
- Fedora Linux x86_64，`cargo build --locked`、Release 安装及 `package-mesh-worker` 冒烟通过。未设置库路径时，安装包从 `lib/` 加载配对 Gmsh 与 OCCT，从系统加载 `libgomp.so.1`。安装版按任务 220 的复杂 STEP 生成并读取网格，Auto 记录 `gmsh-4.15.2-delaunay-r1-t6`，显式 4 线程记录 `gmsh-4.15.2-delaunay-r1-t4`。1.1 mm 的 Auto 产物包含 1,487,845 个 Tet4，并通过安装版质量查询。
- `QtAdapter.UserSettingsStore`、`Qml.SettingsLanguageSwitch`、`App.MeshCommands` 和定向 QML `settings_general_preferences_apply_and_rollback` 通过。覆盖 Auto 文案、数字草稿切页、保存失败回滚、取消、重开恢复及 Linux 持久化。Wayland 桌面以隔离配置启动并退出，当前 AT-SPI 只枚举应用根节点，真实窗口中的设置操作未自动完成。
- `cargo verify-changed` 的格式、静态检查和 Rust 测试通过。CTest 157/159 通过，`Qml.RibbonPanels` 和 `Qml.ShellModuleLoads` 仍复现 [218](218-fedora-wayland-desktop.md) 登记的 offscreen Ribbon 几何断言。后者的 Preferences 子用例通过。
- 独立分领域检查发现下拉框收起时缺少文本角色，修复并复验 Auto 与数字显示。独立终审核对了旧设置读取、线程请求冻结、制品固定值和安装规则，未发现阻塞问题。包含新字段的设置快照按当前版本读取，旧二进制的严格字段校验在降级时会拒绝该字段。

### 三平台正式 SDK 与当前运行限制

- 正式 Release API 已确认 tag 指向 sdk-packaging `59ae40bba88af762b7788ba74a5e48b08a93d2a4`，提供 Linux x86_64、macOS arm64、Windows x86_64 三组 OCCT 8.0.2 / Gmsh 4.15.2 配对归档。三平台校验文件、源码及 recipe 均随 release 发布。该核对确认资产和发行标识存在，macOS 与 Windows 的真实宿主动态加载及 Panta worker 自检还未在本轮运行。
- 正式 Linux 安装树通过 Panta release worker 加载 `libgmsh.so.4.15.2` 和配对 OCCT 8.0.2。动态链接解析 `libgomp.so.1`，归档 `$ORIGIN` 搜索路径工作。Panta CLI 自动线程提交了 `gmsh-4.15.2-delaunay-r1-t6`，显式 4 线程提交了 `...-t4`，均可枚举和回读。具体墙钟曲线和复杂 STEP 输入见 [220](220-cpu-budget-and-baselines.md#复杂-step-的产品入口对照)。
- 当前配方在 Rust 侧冻结请求线程数，原生 worker 在生成前设置全局及 1D/2D/3D 三个上限，并将实效值写入回执核对。配方 revision 保留旧单线程身份，为多线程增加 `-tN`，避免旧网格与结果引用失效。`PANTA_MESH_THREADS`、偏好冻结和准入的错误路径有 Rust 单测。
- 本任务仍需 macOS 与 Windows 上实际 Panta 安装树、OCCT ABI、OpenMP 运行库及 worker 冒烟。当前 Linux 本机验收不能替代两种宿主的动态加载，也不能关闭首项验收。

### Delaunay r2 阶段额度

核对 Gmsh 4.15.2 源码的 `Generator.cpp` 和 `meshGRegionHxt.cpp`。1D/2D 的显式上限覆盖全局值，传统 Delaunay 只需单次 `generate(3)`。worker 生成前后回读四项配置，r2 的全局与 3D 上限为 1。1D/2D 使用请求值。回执保留最高阶段额度，旧配方 r1 与新配方 r2 分开标识资产。

对正式 Linux SDK 的 59 面 STEP，固定 1D/2D 额度为 6，最大边长 2.0 mm，按 3D 额度 6／1 交错各运行五次。2D 墙钟中位数为 74.76／74.84 ms，CPU 时间为 415.71／412.68 ms。3D 为 1.906／1.812 s，`generate(3)` 整次为 2.325／2.284 s，进程用户 CPU 为 2.78／2.68 s。序列间单元数有小幅波动。这组输入的主要结论是压低 3D 额度后维持 2D 吞吐。

本机当前 worker 的 CAD、重划分和保留离散壳、开壳拒绝回归均通过。CLI 用同一 STEP 生成 r2，并核验旧 r1 的网格质量仍可读取。终审复查了单次生成调用、回执核对和放弃仅设置 `Mesh.MaxNumThreads3D` 的候选。上游复评条件见 [CAE 多核设计](../modules/cpu-parallelism.md#gmsh-delaunay-升级复评)。

Panta 的网格生成入口输出三维 Tet4。边和面是 3D 网格的前置阶段，与体网格分别设置。体网格 Auto 为 1，因为传统 Delaunay 的主要体填充在代表性单体上提速有限。支持 OpenMP 的 SDK 允许用户选择更高额度，传给全局和 3D 上限，可影响读取全局值的相关阶段。准入覆盖两档最大值。体网格额度 1 保持旧配方身份，其他额度使用 `-vN` 后缀。

2026-12-13，在 Fedora 本机的正式 Linux SDK 上，以隔离的 QSettings 与独立工程运行 Debug `panta mesh generate`。同一 `box_mm.step`、最大边长 4 mm，保存边界 1 ／体网格 2 时生成 `gmsh-4.15.2-delaunay-r2-v2`，两项均为 1 时生成 `gmsh-4.15.2-delaunay-r2`。无法识别的设置 schema 回退 Auto，生成 `gmsh-4.15.2-delaunay-r2-t6`。三个工程均可用 `panta mesh quality` 读取；这些检查验证配置链路和资产身份，性能结论沿用单独的阶段基准。Rust 子进程测试验证 `OMP_THREAD_LIMIT` 覆盖两档中的较大值及拒绝不匹配的体网格回执。
