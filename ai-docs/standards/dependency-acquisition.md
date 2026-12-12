# 依赖获取与主平台环境

更新日期：2026-12-12。本文维护依赖供给规则和配置入口；技术选择见[版本基线](baseline.md)，构建职责与命令见[构建说明](../architecture/build-and-development.md)，实施证据见责任任务。

## 托管原则

- Cargo 引导将固定预编译包安装到仓库根 `.toolchain/tools/`、`.toolchain/deps/`；Cargo 与 native 构建树、临时编译输出保留在 `target/`。第三方 SDK 由独立管线生产，应用构建直接消费其制品。Cargo 依赖仍按各 crate 的构建脚本编译内置源码，例如 `zstd-sys`。构建不得写入受版本控制的源码文件，SDK 供给不得隐式回退到系统包、Python wheel 或源码。
- 资产必须匹配平台、架构、编译器 / 运行库 ABI、Qt 兼容范围及模块；缺包、摘要或 target 不匹配立即失败并给出诊断。个人安装的同名库不构成项目基线。
- 源码固定 tag 和 commit，归档固定 URL 与 SHA256；尽量选择相容的稳定版。升级同一提交更新实际清单、相关说明和任务，记录来源、构建选项、许可证、验证与回退；受依赖约束不能升级时记录重评条件。

## 主验证平台与宿主前置

任务 002 的初始验证环境为 macOS 26.3.1 arm64、Apple clang 17.0.0 / macOS 26.2 SDK / libc++。当前自有 C++ 使用托管 LLVM；历史主平台记录不等同于发布支持范围。

