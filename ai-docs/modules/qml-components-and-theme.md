# 原子组件库、Theme 与主题 DSL（029、030 已落地）

[模块导航](README.md) · [QML 规范](../standards/qml.md) · [029 组件库](../task/029-qml-component-library.md) · [030 主题切换](../task/030-theme-dsl.md) · [081 视觉与图标统一](../task/081-qml-visual-language-and-iconography.md)

## 当前状态与目标

`GateLocationSettingsDialog` 在 Gate Location 分析序列下打开，配置投影及确认状态来自 Rust；机器编辑、选择和高级选项保持禁用。工艺弹窗通过 `FormSection`、`ThemedNumberField` 与 `ThemedButton` 复用表单结构，按钮和选择外观由 Atoms 提供，不共享候选值。实现见 [095](../task/095-gate-location-process-settings.md)。

`FillProcessSettingsDialog` 与 `HoldingProfileDialog` 复用主题输入、按钮和标题栏；父弹窗持有候选参数，子弹窗确认才替换候选曲线。曲线表格默认至少三行，空白行不提交；绘图使用 Qt Quick Canvas，仅在编辑、显露和尺寸变化时重绘。Rust 提供已保存的 `PlanSettings.fillSettings`，确认命令经 ViewModel 后台写盘，成功后刷新任务行；QML 不保存第二份已确认配置。窗口尺寸在 Theme 的窗口约束分类中，确认与取消按钮统一使用 ThemedButton 的 92 × 24 默认尺寸。实现与验收见 [094](../task/094-fill-process-settings.md)。

