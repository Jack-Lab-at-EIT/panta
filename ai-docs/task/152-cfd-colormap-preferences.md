# 152 — General 中的 CFD 结果色图偏好

- 状态：implemented
- 阶段：应用平台扩展
- 依赖：[115](115-platform-application-menu-and-settings-entry.md)、[125](125-settings-service-and-qt-adapter.md)、[146](146-solid-3d-gui-filling.md)
- 优先级：P2
- 负责人：Codex
- 创建 / 更新：2026-12-02 / 2026-12-03

## 范围

在 Settings → General → Preferences 中分别设置压力、温度、填充率的色图，供当前用户跨工程使用。用户已确认每个字段以参考图 `CFD_colormaps.svg` 的组内首项为默认。多色参考中的两项可用于任一字段。

| 字段 | 默认 | 其他选项 |
|---|---|---|
| 压力 | coolwarm | RdBu_r、viridis、turbo、jet |
| 温度 | inferno | plasma、hot、turbo、jet |
| 填充率 | Blues | cividis、turbo、jet |

依照[原型工作流](../../prototypes/shell/README.md)，先在既有设置与 Fill 结果 HTML 中验证预览、保存和取消。用户确认后再迁移 QML、接入应用偏好持久化，并将同一选色用于桌面云图与色标。

窗口验收时用户指出上端刻度偏低，并明确以灰框为准。上下刻度分别沿灰框的顶边、底边向右延伸，边框和刻度同厚。其余三个刻度在两端之间等距排列，各数值与对应刻度垂直居中。沿用已确认的色标布局和交互，同步修正原型与 QML，并以渲染像素复核。

## 验收

- [x] 原型显示三个字段的默认色带，切换选项只更新对应字段的预览，OK 应用，取消丢弃草稿。
- [x] 结果原型使用所选色图绘制云图和色标，保持物理范围、单位及未填充区域的显示语义。
- [x] 用户确认原型，桌面端实现并在 macOS 验证偏好重启恢复、当前结果重绘及真实窗口显示。
- [ ] Windows 与 Wayland 的原生视口实机验收。

## 验证记录

2026-12-02，对照附件确认各组色图顺序。桌面设置由任务 115、125 提供，三个 Fill 输出字段与现有色标属于任务 146。

同日，Chromium 在本地文件模式验证独立设置页和应用菜单内嵌入口的确认、取消、关闭、跨页草稿和语言提交失败。已打开的结果页收到设置变化后同步更新云图与色标。根据用户反馈修复预览边框重复绘制的对侧端点像素，再从截图复查三个字段的两端；用户确认此版并授权桌面迁移。独立审查按 SVG 复核全部 170 个采样色值，原型阶段的 `cargo verify-changed` 通过 63 项相关 CTest。

桌面迁移后，在 macOS 设置窗口验证取消、保存以及重启恢复。用有空间压力梯度的临时工程复现 VTK 9.7 在换色后沿用旧纹理的问题。仅当当前结果的色图发生变化时，刷新该 mapper 的 GPU 资源，保留已有 CPU 网格、标量和相机。在 33,317 个四面体的工程窗口切换 jet → viridis → jet，模型和色标在同一时间步一起换色。Cocoa / WebGPU 回归以两个位置验证 viridis → coolwarm 的首帧，分别从 `#668bbd`、`#7cf29c` 变为 `#c9e9ff`、`#ffd5b7`。独立评审指出离屏基准也需刷新旧绑定，两个渲染入口现使用同一实现。

按用户放大截图调整灰框后，Chromium 在 1440×900、920×741 两种尺寸，分别以 1× 和 2× 验证普通态与键盘聚焦态。八组截图中的上下端横线与旁边的刻度均连续、同厚。Qt 窗口截图回归逐行比较灰框与端点刻度，在 1×、1.25×、1.5×、2× 下均通过。2× 样图中，两者在顶部同时覆盖第 66–67 行，底部同时覆盖第 514–515 行（从 0 计）。macOS 原生工程窗口同时核对了压力场两端的 9.932823 和 0.07143576 MPa。

在仓库根目录通过 `cargo build --locked` 和 `cargo verify-changed`。变更选择器覆盖完整 Rust 范围与 97 项 CTest，包含使用隔离 macOS 系统偏好域的原生存储测试。压力场回归验证重复保存、修改填充率和修改压力色图分别触发 0、0、1 次网格更新通知。窗口验收使用 macOS arm64，Windows 和 Wayland 尚待实机验证。

2026-12-03，[Windows Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46983973256/job/143832501861) 中 `Qml.ThemeAtoms` 的竖向色带偶发读到透明像素。截图前等待 `Canvas.painted`，继续断言三个取样点的颜色。只调整测试同步，适用原型豁免。

macOS arm64 定向重复 25 轮全部通过，3 路并行的 QML 标签 15 项通过，变更文件通过 clang-format 与 clang-tidy。独立评审核对了绘制信号的订阅时机和颜色断言。[7905cef 的 Windows workspace](https://github.com/Yuki-Nagori/panta/actions/runs/46985795840/job/143839425361) 中 `Qml.ThemeAtoms` 及全部 94 项 CTest 通过。
