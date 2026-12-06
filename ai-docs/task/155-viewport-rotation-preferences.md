# 155 — 视口旋转方向偏好

- 状态：implemented
- 阶段：应用平台扩展
- 依赖：[125](125-settings-service-and-qt-adapter.md)、[152](152-cfd-colormap-preferences.md)、[154](154-viewport-cursor-zoom.md)
- 优先级：P2
- 负责人：Codex
- 创建 / 更新：2026-12-02 / 2026-12-06

## 目标与范围

在 Settings → General → Preferences 加入两个独立开关。X 反转鼠标横向拖动，Y 反转鼠标纵向拖动。两项默认关闭，OK 后应用到已打开和后续打开的模型视口，取消丢弃草稿。两个开关控制右键拖动旋转的方向。

先验证设置和模型视口的 HTML 原型，待维护者确认后迁移到 QML。桌面端由 Rust 设置快照持有默认值和生效值，Qt 适配单次偏好保存，C++ VTK 视口使用设置控制输入增量。保持偏好与工程数据各自的保存入口。[原型工作流](../../prototypes/shell/README.md) · [Qt / Rust 边界](../architecture/native-domain-boundaries.md)

## 验收与验证

- [x] HTML 原型显示两个开关，验证两轴独立翻转、取消、保存和重新打开。
- [x] 维护者确认原型后迁移桌面设置。已有偏好没有两轴字段时保持默认方向，保存后重启恢复选择。
- [x] 本机 VTK 验证右键拖动、两轴同时翻转及设置即时生效。通过受影响测试和独立评审。

## 验证记录

2026-12-02，Chromium 离线文件模式验证 1080×720 和 640×580 的 Settings、内嵌设置入口、保存与取消、两轴独立及同时生效、色图和旋转同时提交，以及已打开 STL 和 Fill 的右键旋转。原型 `cargo verify-changed` 通过，CTest 63/63。独立只读评审通过，维护者确认布局并授权接入桌面版。[设置原型](../../prototypes/shell/application-menu/settings-dialog.html)

2026-12-02，`cargo test-plan` 因 CXX 公共边界扩大到全量范围。`cargo build --locked` 通过。桌面端 `cargo verify-changed` 通过格式、lint 与 Rust 单元测试。CTest 在沙箱内通过 96/97，macOS 系统偏好写入受沙箱限制的 `QtAdapter.UserSettingsStore` 在沙箱外重跑通过，覆盖 NativeFormat 偏好跨进程读写。

macOS Cocoa 测试窗口通过 `settings_pages_register_and_dialog_actions_work`，覆盖两个开关的独立选择、切页后保留草稿、取消、保存失败与提交。Cocoa/WebGPU 视口通过 `native_right_drag_respects_each_rotation_inversion` 和 `native_zoom_uses_current_cursor_and_fit_recenters`。独立评审检查了设置持久化、QML 绑定、原型和 VTK 输入路径，未发现需修复的问题。完整 Panta 窗口已启动并提交 GPU 帧，CUA 未能连接该窗口获取截图。Windows 和 Wayland 的实际窗口输入未验证。

2026-12-06，macOS 27.2.1 arm64，仓库根目录的 `cargo build --locked` 通过。在 commit `886f383` 的完整 Debug 应用里打开 Settings → General，截图与 AX 树均显示两个偏好开关。单独勾选 X 时 Y 保持关闭，接着勾选 Y 后两项均打开。取消并重开设置后，两项恢复到测试前的关闭状态。验收后退出应用。两轴右键拖动沿用上述 macOS 原生测试，Windows 和 Wayland 仍待实机验证。
