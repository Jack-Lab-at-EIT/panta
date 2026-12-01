# QML 页面 HTML 先行复刻

QML 页面设计的视觉原型目录（任务 050 确立工作流，任务 120 迁移至根 `prototypes/shell/`）。每个状态一个子目录，
入口为 `<page>/<page>.html`；公共资源放在本目录，以 homepage 为视觉基准。

## 文件组织

- [shell.css](shell.css)：各状态共用的设计 token、Ribbon、面板和工具栏样式。
- [shell.js](shell.js)：公共壳层、SVG 图标、通用页签状态和视口文档页签交互。
- [homepage/homepage.html](homepage/homepage.html)：启动 / 学习首页。
- [open-project/open-project.html](open-project/open-project.html)：工程任务项与项目工具 Ribbon。
- [imported-project/imported-project.html](imported-project/imported-project.html)：STL 导入后的工程树与视口状态，Create Mesh 可进入 Mesh Tool；Fill 行打开 Analysis Sequence 选择弹窗；Material Data 行打开材料选择弹窗（内置 PP / 25% 矿物填充摘要）；Process Settings 根据分析序列打开 Fill 工艺设置及保压曲线编辑（[任务 094](../../ai-docs/task/094-fill-process-settings.md)），或 Gate Location 浇口定位设置（[任务 095](../../ai-docs/task/095-gate-location-process-settings.md)）；Mesh 行展示默认导入类型 Solid 3D，并保留进入工具的点击行为；Home / Results / Tools / View 在原工程页切换工具栏，保留工程树、任务与视口状态；Results 内容见 [任务 096](../../ai-docs/task/096-results-ribbon.md)，Tools 内容见 [任务 113](../../ai-docs/task/113-tools-ribbon.md)，View 内容见 [任务 114](../../ai-docs/task/114-view-ribbon.md)。
- [mesh-tool/mesh-tool.html](mesh-tool/mesh-tool.html)：Mesh Tool 操作与 General 网格参数布局。
- [application-menu/application-menu.html](application-menu/application-menu.html)：任务 115 的 Windows/Linux P 后台面板（约 440 × 560 CSS px，面板从应用窗口顶部展开并包含完整 P 品牌块，覆盖标题栏和菜单行；左侧显示工程命令，右侧显示最近项目，右下角为 Settings）、macOS 无 P 的系统菜单栏（panta 与 File 由应用定义，Edit/Window 等使用系统项）。菜单图标复用 `shell.js` 的 SVG symbol；共享弹窗见独立的 [settings-dialog.html](application-menu/settings-dialog.html)，由通用弹窗框架打开，使用一致的 SVG 图标和 `shell.css` 对话框样式，底部提供 Cancel / OK。任务 087 在其中增加 General / Appearance / Language 分类与语言选择原型；候选语言暂存至 OK，Cancel 丢弃，`?preview-failure` 可查看提交失败状态。

HTML 只保留标题、菜单、Ribbon、任务、视口和对话框状态模板，脚本将模板嵌入公共壳层。
这些入口通过相对路径引用公共文件，无网络资源和构建步骤；浏览器需启用
JavaScript。可直接打开 HTML；复制参考件时应保留整个目录结构。

`homepage` 通过 New Project 任务入口演示新建项目弹窗；`open-project` 展示打开后的
工程树、多选 STL 导入确认弹窗，以及空 Layers Dock（尚无导入时隐藏 Layers 页签行）；`imported-project`
展示导入后的两个独立 Dock：上部工程 / 任务 Dock 内含工程树和零件任务两个分区，底部
保留工具按钮与 Layers 图标页签，内容暂空。同一工程可展示多个 STL；视口默认显示 Welcome，
点击工程树会创建对应 STL 页签，再次点击会激活既有页签；页签可切换、关闭和水平拖动重排
（拖动非活动页签时会先激活它；被拖标签不透明并持续跟随指针，跨过相邻标签时平滑让位直至松开，标题始终保持固定宽度并截断，垂直拖动不改变位置），全部关闭后
视口与标签栏留空。关闭标签不会删除示例工程树记录。这些页面只演示交互状态，不写工程文件，
不执行 STL 读取、解析或真实 VTK 渲染。
`mesh-tool` 用相同 Shell 组合 Mesh Tool 页面；从 Plan tasks 点击 Create Mesh 后，上方页签选中 Tools，原 Tasks 页的工程树和 Plan tasks 一并切换为工具内容。Cancel 返回导入工程。截图只作为控件与分区参考，页面样式沿用当前 Shell。

