# 146 — 桌面 Solid 3D 充填流程

- 状态：implemented
- 阶段：应用平台扩展
- 依赖：[097](097-analysis-logs-dock.md)、[136](136-molding-solver-mesh-handoff.md)、[145](145-local-solver-adapter.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-11-30 / 2026-12-01

## 范围

新导入默认 Solid 3D。选择 Dual Domain 或 Midplane 时，显示当前桌面充填不支持该网格类型的提示，并阻止借此开始充填。保留已有工程中的网格类型记录。沿用 Home 和 Plan tasks 的 Analyze 入口、启动后打开 Logs、运行中改为 Stop analysis、按方案查看会话内历史运行、选择结果场量并播放已完成帧。输入、日志和结果保留在工程运行目录，重开后恢复结果树另行实施。

充填消费工程已绑定的四面体网格。[141](141-background-step-mesh-operations.md) 将现有 Mesh Tool 接到当前导入零件的后台生成与预览，生成产物随工程保存。各工艺设置弹窗沿用既有布局。网格类型与单元定义见 [网格架构](../architecture/mesh.md#注塑分析的网格类型)。本地运行配置提供材料和默认数值参数，Panta 记录本次输入选择和网格修订。公开源码、配置示例和原型使用通用名称及合成数据。

点击 Home 或 Plan tasks 的 Injection Locations 后直接在型腔表面手动点选。自动候选沿用 Plan tasks 的 Fill 行打开 Analysis Sequence，选 Gate Location，随后使用 Analyze 并在视口选择生成的候选。自动结果默认高亮按体网格内流路长度排序的第一项，仍由用户确认。两条路径用单浇口草稿编辑直径及确认，取消保留原浇口。手动放置可先于体网格，候选生成与 Fill 分析依赖对应的体网格。修订原型经维护者确认后已迁移桌面。流路排序沿用已确认的布局、点选和保存动作。浇口排序及到体网格的映射策略见 [136](136-molding-solver-mesh-handoff.md)。

## 实施

1. 在现有 [Import 原型](../../prototypes/shell/open-project/open-project.html) 和 [已导入工程原型](../../prototypes/shell/imported-project/imported-project.html) 验证默认项、网格兼容性提示、入口设置、运行、停止、失败与结果回放。使用 `?mesh-ready` 模拟已交接的体网格。
2. 依照 [原型工作流](../../prototypes/shell/README.md) 获得原型确认后迁移 QML。Rust 负责运行状态、取消、输出与任务隔离，Qt 展示状态，VTK 负责结果的视口显示。
3. 用可公开合成进程覆盖状态与失败分支，用本地真实用例检查预检、求解、结果播放和切换方案。真实窗口使用 `cargo build --locked` 后的 panta.app。

## 验收

- [x] Solid 3D 为新导入默认项，其他类型的提示明确，历史工程保持可读。
- [x] 手动面上拾取与候选生成均可确认局部浇口，缺网格或浇口映射无效时不能启动充填。
- [x] 启动后显示真实阶段和日志。停止及失败状态准确，当前会话的运行与结果按方案隔离。
- [x] 成功后进入结果树和播放；完成状态需有有效终场。
- [x] 公开暂存区不含本地提供者标识、私有配置值、算例、源码或制品。

## 实际验证

2026-12-01 验收回归。桌面浇口标记改为与缩放和工程直径无关的视口定位点。Fill 和 Gate Location 的入口以当前工程实际提交且文件存在的体网格为准，重新触发 Analyze 时再次核对。此轮修复既有标记和启动前置条件，沿用已确认的面板和操作流程。

- macOS 调试窗口验证保留绑定和浇口记录、缺失网格文件时，Fill 与 Gate Location 的 Analyze 均禁用；网格完整的对照工程仍可分析。缩放型腔时，浇口点保持约 10 个逻辑像素宽。Rust 覆盖未提交资产和已提交文件丢失，6 项相关 CTest、所改 Rust crate 的 Clippy、所改 C++ 编译单元的 clang-tidy 和变更格式检查通过。

- 原型浏览器验证手动入口直接进入视口拾取，点选后可以确认，取消会保留原浇口。既有 Fill 行可切换到 Gate Location，打开对应工艺设置，运行示例 Analyze 后可选候选，确认后保留浇口和日志。小窗口中模型、候选、直径和确认按钮均可见。
- macOS 调试窗口验证原 Mesh Tool 与全局边长完整，Mesh 不再弹出 STEP 文件选择。真实手动拾取的 4 mm 浇口映射到 24 个局部入口三角形，合计约 14.09 mm²。桌面启动充填后日志显示进度，Stop analysis 确认终止。
- 在同一公开合成型腔上从 Fill 行切到 Gate Location，Analyze 产生 3 个几何候选。点选候选能显示有效面积并确认，然后切回 Fill。旧编号面组计划由 Rust 回归测试确认拒绝。
- 流路排序更新后通过 `cargo build --locked`，以及 i18n、Fill ViewModel、AnalysisPanels 和 ViewportModuleLoads 四项 CTest。在 macOS ARM64 实机再次运行 Gate Location。编辑器打开时首选已高亮，直径 4 mm 的入口面积为 11.13 mm²。改选候选并确认后，当前体网格上的自动浇口保存面积为 11.83 mm²。沿用已确认的界面布局，无需新原型。
- 使用生成的 4 mm 浇口，面积约 11.69 mm²，20 张入口面，运行设置为 5% 截止。真实作业以带警告完成返回终场，时间约 0.157 s。Results 中加载填充率云图，从首帧播放到终帧，色标范围为 0–100%。
- 本地 Rust 定向测试、`cargo lint --check --changed` 和变更格式检查通过。macOS 92 项 CTest 通过，其中偏好存储测试单独在可写系统偏好的环境执行。Windows 和 Linux 的桌面交互待实机验收。
- 独立代码评审复核局部入口、网格修订、异步上下文和旧计划拒绝。独立暂存区评审未发现私有标识、真实配置或制品。公开进程与字段映射仍可与已知接口契约比对。
