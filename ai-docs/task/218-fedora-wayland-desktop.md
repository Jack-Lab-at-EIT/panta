# 218 — Linux Wayland 桌面体验与宿主依赖

- 状态：done
- 阶段：应用平台维护
- 依赖：[051](051-integrated-window-titlebar.md)、[133](133-qt-6-12-toolchain.md)、[186](186-vtk-sdk-upgrade.md)、[198](198-window-platform-and-regressions.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 范围

核查 Fedora GNOME Wayland 窗口装饰和启动时重复的 Vulkan 提示。修复 VTK Wayland 子窗口重复创建和借用句柄销毁，以及 Qt 报告最小化时继续提交帧的问题。视口在 VTK 分数 DPI 缓冲区与 Qt 逻辑尺寸之间正确映射，Qt Quick 将视口的鼠标按键、移动、释放与滚轮交给 VTK 通用交互器，沿用现有导航、拾取和相机逻辑。VTK 私有实现按 `platform/`、`scene/`、`viewport/`、`navigation/`、`welcome/` 组织，Wayland surface 和 Qt Quick 指针转发使用 Linux 专用源文件。集中管理 Fedora、Ubuntu / Debian、Arch Linux 与 openSUSE Tumbleweed 的构建前置。任务索引保留六类，各类内按编号升序并校正归类。Linux 顶部窗口装饰沿用当前 Qt 实现。

阅读[原型工作流](../../prototypes/shell/README.md)、[依赖获取规范](../standards/dependency-acquisition.md)、[文档与示例维护](../standards/documentation.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收

- [x] 对照启动日志及实际代码，说明重复探测的来源、可调整范围和保留条件。
- [x] VTK 释放视口后，同一 Qt 进程可再次创建并渲染 Wayland 窗口。重复初始化沿用已建立的子 surface。Qt 报告最小化时暂停提交帧，恢复后可重新绘制。
- [x] GNOME Wayland 中经 Qt Quick 窗口递送的右键拖动、滚轮缩放和左键点选可触发真实 VTK 场景操作。
- [x] 宿主依赖文档能区分系统包、GPU 驱动、托管 Qt 与 native SDK。
- [x] 任务索引覆盖全部任务，核对顺序、分类、链接、阶段、依赖和状态。

## 验证记录

| 日期 | 环境及检查 | 结果 |
|---|---|---|
| 2026-12-12 | Fedora 44 GNOME Wayland，仓库根目录运行 `cargo test-plan` | 改动前工作区无变更，L1/L2 无测试目标 |
| 2026-12-12 | 对照托管 Qt 6.12.1 插件目录和 Fedora Qt 6.11.2 RPM | 托管 Qt 只带 bradient，Fedora Qt 的 Adwaita 插件是同版本私有 Qt 插件 |
| 2026-12-12 | `cargo build --locked` 后在真实 GNOME Wayland 会话运行 Panta，开启 `QT_DEBUG_PLUGINS=1 WAYLAND_DEBUG=client` | Qt 加载 bradient。两次 Vulkan 警告各出现一组，VTK 创建的子 surface 收到 Vulkan buffer |
| 2026-12-12 | 同一会话运行 `QT_QPA_PLATFORM=wayland PANTA_TEST_NATIVE_VIEWPORT=1 QT_QUICK_CONTROLS_STYLE=Basic target/native/debug/app/panta_qml_viewport_module_test` | 首个结果像素用例通过；第二个原生用例创建 Qt 窗口时在 `QWaylandDisplay::createSurface` 中崩溃 |
| 2026-12-12 | Fedora 44 GNOME Wayland，重新构建并运行相同 QtTest，开启 Wayland 协议诊断 | 15 项通过，1 项 offscreen 专用检查跳过。包括分数缩放（协议报告 160/120）、真实 GPU 像素、窗口重建、Qt 最小化状态、以及向 QQuickWindow 注入鼠标事件验证旋转、滚轮和浇口点选。未进行外部物理鼠标自动化 |
| 2026-12-12 | 仓库根目录运行 `cargo build --locked`、构建 `panta_viewport_gpu_benchmark` 和 `panta_project_stl_viewport_gpu_benchmark`，运行 CTest 的 `Visualization.*` 与 `Qml.ViewportModuleLoads` | 构建通过，CTest 5/5；仅编译性能目标 |
| 2026-12-12 | `cargo test --locked -p panta-xtask vtk_viewport_subdirectories_select_visualization_consumers` | 选择器覆盖新增私有子目录和 Objective-C++ 平台文件，保留 visualization、bridge、app、qml label |
| 2026-12-12 | `bash .github/actions/linux-gl-prereqs/host-packages.sh --check`、五种发行版 ID 的 `--install-command` 及 `python3 .github/actions/linux-gl-prereqs/test-install-cache.py` | Fedora glibc 2.43 宿主检查通过，各包管理器命令成功生成，APT 缓存模拟 6 项通过。其他发行版未执行实际安装 |
| 2026-12-12 | `cargo verify-changed`，随后用临时 `XDG_CONFIG_HOME` 复跑失败的 CTest，并在修改前的 `HEAD` 快照中构建和复跑 Ribbon/Shell | 格式、lint 和 Rust 检查通过。CTest 初次 156/159；设置存储用例改用可写配置目录后通过。RibbonPanels 与 ShellModuleLoads 的工具栏布局断言在基线复现相同的 0.5–1 像素偏差 |

## 决策与工作记录

- 独立标题栏和 Panta 自绘的无边框原型均通过 Firefox 布局与交互检查。用户最后确认 Linux 顶部窗口装饰保持现状，已撤回标题栏候选改动和后续 GTK 壳任务。参见 [Qt 的装饰协议说明](https://doc.qt.io/qt-6/qtwaylandcompositor-attribution-wayland-xdg-decoration-protocol.html)与 [FedoraQt 的装饰插件说明](https://github.com/FedoraQt/QAdwaitaDecorations)。
- 桌面视口使用 Wayland 硬件窗口。Dawn 预检在独立实例中请求适配器，实际 VTK 初始化随后再次请求。任务 186 记录了预检所规避的空适配器崩溃。
- Qt Quick 负责 Wayland 子 surface 上方的指针命中。VTK 通用交互器接收 Qt 转发，Cocoa 和 Win32 由各自的原生交互器接收。视口目录移动后由 AUTOMOC 统一编译元对象，避免增量构建复用指向旧头文件位置的手动 moc 包含。
- 分领域和最终独立评审完成。无 viewporter 时统一使用逻辑尺寸缓冲区规避非法缩放提交，并保留非 Wayland 的异步最小化测试。

## 完成摘要

Fedora 44 GNOME Wayland 的视口生命周期和 Qt 窗口输入回归已通过，Linux 顶部装饰沿用原实现。Windows 和 macOS 的平台选择和引用只进行静态核对，本轮实窗验证在 Fedora 完成。
