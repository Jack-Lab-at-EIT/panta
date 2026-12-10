# 测试目录与入口规范

更新日期：2026-12-09。本文定义测试代码归属、发现方式和当前入口；具体领域断言由[验证与评审](validation-and-review.md)、[GTest](gtest.md)、[Rust](rust.md) 和 [QML](qml.md) 约束。

## 目录职责

根 `tests/` 是跨语言测试域，按职责固定分层：

```text
tests/
├── Cargo.toml                 # panta-tests 聚合 package
├── build.rs                   # 解析当前 profile 的 CMake/工具路径
├── src/main.rs                # format/lint/quality 调度器
├── integration/native.rs      # cargo test 触发的 CTest + qmllint 聚合
├── rust/<domain>.rs            # Rust 公共 API 黑盒测试，由所属 crate 注册
├── cpp/<module>/*_test.cpp    # C++20、GTest/QtTest 源文件
├── qml/*_test.cpp             # 面向 QML 组件的 QtTest 源文件
├── support/{rust,qt,qml}/     # 跨功能 / 性能测试共享辅助代码
├── fixtures/                 # 固定回归输入，QML 夹具仍在 fixtures/qml
└── performance/{cpu,gpu,support}/ # 手动性能基准与专用辅助代码
```

- `tests/src/` 只放入口编排代码，不放领域测试断言。
- `tests/integration/` 只放 `panta-tests` package 的 Cargo 集成测试；manifest 用显式 `[[test]]` 注册，不能依赖 Cargo 对 `tests/tests` 的默认猜测。
- `tests/rust/` 放 Rust crate 公共 API 的黑盒测试；所属 crate 的 Cargo manifest 用 `[[test]]` 显式注册相对路径，故 `cargo test -p <crate>` 和 workspace 测试均会运行。
- C++ / QML 功能测试归档于 `tests/cpp/` 和 `tests/qml/`，CMake target 在被测模块注册。手动性能源码归档于 `tests/performance/{cpu,gpu,support}`；native 目标由 `native/performance/CMakeLists.txt` 注册，Rust 手动基准由所属 crate 显式注册 example 或 ignored 性能测试，并从 `cargo performance` 运行；测试二进制不安装、不导出。
- 多种测试实际复用的辅助代码放 `tests/support/`；性能专用辅助代码放 `tests/performance/support/`。局部辅助函数保留在使用者中，不为目录分层制造单一调用的封装。
- `native/cmake/tests/` 只保留 CMake 脚本和小型 configure fixture，不放 C++/QML 行为测试。
- 生产 QML 仍在 `qml/`；`tests/qml/` 只存 QtTest 驱动的验证代码，不复制生产组件。
- 小型、可追溯的输入夹具放 `tests/fixtures/<module>/`；生成物、日志和覆盖率报告放构建树或 `artifacts/`，不混入源码目录。

## Rust 测试与脚本

- 新增的仓库维护、CI、打包验证和测试脚本优先使用 Rust。跨语言编排复用 `panta-tests`，领域验证复用所属 crate 的类型与测试入口。确有现成工具、格式库或平台集成需要时，可使用 Python 或相应工具，在同一变更记录原因。

- Rust 私有单元测试布局遵循 [Rust 编码与工具链](rust.md)：职责明确或规模较大的测试可放到父模块注册的同级 `tests.rs`，保持对子模块私有项的访问；crate 根较大测试放 `src/tests.rs`。小型测试可内联，公共 API 黑盒测试则放根 `tests/rust/`。新建或重构模块采用 `module.rs` 入口；既有 `mod.rs` 不要求无关迁移。
- crate 级公共行为、跨模块和黑盒测试优先放根 `tests/rust/`，按领域命名并由所属 crate 注册；只能使用公开 API。已有的 crate 内 `tests/` 可随相关任务逐步迁移，不能保留同一用例的双份实现。
- 根 `tests/integration/native.rs` 是跨语言聚合测试，不承载 Rust 领域断言；它只验证构建树、qmllint、CTest 的退出码和失败传播。
- 测试应断言行为、不变量和错误上下文；不要复制实现、依赖测试顺序或通过重复调用提升覆盖率。

## C++、QML 与 CMake

- C++ 单元/行为测试遵循 [GTest](gtest.md)，Qt 对象和 QML 资源加载使用 QtTest；每个可执行测试 target 名为 `<被测目标>_test`。
- 功能测试在 `BUILD_TESTING=ON` 时注册；GTest 使用 `gtest_discover_tests`，QtTest 使用 `add_test`，测试名按 `模块.行为` 命名。功能测试禁止只构建测试二进制而不注册 CTest。性能基准及性能辅助正确性测试从默认构建与常规 CTest 排除，由 `cargo performance` 显式运行；源码仍纳入质量检查。
- 根集成测试（随 `cargo test --workspace` 执行）先构建 `all_qmllint`，再运行 `ctest --output-on-failure --no-tests=error -C <profile>`；空套件、构建失败和任一测试失败都返回非零。
- 在 Cargo 准备的 native 运行库环境中，可通过 `-L` 按标签运行测试，通过 `-R` 按用例名筛选。单独运行 FFI panic 用例的示例为 `ctest --test-dir target/native/debug --no-tests=error -L ffi -R FfiBoundary.RustPanicAbortsInsteadOfThrowing`。平台发现时机由 [CMake 构建策略](../../native/cmake/build-policy.cmake)统一设置。
- QML lint/format 使用同一托管 Qt 工具版本；真实窗口、GPU、DPR 和平台生命周期验证另行记录，不能把无头 CTest 结果写成完整图形验收。
- CMake 测试源不得通过宽泛 `GLOB` 自动发现；新增测试必须在对应模块 `CMakeLists.txt` 显式注册并同步 task/验证记录。