Solid 3D 充填原型使用 [已有体网格的工程](imported-project/imported-project.html?mesh-ready) 演示浇口放置、Analyze、日志、停止和播放。打开零件后，点击 Set Injection Locations 直接在模型上手动点选。自动候选经 Fill 行打开 Analysis Sequence，选择 Gate Location 后运行 Analyze，应用候选后可切回 Fill。省略 `mesh-ready` 时可先手动放置，候选生成和分析会等待体网格。Mesh Tool 保留自身原型和入口。网格类型的单元定义见 [网格架构](../../ai-docs/architecture/mesh.md#注塑分析的网格类型)。

[直接点选入口原型](imported-project/imported-project.html?pick-gate) 可在型腔上点一下并立即应用。Esc 退出拾取并保留已有入口。自动候选保留在左侧 Plan tasks，点击某个候选后即应用，在模型上回显入口和左侧勾选。

[Fill 色标原型](imported-project/imported-project.html?fill-colorbar) 打开已完成运行。初始显示灰色型腔，从左侧 Results → Flow 选择填充率、压力或温度后显示相应色标。移入色标或用 Tab 聚焦可查看中间刻度。拖动时间线可查看未填充区域的中性显示。

[网格修订原型](imported-project/imported-project.html?mesh-revisions&mesh-ready) 显示当前分析网格和可展开的历史。点选历史版本只预览，显式使用后更新分析标记和单元数。实现见 [147](../../ai-docs/task/147-volume-mesh-revisions.md)。

[切片原型](imported-project/imported-project.html?cutting-plane) 打开合成四面体型腔。View 的 Cutting Plane 分组打开下方控制条，可选择轴向、编辑法向或移动位置。切换文档和关闭控制条会清除截面。待迁移范围见 [任务 140](../../ai-docs/task/140-resident-mesh-section-scheduling.md)。

## 工作流

1. 取目标页面截图，确定布局与视觉语言；品牌、导航与文案全部使用 panta
   （英文源文案，与 022 口径一致），不出现第三方品牌信息。
2. 在公共壳层上编写状态模板，不复制公共 CSS 或 HTML。设计值（间距、字号、
   配色、圆角）集中在 `shell.css` 的 `:root`；图标集中在 `shell.js` 的 SVG
   symbol 中，以 use 引用。无网络字体、图片或脚本，照片 / 渲染图以 CSS 渐变
   占位并注明语义。
3. 浏览器渲染目标尺寸并检查主要交互，与参照截图对照区块结构、布局与配色。
4. 向维护者展示原型并取得确认；确认前不开始对应的 QML 页面实现。
5. 后续 QML 页面任务以确认过的原型为底稿迁移：盒模型层级 → anchors/Layout，
   `:root` 设计值 → Theme token，占位图 → Image 元素；迁移完成后复刻件保留
   为设计档案。

## 边界

- HTML / CSS 是视觉与交互原型，不作为运行时页面。`shell.js` 的 SVG symbol 同时是正式图标来源，由 `qml/CMakeLists.txt` 打包给 `Qml.ThemeComponentParameters` 测试，对照 QML 图标资源；因此本目录是测试与质量影响范围的生产输入，不能按纯文档跳过。
- 复刻件是布局/配色参考，不追求像素级逐帧校对；视口文档页签演示打开、去重、选择和关闭，
  但不执行工程命令、不解析资产或切换真实业务视图，也不实现移动端布局。
- 复刻对象里的内嵌网页视图等内容区可按需求留空（如桌面主窗口的 WebEngineView
  区域），迁移时映射为对应 QML 元素。

首页早期版本已于任务 029 按设计值迁移为 QML（`qml/App.qml` 与面板组件，见
[组件库与主题 DSL](../../ai-docs/modules/qml-components-and-theme.md)）。本轮两状态整理见
[任务 059](../../ai-docs/task/059-open-project-html-reference.md)，HTML 已经维护者手工验收，
作为 [QML 同步任务 060](../../ai-docs/task/060-qml-project-workspace-reference.md) 的底稿。
布局与状态由 QML 实现。`shell.js` 中的 SVG symbol 是正式图标造型来源，QML 按相同 ID 从 `qml/icons/` 加载独立资源；彩色图标保留源色，单色 utility glyph 由 `panta-icons` provider 按 Theme 着色。资源和来源登记见[`../../ai-docs/standards/icons.md`](../../ai-docs/standards/icons.md)。

## 日志演示（任务 097）

在 `imported-project.html` 单击 Plan tasks 或 Home 的 Logs 打开视口下方日志区，再次点击或使用右上角关闭按钮收起；Logs 的勾选跟随可见性，关闭不删除记录。分类页签沿用现有圆角风格。

HTML 中的 Analyze 用于生成 Preview 示例记录，不执行求解。每次点击追加一条运行，可从日志标题栏选择历史记录；Fill 生成 Flow 结果目录，Gate Location 生成流动阻力与浇口适应性目录。切换方案时日志与结果隔离，初始不显示 Results。QML 已完成展示壳子与 Logs 显隐接线，正式界面保持空态；真实数据服务待求解器接入。
