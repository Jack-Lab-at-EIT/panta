# panta 图标设计规范

更新日期：2026-12-08。适用于 `qml/icons/`、Shell 图标使用点与 HTML 视觉原型。

## 视觉语言

采用紧凑、几何化、轻量多色的线性图标：主要轮廓清楚，使用少量蓝、红、黄、绿等语义点缀与浅色填充；色块帮助识别，不依靠色相单独传达操作状态。保留`shell.js` symbol 中的自然构图、比例、描边与配色，不为匹配旧的 24 网格把原始图形强行拉伸或再次单色化。不同功能可以有小图标、Ribbon 图标与 Start & Learn 入口图标三档画布，最终显示尺寸由 Theme 和宿主上下文控制。

- 操作图标使用明确的主体轮廓与少量语义色；同一动作在菜单、工具栏和 Ribbon 中复用同一概念资源。
- 工程树、STL、Plan tasks 与任务图标允许按本身语义保留不同形状和颜色；任务状态仍须有形状/符号提示，不能只靠绿/灰等颜色。
- caret、关闭、翻页等辅助符号可保持单色；它们也使用 shell.js 对应 glyph 和统一的宿主交互色。
- Welcome `panta` 3D 标志不是操作图标；它的真实几何由任务 053 实现，颜色与表面方向遵循任务 081 的视觉规范。
- `qml/branding/panta-placeholder.svg` 是临时应用标识，由维护者提供的 `.welcome-tab-icon` CSS 视觉规则转为 SVG；它用于 Welcome 文档页签与窗口图标，不属于 `shell.js` 操作图标 symbol 清单。正式品牌资产确定后替换并更新相应资源。
- 不引用、描摹或嵌入第三方应用品牌、专有字形、图标字体或无明确来源的图标包。截图只作为布局与风格方向。

## 权威图形与资源映射

[`prototypes/shell/shell.js`](../../prototypes/shell/shell.js) 中的 HTML SVG `<symbol id="i-<id>">` 集合定义图标的视觉和 ID。新增图标前先核对该 sprite 中的概念与 ID，确需增加时先在原型中补充 glyph，再按同一 ID 建立 QML 资源。ID 命名使用小写 kebab-case，在各宿主中表示同一概念。

[`qml/icons/`](../../qml/icons/) 保存由该清单对应到 QML 的独立 SVG，文件名使用 `<id>.svg`。迁移过程和验收见[任务 081](../task/081-qml-visual-language-and-iconography.md)。

[`资产一致性测试`](../../tests/qml/theme_component_test.cpp) 校验 symbol ID 与 SVG 文件名集合、QML 引用、加载模式及单色 provider 白名单。Ribbon、任务列表和 Layers 的动态图标模型也纳入校验。

[`ThemedIcon.qml`](../../qml/Components/Atoms/ThemedIcon.qml) 提供两种加载方式。多色符号使用 `preserveSourceColors: true` 保留打包资源的原色。默认 `false` 通过[单色 provider](../../native/app/icon_provider.cpp) 加载并着色，适用于白名单中的单色图标。

## QML 资源与颜色

- 以 `qml/icons/` 中独立 SVG 文件供 QML 使用，不让运行中的 QML 加载 `ai-docs/`。静态 SVG 继续经 `qt_add_resources` 随模块打包；遵守仓库对 QML/SVG 的文件规范。
- 保留 symbol 的原始 viewBox 和坐标比例；宿主用 Theme token 控制逻辑像素大小，图标不自行乘 DPR。资源中不嵌入位图、字体、脚本或外部 URL。
- 彩色 SVG 必须使用保留原始填色的资源加载路径，不可经过会把 alpha mask 染成单色的 `panta-icons` provider。caret、close 等单色 utility glyph 可继续走 provider；组件要明确区分两种呈现方式。
- 使用 QML Image / SVG 的具体渲染路径、qsvg 依赖、缓存和 DPI 行为需通过打包测试及适用的 CPU/GPU 基准验证；不得假定彩色 SVG 与单色遮罩的性能完全相同。
- SVG 作为装饰内容时设为屏幕阅读器忽略；操作按钮通过宿主英文源 `qsTr()` 文案提供 `Accessible.name` 与 tooltip，并保留键盘焦点、禁用原因和文字标签。
- 图标状态的颜色与组件状态保持协调；正常、选中、悬停、按下、禁用及焦点不能因 glyph 固定色而无法辨识。需要变色时按设计拆分资源或使用宿主叠层，不得破坏彩色图标本身含义。

## 来源与商业使用记录

- 当前 `shell.js` symbol 是本项目原型内编写的 SVG 路径，不依赖外部图标包；Welcome 字样是 CSS 效果，不是已生成的 STL 或位图。参考截图由维护者提供，不等于其中第三方素材的授权。
- 每项正式资源登记“内部绘制 / 外部来源、作者或来源 URL、许可证、版本、修改情况、使用位置”。不确定来源的旧资源须核验，未澄清前不得视为可发布资产。
- 生成式服务的条款可能将服务输出的权利转让给用户，但该权利归属不证明内容独创，也不保证没有第三方权利冲突。OpenAI 当前条款说明用户拥有 Output，同时指出输出可能相似且不保证准确/无侵权；商业发布前仍需评估商标、外观和第三方输入权利。[OpenAI Terms of Use](https://openai.com/policies/row-terms-of-use/)

## 流程与审查

1. 先查 `shell.js` sprite 复用已有 glyph；改变符号或增加符号先同步原型、QML 资源与调用点。
2. 保留彩色资源的原始颜色；QML 调用点通过统一组件加载，避免散布 SVG 路径和魔法尺寸。
3. 从仓库根执行 `cargo build --locked`、适用的 `cargo lint qmllint`、`cargo format --check` 和 QtTest；检查资源打包后可加载，不以浏览器显示代替真实 QML 渲染证据。
4. 使用所锁定 Qt 实际检查 1.0/1.5/2.0 缩放、浅色背景、选中/悬停/禁用/键盘焦点，以及窄窗口下文字和图标对齐。
5. 影响构造、布局、资源解码、图标更新或帧呈现的 QML 变更须依 [QML 性能基准规范](qml.md#性能基准) 纳入对应手动场景；GPU 性能只在真实窗口测量。

- [ ] 图标概念复用且映射唯一；是否保留源 viewBox 与比例？
- [ ] 正常、禁用和焦点状态清楚，文本/可访问名称完整？
- [ ] 每项资源的来源、许可证、修改和调用点均可追溯？
- [ ] 多色路径未误用单色 mask；打包、缩放和性能证据齐全？
- [ ] HTML sprite、QML SVG、Theme、任务与索引同步，无旧资源残留？