`qml/Themes/Theme.qml` 是颜色、间距、字号和结构尺寸的统一 QML 入口。默认布局和配色源于 050 的 `homepage.html`，029 完成迁移，052 细化了图标与交互尺寸。见[主题数据流](#theme-与-dsl-的单向数据流)与[切换、编辑与持久化](#切换编辑与持久化)。

029 已把 Shell 拼装为复刻件同构桌面框架（顶部 chrome、ribbon、任务/输出面板、VTK 视口、状态栏）；后续页面按同一套 token 与组件拼装，不新增第二套视觉常量。

主窗口标题栏融合见 [051 无边框外观与一体化窗口标题栏](../task/051-integrated-window-titlebar.md)：macOS 查询 AppKit 原生按钮矩形并避让；Windows 按 Qt 6.11.2 窗口布局，通过系统 DPI 指标运行时计算避让；Linux 保留窗口管理器标题栏和系统按钮提示，以零宽标题隐藏文字。三个平台都隐藏系统栏中的应用图标和标题，Windows/Linux 保留应用内 P 品牌块。三平台外观已确认；原生交互、Wayland 和跨 DPI 行为尚未验收，任务暂为 deferred。`WindowChromeMetrics` 只提供原生窗口几何，不承载业务行为。

## 页面设计工作流：HTML 先行复刻

新页面的视觉开发采用 HTML 先行复刻工作流（维护者 2026-09-21 确立）：先在
`../../prototypes/shell/<page>/` 用 HTML 状态模板复刻目标页面——品牌与文案统一 panta，
公共壳层与样式由上一级 shell.js / shell.css 提供，设计值集中在 `:root`，
照片/渲染图以渐变占位——浏览器对照确认后，再由
页面任务迁移为 QML：盒模型层级映射 anchors/Layout，`:root` 设计值映射 Theme
token，占位图映射 Image 元素。这样把视觉迭代与 QML 实现解耦，效率最高。复刻件
是视觉原型；其中 `shell.js` 的 SVG symbol 已作为图标一致性测试的构建输入，变更须触发相关测试与质量检查。约定与边界见
[`../../prototypes/shell/README.md`](../../prototypes/shell/README.md)，首个样例为
panta 桌面主窗口框架（任务 050 复刻、029 迁移）。

## 组件分层与输入输出

项目沿用原子组件 → 组合组件 → 业务界面 → 页面拼装四层规则，职责约束以 [QML 规范](../standards/qml.md#原子组件与主题参数项目约定) 为准。Theme 向四层提供视觉参数。


| 层次 | 位置 | 组件 |
|---|---|---|
| 主题契约 | `qml/Themes/Theme.qml` | 唯一 QML token 门面：颜色、间距、字号、条带高度、控件/图标尺寸、圆角、线宽、栏宽比例、窗口最小尺寸 |
| 原子组件 | `qml/Components/Atoms/` | `ThemedLabel`、`ThemedToolButton`（icon/弱化后缀/caret/包边/选中态/禁用弱化）、`ChromeToolButton`（标题栏直角与灰色悬停/按压态）、`ThemedTextField`（主题输入和校验态）、`ThemedIcon`（模块内 SVG）、`PanelSurface`、`ThemedButton`、`ThemedNumberField`、`MenuTabButton`、`ThemedCheckBox`、`ThemedRadioButton`、`ThemedComboBox`、`CheckIndicator` |
| 组合组件 | `qml/Components/Composites/` | `ToolGroup`（浅灰纯色标题工具分组）、`RibbonTile`、`RibbonGroup`（白底工具分组 / 底部组名）、`RibbonContent`（分组 / 工具模型渲染）、`HorizontalToolStrip`（横向滚动 / 焦点显露）、`PanelTabBar`（96px 等宽分段切换）、`DocumentTabBar`（130px 视口文档页签：关闭、凹弧过渡、拖拽重排，080）、`PaneCloseButton`、`DialogTitleBar`（无边框窗口拖动/关闭）、`DialogWindow`、`DialogFrame`、`DialogButtonRow`、`FormSection` |
| 业务界面 | `qml/Panels/`、`qml/Dialogs/` | `TopChromePanel`、`RibbonPanel`、`SidebarPanel`、`LayersPanel`、`PlaceholderPanel`（无 Bridge 变体用）；Dialogs 持有编辑草稿、上下文快照、校验反馈及保存交互 |
| Ribbon 页签 | `qml/Panels/Ribbon/` | `HomeRibbon`、`ResultsRibbon`、`StartLearnRibbon`：各自的工具定义、启用条件与命令映射 |
| 页面与外壳 | `qml/App.qml`、`AppNoBridge.qml` | 布局、导航、面板装配与主题选择入口 |

组件可以封装 Qt Quick Controls，保留其焦点、键盘、禁用与可访问性行为；不为了“原子化”重新实现所有底层控件。避免为单次无独立职责的布局建立空壳组件。只提取当前界面实际使用的组件，不预建无用途库。

原子/组合组件公开语义清楚的属性与信号，例如 label、iconName、controlHeight、contentPadding、closeRequested。固定控件默认尺寸在原子层绑定 Theme token，调用方仅在已确认的差异处覆盖；组合组件向内部原子组件显式传入参数，不依赖父级 id、parent 链或隐式全局业务状态。不用 imperative 赋值覆盖 token 绑定，保证换主题后未覆盖值能继续更新。

固定控件通过 implicit size 提供已确认的 Theme 默认尺寸；内容驱动的控件才按文本及输入参数计算，外层布局决定实际分配空间。布局拥有尺寸时，组件不要同时强制 anchors 和固定 width/height。工作区先按比例和最小值确定左栏宽度，再以 anchors 把余下空间分配给 VTK 列。点击仅发语义信号，面板再调用 ViewModel。

`ThemedToolButton` 的正文与弱化后缀跟随按钮 `font.pixelSize`，默认使用 `Theme.fontBody`。Layers Dock 的按钮由 `LayersPanel` 按统一尺寸横向排列，目前只发出语义动作信号，不声明图层行为。标题工具分组保留内容所需宽度，中央标题可省略；分组变宽时同步扩展滚动范围，并在布局后重新显露当前焦点。顶栏工具按钮使用中性灰悬停/按压反馈，状态颜色即时切换，避免动画反复触发时闪烁。

业务对话框使用 `DialogTitleBar` 组合组件时，窗口自身设置 `Qt.FramelessWindowHint`，标题栏通过 `QWindow::startSystemMove()` 发起平台移动，受限平台再使用逻辑坐标回退；关闭按钮只发组合组件信号。窗口的模态与居中由 `DialogWindow` 提供，标题和内容布局由 `DialogFrame` 装配；打开条件、关闭守卫与业务命令留在具体对话框。

显示文案使用英文源 + `qsTr()` / `qsTranslate()`，中文译文登记在 `../../resources/i18n/panta-{en,cn}.pa`。`qsTr()` 使用组件同名上下文；需要独立语义时通过 `qsTranslate()` 分配 context。Ribbon 的显式换行属于源文本，译文按目标语言排版分行；运行期加载与语言切换由 022 接入。Shell 自绘控件（自定义 background 等）不能运行于原生 Controls 样式：主入口以 `QQuickStyle::setStyle("Basic")` 固定 Basic，ctest 环境同源（029）。

图标遵循 [SVG 图标设计规范](../standards/icons.md)：`qml/icons/<symbol-id>.svg` 与 `shell.js` 的正式 symbol 一一对应，保留源 viewBox、比例和颜色，并通过 `qt_add_resources` 登记到 `/qt/qml/Panta/Shell/icons/`。`ThemedIcon` 的 `preserveSourceColors` 显式选择加载方式：彩色资源直接从 qrc 加载；单色 utility glyph 由 `panta-icons` provider 使用 qtsvg 渲染，再按 `ThemedIcon.color` 着色。

新增 Theme token 时按 `Theme.qml` 内的色彩、字体、通用间距与图标、形状与边框、通用控件、Shell、Ribbon、侧栏、文档页签、表单、日志、交互、禁用状态和各窗口约束分组归位，不在文件末尾另起重复分类。052 同步修正标题工具分组、搜索入口、32px 面板工具条；060 按已验收的 059 底稿将 Ribbon 改为 96px 分组条带：工具最小宽 56px、高 68px，图标 26px、文字 10px，组名栏高 22px，工具区白底、右侧空白使用单色深灰背景。标题、菜单与 Ribbon 共用滚动 / 键盘焦点显露规则；分段页签保持等宽滑块，不因加粗改变尺寸。

等宽字体由 Shell 模块的 C++ `PlatformFonts` 单例查询系统 FixedFont 的实际字体族，Theme 保留唯一视觉访问入口；不使用可能缺失的 Monospace 名称，也不内置字体资产。Shell 是模块名而非字体名；静态消费者导入 Shell 插件以保留 C++ 类型注册，Theme 显式导入 `Panta.Shell` 后读取单例。当前 macOS 环境查询结果为 Menlo，其他平台按系统配置解析。

App 从 `ProjectViewModel.currentPath` 派生工程打开状态，显式注入 SidebarPanel 和 TopChromePanel。新建或打开成功后，SidebarPanel 显示实际工程名及文件图标，TopChromePanel 切换扩展菜单；失败保留上一有效快照。Start & Learn Ribbon 的新建 / 打开按钮发语义信号，App 调用既有对话框；Home 的 Import 也只发语义信号，由 App 打开 `ImportDialog`，选项预检和持久化经 `ProjectViewModel` 进入 Rust 工程服务。成功导入后 SidebarPanel 展开首期任务树，ViewportPane 只接收工程内复制资产路径；其他 Ribbon 工具仍是设计入口，不表示求解或网格生成业务已实现。长工程名在任务栏省略，完整名称保留在按钮可访问文本中。

061 将活动工具栏与工程状态分离：App 的 `activeRibbonTab` 默认 `start-learn`，菜单 key 和 `projectCreated` / `projectOpened` 成功信号均经 `selectRibbonTab()` 统一校验；只有开始页和已打开工程的 Home 可达。创建 / 打开成功时选择 `home`，改名、保存及失败不改变选中态。TopChromePanel 和 RibbonPanel 显式接收同一页签值，实现 `Home` 的 18 个工具与 `Start & Learn` 的 7 个工具切换，鼠标和空格键激活共用按钮点击逻辑。切换不清空工程、不写文件、不重建 Tasks 或 VTK 视口；未接入的其他菜单不改变活动页签。未打开工程时不显示 Home，沿用开始页布局。

062 按页签拆分 Ribbon 内容。RibbonPanel 只保留公共背景、滚动和对宿主的信号接口，以静态 Component 引用交给 Loader 加载当前页签；切换销毁旧页签，避免隐藏工具参与焦点遍历。Loader 宽度跟随页签内容，继续复用 HorizontalToolStrip 的滚动 / 焦点显露规则。HomeRibbon 与 StartLearnRibbon 分别持有工具定义；StartLearnRibbon 将 new-project / open-project key 转为语义信号，经外壳交给 App，不访问工程服务。

RibbonContent 接收 groups 并组合 RibbonGroup / RibbonTile，仅报告 actionRequested(key)，不解释页签或工程命令。组模型包含 title、可选 caret 和 tools；工具包含 key、label、icon，可选 caret 与 enabled（缺省启用）。新增同类页签复用该渲染器；布局不同的页签可使用独立内容组件，公共外壳不收集各页签的工具条件分支。现有翻译上下文、工具顺序与 Theme token 保持不变。

RibbonTile 将图标、至少两行的文字区和下拉指示区分开；没有下拉的工具仍保留指示区高度。单行 / 双行文案不再改变图标纵向位置，图标顶边与文字首行分别对齐。HTML 的公共 CSS 使用相同三行网格，防止两份设计基准漂移。

布局取证（`tests/cpp/app/shell_module_load_test.cpp`，029 起常驻）：环境变量
`PANTA_SHELL_CAPTURE_PATH` 指向目标 PNG 时保存 Shell 首帧渲染，
`PANTA_SHELL_DUMP_GEOMETRY` 置非空时打印组件内容树几何；ctest 默认不设置、
无副作用。`PANTA_PROJECT_CAPTURE_DIR` 指定目录时，工程状态测试额外保存
created.png / opened.png，以及保留已打开工程的 start-learn.png，工程数据只写测试临时目录。排查布局时的示例如下
（仓库根目录，先 `cargo build --locked`；
`QT_SCALE_FACTOR` 可模拟不同 DPR）：

```sh
STAGING=.toolchain/deps/qt/staging
QT_QPA_PLATFORM=offscreen \
QT_PLUGIN_PATH="$PWD/$STAGING/plugins" \
QML_IMPORT_PATH="$PWD/$STAGING/qml" \
PANTA_SHELL_CAPTURE_PATH=/tmp/panta-shell.png \
PANTA_SHELL_DUMP_GEOMETRY=1 \
QT_SCALE_FACTOR=1.5 \
  target/native/debug/app/panta_qml_shell_module_test
```

## 尺寸集中化规则

Theme 集中管理 spacing、padding、radius、borderWidth、iconSize、fontSize、controlHeight、条带高度（titlebar/menubar/ribbon/statusbar）、leftPanelRatio/MinimumWidth、layersPanelRatio、windowMinimumSize 等可配置视觉值。采用语义 token，例如 `controlHeight`，而不是在各组件重复相同数值。

所有视觉尺寸默认值只在 Theme 的权威默认配置中定义；组件声明输入属性绑定 token，面板若覆盖也应传 Theme token 或根据可用空间计算的值，不另写视觉魔法数字。`0`（无间距）、计数、索引及纯算法常量可以保留；具有视觉设计含义的比例、偏移仍使用 token。width/height 的父布局绑定和内容测量不应改成固定主题尺寸。

UI 尺寸统一采用 Qt Quick 逻辑像素语义，不自行乘设备像素比；图标栅格资源分辨率与控件布局尺寸区分。高 DPI、字体变化、英文/中文长文本和小窗口下仍需验证布局。业务数值、网格单位及几何尺寸不属于 Theme。

## 组件与弹窗整理（099 已实施）

[099](../task/099-qml-components-and-dialog-consolidation.md) 已将公共选择与按钮样式迁入 Atoms，弹窗复用公共窗口和内容外壳；构建、质量检查及视觉验收的真实状态见任务记录。SidebarPanel 装配 Panels/Sidebar 下的 ProjectTasksPage、ToolsPage 和 SharedViewsPage；工程任务页隐藏滚动条，保留滚动。

- 下拉框完整沿用 Import 的 Basic 外观，右侧使用实心三角，高度统一为 30 并由原子层绑定 Theme；模型、当前选择和业务响应由调用方提供；尺寸参数按用途命名，不因数值相同而绑定到无关组件的 token。
- 普通按钮默认 92 × 24；较长表单动作可按内容覆盖宽度。普通 CheckBox 行高 24、无内边距、指示框 16 × 16。圆角保持固定 token，胶囊和圆形指示器按尺寸计算。
- 面板与弹窗关闭按钮的上、右间距使用同一 token，沿用现有右间距。
- 公共弹窗结构及控件样式统一实现，按钮顺序、Help 位置与关闭限制显式配置；草稿初始化、校验反馈、异步保存和上下文检查留在业务界面。
- 原子控件不内置 `Layout.fillWidth` 等父布局分配策略；表单行、单位与分组布局归组合层。当前仅服务于单个业务界面的结构无需拆文件。

## Theme 与 DSL 的单向数据流

桌面启动时，C++ `ThemeViewModel` 从 Qt 资源读取内置主题。Rust `panta-core::theme::ThemeService` 解析并校验基线与覆盖，合并有效值为完整快照。`Theme.qml` 通过只读绑定消费快照。窗口验收见[任务 030](../task/030-theme-dsl.md)。

主题资源按职责分层。

- `gui-default.pa`（`kind: variables`）保存完整默认快照，包括窗口约束、布局尺寸、字号和默认颜色。
- `light.pa`、`dark.pa`（`kind: theme`）保存覆盖参数，未声明的键继承基线。语法和覆盖示例见 [`.pa` 规范](../standards/pa.md#推荐形状)。

这样“换主题”是选择另一份 `.pa` 覆盖，不是复制一份 QML。平台 surface 的运行时位置、实际 item 宽高和 DPR 仍由 C++ 原生适配器计算，不能写成 `.pa` 固定坐标；VTK 相机/几何默认值也不属于 GUI Theme，除非未来明确纳入独立的渲染配置域。

新增可主题化的 QML 视觉参数时，同步添加 Rust `theme_schema.rs` 的 DSL 键、QML 属性名、类型和值域，在 `gui-default.pa` 提供完整默认值，并在 `Theme.qml` 暴露只读绑定；覆盖与快照测试也要验证映射。仅属业务状态或组件内部实现的参数不进入 Theme。

主题覆盖可包含任意 schema token；未声明的尺寸、字号和颜色继承基线。键名映射由单一 Rust schema 明确定义，例如 `spacing-small` 映射到 `Theme.spacingSmall`，不按字符串猜测属性。颜色使用 string 并校验十六进制颜色或 `transparent`；DSL 数值仍无量纲，主题 schema 将尺寸解释为逻辑像素，与 CAE 物理单位无关。业务 key 使用短横线，快照属性使用 schema 声明的 camelCase 名称。

应用主题的生命周期独立于工程。桌面 schema 在服务构造时检查基线完整性和覆盖值，拒绝未知键、错误类型、非法颜色、非有限或越界数值。类型不匹配返回 `theme.invalid_token_type`。运行期切换选择已有的完整快照。

## 切换、编辑与持久化

主题服务默认选择 `light`。完整桌面在启动时通过 `Settings.themeId` 恢复已保存的主题。用户切换时，`ThemeViewModel` 发布已校验的快照，应用通过 `Settings.setThemeId` 保存偏好。保存失败时，应用恢复先前保存的主题。组件通过属性绑定更新；持久化与恢复依据见[任务 125](../task/125-settings-service-and-qt-adapter.md)。

主题编辑器仍为规划。届时由显式服务命令校验并写入主题 DSL，再发布快照，保持 Theme 属性绑定的单向数据流。
