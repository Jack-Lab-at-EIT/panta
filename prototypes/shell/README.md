# 桌面 HTML 原型

已实现的页面和交互以 **QML 为准**。HTML 提供可离线打开的布局和操作示例，使用内置数据演示状态。

| 入口 | QML 参照 |
|---|---|
| [首页](homepage/homepage.html) | [首页工具栏](../../qml/Panels/Ribbon/StartLearnRibbon.qml)、[新建工程](../../qml/Dialogs/NewProjectDialog.qml) |
| [打开工程和导入](open-project/open-project.html?import) | [工程任务树](../../qml/Panels/Sidebar/ProjectTasksPage.qml)、[导入](../../qml/Dialogs/ImportDialog.qml) |
| [导入后的工程](imported-project/imported-project.html) | [侧栏](../../qml/Panels/SidebarPanel.qml)、[视口](../../qml/Panels/ViewportPane.qml) |
| [Mesh Tool](mesh-tool/mesh-tool.html) | [网格工具](../../qml/Panels/MeshToolPanel.qml)。此入口打开导入工程的 Tools 页 |
| [应用菜单](application-menu/application-menu.html)与[设置](application-menu/settings-dialog.html) | [应用后台菜单](../../qml/Panels/ApplicationBackstage.qml)、[原生菜单](../../qml/Panels/PlatformMenuBar.qml)、[设置](../../qml/Dialogs/SettingsDialog.qml) |

## 工程示例

- [STEP 几何](open-project/open-project.html?import&example=step)、[STEP 表面网格](open-project/open-project.html?import&example=faceted)和 [STEP 几何与表面网格](open-project/open-project.html?import&example=combined)展示 [任务 160](../../ai-docs/task/160-step-geometry-import.md)的三种预览状态。
- [IGES 英寸实体](open-project/open-project.html?import&example=iges-solid)和 [IGES 毫米曲面](open-project/open-project.html?import&example=iges-surface)复用 CAD 预览，展示[任务 167](../../ai-docs/task/167-iges-geometry-import.md)的来源单位和工程毫米尺寸。
- [VTU 网格](open-project/open-project.html?import&example=vtu-mesh)、[VTU 网格与结果](open-project/open-project.html?import&example=vtu)和[已导入的结果](imported-project/imported-project.html?external-result)展示 [任务 161](../../ai-docs/task/161-mesh-and-result-import.md)的单位确认、网格导入与字段选择。
- [VTP 表面与结果](open-project/open-project.html?import&example=vtp)复用索引网格预览，展示 [任务 168](../../ai-docs/task/168-vtp-surface-import.md)的单位确认和字段关联。
- [PVD 导入](open-project/open-project.html?import&example=pvd)、[导入结果播放](imported-project/imported-project.html?external-result&result-series&source=volume&file-export)及 Results 的 PVD 导出选项展示 [任务 169](../../ai-docs/task/169-pvd-result-series-import.md)的时间帧与整作业导出。
- [STL 导入](open-project/open-project.html?import&example=stl)、[Mesh Tool 选择](imported-project/imported-project.html?mesh-tool)和[已导入的体网格](imported-project/imported-project.html?mesh-tool&source=volume)展示 [任务 172](../../ai-docs/task/172-mesh-analysis-type.md)的工作流。`Home → Create` 和 Mesh Tool 的分析类型选择联动，`Home → Mesh` 打开工具面板。
- [已有网格](imported-project/imported-project.html?mesh-ready)可在同一工程里选择零件、划分网格、设置入口、开始分析并查看日志。选择 Gate Location 后运行 Analyze，点选候选后可切回 Fill。
- [点选入口](imported-project/imported-project.html?pick-gate)直接进入拾取模式。点模型保存，Esc 保留已确认的入口。
- [Fill 色标与播放](imported-project/imported-project.html?fill-colorbar)预载一项已完成结果。先选择填充率、压力或温度，悬停或聚焦色标时查看中间刻度。选择其他日志时仍可播放当前结果。
- [General → Preferences](application-menu/settings-dialog.html) 可分别调整压力、温度、填充率的色图。用同一浏览器打开 Fill 色标示例，保存后可查看模型和色标的配色。[任务 152](../../ai-docs/task/152-cfd-colormap-preferences.md) 跟踪原型确认与桌面迁移。
- [网格修订](imported-project/imported-project.html?mesh-ready&mesh-revisions)用同一零件展示网格预览和显式分析绑定。
- [历史结果](imported-project/imported-project.html?result-history)展示新网格日志打开时按原网格修订选择历史结果，并标明缺帧的归档。
- [文件导出](imported-project/imported-project.html?file-export)演示 Home 的 `File Exchange` 分组、几何和网格导出，以及 Results 的历史帧和导入结果导出。点 `OK` 打开保存预览，输入 `existing.vtu` 可预览覆盖确认。[任务 173](../../ai-docs/task/173-file-exchange-export-dialog.md)
- [切片设计](imported-project/imported-project.html?cutting-plane)为尚未迁移的独立设计，见 [任务 140](../../ai-docs/task/140-resident-mesh-section-scheduling.md)。[设置失败示例](application-menu/settings-dialog.html?preview-failure)展示设置提交失败。
- [PVTU 体网格](open-project/open-project.html?import&example=pvtu)和 [PVTP 表面](open-project/open-project.html?import&example=pvtp)复用索引网格预览，展示合并后的单元数量、来源编号、温度与压力场。选择长度单位后确认导入。[任务 170](../../ai-docs/task/170-parallel-vtk-import.md)


文件选择使用浏览器原生控件。页面内的示例网格、日志、终场和色标由固定数据生成。STL 解析、工程写入、求解和 VTK 渲染由桌面处理。

## 维护

- `shell.js` 组装公共组件并维护窗口、对话框和文档页签；`shell.css` 提供公共样式。`shell.js` 的 SVG symbol 是正式图标对照测试的输入，见[图标规范](../../ai-docs/standards/icons.md)。
- 导入、方案表单、网格工具和分析脚本只由使用它们的页面加载。`imported-project.html` 包含唯一的 Mesh Tool 模板。保持相对路径和入口，支持浏览器直接打开本地文件。
- 已实现页面的更新从 QML 控件、主题和业务行为校对。只把足以表达布局和操作的状态留在 HTML。新交互仍按[仓库协作指南](../../AGENTS.md)先验收原型，再迁移到 QML。
