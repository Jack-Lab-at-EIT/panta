# 160 — STEP / STP 几何导入与工程资产

- 状态：done
- 阶段：CAE 导入扩展
- 依赖：[088](088-mesh-asset-sidecar-storage.md)、[126](126-native-shape-repository-and-netgen-reuse.md)、[135](135-step-volume-mesh-for-molding.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 目标与现状

将 `.step` 和 `.stp` 接入普通工程导入。导入后的零件可显示、保存和重开。可划分体网格的几何可作为现有 Mesh Tool 的输入。已提供的可用离散数据应沿用，并且保留它来自原文件的身份。

Panta 已识别两个扩展名。任务 126 提供 OCCT 读取和进程内 shape 句柄，任务 135 已有 `mesh generate <工程> <源.step> <最大尺寸-mm>`，入口从 STEP 生成 `.pmesh` 体网格。普通桌面导入仍接 STL。已有 STEP 网格生成及来源快照不等同于持久化的 B-rep 零件。

[External / 非本仓库] `vtk-test` 在已核对的提交 `0d7911c` 有桌面「从 STEP 生成体网格」命令。该命令保存生成网格，`vtk-test` 的独立 STEP 几何资产任务 008 仍为 draft。可参考请求、取消和工程发布接线，几何持久化需要在 Panta 单独验证。 [生成命令](https://github.com/Yuki-Nagori/vtk-test/blob/0d7911c244d9d531ad00bfb7db681d7d2be6eab1/ai-docs/task/023-step-netgen-volume-command.md) · [几何导入计划](https://github.com/Yuki-Nagori/vtk-test/blob/0d7911c244d9d531ad00bfb7db681d7d2be6eab1/ai-docs/task/008-step-project-workflow.md)

## 范围与实施顺序

1. 用已锁定的 OCCT 验证毫米和米的 B-rep、纯三角化 STEP、同时含 B-rep 和三角化的 STEP。记录读出层级、坐标变换和丢失项，用结果确定首批承诺的 STEP 实体范围。OCCT 文档区分附着在形状上的 `Poly_Triangulation` 和精确形状。查阅日期为 2026-12-05。 [OCCT STEP Translator](https://occt3d.com/dev/doc/overview/html/occt_user_guides__step.html)
2. 验证版本化的内部几何载荷。首选候选是将 OCCT B-rep 二进制数据包在 Panta 自有格式和版本约束中，实测单位、归档往返和锁定 SDK 读回后再定案。Rust 拥有工程几何 ID、修订、来源摘要和发布事务。C++ 持有 shape，负责读取、存取和显示离散化。源 STEP 的工程重开独立性必须有实测。
3. 对有 B-rep 的模型保存几何，并将匹配的内嵌三角化用于显示或保存为关联的表面网格。只有三角化时导入表面网格，标注可用能力。有效分析网格的复用和结果场归 [161](161-mesh-and-result-import.md)。面片是否适合作为 Solid 3D 的划分输入取决于已验证的闭合和网格生成条件。
4. 接入共用导入入口、零件列表和 Mesh Tool。保持现有工程的 STL 与 STEP 网格读取行为。解析/生成后台化，工程关闭、切换、来源修改和取消后的迟到结果由 Rust 拒绝。可见交互先在 [HTML 原型](../../prototypes/shell/README.md)验收。

首期复用现有 OCCT 基础阅读路径。装配层级、名称、颜色是否需要 STEPCAF/XDE 以及 IGES 支持，在取得相应文件样例和验收需求后确定。当前单型腔 Netgen 的适用范围独立于几何导入范围。

[163](163-geometry-mesh-and-result-export.md) 使用这里验证的 B-rep 载荷进行 STEP/STP 导出。导入任务先确定保存、重开与几何保真。

## 验收

- [x] 同一模型使用 `.step`、`.stp` 或大小写别名导入符合相同约定。毫米和米样例的尺寸正确。保存、移走源文件、重开、显示及合格零件的再次划分使用工程资产。
- [x] 对纯 B-rep、纯三角化和组合输入明确给出保留内容与可用操作。组合输入核对面片变换与 B-rep 一致。可划分工况提交新体网格修订，保留先前修订。
- [x] 文件损坏、受支持语义缺失、取消、来源变更、写入失败或切换工程时，原工程仍可打开，错误可定位到具体文件或阶段。
- [x] 持久化标识、快照、导入和重开的回归通过。可见入口完成原型确认及真实窗口验收。

## 研究与验证记录

- 2026-12-05：核对 Panta 的 `panta-import`、OCCT adapter 和 STEP 网格命令，以及 `vtk-test` 的已实现命令与仍在规划的几何资产。已将设计写入[几何架构](../architecture/geometry.md)和[导入分层](../architecture/native-domain-boundaries.md)。
- 2026-12-05：macOS arm64 使用工作区 Debug 构建，从仓库根目录用托管 CTest 4.4.3 执行 `-R '^StepImport[.]|^App[.]MeshCommands$'`，9 项 STEP 读取和 1 项应用网格命令通过。验证覆盖现行读取及生成路线。
- 2026-12-05：独立评审发现原分层说明将所有 STEP 输出限定为几何资产。已同步为按读取内容发布 B-rep、表面网格或两者，复核通过。

## 2026-12-05 实施

先更新[工程导入原型](../../prototypes/shell/open-project/open-project.html?import&example=step)，在同一入口选择 STL、STEP、STP。STEP 根据文件单位显示毫米尺寸并区分几何和表面网格。保留导入与显式划分网格两个操作。原型只用合成数据，确认后再迁移 QML。

后台几何适配先验证锁定 OCCT 的精确几何、内嵌三角化与二进制往返。自动检查使用可分发样例。私有样本只在本机以临时目录验证，结果只记录通过数和能力分类。

- macOS arm64 的 Edge 原型验证覆盖三种 STEP 预览、STL 选项、扩展名拦截、帮助、取消与提交跳转。用户已确认按原型迁移 QML。
- macOS arm64 的 OCCT 8.0.1 合成 AP242 验证，精确几何加内嵌面片读出 6 个几何面和 12 个三角形，纯离散输入读出 1 个三角形。`BinTools` 版本 4 往返保留面片计数和包围盒。本机私有 STEP 样本的读取和二进制往返均通过，全部为精确几何输入。
- 工程 `.pbrep` v1 持有 BinTools v4 载荷。`.pmesh` 显示表面和可选 `.pbrep` 共享清单提交，几何读回校验摘要。撤走源文件后从工程内读取表面用于显示，并从保存的几何为单个有效闭合实体生成新体网格。
- 独立评审发现损坏的内嵌三角形可能静默丢弃，且取消 STEP 预览会遗留无界后台任务。已改为拒绝损坏面片，使用单 worker 并在读取和交接阶段检查取消。复核通过。OCCT 已进入的计算会自然结束，过期结果丢弃。
- macOS arm64 的 `cargo build --locked` 成功；真实 Panta 窗口通过合成 STEP 转入、组合预览、毫米尺寸与 VTK 模型显示的检查。应用在验收结束后关闭。
- macOS arm64 的聚焦验证通过。`cargo test --locked -p panta-core -p panta-ffi --lib` 通过 194 项；托管 CTest 执行 `-R '^StepImport[.]|^ProjectViewModelExternalSyncTest[.]StepImportReopensAndUsesSavedGeometryForMeshTool$|^App[.]MeshCommands$'` 通过 15 项，覆盖源文件撤走后的重开、从内部几何划分、取消、变源、AP242 装配变换和损坏面片。
- `cargo verify-changed` 的格式、Clippy、native 静态检查、分层、QML lint 和 Rust 测试通过；CTest 首轮 101/103 项通过。更新中文导入过滤器断言后 `Qml.ShellModuleLoads` 复验通过，新增的装配面片越界用例通过。`QtAdapter.UserSettingsStore` 在允许写入随机隔离偏好项的环境中复验通过。真实窗口验收在 macOS 完成。
