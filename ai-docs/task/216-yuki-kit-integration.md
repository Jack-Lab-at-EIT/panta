# 216 — 接入 yuki-kit 平台库与 Cargo 验证工具

- 状态：implemented
- 阶段：Rust 架构整理
- 依赖：119、120、187
- 优先级：P1
- 负责人：项目维护
- 创建 / 更新：2026-12-11 / 2026-12-11

## 目标与范围

将 Panta 的 `yuki-platform` 切换到 yuki-kit，移除本仓库副本。把质量命令移入 `crates/panta-xtask`，分层和选测复用 kit 的 Cargo 元数据与消费者闭包。`tests/` 保留集成测试包、原生测试及夹具。Panta 继续维护命令、路径规则、产品分层、报告及 CMake、CTest、Qt/QML 验证。纯 Rust 工具与构建依赖调整，无可见交互变化，本任务跳过 HTML 原型。

- 锁定 yuki-kit `4cde9d9e7f4f25447e6534417ddbc4877b515924`。平台基线的 Windows、Linux、macOS、Miri、分层和审计通过。后续 PR #3 只更新 kit 的锁文件，Panta 保留自己的 `cc` 版本。PR #2 暂缓，临时夹具按 Panta 审计策略复现了 `windows-sys`、`windows-link` 重复版本失败。 [基线 CI](https://github.com/Jack-Lab-at-EIT/yuki-kit/actions/runs/48745482262) · [PR #3](https://github.com/Jack-Lab-at-EIT/yuki-kit/pull/3) · [PR #2](https://github.com/Jack-Lab-at-EIT/yuki-kit/pull/2)
- [分层与依赖](../standards/layering.md) · [验证与评审](../standards/validation-and-review.md)

## 实施与验收

质量入口和集成测试按包分工。`panta-xtask` 运行 CLI 单元测试，`panta-tests` 继续通过 `--test native` 执行集成测试。分层和选测分别登记新包与路径。

- [x] 在 Cargo 根清单使用同一 Git rev，并更新锁文件及依赖来源审计。平台库及其专用验证由 kit 维护。Panta 保留各消费者的 feature、产品行为验证和 native 构建路径。
- [x] `panta-xtask` 消费 kit 的元数据与消费者闭包。更新 Cargo 别名、CI、打包与工具缓存，保留现有 Rust 产品规则、native/QML 输出和命令名称。Cargo 根清单与锁文件变更继续触发保守全量路由。
- [x] 清理构建监听、CI、Miri、覆盖率及文档中的旧成员引用。验证已配置构建目录可切换 Git 来源并刷新构建产物。
- [x] 完成选测回归、分领域及最终独立评审，记录构建、格式、lint 和测试结果。

## 验证计划与结果

2026-12-11 在 Panta 根目录，macOS 27.2.1 arm64，Rust 1.100.1。已记录以下结果。

- `cargo build --locked` 在已有 native 构建树中通过。切换到 Git 来源后，构建重新编译受影响的 Rust 包并更新桌面构建产物。
- `cargo test-plan` 对本次根清单与锁文件变更启用完整回退，覆盖全部 workspace 包和 13 组 CTest 标签。选测回归覆盖 kit 路径归属、消费者闭包、原生构建编排和集成测试清单变化。
- `cargo test --locked -p panta-xtask --bin panta-xtask` 通过 55 项，3 项依原有条件忽略。工具包 Clippy 和 workspace Rust 格式检查通过。
- `cargo verify-changed` 通过格式、Clippy、Cargo/CMake 分层、clang-tidy、cppcheck、qmllint、Rust 测试和 160 项 CTest。默认沙箱限制 Qt 设置用例写入隔离的 macOS Preferences；允许写入后，定向 qt-adapter 测试 4/4 与完整 CTest 160/160 均通过。最终选测范围调整后复跑工具单测及 Clippy，通过。
- `cargo panta-run --locked -p panta-xtask -- toolchain` 通过，解析到托管 LLVM、CMake、Ninja、Qt、GoogleTest 和 native 编译数据库。
- `cargo deny --locked --offline check` 的安全通告、依赖、许可证和来源检查通过。原锁文件的 serde 1.0.229 系列已撤回，更新为 1.0.228 系列；保留拒绝撤回版本与重复依赖的门禁。
- `actionlint .github/workflows/*.yml` 通过。yuki-kit PR #3 已合并，目标提交的 main CI 通过。 [yuki-kit main CI](https://github.com/Jack-Lab-at-EIT/yuki-kit/actions/runs/48746624223)
- 分领域独立评审覆盖 CI、打包、引导与选测。复核发现测试清单与迁移后的构建编排需触发原生套件，已补齐规则和回归。最终独立评审发现普通工具源码变更会额外触发分层检查，已恢复原范围并由评审复核。发布前复审同步了仓库目录图中的外部 kit 与工程工具目录，并让新工具包清单沿用 Windows 编译器冒烟检查，覆盖清单单独变更的场景。

Panta PR #171 的 Linux 构建与原生测试、Windows 编译器冒烟及 main CI 已通过。 [PR CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48796239697) · [main CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48797327153)

### kit 依赖跟进

将两个 kit 依赖同时更新到合并后的 `8d014f296e577864515cb053ecd14af9c5e9622d`。kit PR #2 保留 `windows-sys 0.61.2`、`windows-link 0.2.1`，并在 kit 审计拒绝这两个包的重复版本。Panta 继续使用原有审计规则。 [kit PR #2](https://github.com/Jack-Lab-at-EIT/yuki-kit/pull/2)

- 2026-12-11，在 Panta 更新分支使用 CI 锁定的 cargo-deny 0.20.2，`--locked --offline --all-features check` 的通告、依赖、许可证与来源检查通过。锁文件只更新两个 kit 包的 Git 来源，`windows-sys` 和 `windows-link` 各只有一个版本。

## 风险与回退

依赖升级必须一起更新完整 Git rev 与锁文件。回退本次接入时一起恢复根清单、锁文件、本地平台库和对应验证入口。
