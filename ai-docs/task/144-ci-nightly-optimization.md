# 144 — CI 与 Nightly 耗时优化

- 状态：done
- 阶段：验证基础
- 依赖：[012](012-ci-reproducibility.md), [042](042-unified-llvm-toolchain.md), [120](120-pr-affected-test-selection.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-11-30 / 2026-12-09

## 目标与背景

[GitHub issue #105](https://github.com/Yuki-Nagori/panta/issues/105) 以 `58d3d88` 为基线记录了重复编译、重复静态分析和串行动态检查的耗时。缩短 PR 和日常 Nightly 的关键路径，保留完整诊断和明确的回退路径。

## 范围

- 每日 Miri 聚焦基础库与并发、文件系统路径，定期和手动执行完整 Miri。拆分 sanitizer 组合，检查 CTest 并发与 TSan 排除。
- 合并 LLVM 扫描，CI 常规门禁将 analyzer 留给 Nightly。静态分析只准备编译数据库和生成输入。
- 复用编译缓存和既有测试 job，去掉重复的 `cargo check`，避免同一 OS 重复保存资产缓存。只有通过检查且输入等价时才复用 PR 结果。
- 优化测试夹具等待与 sanitizer 断言。这些变化不涉及 QML 页面或可见行为，无需 HTML 原型。

## 验收与验证

- 检查 CI 路由、缓存作用域、Nightly 矩阵和拒绝条件。
- 检查干净质量构建树和正常构建、CTest、Miri 的实际结果，记录平台可用性和测量边界。
- 完成独立评审并复验修复。远端耗时与各宿主覆盖以 GitHub Actions 实测为准。

## 设计决策

- PR 输入以 GitHub 已检出合并提交的第一父提交及树对象记录。main 只复用同仓 PR 的已成功 run，且 `before` 和树都一致。快速合并时仍在执行的 PR、来自 fork 的 PR 和 API 查询失败均由 main 执行门禁。
- PR 复用脚本与 apt 安装只在 Ubuntu 执行。`windows-2022` 的 `shell: bash` 由 GitHub 托管镜像中的 Git for Windows 提供，用于工具链准备与调用 Cargo。[Actions shell 规则](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idstepsshell)
- 使用固定 sccache action v0.0.11 与 sccache v0.20.1。PR 只读，常规 main 构建及 Nightly CPU 基准的构建阶段提供未插桩缓存。Windows 的 CMake 编译通过 CMP0141 选择 `/Z7`。SDK 缓存保存已校验的资产。[sccache action](https://github.com/Mozilla-Actions/sccache-action/releases/tag/v0.0.11) · [sccache](https://github.com/mozilla/sccache/releases/tag/v0.20.1) · [CMake CMP0141](https://cmake.org/cmake/help/latest/policy/CMP0141.html)
- Ubuntu Nightly 用两类 coverage job 承接完整 Rust/native/QML 测试，补跑构建工具、launcher、runner 与 doctest。qmllint 在已生成覆盖率报告后使用同一树。macOS/Windows 保留 workspace 矩阵。共享 SDK 缓存每系统只由一个 Nightly job 保存，并跳过精确命中。
- C++ 静态分析使用独立 CMake 树及 AUTOMOC 聚合前置。Qt `all_qmllint` 会带入真实编译和链接，故在测试作业复用已构建的树。
- 恢复 macOS TSan 的 21 个排除用例。Linux 保留现有过滤，复查条件是在 Ubuntu 对被排除用例重复执行并区分自有代码和未插桩依赖边界。Windows ASan 使用原过滤设置。

## 本地验证结果

环境为仓库根目录，macOS 27.2.1 arm64、Rust 1.99.0、托管 LLVM 22.1.7、CMake 4.4.3 与 Qt 6.12.1。

| 场景 | 结果 |
|---|---|
| `cargo test-plan`、`cargo verify-changed` | 选择器因公共构建改动扩大范围。格式、Clippy、完整 LLVM 检查、Cppcheck、分层、qmllint 和受影响测试通过，常规 CTest 92/92。 |
| 全新质量树执行 `cargo lint native --check` | clang-tidy 和 Cppcheck 通过，扫描 66 个自有翻译单元，包含手动基准的 moc 输入。质量树只有 CMake 编译器探针对象。 |
| `cargo ub-check focused` | `panta-foundation` 与 11 个 `panta-core` 测试通过，核心子集在本机执行 38.98 秒。完整 `panta-core --lib` 执行 728.61 秒，141 项通过，9 项按既有条件忽略。 |
| `cargo ub-check full` | 242 项通过，17 项按既有条件忽略。合并调用的 `project` 套件选中并通过 14 项。 |
| macOS `CTEST_PARALLEL_LEVEL=3 cargo sanitize tsan` | 原排除的 21 个用例各通过三轮，恢复后的完整并行套件 92/92，CTest 83.08 秒。设置存储用例在允许写入其临时偏好条目的环境通过。 |
| macOS `cargo sanitize asan-ubsan` | 同一台机器、同一构建树，`CTEST_PARALLEL_LEVEL=1` 与 `3` 均 92/92。CTest 用时分别为 69.58 秒与 28.80 秒，单次本地对照。 |
| `cargo coverage native`、`panta-tests toolchain --coverage` | CTest 92/92，成功生成覆盖率报告并运行 qmllint，通过覆盖率构建树工具链核验。macOS 本机 LLVM 报告出现 64 个函数的数据不匹配警告，Ubuntu 报告口径以远端实测为准。 |
| Nightly 合并后的单项入口 | Objective-C++ 扫描 4 个翻译单元通过。分层夹具、构建工具、launcher、runner 与 workspace doctest 通过。 |
| 本机 sccache 0.19.0 | 临时 Cargo/CMake 冷、热构建分别观察到 Rust 和 C++ 各一次缓存命中。GitHub 后端和 Windows `/Z7` 需要远端验证。 |
| Actions 静态检查、复用脚本和 apt 分支 | `actionlint`、`shellcheck`、`git diff --check` 通过。复用脚本夹具覆盖匹配、指纹不符、分类 job 失败、run 失败、fork、API 错误和强推。apt 夹具覆盖前置已安装、现有索引可安装、索引过期后回退更新。 |

## 工作记录

- 2026-11-30：登记任务。基线 CI 与 Nightly 耗时见 issue #105。
- 2026-11-30：独立评审核对 Linux 覆盖等价性、sanitizer 并发隔离、复用失败回退和 Windows 编译参数。按评审补上 Ubuntu 常规 native 缓存写入路径，避免成功 PR 复用后缺少可用对象缓存。
- 2026-11-30：补证据后重跑 CI 时，`panta-ffi` 单三角形激活可能在调用取消前完成，暴露测试对调度顺序的隐含依赖。修正跨桥接断言，并用现有注入入口确定性地验证在飞取消。
- 2026-11-30：取消回归通过本地 `panta-core` 与 `panta-ffi` 库测试（181 项）、FFI 用例连续 30 次、定向 Miri 与受影响 Clippy。独立复核确认桥接测试覆盖两种合法终态，core 测试实际执行 worker 的取消检查点。

## 远端验收

- [PR #106 首轮 CI](https://github.com/Yuki-Nagori/panta/actions/runs/46429486397) 10 项作业全部通过，端到端 8 分 32 秒。C++ lint 作业 3 分 01 秒，其中合并的分析步骤 2 分 19 秒。Ubuntu CTest 91/91，关键路径移至构建与测试作业。
- [分支 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46429511713) 12 项全部通过，手动全量运行 28 分 51 秒。Windows workspace CTest 89/89、ASan 78/78，macOS TSan 92/92，Ubuntu native coverage CTest 91/91。Ubuntu full-lint 5 分 46 秒。每日聚焦运行的端到端用时随常规调度观察。
- 首轮 sccache 为冷缓存，编译及测试通过，日志显示读取错误为 0。只读存储的拒写计入 `Cache write errors`。[sccache 只读实现](https://github.com/mozilla/sccache/blob/v0.20.1/src/cache/readonly.rs)
- 取消测试修复后的 [#106 最终 PR CI](https://github.com/Yuki-Nagori/panta/actions/runs/46433121182) 10 项全部通过，端到端 5 分 16 秒。
- [首次 main push](https://github.com/Yuki-Nagori/panta/actions/runs/46434661183) 回退到完整门禁并通过，用时 6 分 29 秒。真实 API 在同时传入 `head_sha` 和 `status=success` 时返回空列表，只按 SHA 和事件查询可找到对应成功运行。
- [PR #107](https://github.com/Yuki-Nagori/panta/pull/107) 将成功状态核对放到脚本内。首次 main 事件用真实 API 重放后复用 `46433121182`，强推继续回退。[#107 CI](https://github.com/Yuki-Nagori/panta/actions/runs/46435470035) 全部通过，用时 3 分 16 秒，构建与测试作业观察到 473 次 sccache 命中，命中率 91.84%。
- [最终 main CI](https://github.com/Yuki-Nagori/panta/actions/runs/46436310938) 核对基线及树指纹后复用 `46435470035`，11 秒通过。九项下游作业跳过。

## Windows Nightly 复验入口

- 手动触发可选 `windows`，仅运行 Windows 的 workspace 和 ASan。定时调度和默认手动触发保留原矩阵及 Miri 范围。Windows 复验独立于全量运行排队，复用共享依赖缓存。
- Windows 普通 workspace 的 CTest 同时运行最多三项。现有 sanitizer 并行度保持为三，macOS workspace 沿用原有执行方式。
- 用现有全量手动 Nightly 作为端到端基线，记录专用模式实际作业和结束时间。用同一 Windows runner、同一普通构建对照 CTest 一路与三路，核对测试数量和失败情况。

### 计时与入口核对

- [优化前全量 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46985795840) 的 12 项全部通过。以 GitHub 接收触发为起点，到最后一个作业完成为止共 20 分 15 秒，两项 Windows 检查在 6 分 35 秒完成。普通 Windows CTest 串行 94/94，自报耗时 60.97 秒。
- `actionlint`、工作流矩阵展开、两种 workspace shell 分支和独立评审通过。默认手动与定时选中原有 12 项，Windows 专用选中原有的两项。Windows 普通 workspace 将 `CTEST_PARALLEL_LEVEL=3` 传入 Cargo，macOS 命令及原 sanitizer 环境保持一致。
- 本地 macOS `cargo test-plan` 按未知工作流路径回退到完整范围，`cargo verify-changed` 通过，CTest 97/97。
- macOS arm64 使用同一 Debug 构建和托管 CTest 4.4.3，分别以 `CTEST_PARALLEL_LEVEL=1` 和 `3` 各执行一次，运行前恢复同一调度成本文件。两轮均通过 97 项，自报耗时分别为 105.05 秒和 37.85 秒。本地结果用于核对并行配置，Windows 耗时以远端对照为准。
- [正式 Windows 专用 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46991384202) 实际仅启动 workspace 与 ASan，分别通过 94 项和 83 项。普通 CTest 用时 24.45 秒。从 GitHub 接收触发到两项完成为 6 分 29 秒，较优化前全量手动运行完成早 13 分 46 秒，较其两项 Windows 检查完成早 6 秒。本轮两项的结束时间由 ASan 决定。
- [同一 Windows runner 对照](https://github.com/Yuki-Nagori/panta/actions/runs/46991543196/job/143859580650) 使用同一 Debug 构建、测试程序和调度成本文件，按 1 / 3 / 3 / 1 路分别用时 57.54 / 20.10 / 19.94 / 56.48 秒。四轮测试集相同，均为 94/94，Ninja 无需重建。CTest 自报时间的中位数从 57.01 秒降至 20.02 秒，缩短 64.9%。
- [PR #126 实现提交的 CI](https://github.com/Yuki-Nagori/panta/actions/runs/46991393326) 9 项通过，2 项按既有条件跳过。一次性计时步骤在隔离分支运行。

## Windows GoogleTest 发现时机

- [2026-12-05 定时 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/47458779193/job/145478822355) 在 Ninja 并行构建时启动 `panta_bridge_project_view_model_test.exe --gtest_list_tests`，返回 `0xc0000043`（`STATUS_SHARING_VIOLATION`）。同一构建向测试程序所在目录部署 Qt 和 SDK DLL。日志未记录冲突的具体文件。
- 将 Windows 的 GoogleTest 枚举移到 CTest 阶段，消除同一次构建中枚举与应用 DLL 部署并发的机会。CTest 的未筛选清单、按标签清单和执行入口需使用同一托管运行库环境。保留逐用例注册、标签、发现超时及夜间三路执行，不涉及可见界面，无需原型。
- 托管 CMake 4.4.3 的 `PRE_TEST` 在每次 CTest 调用时枚举。完整套件先构建 `all` 再调用一次 CTest。按标签运行时保留占位恢复，并从清单的直接路径或 `TEST_EXECUTABLE=<path>` 参数识别可执行目标。
- 本地验证构建与测试发现的时序、标签选测和完整变更门禁。远端复验 Windows workspace 和 ASan，定时 Nightly 与 Windows 专用模式共用这两个作业。

### 验证记录

- macOS arm64、托管 CMake 4.4.3 和 GoogleTest 1.18.0 的隔离夹具以部署标记模拟运行库就绪。旧的 `POST_BUILD` 在部署前枚举使构建失败。`PRE_TEST` 在 Ninja 与 Ninja Multi-Config 均通过干净和增量构建，构建阶段不枚举。CTest 保留 `NOT_BUILT` 占位和标签，正常执行两项用例，重新链接后发现新增用例，缺少枚举环境时返回退出码 8。
- 独立评审在 CTest 4.4.3 清单中确认 `TEST_EXECUTABLE=<path>` 包装参数。修复后复核通过，Rust 回归覆盖直接路径、包装参数、含空格的路径以及构建目录边界。
- macOS arm64 在仓库根目录执行 `cargo test-plan`，公共构建变更触发完整回退。运行 `cargo verify-changed` 通过格式、lint、Rust 测试和 96 项 CTest，`QtAdapter.UserSettingsStore` 因偏好写入受沙盒限制失败。允许写入临时偏好后用托管 CTest 按名复跑，该项通过。对最终 Native runner 另运行 `cargo clippy --locked -p panta-tests --test native -- -D warnings` 通过。
- `PANTA_TEST_CTEST_LABELS='^(foundation|app)$' CTEST_PARALLEL_LEVEL=3 cargo test --locked -p panta-tests --test native -- --nocapture` 通过 3 项 CTest 和 4 项 Rust 测试，覆盖直接注册与 GoogleTest 两类目标。远端复验见下一条。
- 2026-12-08：复核含 #127 修复的 main 提交 `760131a2` 的 [定时 Nightly](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47999719286)。Windows workspace 的 Rust 测试、工具链核验与 124 项 CTest 通过，ASan 的 113 项 CTest 通过。这两项与 Windows 专用模式使用相同的作业和命令。此前的 Windows 专用运行已单独验证筛选和计时。

## 完成摘要

PR 复用、Nightly 工作流和 Windows CTest 并行优化已验收。合并后的定时 Nightly 补齐 `PRE_TEST` 修复的 Windows workspace 与 ASan 证据。

## Ubuntu 宿主依赖供给补充

2026-12-09，PR #154 的 C++ 静态检查中，`linux-gl-prereqs` 用时 11 分 30 秒。APT 从 Ubuntu 区域镜像取得包时多次等待，共用 11 分 10 秒取得约 2.1 MB 的归档，随后数秒完成安装。同次 CI 的构建测试作业中，该步骤用时 15 秒。[静态检查日志](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48097812771/job/147589028133) [构建测试作业](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48097812771/job/147589028300)

沿用构建、静态检查、打包和 Nightly 共用的 composite action。Ubuntu 宿主包由一个清单维护。runner 已安装时直接返回，缺包时只下载缺失项及其依赖，下载失败才尝试刷新 APT 索引并重试一次，之后从本机已下载的归档安装。各阶段限制 APT 连接、锁和进程等待时间，失败时保留阶段及退出状态。继续使用同一 Ubuntu 版本、软件源和 Cargo 托管 SDK。

缺包时尝试从 GitHub Actions 恢复 Ubuntu 24.04 同架构、同包清单的 `.deb`，以 APT 软件源元数据中的 SHA-256 校验候选归档。缓存键含 UTC 周，可以恢复此前有效的归档。main 的 Ubuntu 构建测试和 native coverage 作业可以写入新归档，PR 作业只读。APT 下载缺少或校验失败的归档。刷新索引后清空暂存目录，按新索引重验缓存，再重试下载。安装状态与索引保留在各 runner。缓存下载段超时为 1 分钟。APT 每个阶段在 60 秒时收到 TERM，5 秒后仍未退出则收到 KILL。

macOS 27.2.1 arm64 上的 `bash -n`、ShellCheck 0.12.0、actionlint 1.7.12、工作流调用点核对、文档链接和 `git diff HEAD --check` 通过。17 项隔离模拟覆盖已安装、缺包、冷缓存写入、命中、等长篡改、旧归档、符号链接、无效 URI 计划、刷新索引、重试与安装失败及缓存导出失败。分领域评审核对了 APT 归档校验与失败路径，以及三个工作流中的八处调用与缓存写入条件。

最终独立评审发现索引刷新后，新的候选版本可能已存在于恢复的缓存，但原重试路径会重新请求镜像。修复后复用同一校验流程。隔离模拟分别确认旧归档无法沿用，以及新索引匹配的归档在镜像不可用时仍可安装。独立复审未发现剩余问题。

`cargo test-plan` 对工作流改动扩大至完整范围。macOS 上 `cargo verify-changed` 的格式、质量检查和 Rust 测试通过，CTest 通过 132/133 项。`QtAdapter.UserSettingsStore` 因沙盒拒绝写入隔离的 macOS 测试偏好而失败，允许写入后使用托管 CTest 按名复跑通过。

[PR #155 首轮 CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48104997866) 无 `.deb` 缓存。Clippy 下载约 2.1 MB 并完成离线安装，但构建作业两次经过 US East 区域镜像时均在 60 秒后退出 124，刷新索引本身成功。[Clippy 日志](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48104997866/job/147614560860) [构建日志](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48104997866/job/147614561108)

托管 runner 以 `mirror+file` 引用镜像清单。首次下载失败时，APT 在私有挂载命名空间内使用原清单中的 Ubuntu 公共 HTTPS 条目，沿用同一软件源标识和签名配置。没有匹配条目时继续按原清单重试。Bash 语法、ShellCheck、actionlint 和 20 项隔离模拟通过。新增模拟检查回退选中、临时镜像清单及原文件保留，并核对其他 runner 或没有公共镜像条目时的原路径。[Runner 镜像配置](https://github.com/actions/runner-images/blob/main/images/ubuntu/scripts/build/configure-apt-sources.sh)

本次后续冷安装及镜像回退的远端证据随 [PR #155 验收记录](https://github.com/Jack-Lab-at-EIT/panta/pull/155#remote-validation) 保存。main 写入及后续 PR 恢复属于独立的缓存验证。

2026-12-09 将 APT 缓存回归登记为 CI 作业。修改前置 action 或 CI 工作流时运行，覆盖前置已装、缓存命中、等长损坏、计划失败、刷新索引后的新归档命中和公共镜像回退。macOS 本地运行 `python3 .github/actions/linux-gl-prereqs/test-install-cache.py` 通过六项模拟，测试不调用宿主 APT、sudo 或 mount。
