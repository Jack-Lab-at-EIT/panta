# panta

[![CI](https://github.com/Yuki-Nagori/panta/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Yuki-Nagori/panta/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)

> **命名**：Panta 取自赫拉克利特的名言 *Panta rhei*（希腊语 **πάντα ῥεῖ**，意为"万物皆流"）。注塑过程中，聚合物熔体、温度场、压力场与材料形态始终处于动态演化之中；CAE 的本质，正是对这一"流变万物"过程的数值再现。

Panta 是一个规划中的 CAE 桌面平台，使用 Qt Quick/QML 构建界面，以 OpenCASCADE、Gmsh 和 VTK 提供几何、网格与可视化基础；物理求解通过外部进程接入。

**当前已交付：** Rust workspace、Cargo 驱动的 native 构建、Qt Quick/C++ ViewModel 桌面骨架、`.pa` parser/formatter CLI、工程与 STL、STEP/STP、IGES/IGS 导入、VTU 网格和 VTP 三角表面及其节点和单元标量导入、PVTU/PVTP 分块导入，Legacy VTK 网格和标量交换、PVD 固定网格结果序列导入播放和历史 Fill 作业导出，以及 STEP 四面体网格生成、质量统计和 VTU 检查导出。外部物理求解接入仍在开发中。

## 快速开始

安装下表所列基础工具后，在仓库根目录运行。Windows 推荐使用 `cargo panta-run`，它会为 Cargo 依赖自动准备托管 clang-cl，可以直接在 CMD 或 PowerShell 中运行。Linux 和 macOS 也可以直接用 `cargo run`。

```sh
cargo panta-run
```

`cargo panta-run` 和 `cargo panta-package` 在进程中将 `TMP` 和 `TEMP` 指向仓库的 `.cargo/tmp/`，供 Windows 链接器写入临时文件。

Cargo 按锁定清单将 LLVM、CMake、Ninja、Qt 和 native SDK 安装到 `.toolchain/`，编译产物位于 `target/`。首次供给需要网络访问。Rust 版本见 [rust-toolchain.toml](rust-toolchain.toml)，依赖来源、版本和平台限制见[依赖获取规范](ai-docs/standards/dependency-acquisition.md)。

## 系统要求

| 平台 | 需要预装 |
|---|---|
| macOS（arm64；最低 14.4） | git、[rustup](https://rustup.rs)、Apple 命令行工具（`xcode-select --install`） |
| Linux x86_64 | git、[rustup](https://rustup.rs)、glibc 2.39 或更新版，及 [Linux 构建前置](ai-docs/standards/dependency-acquisition.md#linux-开发与运行)。桌面视口使用 Wayland 与 Vulkan。 |
| Windows x64 | git、[rustup](https://rustup.rs) 的 MSVC 工具链、Visual Studio Build Tools 2022（C++ 工作负载和 Windows SDK） |

Linux 开发机可在仓库根目录运行以下命令。第一条输出当前发行版对应的安装命令，第二条核对本机前置，两个入口都只读。

```sh
bash .github/actions/linux-gl-prereqs/host-packages.sh --install-command
bash .github/actions/linux-gl-prereqs/host-packages.sh --check
```

## 常用命令

工程、STL、STEP 网格、导出和本地求解器的公开命令与示例见 [Panta CLI 使用指南](cli.md)。

| 命令 | 用途 |
|---|---|
| `cargo build --locked` | 构建默认成员 `panta-launcher` 及其依赖，并生成桌面程序 `panta`（Windows 为 `panta.exe`）。 |
| `cargo build --locked --workspace` | 构建 workspace 全部成员。 |
| `cargo panta-run [Cargo 参数] [-- 程序参数]` | 构建并启动桌面程序。推荐在 Windows 使用，支持 Linux 和 macOS。 |
| `cargo run --locked` | 启动桌面窗口并转发程序参数与退出码。 |
| `cargo panta-package` | 生成当前 profile 的可搬迁安装目录，默认位于 `target/package/<profile>`。 |
| `cargo panta-package /path/to/output` | 将安装目录写到指定路径。macOS 输出 `panta.app`，Windows/Linux 输出 `bin/panta[.exe]`。 |
| `cargo test --locked --workspace` | 运行 Rust、native、QML 聚合测试。 |
| `cargo test-plan` | 显示当前工作树相对 `origin/main` 的 L1/L2 受影响测试范围。 |
| `cargo test-scope l1\|l2\|all [--base <ref>]` | 使用与 PR CI 相同的 Rust 选择器执行局部测试；可指定比较基线。 |
| `cargo verify-changed` | 聚合运行变更文件格式检查、受影响 lint，以及 L1 和 L2 测试。 |
| `cargo format` | 检查 Rust、C++、CMake 和 QML 格式。 |
| `cargo lint` | 运行 Clippy、依赖、CMake、Rust/CMake 分层、QML、C++ 静态检查。 |
| `cargo quality` | 依次运行格式、lint、依赖审计和测试。 |
| `cargo coverage` | 运行 Rust 覆盖率门禁，当前要求全局函数和行覆盖率均不低于 85%；CI 在 nightly 执行完整覆盖率。`cargo coverage native` 生成 C++ 报告 artifact，当前不设阈值。其余门槛规划见任务 032（deferred）。 |
| `cargo performance` | 手动运行 CPU / GPU 性能套件，不纳入常规测试门禁；Rust Criterion 微基准、剖析和对比命令见[性能模块](ai-docs/modules/performance.md)。 |
| `cargo hyperfine --runs 15 <命令>` | 按需下载并校验托管的 hyperfine 2.0.0，再执行命令级性能测量。 |
| `cargo run --locked --package panta-xtask -- toolchain` | 检查 Cargo 托管的编译、格式和构建工具。 |
| `cargo run -p panta-dslc -- check resources/i18n/panta-cn.pa` | 校验 `.pa` 语言字典；`format --check` 检查格式。 |

桌面 Home 的 File Exchange 分组提供 Import 和 Export。使用 `Home → Export` 导出几何或网格，或使用 `Results → Export Results` 导出导入结果或历史作业帧。选择资产和格式后点 `OK`，在保存窗口选择输出位置。支持的格式、数据类型和模块分工见 [File Exchange 文件交换](ai-docs/architecture/file-exchange.md)。

本地 Debug、Release、Windows 内部包和 GitHub Actions 公共交付统一见 [桌面打包与交付](package.md)。

## 构建与测试

Cargo 负责 Rust workspace 和 native 构建调度，CMake 管理 C++、Qt/QML 和桌面程序构建图。独立 CMake 操作需要先准备生成输入，见[构建说明](ai-docs/architecture/build-and-development.md#cmake-诊断边界)。

日常构建可按 Cargo 常规行为解析依赖；CI 和可复现验证使用 `--locked`。跨语言测试、质量门禁和任务约束见 [AGENTS.md](AGENTS.md)、[测试规范](ai-docs/standards/testing.md)和[任务索引](ai-docs/task-index.md)。

## 项目说明

Panta 源码采用 Apache-2.0。安装包内独立的网格 worker 使用 Gmsh 4.15.2 C++ 库，其组合发行采用 GPLv3。桌面和 CLI 自动调用随附的 worker。[交付、许可与对应源码](package.md#gmsh-运行组件) · [依赖获取规范](ai-docs/standards/dependency-acquisition.md)

- [架构总览](ai-docs/architecture/README.md)
- [构建、开发与部署](ai-docs/architecture/build-and-development.md)
- [重要模块说明](ai-docs/modules/README.md)
- [实施任务索引](ai-docs/task-index.md)
- [MoldSolver 外部边界](ai-docs/architecture/external-moldsolver.md)
- [Mold Protocol 外部边界](ai-docs/architecture/external-mold-protocol.md)
