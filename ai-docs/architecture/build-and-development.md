# 构建、开发与部署

[架构总览](README.md) · [常用命令](../../README.md#常用命令) · [依赖获取](../standards/dependency-acquisition.md)

更新日期：2026-12-06。本页说明构建职责与产物；产品能力和实施状态以 README、任务索引为准。

## 构建职责与产物

调用方向为 `Cargo → launcher build.rs → CMake / Ninja → native targets`，CMake 不回调 Cargo。Rust 工具链由根 [rust-toolchain.toml](../../rust-toolchain.toml) 锁定，workspace 默认成员为 `panta-launcher`；完整 Rust 构建需显式 `--workspace`。

| 内容 | 责任与路径 |
|---|---|
| Rust 与 CXX | Cargo 先构建 `panta-ffi`，launcher 从该构建依赖取得生成的桥接头，并把同一 Rust 编译单元的静态库路径交给 CMake。 |
| Qt / QML / C++ | CMake 管理 native 编译、moc、rcc、qmlcachegen、静态 QML 插件和桌面可执行文件；Ninja 执行构建图。 |
| 构建目录 | 默认 `target/native/<profile>`，Debug / Release 分开。 |
| 固定工具与 SDK | 工具位于 `.toolchain/tools/`，Qt 与 native SDK 位于 `.toolchain/deps/`；版本与摘要见[依赖规范](../standards/dependency-acquisition.md)。 |
| 增量重建 | 跟踪 native 源码/配置、QML、正式资源及测试使用的原型输入；`prototypes/shell/shell.js` 是图标 symbol 来源，不能因位于原型目录而跳过。 |

launcher 根据本次构建脚本的指纹定位所用的 `panta-ffi` 归档。Cargo 在 `<profile>/build/<package>/<unit>` 下为每个编译单元保存指纹和产物。Release workspace 构建中，多个 Rust 编译单元可以共用生成桥接头的 `OUT_DIR`，归档仍按实际构建依赖选择。缺少该归档或匹配有歧义时，构建会报出具体路径。升级 Cargo 时复查 Debug、Release 和显式主机 `--target` 构建。CMake 根目录统一向消费者传递静态库与平台链接依赖，包括 Windows 的 `synchronization.lib`。 [Cargo 构建缓存](https://doc.rust-lang.org/cargo/reference/build-cache.html)

Release 的 `build-override` 使用 `opt-level = 3` 和 `codegen-units = 16`，因此 CMake 链接的 `panta-ffi` 及其依赖按发行版优化。首次 Release 构建会承担构建依赖的优化编译成本。实测见[任务 156](../task/156-application-performance.md)与 [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html#build-dependencies)。

Qt 入口为 `native/app`；`Panta.App` 包装可复用的 `Panta.Shell`，使部署扫描能解析传递的 QML imports。应用和测试显式链接静态插件，保留类型注册。i18n 的 `.pa → TS → QM` 产物均在构建树生成，QM 随资源打包；运行期切换见任务 022。

默认启用 `bridge-module`。诊断时可用 `cargo build --locked --no-default-features`，launcher 映射为 `PANTA_ENABLE_BRIDGE_MODULE=OFF` 并使用 `AppNoBridge` 入口。Rust 库由 CMake target 消费的规则见[职责边界](native-domain-boundaries.md)，不以示例构建 API 代替真实安装、链接和运行库部署。

## CMake 诊断边界

日常桌面构建、测试和安装从 [Cargo 入口](#cargo-入口)进入。`native/CMakePresets.json` 设置生成器、profile 和构建目录。独立 CMake 配置需要 Cargo 生成的 i18n TS，启用 Bridge 或 FFI 测试时还需要 CXX 生成头和 Rust staticlib。缺少生成输入时，先通过 Cargo 准备构建树。

从已配置的构建树做 CMake 诊断。手动安装时，将实际构建目录传给 `cmake --install`。桌面运行包的命令和布局见[桌面打包与交付](../../package.md)。

## IDE 编译数据库

普通 `cargo build --locked` 生成供 IntelliSense 使用的编译数据库，其中合并了 CMake 与 `panta-ffi` 的 CXX 编译命令。路径见 [VS Code 配置](../../.vscode/settings.json)中的 `C_Cpp.default.compileCommands`。首次构建后重载 VS Code。静态检查使用[独立质量构建树](../standards/testing.md#命令与-ci)。

## Cargo 入口

在 Windows 的 CMD 或 PowerShell 中可以直接用 `cargo panta-run`。Linux 和 macOS 提供同一入口，也可直接使用 `cargo run`。

```text
cargo panta-run
```

`panta-xtask` 用纯 Rust 引导。在 Windows 上，它为每次运行解析当前托管 clang-cl，再把目标专用的 `CC` 和 `CXX` 传给子 Cargo 进程。Cargo 依赖的 cc-rs 构建脚本因此能在 Panta 自身的 CXX 和 CMake 构建之前找到 clang-cl。直接运行 `cargo run` 时，依赖构建遵循 cc-rs 的普通编译器选择规则。Rust 链接和 Windows SDK、CRT 与 STL 继续使用 MSVC 工具链提供的能力。

| 命令 | 行为 |
|---|---|
| `cargo build --locked` | 构建默认桌面入口、FFI 及其 native 依赖；`--workspace` 扩大到全部 Rust 成员。 |
| `cargo panta-run [Cargo 参数] [-- 程序参数]` | 在 Windows 准备编译器后执行 Cargo run，在 Linux 和 macOS 直接转发。 |
| `cargo run --locked` | 启动 native 桌面程序并转发参数、退出码及信号结果。 |
| `cargo verify-changed` | 日常变更范围内的格式、lint 和 L1/L2 回归；选择规则见 AGENTS.md。 |
| `cargo test --locked --workspace` | 完整 Rust / native / QML 聚合测试，用于无法缩小范围的验收和 nightly。 |
| `cargo panta-package [安装前缀]` | 通过托管 CMake 安装 Runtime 组件，默认输出到 `target/package/<profile>`。 |

`cargo package` 保留给 Rust crate 打包。桌面安装入口不附带开发用静态库、头文件或 CMake 导出，也不生成平台安装器、签名或公证。

## 可选 LLVM 与 Qt

`panta-xtask` 可按宿主下载 yuki-kit 固定的 LLVM 22.1.7 和 Qt 6.12.1。两项各自选择；命令在标准输出返回实际安装根。Windows LLVM 需要能解包 NSIS 的 7-Zip，Qt 需要 CMake。可在安装命令末尾使用 `--extractor <路径>` 指定对应解包程序。

```sh
cargo run --locked -q -p panta-xtask --features llvm -- assets llvm
cargo run --locked -q -p panta-xtask --features qt -- assets qt
```

命令成功后，将各自输出的绝对路径设为 `PANTA_LLVM_ROOT` 或 `PANTA_QT_ROOT`，再执行 `cargo build --locked`。两个变量可以单独设置。

`PANTA_LLVM_ROOT` 必须是含 `bin` 的 LLVM 绝对安装根。Cargo CXX、CMake 与 LLVM 质量工具使用同一个根。`PANTA_QT_ROOT` 必须是含 `lib/cmake/Qt6` 和 `bin` 的 Qt 绝对安装根。CMake 校验固定版本，QML 工具与 Windows 部署使用同一 Qt。取消设置对应变量后恢复 Panta 托管制品。 [任务 217](../task/217-yuki-kit-toolchain-consumers.md)

## 环境与依赖

各平台前置条件、固定版本、下载校验、离线缓存和显式本机工具旁路，统一见[依赖获取规范](../standards/dependency-acquisition.md)。构建配置不得硬编码个人路径。第三方库自身不要求使用 C++20，但其头文件、ABI、运行库和链接方式必须兼容自有代码。

三平台构建由 CI 覆盖；它不代替目标机安装、真实窗口、跨显示器 DPR 或 Wayland 验收。图形与部署的剩余范围分别见任务 007、013。

## 安装与部署

命令、输出布局、本地内部包和 GitHub Actions 交付见 [桌面打包与交付](../../package.md)。无开发环境变量的启动和真实窗口检查按 AGENTS.md 执行。

Qt 部署脚本收集运行期 QML imports、平台插件和 Qt 动态库。CMake runtime dependency set 收集桌面程序及网格 worker 实际链接的 SDK 动态依赖。桌面程序链接 VTK 和 OCCT，网格 worker 链接 Gmsh 及同一套 OCCT。

许可、SDK provenance 与 Qt SBOM 在 macOS 的 `.app/Contents/Resources/{licenses,sdk,sbom}`，其他平台在安装前缀的 `share/panta/`。发布前按实际包内容复核再分发要求；验证结果和未完成的平台验收统一记录在任务 013。
