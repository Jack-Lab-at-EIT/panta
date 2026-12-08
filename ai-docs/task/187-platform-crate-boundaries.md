# 187 — Rust crate 边界与工程会话职责

- 状态：done
- 阶段：Rust 架构整理
- 依赖：023、047、111、117、119、120、121、170
- 优先级：P1
- 负责人：项目维护
- 创建 / 更新：2026-12-08 / 2026-12-08

## 目标与范围

参考 [Historia 的 crate 分层提案](https://github.com/Aoidos-Games/aoidos-historia/issues/25)，在当前 workspace 内确立可独立维护的 `yuki-*` 与产品专用的 `panta-*`。先提取已有多个调用方的平台原语，为工程服务内部的文档会话协调划出职责，并收紧分层和增量验证。仓库协作指南同步采用维护者给定的实现委派、分领域检查和最终独立评审。

## 必读

- [分层规范](../standards/layering.md)、[验证与评审](../standards/validation-and-review.md)、[注释规范](../standards/comments.md)、[仓库文件规范](../standards/repository-hygiene.md)
- [路径与运行时](../modules/paths-and-runtime.md)、[应用命令层](../architecture/command-layer.md)

## 实施与边界

1. 创建 `yuki-platform` 并收拢 Rust 侧的操作系统差异。路径原语覆盖文件名、目录包含、文件身份和无覆盖发布。宿主原语覆盖平台识别、可执行文件名、Unix 权限、进程退出及替换、系统 SDK 发现和原生崩溃记录。系统绑定通过目标条件和 feature 启用。调用方继续决定输入语法、资产事务、路径上下文和诊断，保留现有工程及交换格式的接受范围。
2. 在 `panta-core` 内收拢文档窗口协调，保留 `ProjectService` 的 CLI / FFI 门面以及既有激活、驻留和清理顺序。工程 repository 集中拥有清单 schema 与读写转换，领域校验接收所需数据。保留清单格式、校验顺序和诊断。无可见布局或交互变更，本任务跳过 HTML 原型。
3. 登记当前 crate 职责和允许边。分层检查按真实包名拒绝 `yuki-*` 对 `panta-*` 的依赖，系统绑定按目标和 feature 启用。依赖闭包继续使用 Cargo 元数据，更新格式、lint 和 native 测试影响选择及回归。按包选择测试时为 `yuki-platform` 显式启用平台能力。Windows PR 作业直接执行该库的全功能测试，覆盖 Windows 崩溃回调和文件发布。
4. `panta-ffi` 用应用标识装配崩溃记录，迁移后删除空的 Rust `panta-foundation`。Panta 自有构建、制品选择和部署策略消费平台接口。Qt 标准目录、系统外观与窗口属于现有原生适配层。独立求解器客户端、批处理产物和拆仓发布留待各自需求触发。

## 验收标准

- [x] `yuki-platform` 可独立测试，公共原语由实际消费者调用。原生发布覆盖成功和冲突时的保全行为，崩溃日志保留 Panta 文件名、记录格式和系统退出语义。
- [x] 内部资源、工程名与 VTK 索引各自保留语法、诊断和已接受的工程数据，规范化越界继续拒绝。
- [x] CLI / FFI 入口及工程切换、陈旧激活结果和驻留释放的行为由既有测试验证。
- [x] 分层 lint、影响选择、规范和仓库委派工作流同步，完成分领域检查和独立最终评审。

## 验证计划与结果

2026-12-08 在仓库根使用 macOS arm64、Rust 1.100.1 和 Qt 6.12.1 验证。

| 检查 | 实际结果 |
|---|---|
| `cargo test-plan` / `cargo verify-changed` | 根清单与 lock 改动按完整范围验证。格式、Clippy、Rust/CMake 分层、90 个 native 翻译单元及所选 Rust 测试通过。CTest 在沙箱内通过 126/127，其中 `QtAdapter.UserSettingsStore` 写随机 Preferences 文件时遇到访问限制。用 `ctest --test-dir target/native/debug --output-on-failure -R '^QtAdapter\.UserSettingsStore$'` 独立复跑，1/1 通过。 |
| 从 workspace 复制 `crates/yuki-platform` 到独立临时目录，分别运行 `cargo +1.100.1 test --offline` 与 `cargo +1.100.1 test --offline --all-features` | 默认 8 项通过。全 feature 15 项单元测试和 1 项集成测试通过。崩溃子进程入口由父测试显式调用。 |
| `cargo clippy --locked --offline -p yuki-platform -p panta-build --all-features --all-targets --target x86_64-pc-windows-msvc --target x86_64-unknown-linux-gnu -- -D warnings` | Windows MSVC 与 Linux GNU 两个目标通过。跨目标检查覆盖类型与 lint，平台运行行为待实机验证。 |
| Miri `-p yuki-platform --features crash-reporting --test crash_handler` | 固定 `nightly-2026-11-19`，使用与 `cargo ub-check` 相同的隔离设置。Unix 日志文件打开失败测试 1/1 通过。 |
| 只向 `cargo test-plan --ci` 输入 `crates/yuki-platform/src/crash.rs`，用 L1 输出执行 `cargo test --locked --offline -p yuki-platform --features <test_features_l1>` | L1 选择平台库与三个 feature，L2 包含实际消费者。15 项单元测试、1 项集成测试通过。 |
| `cargo test --locked -p panta-tests --bin panta-tests` 与 `actionlint .github/workflows/ci.yml` | 54 项通过，3 项性能入口测试按原约定忽略。workflow 检查通过。单独输入 `crates/yuki-platform/src/sdk.rs` 时确认启用全 native labels、全量 LLVM 扫描和 Windows 编译器探测，仍保留精确的 Rust 包闭包。 |
| `cargo fmt --all -- --check`、变更包 Clippy 及 `git diff --check HEAD` | 最后一次 Rust、CI 路由和测试修改后通过。 |
| PR #150 与合并后 `main` CI | PR 的 11 项检查通过。Linux 完成 Rust 与相关 native/QML 测试。Windows 完成托管 Clang/MSVC 编译器探测，以及 `yuki-platform` 全功能运行测试（11 项通过，崩溃子入口由父测试驱动）。实际覆盖 SEH 日志和退出、文件无覆盖发布与路径包含判断。合并后 `main` CI 通过。[PR CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48018889351) · [main CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48019916326) |
| PR #151 Windows CI，提交 `7b20324e` | Windows Server 2022 执行 `cargo test --locked -p yuki-platform --all-features`，11 项通过。路径包含性用例创建实际目录 junction，将指向根目录外部的目标解析为越界并拒绝。[Windows 作业](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48025135060/job/147335957483) |

## 独立评审

实施按平台原语、工程会话、崩溃处理与构建/验证分工。分领域评审覆盖工程读写和会话状态、Cargo 与 native 分层、平台调用边界、测试路由及文档。修复了变量文档重复的包含检查、无覆盖冲突测试的源文件保全断言、并发安装的崩溃快照一致性、以 MSVC ABI 识别归档后缀，以及按包选测时的可选 feature 漏测。

最终独立评审使用 `gpt-6.2-sol`（`medium`），复核完整差异及修复后的 CI 接线，共享构建输入触发完整 native 质量检查，运行时输入保留局部路由。评审未发现阻塞事项。

提交前复核补齐 Windows PR 运行入口。仅修改平台运行时也可触发全 feature 测试，主分支复用 PR 结果时跳过该作业。独立步骤设十分钟超时。本地 `actionlint .github/workflows/ci.yml` 与平台库全 feature 测试通过。

## 风险与回退

路径复用可能改变持久化名称、索引引用或错误分类。保留现有调用方规则，通过原有行为断言与共享原语测试验证。所有变更可以按平台路径、工程会话或质量规则分别回退，工程清单不需要迁移。

## 完成摘要

架构调整已通过 macOS、Linux 和 Windows 平台验证，并随 PR #150 合并。Windows 目录 junction 越界回归在 PR #151 的 Windows 作业通过。[PR #150](https://github.com/Jack-Lab-at-EIT/panta/pull/150) · [PR #151](https://github.com/Jack-Lab-at-EIT/panta/pull/151)
