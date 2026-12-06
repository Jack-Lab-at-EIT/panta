# 153 — 视口投影切换、缩放与重置

- 状态：implemented
- 阶段：应用平台扩展
- 依赖：[064](064-vtk-navigation-and-orientation.md)、[065](065-vtk-zoom-and-cube-transition.md)、[114](114-view-ribbon.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-02 / 2026-12-06

## 目标与范围

模型视口默认使用透视投影。浮在 VTK 画面右侧居中的按钮从上到下是重置视图、透视、正交。顶部 View Ribbon 的投影入口和缩放全部共用同一个视口控制器，并提供相同的重置命令。切换投影保留朝向和焦点平面上的倍率。正交滚轮调整投影比例，透视滚轮调整视场角。缩放全部适配可见模型并保留朝向，重置视图恢复默认朝向并适配模型。两个命令均保留已选投影。

## 必读

- [桌面 HTML 原型](../../prototypes/shell/README.md)、[视口](../architecture/visualization.md)、[Qt / Rust 边界](../architecture/native-domain-boundaries.md)
- [注释](../standards/comments.md)、[仓库文件](../standards/repository-hygiene.md)、[验证与评审](../standards/validation-and-review.md)、[代码生命周期](../standards/code-lifecycle.md)、[提交](../standards/commits.md)
- [VTK 相机 API](https://vtk.org/doc/nightly/html/classvtkCamera.html)，仓库使用 VTK 9.7.0，2026-12-02 查阅。

## 职责与实施

1. 更新导入工程 HTML 原型，验证子视口导航和顶部 View Ribbon 的交互。2026-12-02 维护者在对话中确认右侧布局和重置语义，并要求接入工具栏。原型试用后，默认投影按维护者要求采用透视，与 Abaqus/CAE、COMSOL、Fluent 一致。
2. C++ 原生视口持有临时相机状态，处理投影、构图、滚轮和裁剪。悬浮按钮由 VTK 层绘制并命中，避免原生表面盖住 QML 控件。`CaeViewport` 为 QML 提供后端中立的属性与命令。QML 显示顶部工具栏状态、派发操作。继续由 Rust 持有工程、资产和求解状态，无 CXX 或持久化格式改动。
3. 清理移动相机的滚轮实现及其过时断言，验证正交、透视、连续滚轮、方向切换、适配窗口与两个 UI 入口。无兼容例外，无新增构建模块。

## 验收标准

- [x] 初始透视，视口与 Ribbon 选择同步，切换投影保留焦点和观察方向。
- [x] 两种模式连续缩放时，相机位置、朝向和深度裁剪范围稳定。
- [x] 缩放全部保留角度，重置视图恢复默认角度。两者都显示完整模型并保留投影。
- [x] 原型、受影响检查、真实窗口及独立评审结果已记录。

## 评审后续

- 相同几何的连续标量帧保留待执行的相机命令和悬浮按钮按下状态。仅在存在待执行命令或按住按钮时比较顶点，便于在模型替换后刷新前释放的情况下取消旧交互。自动构图继续使用现有的结果帧包围盒判定。
- HTML 的 STL 和 Fill 云图共用投影、旋转和缩放变换，分别保留原有的初始姿态。保持已确认的布局与交互，更新原型并复验。

## 验证计划与结果

2026-12-02，macOS 27.2.1 ARM64。命令从仓库根目录运行，native Debug 使用 Qt 6.12.1、VTK 9.7.0、LLVM 22.1.7。

| 入口 | 实际结果 |
|---|---|
| Chromium 1280×720 离线渲染导入工程 | 检查截图。按钮在画面内贴右且垂直居中，重置在最上，透视默认选中。两个入口同步，缩放全部保留方向，重置恢复方向并保留投影。两个 JS 文件通过 `node --check`。 |
| `cargo build --locked` | 桌面目标构建通过。 |
| `cargo test-plan` | 变更包含 native CMake 配置，选择器按规则扩大到完整范围。 |
| `cargo verify-changed` | 格式、lint、Rust 测试通过。沙箱内 CTest 96/97 通过，`QtAdapter.UserSettingsStore` 无权写随机测试域的系统 plist。仅在沙箱外补跑该测试，1/1 通过。最后调整的四个翻译单元另以同一编译数据库复跑 clang-tidy，全部通过。 |
| CTest 定向运行 `Visualization.PrimitiveScene`、`Visualization.ViewportNavigation`、`Qml.RibbonPanels`、`Qml.ViewportModuleLoads` | 4/4 通过。覆盖两种投影倍率、滚轮姿态和深度范围、Framebuffer 命中及 Ribbon 响应。Ribbon 另以 Qt `click()` 复验可选状态外部更新。 |
| Cocoa 原生测试 `panta_qml_viewport_module_test`，`QT_QPA_PLATFORM=cocoa PANTA_TEST_NATIVE_VIEWPORT=1` | 悬浮层 GPU 像素、VTK 点击派发、视口生命周期、结果着色均通过。另读回连续缩放后覆盖模型近表面的按钮像素。CLI 沙箱内无 Qt 屏幕，使用本机图形会话运行。CUA 两次返回连接续期失效，完整应用窗口的 AX 与人工点按待验收。 |
| 独立只读评审和后续复核 | 检查相机计算、原生覆盖层、Ribbon 调用、状态边界及回归证据，未发现需修复问题。 |

### 正交高亮补验

2026-12-02，维护者报告悬浮按钮切到正交时缺少高亮。Cocoa 像素回归复现了相机已切换、正交背景仍偏亮的情况，读回 `#e8ffff`，预期与透视选中背景 `#e3f0fc` 一致。修复后使用固定材质的选中图元，并清理覆盖层深度、保留场景颜色。此次修复沿用已确认的原型交互。

- `cargo build --locked`、定向 CTest 3/3、涉及文件的 clang-format 和 clang-tidy 通过。
- Cocoa/WebGPU 原生测试读回两个按钮的像素，确认模型与按钮重叠、两种投影往返和重置后均正确显示高亮。窗口生命周期和结果着色用例通过。以 `QT_SCALE_FACTOR=0.75` 复跑悬浮导航用例通过。
- 独立只读复核检查选中图元的更新及销毁路径，无需修复的发现。

### 评审发现复验

- 2026-12-02，Cocoa/WebGPU `native_preserves_camera_commands_across_result_frames` 通过。覆盖缩放全部排队后换帧、重置按钮按下与释放两侧各换一帧，以及相同包围盒的不同几何在刷新前取消旧投影点击。原生悬浮导航和窗口生命周期回归通过。
- Chromium 1280×720 检查 STL 与 Pressure 云图原型，验证初始变换、两种投影、滚轮倍率、右键旋转、适配保留角度和重置保留投影。渲染截图确认云图、色标和导航仍可辨认。
- `cargo test-plan --ci` 按本次后续改动路径选择 `app|bridge|mesh-cli|qml|visualization`，相应 CTest 64/64 通过。`cargo build --locked`、相关 clang-format、clang-tidy、qmllint、`node --check` 与 `git diff --check` 通过。
- 独立评审发现刷新前释放旧按钮的边界，补齐即时取消和同包围盒异几何断言。复核无剩余发现。

### View Ribbon 性能场景

Apple M4，Debug。`panta_qml_cpu_benchmark measures_view_ribbon_construct` 覆盖无模型及已加载模型，预热 1 次、采样 31 次，构造 p50/p95 分别为 8.66/11.62 ms 和 4.50/9.56 ms。`panta_qml_gpu_benchmark measures_view_ribbon_rendering` 使用 Metal、1000×700、DPR 2，预热 30 帧、采样 3×60 帧。无模型和已加载模型的 GPU 时间戳 p50/p95 分别为 0.092/0.138 ms 和 0.082/0.252 ms。该场景只测 Qt 工具栏，供后续同环境比较。

### macOS 完整应用复验

2026-12-06，在 macOS 27.2.1 arm64、commit `886f383` 的仓库根目录执行 `cargo build --locked` 通过。打开 Debug 应用，在既有临时工程中加载 `box_mm`，获取 AX 树和真实窗口截图。默认透视时 Ribbon 和悬浮按钮均显示选中。点按悬浮正交后 Ribbon 透视复选框取消选中。点按 Ribbon Reset View 后仍为正交，从 Ribbon 切回透视后悬浮透视重新高亮，随后 Zoom All 显示完整模型。悬浮重置和滚轮输入沿用已有 Cocoa 原生测试结果。验收后退出应用。

## 完成摘要

模型视口默认透视。右侧 VTK 悬浮按钮和顶部 View 工具栏共用临时相机状态，两种投影中的滚轮缩放都只改变倍率。macOS 已完成 Cocoa/WebGPU 原生窗口测试，并通过完整应用截图和点按复验投影同步。Windows / Wayland 实机验收待补。
