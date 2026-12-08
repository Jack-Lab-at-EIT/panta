# panta

[![CI](https://github.com/Yuki-Nagori/panta/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Yuki-Nagori/panta/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)

> **命名**：Panta 取自赫拉克利特的名言 *Panta rhei*（希腊语 **πάντα ῥεῖ**，意为"万物皆流"）。注塑过程中，聚合物熔体、温度场、压力场与材料形态始终处于动态演化之中；CAE 的本质，正是对这一"流变万物"过程的数值再现。

Panta 是一个规划中的 CAE 桌面平台，使用 Qt Quick/QML 构建界面，以 OpenCASCADE、Netgen 和 VTK 提供几何、网格与可视化基础；物理求解通过外部进程接入。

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
| Linux | git、[rustup](https://rustup.rs)、C 编译器及 OpenGL/Wayland 前置；Debian/Ubuntu 需要 `pkg-config`、`libgl-dev`、`libegl1`、`libxkbcommon0`、`libxkbcommon-dev`、`libwayland-dev`、`wayland-protocols`，运行 QML 另需 `libgl1-mesa-dri`。Qt 本身要求 glibc ≥ 2.34；当前 native SDK 的构建基线为 Ubuntu 24.04 / glibc 2.39。 |
| Windows x64 | git、[rustup](https://rustup.rs) 的 MSVC 工具链、Visual Studio Build Tools 2022（C++ 工作负载和 Windows SDK） |

## 常用命令

| 命令 | 用途 |
|---|---|
| `cargo build --locked` | 构建默认成员 `panta-launcher` 及其依赖，并生成桌面程序 `panta`（Windows 为 `panta.exe`）。 |
| `cargo build --locked --workspace` | 构建 workspace 全部成员。 |
| `cargo panta-run [Cargo 参数] [-- 程序参数]` | 构建并启动桌面程序。推荐在 Windows 使用，支持 Linux 和 macOS。 |
| `cargo run --locked` | 启动桌面窗口并转发程序参数与退出码。 |
| `cargo run --locked -p panta-cli -- project inspect <工程文件.panta>` | 读取工程清单并输出名称、路径、修订号及已导入资产 ID、显示名和来源摘要；与 GUI 共用 Rust 打开工程命令。 |
| `cargo run --locked -p panta-cli -- project create <父目录> <工程名>` | 创建 `<父目录>/<工程名>/<工程名>.panta`；复用 GUI 工程服务的名称校验和冲突保护。 |
| `cargo run --locked -p panta-cli -- stl inspect <文件.stl>` | 只读预检 STL 并输出来源名、面片数和尺寸；解析规则与 GUI 导入预检共用，尺寸沿用来源坐标（STL 不记录单位），不评估网格质量。 |
| `cargo run --locked -p panta-cli -- stl import <工程文件.panta> <文件.stl> [--units <unit>]` | 将 STL 导入现有工程，默认单位为毫米。展开网格估算超过 2 GiB 时提醒。分析类型在桌面的 Mesh Tool 里设置。 |
| `cargo run --locked -p panta-cli -- solver <check\|run> <求解器描述.json> <输入文件> <新作业目录>` | 预检或运行准备好的本地输入，保留作业日志与结果文件。配置见[本地求解器](ai-docs/architecture/solver-integration.md)。 |
| `cargo run --locked -- mesh generate <工程文件.panta> <文件.step> <最大尺寸-mm>` | 将一个闭合 STEP 实体划分为线性四面体，提交工程网格修订并输出资产 ID。 |
| `cargo run --locked -- mesh list <工程文件.panta>` | 列出已提交的 STEP 网格资产 ID、修订号和来源摘要。 |
| `cargo run --locked -- mesh quality <工程文件.panta> <资产ID>` | 报告体积、单元数量、最差单元 ID、最小内二面角和半径比分布。 |
| `cargo run --locked -- mesh export-vtu <工程文件.panta> <资产ID> <输出.vtu>` | 导出指定修订的四面体、区域、边界三角形及来源面 ID，供独立读取器检查。 |
| `cargo run --locked -- export list <工程文件.panta> [--results]` | 列出可导出的已提交资产、结果作业和帧数。 |
| `cargo run --locked -- export <step\|stl\|grid> <工程文件.panta> <零件ID> <输出路径>` | 导出 B-rep 到 STEP/STP、表面到 STL、导入网格到 VTU 或 Legacy VTK。 |
| `cargo run --locked -- export result <工程文件.panta> <零件ID> [<帧号>] <输出路径>` | 将导入结果的指定帧导出到 VTU 或 Legacy VTK，帧号从 1 开始，省略时使用首帧。 |
| `cargo run --locked -- export mesh <工程文件.panta> <资产ID> <输出路径>` | 将指定体网格修订导出为 VTU 或 Legacy VTK。 |
| `cargo run --locked -- export fill <工程文件.panta> <零件ID> <作业ID> <帧号> <输出.vtu>` | 导出历史作业的单帧 VTU，帧号从 1 开始。 |
| `cargo run --locked -- export fill-series <工程文件.panta> <零件ID> <作业ID> <输出.pvd>` | 导出已完成历史作业的全部帧。移动时同时携带索引及其引用的 VTU 帧目录。 |
| `cargo run --locked -- mesh section-vtu <工程文件.panta> <资产ID> <nx> <ny> <nz> <比例> <输出.vtu>` | 以法向和投影区间的 0 到 1 比例提取平面截面，输出含原四面体和区域编号的三角网格。 |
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
| `cargo run --locked --package panta-tests -- toolchain` | 检查 Cargo 托管的编译、格式和构建工具。 |
| `cargo run -p panta-dslc -- check resources/i18n/panta-cn.pa` | 校验 `.pa` 语言字典；`format --check` 检查格式。 |

桌面 Home 的 File Exchange 分组提供 Import 和 Export。使用 `Home → Export` 导出几何或网格，或使用 `Results → Export Results` 导出导入结果或历史作业帧。选择资产和格式后点 `OK`，在保存窗口选择输出位置。CLI 导出已有目标时需显式加入 `--overwrite`。支持的格式、数据类型和模块分工见 [File Exchange 文件交换](ai-docs/architecture/file-exchange.md)。

本地 Debug、Release、Windows 内部包和 GitHub Actions 公共交付统一见 [桌面打包与交付](package.md)。

## 构建与测试

Cargo 负责 Rust workspace 和 native 构建调度；CMake 管理 C++、Qt/QML 和桌面程序构建图。native 诊断命令也可直接在 `native/` 下运行：

```sh
cmake --preset debug
cmake --build --preset debug
ctest --preset debug
cmake --install ../target/native/debug --prefix /path/to/output
```

日常构建可按 Cargo 常规行为解析依赖；CI 和可复现验证使用 `--locked`。跨语言测试、质量门禁和任务约束见 [AGENTS.md](AGENTS.md)、[测试规范](ai-docs/standards/testing.md)和[任务索引](ai-docs/task-index.md)。

## 项目说明

项目采用 Apache-2.0，第三方依赖按各自许可分发，见[依赖获取规范](ai-docs/standards/dependency-acquisition.md)。

- [架构总览](ai-docs/architecture/README.md)
- [构建、开发与部署](ai-docs/architecture/build-and-development.md)
- [重要模块说明](ai-docs/modules/README.md)
- [实施任务索引](ai-docs/task-index.md)
- [MoldSolver 外部边界](ai-docs/architecture/external-moldsolver.md)
- [Mold Protocol 外部边界](ai-docs/architecture/external-mold-protocol.md)
