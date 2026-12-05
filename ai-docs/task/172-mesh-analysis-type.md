# 172 — 在 Mesh 中选择分析网格类型

- 状态：done
- 阶段：应用平台扩展
- 依赖：[092](092-plan-analysis-sequence-and-mesh-settings.md)、[146](146-solid-3d-gui-filling.md)、[147](147-volume-mesh-revisions.md)、[160](160-step-geometry-import.md)、[161](161-mesh-and-result-import.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-05 / 2026-12-06

## 目标与范围

通过 `Import` 导入文件时，根据内容识别几何、网格和结果，并保留文件所需的单位确认。新导入零件的目标分析网格类型初始为空。`Home → Create` 的分析类型下拉和 `Mesh Tool → Analysis mesh type` 都设置当前零件的同一项选择。`Home → Mesh` 和 `Plan tasks → Mesh` 打开网格工具。`Analysis Sequence` 继续管理分析阶段。

- STL 和可划分的 STEP 实体在选择 `Solid 3D` 后可生成体网格。对象能否生成体网格由源资产检查决定。
- VTU 显示已导入的单元。具备当前求解要求的四面体网格可在选择 `Solid 3D` 后直接供分析使用，结果仍关联原始网格。仅含表面单元的 VTU 可查看，按当前能力禁用 3D 充填。
- 目前只开放 `Solid 3D`。`Dual Domain` 和 `Midplane` 作为不可用选项展示，其网格生成与求解实现在本次范围之外。
- 持久化的分析目标与资产真实网格类型分开。应用重开恢复已保存的显式选择。导入流程去掉目标类型请求、默认值和对应的求解能力检查。保留原有网格修订和历史结果关联，按实际工程格式标注支持范围，不新增旧工程迁移代码。
- 最终评审跟进：命令层说明同步现有 STL 导入参数，任务验收记录保留经过确认的原型和分支实现状态。

## 实施与验收

- [x] 在 [Import](../../prototypes/shell/open-project/open-project.html?import&example=stl) 与 [Mesh Tool](../../prototypes/shell/imported-project/imported-project.html?mesh-tool) 原型演示导入、选择、生成和切换零件。
- [x] 在 [已有四面体网格](../../prototypes/shell/imported-project/imported-project.html?mesh-tool&source=volume) 与 [导入表面网格](../../prototypes/shell/imported-project/imported-project.html?mesh-tool&source=surface) 原型检查能力差异。
- [x] 用户已确认原型。本分支已迁移确认后的界面和流程。
- [x] 迁移到 QML 与领域层。Rust 负责按零件持久化与能力校验，CXX 映射类型，QML 展示选项及可用性。
- [x] 在 macOS 桌面验证 STL、STEP、VTU 导入，体网格生成和预览，以及重开后的分析类型与 VTU 字段。
- [x] 完成求解准入、网格修订、历史结果和界面交互的回归检查，记录独立评审及受影响检查。

## 相关说明

- [HTML 原型工作流](../../prototypes/shell/README.md)
- [网格架构](../architecture/mesh.md)
- [分层规则](../standards/layering.md)
- [代码生命周期](../standards/code-lifecycle.md)
- [验证与评审](../standards/validation-and-review.md)

## 桌面迁移范围

- 工程清单在各零件的方案中记录显式选择，缺少条目表示未选择。`ImportRecord` 的 `mesh_type` 保留解析后的来源能力，原有 schema 5 工程可继续重开。新入口移除导入时的分析网格类型参数与默认值。选择前已经存在的体网格及历史结果仍可查看。
- `Solid 3D` 由 Rust 根据来源能力准入。STL 和可划分 STEP 生成分析网格，具备求解条件的 VTU 复用原网格。选择设置经后台事务提交，写入失败保留当前选择。
- `Home → Create` 与 Mesh Tool 的分析类型选择共用同一后台命令。`Analyze` 和浇口设置使用已提交的类型。本次开放 `Solid 3D`。
- 网格工具将操作放在上方、网格参数放在下方。`Mesh Now` 创建网格修订，`Preview` 查看已导入或已生成的体网格，`Help` 展开说明，`Cancel` 取消生成或退出工具。已有体网格的 VTU 显示来源与单元数，支持生成体网格的几何直接显示全局边长。面板标题显示当前操作。
- 工具切换需要多个可用工具，快捷键设置需要可编辑的键位，参数页签需要多组可切换的参数。当前网格工具直接显示可用的设置。生成前的边界节点预览、表面划分后暂停、浇口局部加密和四面体算法选择需要对应网格能力，留待单独实现。
- Home 类型下拉随当前零件更新。未选时使用通用网格图标，Solid 3D 使用 Panta 内部绘制的四面体图标。原型 symbol、QML SVG 和图标清单同步。[图标规范](../standards/icons.md)
- 本分支代码评审覆盖工程重开、体网格目录和分析状态同步。零件及其体网格修订按来源索引，保留排序、准入与诊断规则。分析类型提交新修订后刷新工程树的分析标记，重复确认当前类型保留既有目录。

## 验证记录

- 2026-12-05：在 macOS arm64 的 Chromium 中渲染并检查原型。STL、STEP 与 VTU 导入后分析类型为空。STL、STEP 选择 `Solid 3D` 后可生成示例体网格。含四面体的 VTU 可直接预览，表面 VTU 禁用 3D 分析。检查 VTU 单位确认及不同零件的选择隔离。
- 独立评审发现网格修订示例会覆盖其他零件的类型文案，已导入结果也会遮住网格预览。修复后用 Chromium 复验切换零件及从温度结果返回网格预览。相关脚本 `node --check` 与 `git diff --check` 通过。
- 2026-12-06：在 Chromium 复验 Home 类型菜单与 Mesh Tool 同步、不同零件的选择隔离、STL／STEP／VTU 导入和结果预览。面板显示通用操作和当前数据可用的网格参数。
- macOS arm64 使用 `cargo build --locked` 构建，在真实 Qt／VTK 窗口导入 STL 和 STEP，分别生成 921 与 7,846 个四面体。导入带压力的 VTU 后，从 Home 选择 Solid 3D，确认工具面板与四面体图标同步。直接预览 1 个四面体，重开后从工程树载入网格，仍可将 `pressure` 单元字段显示为 125。验收完成后关闭应用。
- 独立评审发现未确认分析类型的导出项仍标有求解标签，以及 QM 测试仍读取旧上下文。已修复并增加内容断言。复审覆盖 Home 菜单捕获工程与零件、面板状态、图标资源和翻译，未发现新增阻塞问题。
- `cargo test-plan` 将跨领域、桥接和 QML 的变更纳入完整范围。`cargo verify-changed` 的格式及静态检查通过。回归测试中更新了显式设置占用一个工程修订的断言、窄栏视口尺寸和无头菜单的触发方式。原生与 QML 的 105 项测试中，102 项首次通过，修复后的定向复验 4 项全部通过，包含初次失败的 3 项。Home 菜单的实际点击另在 macOS 窗口验证。
- 2026-12-06：在仓库根目录运行最终的 `cargo verify-changed`，Rust 检查及原生和 QML 的 105 项测试全部通过。独立最终评审核对并行命令准入、过期目标、按零件持久化、schema 5 缺省状态、STL／STEP／VTU 划分或复用以及历史结果，未发现阻塞问题。
- 代码复审发现选择 Solid 3D 后工程树仍使用旧目录。修复后，`ProjectViewModelExternalSyncTest.VtuImportRetainsMeshAndBothScalarAssociationsAfterReopen` 验证 VTU 的分析标记随选择提交从 `false` 更新为 `true`。独立复审批量查询的来源隔离、同修订排序、手动绑定和局部诊断。
- 在 macOS arm64 用相同 Rust debug 构建对照评审修复前后。工程样本分别包含 300 和 1,200 个已选 Solid 3D 的 VTU 零件，每个零件有一个四面体及独立的资产引用。预热 3 次后取 15 次中位数，并验证每个零件的分析标记和单元计数。300 零件的工程重开从 31.8 ms 降至 24.9 ms，目录从 52.5 ms 降至 24.5 ms。1,200 零件的重开从 212.0 ms 降至 102.8 ms，目录从 538.4 ms 降至 99.5 ms。测量覆盖领域查询及其文件访问。
- 评审优化后的代码在 macOS arm64 运行 `cargo verify-changed` 通过。Rust 测试及原生和 QML 的 105 项测试全部通过，包含分析标记刷新回归。
- 最终评审修正文档后，用 CLI 将 STL 导入临时工程，确认 `--units millimeters` 生效且工程未预设分析类型。独立复审确认命令文档与任务验收说明准确。
