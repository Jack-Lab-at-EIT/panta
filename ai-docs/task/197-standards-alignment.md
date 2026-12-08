# 197 — 规范去重与实际入口对齐

- 状态：done
- 阶段：仓库与文档维护
- 依赖：[017](017-code-lifecycle-and-commits.md)、[019](019-gtest-native-testing.md)、[030](030-theme-dsl.md)、[129](129-repository-docs-alignment.md)、[130](130-toolchain-root-and-pr-ci.md)
- 优先级：P1
- 负责人：Codex
- 创建 / 更新：2026-12-08 / 2026-12-08

## 范围

落实对 `ai-docs/standards/` 的 Brooks-Lint 评审发现。同步 CXX 失败语义、`main` 提交路径、构建与安装、`.pa` 和桌面主题校验、GoogleTest / GMock、编译数据库、Python 托管工具目录、Qt DPR API 与图标清单。复用现有权威来源，各使用页保留入口链接。

FFI 边界测试遵循其他 GoogleTest 目标的逐用例发现，保留 `ffi` 标签、原有断言和平台发现策略。Linux TSan 按新用例名前缀继续排除这组 Rust FFI 测试。改动范围为规范、直接关联的构建说明和测试注册及过滤。

## 验收

- [x] 10 项发现都有对应改动。链接指向现行规则，旧命令、重复清单和过时状态说明已收敛。
- [x] 以文档示例核对 DSL 解析和桌面主题校验，测试配置可按 `ffi` 标签运行，并可按 GTest 用例名单独运行。
- [x] 核对文档链接、任务索引、格式和受影响验证，完成分领域检查和最终独立评审。

## 验证计划与结果

2026-12-08，macOS 27.2.1 arm64，Rust/Cargo 1.100.1，托管 CTest 4.4.3。以下命令从仓库根目录执行。

- `cargo test-plan` 因 `panta-build` 与 native 配置变更选择完整回退。`cargo verify-changed` 通过格式、适用 lint、Rust 测试及 133 项 native/QML CTest。
- 分领域复核后运行 `cargo format --changed --check`、`cargo clippy --locked -p panta-tests --all-targets -- -D warnings` 和 `cargo test --locked -p panta-tests --bin panta-tests sanitize::tests`，通过。`PANTA_TEST_CTEST_LABELS='^ffi$' cargo test --locked -p panta-tests --test native -- --nocapture` 复验 7 个 FFI 用例均通过。
- `ctest --test-dir target/native/debug --no-tests=error -L ffi -R FfiBoundary.RustPanicAbortsInsteadOfThrowing` 选中 1 个用例并通过。用实际 Linux TSan 排除表达式对同一 CTest 清单枚举，7 个 FFI 用例均被排除。该检查验证名称匹配，Linux TSan 和 Windows 实机运行留由各自平台执行。
- `panta-dslc check` 接受语言字典、变量和主题三段文档示例。临时 Rust 验证程序调用实际 `ThemeService`，确认主题示例的两个 `int` token 均有效，分别改回 `real` 时返回 `theme.invalid_token_type`。
- 内部链接与锚点、任务依赖和状态、`git diff HEAD --check` 通过。图标 symbol 与 SVG 各 149 个，ID 集合一致。锁定 Qt 头文件确认 `QWindow` 和 `QScreen` 的 `devicePixelRatio()` 返回 `qreal`。
- 最终独立评审复核了全部差异。补齐主题偏好持久化、显示服务规划状态、CXX 默认异常转换以及 GTest 制品和发现说明后，定向重跑格式、CMake lint 和 7 个 FFI 用例通过，独立复核无剩余问题。

## 决策与工作记录

- 2026-12-08：登记 27 篇规范的评审整改。用提交规范解释与当前 hooks 一致的 PR 路径，保留已登记的合并后本地收尾流程。

## 完成摘要

10 项问题均已落实。构建、语言边界、缓存和图标分别引用各自的规范或配置来源。FFI 改为逐用例注册并保留标签，Linux TSan 过滤随测试名称更新。
