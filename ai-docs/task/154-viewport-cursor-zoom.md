# 154 — 视口滚轮以鼠标位置缩放

- 状态：implemented
- 阶段：应用平台扩展
- 依赖：[153](153-viewport-projection-navigation.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-02 / 2026-12-02

## 目标与范围

透视和正交滚轮缩放使用事件发生时的鼠标位置。光标下已有的几何保持原屏幕坐标，空白区也按同一屏幕位置缩放。维持相机位置、焦点、观察方向和深度裁剪范围。缩放全部、重置视图和自动构图从居中的投影开始。

C++ VTK 视口处理滚轮坐标和投影偏移。导入工程的 HTML 原型沿用页面布局，同步滚轮缩放计算和构图复位。[视口](../architecture/visualization.md) · [Qt / Rust 边界](../architecture/native-domain-boundaries.md)

VTK 使用实际限幅后的倍率和 `vtkCamera::SetWindowCenter` 补偿屏幕位移，整个光标射线上的位置共享同一投影变化。[VTK 9.7.0 相机投影实现](https://github.com/Kitware/VTK/blob/23f0a095621e91bbdbeace8451e22b950c8e5f46/Rendering/Core/vtkCamera.cxx)

## 验收与验证

- [x] 两种投影保持离中心的鼠标锚点，支持缩放往返和到达倍率上下限。
- [x] 真实视口的滚轮事件使用当前坐标，缩放全部和重置视图重新居中。
- [x] 原型的 STL 和 Fill 结果使用相同滚轮行为，构建、受影响测试和独立评审通过。

2026-12-02，在仓库根目录使用 macOS 27.2.1 ARM64、Qt 6.12.1、VTK 9.7.0 验证。

- `cargo build --locked` 通过。`cargo test-plan` 选中 `app|bridge|mesh-cli|qml|visualization`，`cargo test-scope l2` 和 `cargo verify-changed` 均通过，CTest 64/64。两种投影的前后两个深度点均保持锚点，覆盖缩放限幅且相机姿态与裁剪范围稳定。
- Cocoa/WebGPU `native_zoom_uses_current_cursor_and_fit_recenters` 验证两种投影使用两处鼠标位置、GPU 像素变化、缩放全部和重置；`QT_SCALE_FACTOR=0.75` 复跑通过。悬浮层、换帧命令和窗口生命周期回归也通过。
- CUA 绑定本机构建的 `panta.app`，在 Welcome 字标右端滚轮放大，橙色字标边缘留在光标处。检查截图后关闭应用。
- Edge Chromium 实测 STL 和 Pressure 云图原型各两种投影的屏幕锚点、缩放往返和居中。`node --check`、`git diff HEAD --check` 通过。
- 独立只读评审核对投影偏移、framebuffer 坐标、居中路径、原型变换与回归证据，未发现本次引入的缺陷。

Windows 和 Wayland 的原生窗口交互待实机复验。

## 评审后续

本次补齐滚轮放大后 GPU 像素读回的有效性断言。使用 `main`（`0223d64`）的视口实现对照 `QT_SCALE_FACTOR=0.75` 实窗，复现了 VTK 视口偏离 Qt 内容区及首次滚轮重绘的位置异常。根据维护者反馈，本次同时修正 Cocoa 子视图在 Qt 缩放下的位置与大小，并验证原生鼠标坐标仍与 framebuffer 对齐。

- Qt 逻辑坐标先换算为 backing 像素。VTK 按 backing 像素同步大小，Cocoa 将尺寸和位置偏移换算为宿主坐标的点，再按宿主轴向放置子视图。[VTK 9.7.0 Cocoa 窗口实现](https://github.com/Kitware/VTK/blob/23f0a095621e91bbdbeace8451e22b950c8e5f46/Rendering/UI/vtkCocoaHardwareWindow.mm)
- 新的原生位置回归使用窗口坐标和实际 backing scale。旧实现在 `QT_SCALE_FACTOR=0.75` 时将 X 放在 88 px，期望 66 px。回归也捕获了试改方案中的纵向翻转。最终验证 `1`、`0.75`、`1.25` 三种缩放因子下的位置、resize、原生 GPU 缩放、悬浮按钮和生命周期，全部通过。
- 在隔离测试程序中注入无效的放大帧颜色，确认断言按预期报告读回失败。正常 WebGPU 像素测试通过。
- CUA 在 `QT_SCALE_FACTOR=0.75` 下验证修复后的完整应用。VTK 视口与工具栏、文档区域对齐，首次滚轮后边界稳定，换位置缩小仍保持光标锚点。验收后关闭应用。独立只读复核通过。跨显示器动态 DPR 切换待实机验收。
- 最终 `cargo build --locked`、`cargo verify-changed`（CTest 64/64）和 `git diff HEAD --check` 通过。
