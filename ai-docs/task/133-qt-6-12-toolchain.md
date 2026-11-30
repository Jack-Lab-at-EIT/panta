# 133 — Qt 6.12.1 托管工具链

- 状态：done
- 阶段：验证基础
- 依赖：[005](005-qt-qml-shell.md)、[013](013-desktop-deployment-smoke.md)、[074](074-qt-interaction-state-machine.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-11-30 / 2026-11-30

## 范围与验收

将三平台托管 Qt 升级到 6.12.1，包含 StateMachine 附加包和 Linux ICU。按维护者确认将 macOS 最低部署版本提高到 14.4，同步 Cargo、CMake、打包和技术基线。借鉴 Caret 任务 067 的整套 Qt 归档指纹，使切换版本时工具、库和 QML 资源来自同一 kit。预编译 SDK 各自的产物基线沿用上游发布记录。

核对官方归档路径和 SHA256，验证独立 QML 格式检查与构建共用托管 kit、缓存复用、最低部署版本校验、QML/native 测试、质量门禁与 sanitizer。按依赖升级范围跳过 HTML 原型，验证现有应用的真实窗口。

回退到使用逐归档指纹的旧分支时先移除 `.toolchain/deps/qt`，由该分支重新供给 Qt。升级分支读取到旧式指纹时重建 staging。

修正 Qt 6.12.1 检出的 Shell 类型导入歧义和工程 ViewModel ID 遮蔽。将 VTK 包发现放在 native 根目录，使 Qt 的应用依赖扫描可见视口库引用的 imported targets。

依据：[Qt 6.12.1 发布公告](https://www.qt.io/blog/qt-6.12.1-released)、[Qt 6.12 支持平台](https://doc.qt.io/qt-6.12/supported-platforms.html)。

## 验证记录

| 日期 / 环境 | 检查 | 实际结果 |
|---|---|---|
| 2026-11-30，Qt 官方在线仓库 | `Updates.xml`、MirrorBrain `Digest: SHA-256` | 核对三平台 16 个归档路径与摘要。五个 macOS 归档及 Linux ICU 实际下载并校验，ICU 含 `libicu*.so.73.2`。 |
| 2026-11-30，macOS 27.2.1 arm64 / Xcode 27.2 / CMake 4.4.3 | `cargo build --locked`、`moc -v`、二进制元数据 | 构建通过，`moc 6.12.1` 的输出修订为 69。QtCore 与 Panta Mach-O 的 `minos`、应用 Info.plist 的 `LSMinimumSystemVersion` 均为 14.4。 |
| 2026-11-30，macOS arm64 | 隔离 Qt 缓存迁移、重复 `cmake -P native/cmake/qt-provision.cmake` | 存在旧式指纹时清除旧 staging 和残留文件，解包新 kit；`qmlformat --version` 为 6.12.1，第二次命中缓存。 |
| 2026-11-30，macOS arm64 | CMake configure 及 Cargo/CXX 检查，显式部署目标 14.3 | 两者均按预期拒绝，诊断明确要求 14.4。 |
| 2026-11-30，macOS arm64 | `PANTA_ENABLE_BRIDGE_MODULE=OFF` 的独立 CMake configure、`panta-tests toolchain` | 无 Bridge 配置与生成通过，构建图未纳入视口。托管 Qt、LLVM、CMake、Ninja 与 GoogleTest 路径核验通过。 |
| 2026-11-30，macOS arm64 / 真实窗口 | CUA 绑定构建后的 `panta.app`，检查 AX 与窗口截图 | 主窗口和欢迎场景渲染正常，新建工程对话框可打开并取消；QML 名称修正后再次验证对话框渲染及应用退出。 |
| 2026-11-30，macOS arm64 | `cargo verify-changed` | 公共构建边界触发完整受影响范围。格式、lint（含 Qt 6.12.1 的 qmllint）、Rust 测试和 91 项 native/QML CTest 均通过。 |
| 2026-11-30，macOS arm64 / LLVM 22.1.7 | `cargo sanitize` | ASan/UBSan 91/91、TSan 70/70 通过，TSan 覆盖原 nightly 失败用例。 |
| 2026-11-30 | 独立只读评审（`gpt-6.1-sol`, medium） | 已审查完整 diff，复核 Qt kit/QML 格式入口、Shell 名称解析和 VTK 发现作用域更新，无阻断问题。 |
| 2026-11-30，GitHub | [PR #96](https://github.com/Yuki-Nagori/panta/pull/96)、[主分支 CI](https://github.com/Yuki-Nagori/panta/actions/runs/46382875797) | PR 的 11 项常规检查均通过，合并提交为 `fb30a8a`。该提交的主分支 CI 通过。 |
| 2026-11-30，GitHub | [三平台打包](https://github.com/Yuki-Nagori/panta/actions/runs/46396646122) | 包含 Qt 升级的主分支 `2dafaba` 在 Linux x86_64、Windows x86_64、macOS arm64 的打包均通过。 |
| 2026-11-30，GitHub | [Nightly 复验](https://github.com/Yuki-Nagori/panta/actions/runs/46396643992) | `2dafaba` 上 12 项作业中 9 项通过，含 Linux 与 macOS 完整测试、sanitizer 和 Linux 完整质量门禁。Windows 的完整测试与 sanitizer 各只有 `App.MeshCommands` 失败，日志未包含具体断言。Miri 遇到任务 135 新增用例的原生 Zstd 调用。 |
| 2026-11-30，GitHub | [#100 后 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46401249879) | `565d513` 上 12 项中 11 项通过，包含 Windows 全量测试及 Ubuntu Miri。唯一失败是 [Windows ASan](https://github.com/Yuki-Nagori/panta/actions/runs/46401249879/job/141788005265) 的 `App.MeshCommands`。它启动的桌面进程在 `main` 前的 `qInitResources_panta_shell_raw_qml_0_extra_qmldirs` 内，经预编译 `Qt6Core.dll` 报 `bad-free`。 |
| 2026-11-30，GitHub | [#102 后 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46406958056) | `758ea71` 的 12 项作业全部通过。[Windows ASan](https://github.com/Yuki-Nagori/panta/actions/runs/46406958056/job/141807694464) 的 CTest 78/78 通过，含 `Ffi.RustCppBoundary`。[普通 Windows CTest](https://github.com/Yuki-Nagori/panta/actions/runs/46406958056/job/141807694351) 89/89 通过，含 `App.MeshCommands`。Ubuntu Miri 通过，macOS ASan/UBSan 92/92、TSan 71/71 通过。 |

沿用 [042](042-unified-llvm-toolchain.md) 和 [049](049-ci-mesh-sigill-windows-asan.md) 已验证的未插桩 Qt 运行时边界，Windows ASan 精确排除会启动该桌面进程的 `App.MeshCommands`。各平台常规测试及 Linux/macOS ASan/UBSan 继续运行此用例。

macOS arm64 上 `cargo test --locked -p panta-tests --bin panta-tests sanitize::tests` 三项通过。使用 CTest 的实际枚举比较原有和新过滤，新增排除项只有 `App.MeshCommands`，Netgen 和 FFI 用例保留。独立复审核对日志及平台范围，无阻断问题。

## 完成摘要

三平台托管工具链已升级至 Qt 6.12.1，macOS 最低部署版本为 14.4。三平台打包和 #102 合并后的完整 Nightly 均通过，满足验收条件。
