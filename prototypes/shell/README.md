# 桌面 HTML 原型

已实现的页面和交互以 **QML 为准**。HTML 提供可离线打开的布局和操作示例，使用内置数据演示状态。

| 入口 | QML 参照 |
|---|---|
| [首页](homepage/homepage.html) | [首页工具栏](../../qml/Panels/Ribbon/StartLearnRibbon.qml)、[新建工程](../../qml/Dialogs/NewProjectDialog.qml) |
| [打开工程和导入](open-project/open-project.html?import) | [工程任务树](../../qml/Panels/Sidebar/ProjectTasksPage.qml)、[导入](../../qml/Dialogs/ImportDialog.qml) |
| [导入后的工程](imported-project/imported-project.html) | [侧栏](../../qml/Panels/SidebarPanel.qml)、[视口](../../qml/Panels/ViewportPane.qml) |
| [Mesh Ribbon 与 Mesh Tool](mesh-tool/mesh-tool.html) | [Mesh 工具栏](../../qml/Panels/Ribbon/MeshRibbon.qml)和 [Mesh 工具面板](../../qml/Panels/MeshToolPanel.qml) |
| [应用菜单](application-menu/application-menu.html)与[设置](application-menu/settings-dialog.html) | [应用后台菜单](../../qml/Panels/ApplicationBackstage.qml)、[原生菜单](../../qml/Panels/PlatformMenuBar.qml)、[设置](../../qml/Dialogs/SettingsDialog.qml) |

## 工程示例

- [STEP 几何](open-project/open-project.html?import&example=step)、[STEP 表面网格](open-project/open-project.html?import&example=faceted)和 [STEP 几何与表面网格](open-project/open-project.html?import&example=combined)展示三种预览状态。
- [IGES 英寸实体](open-project/open-project.html?import&example=iges-solid)和 [IGES 毫米曲面](open-project/open-project.html?import&example=iges-surface)复用 CAD 预览，展示来源单位和工程毫米尺寸。
- [VTU 网格](open-project/open-project.html?import&example=vtu-mesh)、[VTU 网格与结果](open-project/open-project.html?import&example=vtu)和[已导入的结果](imported-project/imported-project.html?external-result)展示单位确认、网格导入与字段选择。
- [VTP 表面与结果](open-project/open-project.html?import&example=vtp)复用索引网格预览，展示单位确认和字段关联。
- [PVD 导入](open-project/open-project.html?import&example=pvd)、[导入结果播放](imported-project/imported-project.html?external-result&result-series&source=volume&file-export)及 Results 的 PVD 导出选项展示时间帧与整作业导出。
- [STL 导入](open-project/open-project.html?import&example=stl)、[Mesh Tool 选择](imported-project/imported-project.html?mesh-tool)和[已导入的体网格](imported-project/imported-project.html?mesh-tool&source=volume)展示工作流。`Home → Mesh` 打开划分面板。
- [开壳 STEP](imported-project/imported-project.html?repair-example=step)、[闭合 STEP](imported-project/imported-project.html?repair-example=closed)、[离散 STEP](imported-project/imported-project.html?repair-example=discrete)和[闭合 STL](imported-project/imported-project.html?repair-example=stl)使用固定示例数据展示几何诊断与修复。开壳 STEP 可比较原几何与候选，再继续划分。以 `0.01 mm` 缝合会保留缺口，以 `0.02 mm` 可演示保存。用同一来源和尺寸再次划分，可跳转到已有网格或取消。
- [项目树选择与网格工具](imported-project/imported-project.html?repair-example=step&geometry-tree)可切换原始零件、修复或网格分支。用 Mesh 工具栏打开当前对象的检查、修复、划分或统计面板。
- [已有网格](imported-project/imported-project.html?mesh-ready)可在同一工程里选择零件、划分网格、设置入口、开始分析并查看日志。选择 Gate Location 后运行 Analyze，点选候选后可切回 Fill。
- [点选入口](imported-project/imported-project.html?pick-gate)直接进入拾取模式。点模型保存，Esc 保留已确认的入口。
- [Fill 色标与播放](imported-project/imported-project.html?fill-colorbar)预载一项已完成结果。先选择填充率、压力或温度，悬停或聚焦色标时查看中间刻度。选择其他日志时仍可播放当前结果。
- [General → Preferences](application-menu/settings-dialog.html) 可分别调整压力、温度、填充率的色图。用同一浏览器打开 Fill 色标示例，保存后可查看模型和色标的配色。
- Task 189 的局部原型展示[工程树中的 Logs](imported-project/workspace-flow/logs.html)和 [Layers 分层显示](imported-project/workspace-flow/layers.html)。结果播放入口见 [ResultsRibbon.qml](../../qml/Panels/Ribbon/ResultsRibbon.qml)。
- [网格修订](imported-project/imported-project.html?mesh-ready&mesh-revisions)用同一零件展示网格预览和显式分析绑定。
- [历史结果](imported-project/imported-project.html?result-history)展示新网格日志打开时按原网格修订选择历史结果，并标明缺帧的归档。
- [文件导出](imported-project/imported-project.html?file-export)演示 Home 的 `File Exchange` 分组、几何和网格导出，以及 Results 的历史帧和导入结果导出。点 `OK` 打开保存预览，输入 `existing.vtu` 可预览覆盖确认。
- [切片设计](imported-project/imported-project.html?cutting-plane)为尚未迁移的独立设计。[设置失败示例](application-menu/settings-dialog.html?preview-failure)展示设置提交失败。
- [PVTU 体网格](open-project/open-project.html?import&example=pvtu)和 [PVTP 表面](open-project/open-project.html?import&example=pvtp)复用索引网格预览，展示合并后的单元数量、来源编号、温度与压力场。选择长度单位后确认导入。


文件选择使用浏览器原生控件。页面内的示例网格、日志、终场和色标由固定数据生成。STL 解析、工程写入、求解和 VTK 渲染由桌面处理。

## 维护

- `shell.js` 组装公共组件并维护窗口、对话框和文档页签；`shell.css` 提供公共样式。`shell.js` 的 SVG symbol 是正式图标对照测试的输入，见[图标规范](../../ai-docs/standards/icons.md)。
- 导入、方案表单、网格工具和分析脚本只由使用它们的页面加载。`imported-project.html` 包含唯一的 Mesh Tool 模板。保持相对路径和入口，支持浏览器直接打开本地文件。
- 已实现页面的更新从 QML 控件、主题和业务行为校对。只把足以表达布局和操作的状态留在 HTML。新交互仍按[仓库协作指南](../../AGENTS.md)先验收原型，再迁移到 QML。
