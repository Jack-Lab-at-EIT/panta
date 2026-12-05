# 174 — 在 Mesh 中选择分析网格类型

- 状态：in-progress
- 阶段：应用平台扩展
- 依赖：[092](092-plan-analysis-sequence-and-mesh-settings.md)、[146](146-solid-3d-gui-filling.md)、[147](147-volume-mesh-revisions.md)、[160](160-step-geometry-import.md)、[161](161-mesh-and-result-import.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-05 / 2026-12-05

## 目标与范围

通过 `Import` 导入文件时，根据内容识别几何、网格和结果，并保留文件所需的单位确认。新导入零件的目标分析网格类型初始为空。打开 `Plan tasks → Mesh` 或 `Mesh Tool` 后，在 `Analysis mesh type` 选择当前零件的目标类型。`Analysis Sequence` 继续管理分析阶段。

- STL 和可划分的 STEP 实体在选择 `Solid 3D` 后可生成体网格。对象能否生成体网格由源资产检查决定。
- VTU 显示已导入的单元。具备当前求解要求的四面体网格可在选择 `Solid 3D` 后直接供分析使用，结果仍关联原始网格。仅含表面单元的 VTU 可查看，按当前能力禁用 3D 充填。
- 目前只开放 `Solid 3D`。`Dual Domain` 和 `Midplane` 作为不可用选项展示，其网格生成与求解实现在本次范围之外。
- 持久化的分析目标与资产真实网格类型分开。应用重开恢复已保存的显式选择。导入流程去掉目标类型请求、默认值和对应的求解能力检查。保留原有网格修订和历史结果关联，按实际工程格式标注支持范围，不新增旧工程迁移代码。

## 实施与验收

- [x] 在 [Import](../../prototypes/shell/open-project/open-project.html?import&example=stl) 与 [Mesh Tool](../../prototypes/shell/imported-project/imported-project.html?mesh-tool) 原型演示导入、选择、生成和切换零件。
- [x] 在 [已有四面体网格](../../prototypes/shell/imported-project/imported-project.html?mesh-tool&source=volume) 与 [导入表面网格](../../prototypes/shell/imported-project/imported-project.html?mesh-tool&source=surface) 原型检查能力差异。
- [x] 用户确认原型。当前分支交付 164 的桌面实现及 174 的原型，174 的桌面迁移延后。
- [ ] 迁移到 QML 与领域层。Rust 负责按零件持久化与能力校验，CXX 映射类型，QML 展示选项及可用性。
- [ ] 在桌面实际验证 STL、STEP、VTU 导入与重开、求解准入、网格修订和历史结果。记录独立评审及受影响检查。

## 相关说明

- [HTML 原型工作流](../../prototypes/shell/README.md)
- [网格架构](../architecture/mesh.md)
- [分层规则](../standards/layering.md)
- [代码生命周期](../standards/code-lifecycle.md)
- [验证与评审](../standards/validation-and-review.md)

## 验证记录

- 2026-12-05：在 macOS arm64 的 Chromium 中渲染并检查原型。STL、STEP 与 VTU 导入后分析类型为空。STL、STEP 选择 `Solid 3D` 后可生成示例体网格。含四面体的 VTU 可直接预览，表面 VTU 禁用 3D 分析。检查 VTU 单位确认及不同零件的选择隔离。
- 独立评审发现网格修订示例会覆盖其他零件的类型文案，已导入结果也会遮住网格预览。修复后用 Chromium 复验切换零件及从温度结果返回网格预览。相关脚本 `node --check` 与 `git diff --check` 通过。
- 维护者确认本分支保留 HTML 原型，QML 与领域层实现另行安排。
