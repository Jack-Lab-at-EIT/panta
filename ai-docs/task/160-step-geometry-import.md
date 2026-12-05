# 160 — STEP / STP 几何导入与工程资产

- 状态：planned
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

- [ ] 同一模型使用 `.step`、`.stp` 或大小写别名导入符合相同约定。毫米和米样例的尺寸正确。保存、移走源文件、重开、显示及合格零件的再次划分使用工程资产。
- [ ] 对纯 B-rep、纯三角化和组合输入明确给出保留内容与可用操作。组合输入核对面片变换与 B-rep 一致。可划分工况提交新体网格修订，保留先前修订。
- [ ] 文件损坏、受支持语义缺失、取消、来源变更、写入失败或切换工程时，原工程仍可打开，错误可定位到具体文件或阶段。
- [ ] 持久化标识、快照、导入和重开的回归通过。可见入口完成原型确认及真实窗口验收。

## 研究与验证记录

- 2026-12-05：核对 Panta 的 `panta-import`、OCCT adapter 和 STEP 网格命令，以及 `vtk-test` 的已实现命令与仍在规划的几何资产。已将设计写入[几何架构](../architecture/geometry.md)和[导入分层](../architecture/native-domain-boundaries.md)。
- 2026-12-05：macOS arm64 使用工作区 Debug 构建，从仓库根目录用托管 CTest 4.4.3 执行 `-R '^StepImport[.]|^App[.]MeshCommands$'`，9 项 STEP 读取和 1 项应用网格命令通过。验证覆盖现行读取及生成路线。
- 2026-12-05：独立评审发现原分层说明将所有 STEP 输出限定为几何资产。已同步为按读取内容发布 B-rep、表面网格或两者，复核通过。
- 当前为研究记录。三角化样例矩阵、内部几何载荷和通用导入尚待实现与验证。