## 命令与 CI

CI L1 运行直接受影响的 Rust package，L2 沿 Cargo 与跨语言消费边运行受影响的 Rust/native/QML 测试。`panta-tests` 为 CI 与本地 `cargo test-plan` / `cargo test-scope l1|l2|all` 提供共同的选择规则。公共接口、构建图、共享夹具与无法分类的变更扩大测试范围。相关记录见[任务 120](../task/120-pr-affected-test-selection.md)。

当 Rust 测试范围选中 `yuki-platform` 时，本地和 CI 需启用它的可选文件发布、崩溃记录及 SDK 能力。直接验证该 crate 的完整能力可运行 `cargo test --locked -p yuki-platform --all-features`。默认配置用于验证轻量消费者的依赖范围。

PR 和 main push 默认执行受影响的构建与测试。Clippy 用 `--all-targets` 检查受影响 Rust 包，完整回退时检查 workspace。qmllint 复用 native 测试构建。常规 CI 在同一遍 clang-tidy 中执行 bugprone、performance 和 include-cleaner，Nightly 加入 clang analyzer。clang-tidy 和 Cppcheck 使用独立 `target/native/<profile>-quality` 树，由 `panta_quality_prereqs` 生成 moc 等编译输入和数据库。CMake 配置审计实际分层图，CI 独立分层 job 检查 Cargo 图和 CMake 回归夹具。

main push 可复用本仓库已完成且成功的 PR CI。PR 检出的树和比较基线都须与 push 一致。直接 push、强推、合并时 PR 尚未成功以及 API 不可用均执行正常门禁。实测记录见[任务 144](../task/144-ci-nightly-optimization.md)。

本地日常入口：

```sh
cargo test --locked --workspace   # workspace Rust + 根 tests/integration/native.rs
cargo test-plan                   # 显示当前工作树的受影响 L1/L2 范围
cargo test-scope l1               # 执行直接受影响的 Rust package 测试
cargo test-scope l2               # 执行受影响消费者及 native/QML 测试
cargo test-scope all              # 执行 L1、L2 与 native/QML 受影响测试
cargo performance # 辅助正确性测试 → CPU → GPU；nightly 收集 CPU 样本，不设性能阈值
cargo format     # Rust、C++/Objective-C++/CXX、CMake、QML 与 .pa 格式
cargo lint       # Clippy、machete、cmake-lint、layering、qmllint、Clang-Tidy、include-cleaner、Cppcheck
cargo audit      # cargo-deny 依赖、许可证和 RustSec 审计
cargo coverage   # cargo-llvm-cov Rust 覆盖率门禁
cargo sanitize   # 当前平台全部 sanitizer 组合，可指定 asan、asan-ubsan 或 tsan
cargo ub-check   # 完整 Miri 范围，可指定 focused 运行基础库和并发/I/O 子集
```

Nightly 在上海时间 02:17 调度。周日和默认手动运行使用完整 Miri，其余日期使用聚焦范围。macOS 和 Windows 运行完整 workspace 测试，Windows 普通 CTest 并发度为 3，macOS 同一 job 检查 Objective-C++。Ubuntu 将 workspace 测试分配到 Rust coverage、native coverage 与补充的构建工具、runner 和 doctest 步骤。Rust coverage 门槛为函数 / 行各 85%，native coverage 归档报告。每个 sanitizer 组合独立构建和测试，CTest 并发度为 3。性能基准不设 CI 失败阈值。

每天的定时 Nightly 都包含 Windows workspace 和 ASan。需要随时复验这两项时，可在 Actions 手动选 `windows`，或执行 `gh workflow run nightly.yml -f mode=windows`。专用运行可以与全量 Nightly 并行，复用全量运行保存的工具和 SDK 缓存。

依赖未插桩 Rust 或 Qt 同步的工程桥接用例注册在 `ProjectViewModelExternalSyncTest` 和 `ProjectViewModelGeometryRepairTest`。Linux TSan 按测试套件排除，常规 CTest、ASan/UBSan 和 macOS TSan 继续执行。独立的 `GeometryRepair` 测试仍由 Linux TSan 执行。

`cargo test-scope` 默认将工作树与 `origin/main` 的 merge-base 比较；可传 `--base <ref>` 选择其他基线。运行 native 范围时，命令会先准备 launcher/native 构建树，再只构建并执行所选 CTest labels。

`cargo lint <tool>` 用于单项定位。`cargo lint clang-tidy --check` 包含 analyzer 和 include-cleaner，`cargo lint includes --check` 可独立定位头文件诊断。`cargo quality` 是本地全量聚合入口。CI 命令锁定依赖，确保 `Cargo.lock` 与 manifests 漂移时立即失败。

测试迁移必须同时更新 CMake source path、Cargo manifest、根 aliases、README、task 和索引，并用 `rg` 清理旧目录引用；禁止保留同一测试的双份实现。
