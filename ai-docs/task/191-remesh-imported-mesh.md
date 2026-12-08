# 191 — 导入网格重新划分与结果修订

- 状态：planned
- 阶段：CAE 网格扩展
- 依赖：[147](147-volume-mesh-revisions.md)、[162](162-result-history-across-mesh-revisions.md)、[164](164-indexed-pmesh-vtu.md)、[172](172-mesh-analysis-type.md)、[189](189-imported-mesh-display-layers.md)、[190](190-unified-import-state.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-08 / 2026-12-08

## 目标与背景

VTU 导入后，单一区域的有效 Tet4 可直接用于 Solid 3D。当前 `PlanSettings` 仅对 `MeshSource::Generatable` 开放生成，导入的体网格被分类为 `ImportedVolume`。二者目前互斥，但可复用与可重新划分是独立能力。索引 `.pmesh` 可保留节点、单元和标签，现有网格任务已能从持久化资产读取表面用于生成。一个 `.pmesh` 可以描述开放表面、多区域体网格或有效闭合边界，划分资格取决于它的内容。见 [分析能力](../../crates/panta-core/src/project/plan_settings.rs)、[生成网格的来源](../../crates/panta-core/src/project/import_volume_mesh.rs)和[当前支持范围](../architecture/file-exchange.md)。

目标是让符合条件的既有网格同时支持直接复用和重新划分。保留原始索引网格及其导入结果。每次生成或求解按实际网格修订保存，用户从相应网格的 Logs 访问结果。现有 Fill 作业已记录当次网格资产、修订和入口。Task 164 曾验证生成新修订后原导入压力仍可显示，可复用其测试路径。见 [工作区设计](../architecture/imported-model-workspace.md)、[作业归档](../../crates/panta-core/src/solver/fill_run.rs)和[历史作业契约](../architecture/solver-integration.md#历史作业与网格修订)。

## 必读

[网格与结果资产格式](../architecture/mesh-file-format.md)、[原型工作流](../../prototypes/shell/README.md)、[分层](../standards/layering.md)、[注释](../standards/comments.md)、[文档](../standards/documentation.md)、[仓库文件](../standards/repository-hygiene.md)、[验证与评审](../standards/validation-and-review.md)、[提交](../standards/commits.md)。

## 范围与实施顺序

1. 使用 Task 190 的资产能力表达，允许具有有效单体闭合边界的索引数据生成新 Tet4 网格。以单区域 Tet4 VTU 的外边界和闭合 Tri3 VTU 表面作为首批验收输入。来源能力适用于其他能产生同等索引拓扑的格式。开放、非流形或该生成路径无法保留必需区域和边界语义的输入，应返回具体原因。首版不做多区域重划分。
2. 复用现有后台体网格任务和修订发布。保留原网格作为来源；原有 Tet4 也继续可选作分析网格。重新划分以毫米参数生成独立修订，预览或选择新修订后按现有规则核对入口与边界条件。按原型确认 Mesh Tool 如何区分复用和重新划分。
3. 导入压力场仍归原索引网格。新的 Fill 作业使用它实际绑定的网格和入口，结果帧随其网格资产、修订和作业归档。压力近似值和分布可能随网格改变。跨网格插值、旧结果自动映射和定量比较工具留在本任务范围之外。

## 验收标准

- [ ] 有效单区域 Tet4 VTU 可直接选用，也可在 Mesh Tool 启动重新划分；闭合 Tri3 可生成分析网格。开放表面保留显示。无效边界或生成器不能保留的必要标签给出说明，保留原视图和网格。
- [ ] 生成新修订后，原始 `.pmesh`、原始字段及旧网格仍可独立显示和导出。切换到新网格时，原入口只有通过现有网格匹配与验证才可复用。取消或失败保留已有修订、分析绑定和结果。
- [ ] 用同一零件对可直接选用的 VTU 体网格及重新划分后的体网格分别求解。两次作业引用各自的网格资产与修订，重开后可从两个网格各自的 Logs 独立查看压力、时间、几何和色标。用受控用例验证字段归属，数值可以相同。
- [ ] 搬移工程并移走来源 VTU 后，原始结果、两份网格和各自作业仍可打开。导出旧结果时仍使用它原先绑定的网格。

## 验证计划与结果

先确认 Mesh Tool 原型，再运行 `cargo test-plan`、`cargo verify-changed` 和 `cargo build --locked`。真实窗口验证 VTU 导入、直接复用、重新划分、作业切换和重开；记录网格 ID、修订与结果帧。后续执行，当前只登记任务。

## 风险、清理与回退

从离散边界重新生成的网格可能改变节点、单元编号及入口或边界分组。发布前校验生成路径支持的边界语义，旧结果继续在原网格上显示。新行为沿用现有修订保存策略，保留原工程资产和当前路径作为回退。无废弃项与兼容例外。

## 决策与工作记录

- 2026-12-08：登记按资产能力支持导入网格重新划分，验证各次求解结果跟随自己的网格修订。

## 完成摘要

待实施。