| 平台 | 开发者安装的宿主能力 |
|---|---|
| 全部 | git、rustup；Rust 版本和组件由根 [rust-toolchain.toml](../../rust-toolchain.toml) 固定。首次供给需联网，完整依赖缓存可供离线构建。 |
| macOS | Apple 命令行工具、SDK 与系统运行库；独立 Qt 源码生产还需系统 Perl。 |
| Linux | 见 [Linux 开发与运行](#linux-开发与运行)。 |
| Windows | MSVC Build Tools、Windows SDK 与 CRT；项目编译器为托管 clang-cl。 |

托管解析器仅在显式设置 `PANTA_USE_SYSTEM_TOOLS=1` 时读取 `CMAKE`、`CC`、`CXX` 或 PATH 中的本机工具。Windows 的 [Cargo 启动入口](../architecture/build-and-development.md#cargo-入口) 每次调用同一个解析器，并把目标专用编译器路径传给子 Cargo 进程。Linux aarch64 缺少固定工具资产时需走显式旁路；它只解决工具选择，不保证 Qt / native SDK 对该平台的完整支持。

### Linux 开发与运行

Linux x86_64 托管 SDK 以 Ubuntu 24.04 / glibc 2.39 为基线。本地构建的最小宿主前置包括 C 链接器、`pkg-config`、GL、xkbcommon、Wayland client / cursor、协议 XML 和 `wayland-scanner`。在仓库根目录运行 [宿主包检查](../../.github/actions/linux-gl-prereqs/host-packages.sh) 的 `--check`，或用 `--install-command` 查看包管理器命令。命令根据 `/etc/os-release` 识别 Fedora、Ubuntu、Debian、Arch Linux 和 openSUSE Tumbleweed，也接受显式发行版 ID。Debian 需使用满足 glibc 基线的版本，例如 Debian 13。Rustup 和 Git 另按快速开始准备。

桌面运行需要 Wayland 会话、可用的 EGL/OpenGL 驱动和 Vulkan ICD。优先使用发行版为当前 GPU 提供的驱动。AMD/Intel 的 Mesa Vulkan 软件包在 Fedora 和 Ubuntu/Debian 称为 `mesa-vulkan-drivers`，Arch Linux 按 GPU 选择 `vulkan-radeon` 或 `vulkan-intel`，openSUSE 按显卡选择其 Mesa Vulkan 实现。NVIDIA 应使用相应驱动的 ICD。Gmsh 网格 worker 需要系统 `libgomp.so.1`（Ubuntu 的 `libgomp1`）。宿主检查覆盖构建工具与开发文件，GPU 渲染由真实窗口单独验收。

Qt、VTK、OCCT 和 Gmsh 由锁定的预编译制品提供。Qt 在 GNOME Wayland 中以客户端插件绘制边框。当前托管 Qt 使用 bradient，样式与 Fedora Qt 的 Adwaita 装饰有差异。Adwaita 插件依赖对应版本的 Qt 私有接口。参见 [Qt Wayland 装饰协议](https://doc.qt.io/qt-6/qtwaylandcompositor-attribution-wayland-xdg-decoration-protocol.html)及 [FedoraQt 插件版本说明](https://github.com/FedoraQt/QAdwaitaDecorations)。

Ubuntu CI 通过 [APT action](../../.github/actions/linux-gl-prereqs/action.yml)安装与本地 Debian / Ubuntu 入口共用的 [宿主包清单](../../.github/actions/linux-gl-prereqs/packages.txt)。缓存仅保存 `.deb` 归档，按 Ubuntu 版本、runner 架构与包清单隔离。main 的指定构建测试与 Nightly 作业写入，PR 作业可以恢复。每个缓存包都按当前 APT 软件源元数据校验 SHA-256。缺少匹配归档时由 APT 下载，索引与安装状态留在各 runner。下载失败时，托管 runner 可以使用镜像清单中已有的 Ubuntu 公共 HTTPS 镜像刷新索引并重试。前置包已全部安装时跳过缓存恢复和安装。

## 固定清单与验证入口

下表提供检索入口；精确版本、逐平台 URL / SHA256 由链接的配置维护，避免复制后漂移。技术版本摘要见[基线](baseline.md)。下载校验、configure、链接和真实运行是不同证据，不以安装成功代替验收。

| 依赖 | 权威配置 / 制品说明 | 消费边界与验证任务 |
|---|---|---|
| CMake / Ninja / LLVM | [assets.rs](../../crates/panta-build/src/assets.rs) | 官方预编译工具；Unix 用 clang/clang++，Windows 用 clang-cl；格式与 LLVM 检查使用同一工具链。任务 020 / 042。 |
| 7-Zip | [assets.rs](../../crates/panta-build/src/assets.rs) | Windows LLVM 冷缓存的托管解包器。系统自带 tar 读取已验证自解包文件内的 7z 载荷，提取 7z.exe、7z.dll 及许可文件。下载的两个自解包文件只按归档读取。任务 042。 |
| Qt | [qt-provision.cmake](../../native/cmake/qt-provision.cmake) | 官方 qtbase / qtdeclarative / qttools / qtsvg 与 qtscxml 包；Core / Gui / Qml / Quick / QuickControls2 / Test / StateMachine、固定 lrelease 及 qsvg 插件。StateMachine 仅在启用 bridge 时查找和链接。任务 005 / 029 / 034 / 074 / 133。 |
| Linux ICU | 同 Qt 供给配置 | ICU 73.2 与 Qt Linux 工具 ABI 匹配，解包到 `qt/staging/lib`；不替换为系统 ICU、不伪造 SONAME。任务 036。 |
| VTK / Dawn | [SDK manifest](../../native/cmake/sdk-provision.cmake)、[9.7.2 WebGPU Release](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-vtk-9.7.2-webgpu) | 固定归档提供 `VTK::RenderingWebGPU`、`VTK::RenderingUI`、`VTK::IOHDF` 及同包 `dawn::webgpu_dawn`。IOHDF 使用内置 HDF5 1.14.6。原生窗口支持 Cocoa、Wayland 和 Win32。Linux 制品由 Ubuntu 24.04 / GCC 13 生产，glibc 2.39 基线，仅支持 Wayland。消费与换版见任务 031、038、186，窗口见 007。 |
| OCCT 8.0.2 | [SDK manifest](../../native/cmake/sdk-provision.cmake)、[配对制品说明](https://github.com/Jack-Lab-at-EIT/sdk-packaging/blob/main/tools/sdk/releases/gmsh-4.15.2.md) | `find_package(OpenCASCADE CONFIG)` 消费 `TKernel`、`TKDESTEP` 等 targets。保留建模、修复、STEP/XCAF、布尔和偏移。Windows 的运行库可能位于 `win64/vc14/bin/`。 |
| GoogleTest | [SDK manifest](../../native/cmake/sdk-provision.cmake)、[外部生产说明](https://github.com/Jack-Lab-at-EIT/sdk-packaging/blob/main/tools/sdk/releases/googletest-1.18.0.md) | 仅 `BUILD_TESTING=ON` 获取静态 SDK，消费 `GTest::gtest` 与 `GTest::gtest_main`。现有制品关闭 GMock；引入前需生产并校验含 GMock targets 的制品。任务 019 / 070 / 071。 |
| Gmsh 4.15.2 | [SDK manifest](../../native/cmake/sdk-provision.cmake)、[配对制品说明](https://github.com/Jack-Lab-at-EIT/sdk-packaging/blob/main/tools/sdk/releases/gmsh-4.15.2.md) | 只有独立网格 worker 链接 `gmsh::shared`。OCCT 与 Gmsh 使用同一 Release 中对应平台的两份校验归档。随包保留 Gmsh 上游许可、GPLv3 文本和制品元数据。 |

Qt 缓存为 `.toolchain/deps/qt/staging`，跨 profile 共享。所有归档成功解包后写入 `qt/kit.sha256`，归档清单变化时重建 staging。官方源失败或摘要不符时可尝试 TUNA 镜像；`PANTA_QT_MIRROR` 可插入同构镜像，所有来源均强校验。SDK 使用 `panta_require_sdk`，在 `.toolchain/deps/sdk/<name>/<version>/<triple>` 缓存，并用受限的 `find_package(... CONFIG ... NO_DEFAULT_PATH)` 消费。

许可证随发布包保留：CMake / VTK / GoogleTest 为 BSD 系列，Ninja 为 Apache-2.0，LLVM 带 LLVM exceptions，Qt 为 LGPL-3.0，OCCT 为 LGPL-2.1 加例外，网格 worker 与 Gmsh 的组合按 GPLv3 分发，Dawn / ICU 各按上游许可证。具体模块及再分发要求以各归档的 license / provenance 和制品说明为准，不将仓库许可证套用于依赖。

## 依赖间版本关系

- **Panta OCCT ↔ Gmsh**：worker 从配对制品加载共享库，在同一进程内由 OCCT 读取二进制 B-rep，再通过 Gmsh C++ API 交接形状。

- **VTK ↔ Qt**：WebGPU SDK 不依赖 Qt VTK GUI 模块；Qt Quick 承载界面，平台桥接管理 native view / layer / surface。窗口、事件及运行时加载由 007 验证，保留 WebGPU 与 Qt Quick 叠加的实机验收边界。
- **Rust / CXX**：固定编译器与 MSRV 的区别、升级规则见 [Rust 规范](rust.md)；Rust 侧版本不替代 native ABI 验证。

## CI 与干净重建

[ci.yml](../../.github/workflows/ci.yml) 在 Ubuntu 构建并按影响范围执行测试及质量检查；Windows/macOS 完整测试与 macOS Objective-C++ 检查由 [nightly.yml](../../.github/workflows/nightly.yml) 承担，nightly 覆盖三平台。纯文档规则与代码目录内 Markdown 夹具的例外以 workflow 为准；选择器与日常验证见 AGENTS.md。固定编译工具、Qt 与 native SDK 由 Cargo 入口供给。

干净检出后安装上述宿主前置，在仓库内由 rustup 按工具链文件补齐组件。Windows 推荐使用 `cargo panta-run`，由入口为本次 Cargo 依赖构建准备托管 clang-cl。构建目录、无桥接诊断和安装命令统一见[构建说明](../architecture/build-and-development.md)。回退时恢复上一版配套配置并重建；删除构建树不影响源码。跨平台窗口及部署限制分别记录在 007 / 013。

## 质量工具供给与缓存

`panta-build` 的 [assets.rs](../../crates/panta-build/src/assets.rs) 与 [install.rs](../../crates/panta-build/src/install.rs) 统一固定资产、校验、加锁及安装。默认配置下托管根为仓库内 `.toolchain/`，隔离构建可用 `PANTA_TOOLCHAIN_ROOT` 指定共享根。Python 解释器、环境和缓存统一位于托管根下的 `tools/python/`，由 [python.rs](../../crates/panta-build/src/python.rs) 设置 uv 路径和解释器版本。清理 Cargo 构建树会保留该目录。工具依赖锁见 [pyproject.toml](../../pyproject.toml) 和 [uv.lock](../../uv.lock)。`cargo hyperfine` 按需安装，命令见[性能模块](../modules/performance.md)。Cppcheck 是仅开发 / CI 使用的 GPL-3.0 工具，不链接进应用；工具及解释器许可证沿分发包保留。质量入口见[质量工具链](../modules/quality-tooling.md)。

CI 的依赖缓存保存 Cargo registry/git 和 `.toolchain/` 中可校验的工具与 SDK。键包含布局版本、平台、架构、工具版本与供给清单，回退命中仍需校验版本及摘要。Nightly 每个系统仅由一个 job 写入共享依赖缓存，精确命中的条目直接复用。

常规构建、编译型 lint 和 Nightly CPU 基准的构建阶段使用固定版本的 sccache，复用按编译输入寻址的 Rust 和 C/C++ 对象。Windows clang-cl 使用嵌入式调试信息 `/Z7`。PR 使用只读缓存，main 可写入。即使 main push 复用 PR 结果，Nightly 的 CPU 基准构建也会补充 Ubuntu 正常编译对象，性能采样在构建之后执行。Miri、sanitizer 和覆盖率各用独立的构建目录。CI 每次从干净的 Cargo 与 CMake 构建树配置和生成产物。版本及实测记录见[任务 144](../task/144-ci-nightly-optimization.md)。

工具下载由父进程限制含重试的总耗时 30 分钟，解包上限 20 分钟；超时回收直接子进程，不发布 `.complete`，临时目录留待下次持锁清理。安装各阶段有日志，长操作每 30 秒报告耗时。不能只用 curl `--max-time` 代替总预算：每次重试会重置该计时，`--retry-max-time` 也不截断在途传输。依据见 [curl 手册](https://curl.se/docs/manpage.html#--max-time)，实跑诊断见任务 [044](../task/044-windows-ci.md)。
