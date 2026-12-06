# 181 — Nightly Diagnostics 失败修复

- 状态：done
- 阶段：验证基础
- 依赖：[019](019-gtest-native-testing.md)、[042](042-unified-llvm-toolchain.md)、[133](133-qt-6-12-toolchain.md)、[174](174-fill-background-lifecycle.md)
- 优先级：P1
- 负责人：维护者
- 创建 / 更新：2026-12-06 / 2026-12-06

## 目标与范围

调查并修复 Nightly Diagnostics 的失败。在 [基线运行](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187) 中，四个失败作业对应以下路径。

| 作业 | 失效证据 |
|---|---|
| [Windows workspace](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187/job/146034122586) | `panta-build` 夹具使用带 `/` 的路径字符串，解析器按路径组件拼接待查文件，诊断中的实际路径分隔符与断言不同。 |
| [Windows ASan](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187/job/146034122593) | `Visualization.PrimitiveScene` 完成插值测试后，在 Fill 无效数据的测试中以 `0xc0000409` 退出。日志没有 ASan 堆栈。 |
| [macOS TSan](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187/job/146034122614) | Fill 关闭回归的归档读取在显式释放前完成。夹具的 5 秒等待到期后会自动继续，作业在插桩并发下可能晚于这个时限。 |
| [Ubuntu TSan](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187/job/146034122639) | `App.MeshCommands` 的两个 CLI 场景通过，TSan 在创建临时工程的未插桩 Rust 通道上报缺少同步。 |
| [Windows workspace 复验](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47640722474/job/146054261948) | Cargo 制品回归通过。后续 Fill 桥接回归将归档帧路径作为字符串比较，预期夹具里有 `/`，实际序列化路径使用 `\`。改用路径等值比较。 |

同时对照 [前次运行](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47586338158) 的 Rust 覆盖率及 Miri 失败。本任务沿用现有测试命令与应用布局。

## 必读

[注释规范](../standards/comments.md)、[仓库文件规范](../standards/repository-hygiene.md)、[验证与评审](../standards/validation-and-review.md)、[测试规范](../standards/testing.md)、[提交规范](../standards/commits.md)。

## 验收标准

- [x] Windows Cargo 制品查找回归同时覆盖缺失、歧义和正确路径，Fill 桥接回归核对同一帧路径、内容与来源。
- [x] Fill 关闭回归用测试显式控制后台释放，提前退出时也能清理，macOS TSan 通过。
- [x] Ubuntu TSan 继续执行 Mesh CLI 两个场景，避免由创建夹具引起的未插桩同步报告。
- [x] Windows ASan 对现有 Fill 数据校验场景通过，仍验证缺失字段和损坏数据的错误语义。
- [x] 对照 Rust 覆盖率与 Miri 的运行范围，记录复验结果，修复仍能复现的故障。

## 验证记录

- 2026-12-06：核对基线运行 `47634420187` 的四个失败日志，在 `main` 的 `a621d53` 从独立分支实施。
- 上一次全量 Miri 因表面导出用例调用 native `ZSTD_createCCtx` 失败。基线中的修复仅影响 Miri 对该用例的执行，普通测试仍覆盖表面导出。基线的完整 Miri 通过 251 项，Rust 覆盖率为函数 88.68%、行 90.80%，保持 85% 门槛。此次在未修改的交换 crate 上另跑锁定 Miri 工具链，23 项均通过。 [完整 Miri](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187/job/146034122577) · [覆盖率](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47634420187/job/146034122310)
- Windows ASan 的首个失败位于无效输入测试，发生位置与 LLVM 已报告的 clang-cl ASan 从 `catch` 抛出异常故障吻合。改为让预期数据校验失败显式返回，在读取入口区分字段错误与坏帧。原失败只有退出码，LLVM 故障为可能机制。 [LLVM #215376](https://github.com/llvm/llvm-project/issues/215376)
- 网格 CLI 测试改为复制空工程清单，测试进程从链接图移除 Rust FFI，继续调用真实 `panta mesh`/`export` 命令并独立回读。Rust 通道仍由工程相关测试覆盖。 [Rust TSan 文档](https://doc.rust-lang.org/unstable-book/compiler-flags/sanitizer.html#threadsanitizer)
- Fill 阻塞夹具的释放信号由测试持有，后台只持有等待端和状态。正常显式释放，提前退出析构 promise 时也会唤醒后台。
- macOS arm64 本地 `cargo test-plan` 因 CMake 和测试夹具变更选择完整范围。`cargo verify-changed` 通过，107 项 native/QML CTest 全通过。独立评审复核了错误分类、夹具释放和提前退出、Windows 路径诊断及 CLI 测试覆盖，通过。
- 本地 macOS `CTEST_PARALLEL_LEVEL=3 cargo run --quiet --locked -p panta-tests -- with-cargo sanitize tsan` 通过 107 项，包括 Fill 关闭和 Mesh CLI。首轮远端 Windows ASan 通过 93 项，包含 `Visualization.PrimitiveScene`。Ubuntu TSan 同样通过。
- 首轮 Windows workspace 通过 `panta-build` 制品用例后，在 Fill 归档帧路径断言失败。修正后本地 `cargo test --locked -p panta-ffi --lib` 44 项通过，`cargo clippy --locked -p panta-ffi --all-targets -- -D warnings` 与独立复核通过。
- [完整 Nightly `47640722474`](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47640722474) 在 `a0cf4f7` 上验证产品改动。远端 macOS TSan 107/107，含原失败的 Fill 关闭用例。Ubuntu TSan 55/55，含两个 Mesh CLI 数据场景。Rust 覆盖率通过，函数 88.14%、行 90.50%。完整 Miri 执行 251 项通过。macOS workspace、macOS 与 Ubuntu ASan/UBSan、Ubuntu 原生覆盖率、质量检查和性能样本也通过。
- `4908142` 仅修改 FFI 测试的路径断言及任务记录。采用现有 Windows 专项重跑 workspace 与 ASan，保留首轮完整 Miri，撤销仍在队列中的重复完整复验。Windows workspace 通过两个路径回归及 104 项 native/QML CTest。ASan 93/93，含 `Visualization.PrimitiveScene`。 [Windows 专项](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47641682729)

## 完成摘要

Windows 制品与 Fill 归档帧回归按路径组件验证。Fill 关闭夹具由测试显式释放，结果读取入口区分缺失字段与损坏帧。Mesh CLI 以空工程夹具执行，保留正常命令及 VTK 回读覆盖。验收证据由首轮完整 Nightly 的成功作业及最新提交的 Windows 专项复验共同提供。
