# 042 — 三平台自有 C++ 统一 LLVM/Clang 工具链

- 状态：implemented
- 阶段：验证基础
- 依赖：[018](018-cross-platform-ci.md)、[020](020-toolchain-provisioning.md)
- 优先级：P2
- 负责人：Yuki
- 创建 / 更新：2026-09-18 / 2026-12-06

## 目标

让 macOS arm64、Linux x86_64、Windows x64 上的自有 C++ 构建和 LLVM 质量工具使用同一固定 LLVM 版本，避免各平台默认编译器及工具版本漂移。统一编译器来源和版本，不统一平台 ABI、系统 SDK 或运行库。

## 范围

- 三个平台提供 `cargo panta-run`。Windows 推荐使用该入口，在启动 Cargo 之前准备依赖编译器；macOS 和 Linux 继续支持直接运行 `cargo run`。本次只调整构建入口和 CI，无可见界面改动。
- CMake native 与 Cargo CXX（`cxx-build`）使用托管 LLVM 22.1.7；macOS/Linux 使用 `clang`/`clang++`，Windows 使用 `clang-cl`。
- `clang-format`、`clang-tidy` 和 native coverage 工具使用同一 LLVM 发行包。Rust 编译器及 Rust coverage 工具继续由 Rust 工具链提供。
- 编译器、构建工具和依赖资产统一安装到仓库根 `.toolchain/`；构建树及临时产物仍位于 `target/`。显式系统工具旁路只由 `PANTA_USE_SYSTEM_TOOLS=1` 启用。
- 通过现有三平台构建、测试及工具链核验验证当前 Qt、GoogleTest 和 native SDK 消费路径。
- Windows 的 Cargo 启动入口补齐传递依赖中的 C/C++ 编译环境。复用托管 clang-cl，继续使用现有 MSVC ABI、SDK、CRT/STL 和 Rust 工具链。
- Windows nightly [运行 46598359636](https://github.com/Yuki-Nagori/panta/actions/runs/46598359636/job/142473044093) 的 workspace 测试尝试替换仍在运行的 `target/debug/panta-tests.exe`，返回系统错误 5。用 release profile 启动外层运行器，内层测试保留 debug profile 及原有工具链缓存。
- 修复 Windows 本机 `cargo panta-run` 的 LLVM 冷缓存供给。已校验的官方 LLVM 22.1.7 NSIS 文件只作为归档读取，并在原缓存 staging 解包。已完成的同版本缓存直接复用。
- Windows 本机解包成功后，MSVC 链接器可能因用户临时目录无法打开 `lnk{…}.tmp` 而报 `LNK1104`。为 `cargo panta-run` 和 `cargo panta-package` 提供随仓库交付的临时目录，从编译外层 `panta-tests` 之前生效。用户环境变量无需持久修改。

## 不在本任务范围

- 重产或发布 VTK、OCCT、Netgen 等第三方 SDK；生产由 [sdk-packaging](https://github.com/Jack-Lab-at-EIT/sdk-packaging) 负责，Panta 的管线迁移和消费清单切换见 [038](038-native-sdk-artifact-production.md)。应用消费已发布 SDK 的构建测试仍属于本任务验证范围。
- Rust 覆盖率门槛及跨语言质量门禁；由 [032](032-cross-language-quality-gates.md) 决定。本任务只保证 native coverage 使用对应 LLVM 的工具。
- 穷举所有 Debug/Release、系统 SDK、ABI 和第三方库版本组合。验证以仓库当前支持配置的真实构建和测试为准。
- 宣称 sanitizer 在各平台能力等价。支持组合与平台差异以 `tests/src/sanitize.rs`、`native/cmake/build-policy.cmake` 及其 CI 结果为准。

## 当前实现

- `crates/panta-build/src/assets.rs` 固定 LLVM 版本及平台资产；供给代码校验摘要并安装到 `.toolchain/tools/`。
- Windows 在 LLVM 未发布或需重建时，以固定 7-Zip 26.06 解包原 LLVM 22.1.7 归档。先从已校验的 7-Zip 自解包文件提取内嵌 7z 载荷，再交给 [Windows 内置 tar](https://learn.microsoft.com/en-us/windows/tar/)。7-Zip 缓存与 LLVM 缓存分别持锁，保持 LLVM → 7-Zip 获取顺序。解包失败保留已校验归档供下次重试。
- `crates/panta-build/src/compiler.rs` 为 Cargo CXX、CMake 和质量工具解析共享 LLVM。`native/cmake/build-policy.cmake` 检查托管工具链版本；macOS 的标准库头和运行库仍取自 Apple SDK，Windows 保留 MSVC ABI、CRT/STL 与 Windows SDK。
- `tests/src/toolchain.rs` 的 `panta-tests toolchain` 核对工具链路径、CMake 配置及实际 native 编译器信息。PR CI 执行受影响范围检查；nightly 执行三平台完整测试、平台工具链核验及 sanitizer 矩阵。
- `cargo panta-run` 用纯 Rust 的 `panta-tests` 解析当前锁定的 clang-cl，把 x64 MSVC target 专用的 `CC` 和 `CXX` 传给子 Cargo 进程。`cargo panta-package`、Windows nightly 和打包 CI 复用相同逻辑。Windows PR 冒烟用独立的临时构建目录检查 `link-cplusplus` 和 `zstd-sys` 的实际源码编译命令。
- `cargo panta-run` 和 `cargo panta-package` 通过 Cargo 配置将 `TMP`、`TEMP` 设为仓库根下的 `.cargo/tmp/`。目录随检出建立，内部生成文件被 Git 忽略。外层编译和子 Cargo 均使用此目录，普通 Cargo 调用保留已设置的值。
- Windows ASan 链接边界及 Netgen ISA 基线曾在 [049](049-ci-mesh-sigill-windows-asan.md) 单独修复并验收；其历史诊断不在本任务重复维护。

### Sanitizer 支持范围

| 平台 | Nightly 组合 |
|---|---|
| Linux x86_64、macOS arm64 | ASan+UBSan；独立 TSan |
| Windows x64 | ASan |

TSan 不支持 Windows，clang-cl 的 UBSan 能力不满足本仓库完整矩阵；TSan 不能与其他 sanitizer 组合。插桩范围是自有 native CMake C++，不包含 Rust、Cargo CXX 桥接和预编译 Qt/SDK。Windows ASan 排除 `Qml.*` 和会启动桌面程序并在 `main` 前注册 QML 资源的 `App.MeshCommands`（[133](133-qt-6-12-toolchain.md)）。Linux TSan 过滤未插桩 Rust/Qt 同步和第三方栈噪声相关的测试，macOS TSan 按[任务 144](144-ci-nightly-optimization.md)恢复全部用例。常规 CTest 仍运行所有用例。支持范围以 [Clang ASan](https://clang.llvm.org/docs/AddressSanitizer.html)、[UBSan](https://clang.llvm.org/docs/UndefinedBehaviorSanitizer.html) 和 [TSan](https://clang.llvm.org/docs/ThreadSanitizer.html#supported-platforms)文档为准。

## 验收结果

- [x] 任务 130 的 `.toolchain/` 布局合并后，三平台 nightly 完整测试及 `panta-tests toolchain` 通过；三平台均解析到固定 LLVM，实际构建链可用。
- [x] 同一 main commit 的 nightly sanitizer job 通过仓库已登记的平台/组合。
- [x] 按验收结果更新本任务与索引；没有触发需要扩展范围的平台构建或 ABI 失败。
- [ ] 复核 Windows LLVM 冷缓存可完整解包，机器上已有 LLVM 时仍可运行 `cargo panta-run`，且现有安装及注册表不变。
- [x] 在 Windows nightly 复核 release 运行器启动 debug workspace 测试并跑完整套测试。
- [ ] 在此前触发 `LNK1104` 的 Windows 终端用仓库配置验证启动和 Release 打包。

不再要求单独穷举 clean/incremental × Debug/Release 矩阵，也不以 SDK 生产链、覆盖率阈值或未接入的第三方库组合阻塞本任务。

## 验证记录

| 日期 / 证据 | 结果 |
|---|---|
| 2026-09-24：Actions [run 36001859191](https://github.com/Yuki-Nagori/panta/actions/runs/36001859191)，commit `48ea4b4` | macOS/Linux/Windows 构建与测试成功（Linux CTest 56/56、macOS ASan/UBSan 56/56、Windows CTest 54/54）。该运行早于 `.toolchain/` 迁移，不能作为迁移后的三平台验收。 |
| 2026-10-25：PR [#88](https://github.com/Yuki-Nagori/panta/pull/88) Actions run `40123160060` | Ubuntu PR 影响范围 CI 全部通过；冷缓存构建与测试成功。该运行没有覆盖 Windows/macOS。 |
| 2026-10-25：本地 `cargo clean`、`cargo build --locked`、`cargo run --locked --package panta-tests -- toolchain` | `target/` 清理后重建成功；CMake、Ninja、LLVM、Qt 与 GoogleTest 均从 `.toolchain/` 解析。 |
| 2026-10-25：main commit `ae4f7c5` nightly [run 40125142431](https://github.com/Yuki-Nagori/panta/actions/runs/40125142431) | macOS/Linux/Windows workspace tests 与 `panta-tests toolchain` 全部通过；三平台 sanitizer 全部通过（Windows ASan、macOS/Linux ASan+UBSan 与 TSan），Ubuntu 全量质量检查及 macOS Objective-C++ 检查通过。这是 `.toolchain/` 迁移后的验收证据；其他 nightly job 不属于本任务门槛。 |
| 2026-10-25：独立只读 final review（`gpt-6.1-sol`, medium） | 检查任务范围、依赖、实现/CI 对齐及 sanitizer 矩阵；补回精简矩阵和插桩/过滤边界后复查通过。review 本身未重跑测试；nightly 证据见上行。 |
| 2026-12-01：Windows 本机 `cargo run` 报告 | `link-cplusplus` 和 `zstd-sys` 的 cc-rs 在依赖阶段启动 Visual Studio 18 的 `cl.exe`，均退出 2；日志缺少编译器具体诊断。Panta 的后续 CXX/CMake 编译器选择发生在依赖构建之后。 |
| 2026-12-01：macOS arm64 本地 | `panta-tests` 41 项通过、3 项性能 CLI 检查按既定规则忽略；runner 格式、Clippy 和三个 workflow 的 actionlint 通过。变更路径和正常应用源码分别验证了 Windows 冒烟的启用与跳过。隔离的 `panta-ffi` verbose 检查确认两个依赖的源码编译日志格式。Windows 编译路径由 PR 的 Windows 冒烟验证。 |
| 2026-12-01：macOS arm64 变更门禁 | `cargo verify-changed` 通过。公共 Cargo 路径触发完整范围，Rust 测试与 97 项 native/QML CTest 通过。 |
| 2026-12-01：PowerShell 7.7.0 临时 Cargo 夹具与独立复核 | 五项脚本场景通过，覆盖带空格和反斜杠的路径、进程与 Actions 环境传递、错误编译器、缺少实际源码编译和 Cargo 失败码。独立复核未发现阻塞问题。Windows 真机编译证据由 PR 冒烟提供。 |
| 2026-12-01：PR #110 [Windows 编译检查](https://github.com/Yuki-Nagori/panta/actions/runs/46574003377/job/142392045894) | 进程级配置通过实际 Windows 编译验证。两个依赖的 37 条源码编译命令全部使用 LLVM 22.1.7 的 clang-cl。 |
| 2026-12-01：`cargo panta-run` 本地验证及独立评审 | macOS 上两个入口输出相同应用版本。新入口成功转发带空格和中文的工程路径，两种入口对缺失工程均退出 2。`panta-tests` 43 项通过、3 项性能 CLI 检查按既定规则忽略，三个 workflow 通过 actionlint。独立评审核对了 cc-rs 编译器选择、缓存隔离及 CI 调用，修正一处仍描述持久配置的文档。新入口的 Windows 原生编译由后续 CI 验证。 |
| 2026-12-01：`cargo verify-changed` | macOS 变更门禁通过，覆盖 Rust 测试和 97 项 native/QML CTest。按维护者要求，合并后在 Windows 上手动验证新入口。 |
| 2026-12-01：Windows LLVM 供给修复的本地验证 | macOS arm64 上 `cargo test --locked -p panta-build` 26 项通过，`cargo clippy --locked -p panta-build --all-targets -- -D warnings` 通过。核对 7-Zip x64 官方文件 SHA256，并用同系 libarchive 的 bsdtar 提取 x64 7z.exe、7z.dll 和许可证。核对 455,582,838 字节的 LLVM 22.1.7 Windows 官方文件 SHA256，以同版本 7-Zip 按实际参数解到含空格和中文的目录，耗时约 14 秒。确认 clang 系编译器、lld-link、质量工具、内建头和 ASan DLL 存在，安装器插件和卸载器未提取。尚未在 Windows 实机冷缓存上运行。 |
| 2026-12-01：Windows nightly EXE 占用修复 | 使用 `gh api` 核实失败为正在执行的 `target/debug/panta-tests.exe` 无法替换。macOS arm64 用 `cargo run --quiet --locked --release -p panta-tests -- with-cargo test --locked -p panta-tests --bin panta-tests` 验证两个 profile 的调用，43 项通过，3 项既有性能检查忽略。nightly workflow 通过 actionlint。独立静态复审确认外层 release、内层 debug 及 CTest 路径分离，同时检查归档校验、解包参数与缓存锁。Windows 冷缓存和远端 nightly 复验待运行。 |
| 2026-12-01：Windows 链接临时目录 | 维护者在 Windows 确认会话内将 `TMP`、`TEMP` 指向仓库下的可写目录后恢复构建。macOS arm64 上的干净 Cargo 夹具及独立评审验证了外层编译、命令参数、子目录、嵌套 Cargo 环境和普通 Cargo 行为。`cargo panta-run --locked -- --version` 输出应用版本。`cargo test-scope l1` 回退到完整范围，Rust 测试及 96 项 CTest 在沙箱内通过，余下的 `QtAdapter.UserSettingsStore` 需要写入用户偏好目录，在沙箱外定向复跑通过。PowerShell 生成本地求解器运行包，CMake 脚本验证 Windows 安装布局。新配置仍需在 Windows 复跑完整链接和打包。 |
| 2026-12-06 复核：commit `5e735f9` 的 [Windows nightly](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47187239199/job/144542510460) | 仓库根目录运行 `cargo run --quiet --locked --release -p panta-tests -- with-cargo test --locked --workspace`，Rust 测试和 94 项 native/QML CTest 通过，随后工具链路径核验通过。此运行恢复了已有工具缓存。 |
| 2026-12-06 复核：commit `e63dd54` 的 [Windows Release 打包](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47632560836/job/146028226392) | 托管 Windows runner 的 Release 构建、安装树、清单和归档成功。此前出现 `LNK1104` 的 Windows 终端仍待用仓库配置复跑 `cargo panta-run` 和 `cargo panta-package`。 |

## 决策

- 2026-09-18：维护者要求三平台自有 C++ 统一 LLVM；锁定 LLVM 22.1.7，Windows 继续使用 clang-cl/MSVC ABI。
- 2026-09-21：sanitizer 只按各平台实际支持矩阵验证；Rust 与 C++ coverage 工具分别配套各自编译器工具链。
- 2026-10-25：任务 130 将已安装工具和依赖迁至 `.toolchain/`，并将 Windows/macOS 完整测试移至 nightly。042 只保留迁移后尚缺的三平台证据；SDK 生产与质量门槛不再作为依赖或阻塞项。
- 2026-10-25：main commit `ae4f7c5` 的 nightly run `40125142431` 完成三平台 workspace/toolchain 验收与 sanitizer 矩阵，所有 042 验收项通过，状态改为 done。
- 2026-12-01：为 Windows Cargo 依赖构建增加进程级 LLVM 准备入口。准备命令与应用 Cargo 构建顺序执行，共用托管下载与校验机制。PowerShell 会话关闭后编译器环境随之释放。
- 2026-12-01：由 `cargo panta-run` 在进程内解析当前锁定的 LLVM，Windows 编译器环境随子进程生效。把开发入口和 Windows CI 接到同一套编译器准备逻辑。
- 2026-12-01：Windows 本机日志已通过 LLVM 归档校验，执行缓存安装器时退出 2。LLVM 22.1.7 开启 CPack 的旧版卸载。CPack 会按安装目录登记卸载器，旧流程登记的是发布后会被重命名的 staging 路径。后续安装读取机器级 LLVM 卸载记录，静默模式默认启动已有卸载器，启动失败时中止。该路径也可能影响系统预装 LLVM，现有日志不足以确定用户机器上具体触发条件。修复采用托管 7-Zip 解包同一已锁定的 LLVM 资产。见 [LLVM 22.1.7 CMakeLists](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.7/llvm/CMakeLists.txt#L432-L446)、[CPack 登记卸载器](https://github.com/Kitware/CMake/blob/v3.31.12/Modules/Internal/CPack/NSIS.template.in#L658-L680)及 [NSIS 初始化](https://github.com/Kitware/CMake/blob/v3.31.12/Modules/Internal/CPack/NSIS.template.in#L920-L952)。

## 完成摘要

三平台统一 LLVM 22.1.7 的供给、CMake/Cargo CXX 编译器选择和 LLVM 质量工具闭环已完成。迁移至 `.toolchain/` 后，main nightly 的三平台完整测试、实际工具链核验和登记的 sanitizer 矩阵全部通过。Windows nightly 的双 profile 测试入口已复验。Windows 实机仍待验证 LLVM 冷缓存解包及现有安装和注册表，以及曾触发 `LNK1104` 的环境中的启动和 Release 打包。
