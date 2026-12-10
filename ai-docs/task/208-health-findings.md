# 208 — 修复网格与测试健康检查发现

- 状态：done
- 阶段：应用平台与验证维护
- 依赖：127、189、190、191
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-11 / 2026-12-11

## 目标与范围

修复 `main @ 9ea0be6d` 健康检查报告的五项发现。网格绑定由工程方案拥有，保留已保存工程和绑定格式。工程树在既有状态位反映可确认的网格损坏，并在实际预览失败后记住该修订的诊断。移除没有产品消费者的 Qt 资产能力订阅，保留 Rust 能力查询和有效行为验证。补足变量读取阻塞时的析构验证，恢复求解 CLI 的测试发现和筛选。

本次沿用现有工程树、状态文案和交互布局，调整错误投影及既有入口的可用状态，无新增页面或可见布局，跳过 HTML 原型。没有新增 crate、原生 target 或 QML 模块。

## 依据

[应用与存储](../architecture/application-and-storage.md)、[分析工作区](../architecture/imported-model-workspace.md)、[分层](../standards/layering.md)、[验证与评审](../standards/validation-and-review.md)、[测试](../standards/testing.md)、[注释](../standards/comments.md)、[代码清理](../standards/code-lifecycle.md)、[仓库文件](../standards/repository-hygiene.md)、[提交](../standards/commits.md)。

## 验收标准

- [x] 同参网格跨会话定位和已绑定网格的保护由工程方案提供，现有显式绑定、默认网格和 Fill 历史继续读取。
- [x] 目录通过有界前缀发现损坏资产。完整预览确认载荷损坏时，保留当前画面和该修订的诊断。临时读取错误可重试。
- [x] 生产 Qt/FFI 不登记无人请求的订阅，Rust 能力、恢复凭据和现有工程树继续受行为测试保护。
- [x] macOS 的 FIFO 回归确认变量读取阻塞时，GUI 线程在放行 I/O 前销毁 ViewModel。
- [x] 求解 CLI 集成场景可用 `--list` 列举并用 `--exact` 筛选，测试继续使用合成求解子进程。

## 验证记录

- 基线为健康审计的 7 项 Rust 网格修订用例、7 项 macOS 定向 native/QML CTest、分层夹具和临时工程复现。坏的历史载荷在旧目录仍为可用且无诊断；自定义求解 harness 忽略发现与筛选参数。
- 2026-12-11 在仓库根目录以 macOS arm64、Rust 1.100.1 和 Qt 6.12.1 验证。`cargo test-plan` 因公共边界和测试支持文件变化选择完整 L2 范围。`cargo build --locked --offline` 和 5 项定向 CTest 通过，覆盖损坏历史网格、阻塞读取析构、恢复收据、目录复用及 QML 网格状态。8 项 Rust 网格修订用例和 1 项 CXX 预览桥接用例通过。3 项求解 CLI 测试全部通过，`--list` 列举 3 项，`--exact` 独立执行超限场景通过。
- `cargo verify-changed` 的格式、Clippy、分层、Clang-Tidy、Cppcheck、qmllint 和 Rust 测试通过。native/QML CTest 在沙箱内通过 159 项。唯一失败的 `QtAdapter.UserSettingsStore` 需要写入 macOS 偏好目录，使用同一构建产物在沙箱外定向执行通过。未进行 Windows、Linux 或真实 GPU 窗口验收。
- 分领域检查和最终独立评审完成。复核后保留了后台目录读取不消耗恢复凭据和跨页签复用目录的行为断言，区分了过期回执、临时 I/O 和确认损坏的载荷。任务及架构文档链接和 `git diff --check` 通过。
- PR #168 首轮 Ubuntu C++ lint 报告 `project_view_model_test.cpp` 仍包含旧析构测试使用的 `qtestsupport_core.h`。删除该头文件后，macOS 的定向 include-cleaner、格式检查、桥接测试目标构建及阻塞读取析构和目录复用两项 CTest 通过。

## 合并后 CI 修复

- [常规 CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48618747175/job/149411281743) 在 Ubuntu 的 Shell 用例中报告工程树回到原始资产后仍保持网格预览。
- [Nightly](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48618970909) 还报告 Rust 覆盖门槛、Miri 的原生 zstd 调用、Windows 工作区测试及 sanitizer 失败。逐项核对失败的行为与平台边界，保留现有门槛和适用的动态检查。
- 本轮调整回归夹具、后台交接验证及工具链边界，沿用既有原型范围。
- 工程树的 `ListView` 会裁剪已经滚出视口的零件行。Shell 用例在真实鼠标点击前定位回工程树顶部，并核对点击点落在视口内。本地 macOS 普通 CTest 的 `Qml.ShellModuleLoads` 通过。
- Linux TSan 报告来自未插桩 Rust 标准库通道的同步边界，排除范围增加到使用该通道的 `ProjectViewModelGeometryRepairTest`。独立 `GeometryRepair`、常规 CTest、ASan/UBSan 和 macOS TSan 仍覆盖适用测试。升级插桩工具链或调整工程桥接同步边界后复查。
- Gmsh 4.15.2 的离散面分类在 worker 结束时有 SDK 内部分配存留。LSan 仅登记 `classifyFaces` 与 `gmsh::model::addDiscreteEntity` 两个已确认的栈帧。macOS 使用同一插桩构建对照运行 `RepairedSourcesPublishAndMeshIndependently`，移除两条规则时报告 5448 字节泄漏并使 worker 退出 1，恢复规则后用例通过。Ubuntu 日志报告相同的两个分配来源，升级 Gmsh 后复查。
- OCCT 8.0.2 在 Linux 和 macOS 的混合 STEP 预览中访问内部逐面状态时触发 UBSan 对齐检查。改用公共聚合状态接口，在同一个复制拓扑上对混合输入只离散缺少面片的面，逐面校验所需三角化。已嵌入的有效面片继续参与预览，损坏精确面仍拒绝发布不完整预览。
- Windows 工作区测试按路径组件定位 Fill 归档。Miri 只跳过实际经过原生 zstd 编解码的夹具，普通 Rust 套件继续执行这些用例。
- PVD 拒绝分支仍由 Miri 执行。macOS 的原 2 秒后台等待在解释执行时超时，Miri 专用等待上限调整为 30 秒后定向用例通过，普通测试沿用 2 秒上限。Rust 覆盖回归核对发布回执、预览版本和网格来源，保持函数与行各 85% 的原门槛。
- macOS arm64 使用仓库固定 LLVM 22.1.7 完整运行 `CTEST_PARALLEL_LEVEL=3 cargo sanitize asan-ubsan`，160 项通过，包含混合精确与内嵌面、损坏精确面、离散面重建和 Shell 工程树用例。
- Windows ASan 首次运行有 20 项工程桥接用例出现访问冲突，日志没有 sanitizer 调用栈。针对原提交 `1b16786c` 的[单作业重跑](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48618970909/job/149426970363)通过 145 项，未复现访问冲突。
- macOS arm64 的 `cargo verify-changed` 通过，包含格式、Clippy、分层、原生静态检查、qmllint、Rust 套件及 160 项 native/QML CTest。分领域和最终独立评审复核了工程树命中区域、共享拓扑与面顺序、原生压缩边界、平台路径及 sanitizer 匹配范围，变更差异检查通过。
- macOS Rust 覆盖率通过，函数 2561/3004（85.25%），行 23502/26545（88.54%）。删除无工程查询测试中遗留的 `mut`，避免 CI 的 Clippy 将未使用的可变绑定视为错误。
- macOS arm64 的 `CTEST_PARALLEL_LEVEL=3 cargo sanitize tsan` 通过 160 项，包含 Shell 工程树及完整工程修复桥接套件。
- macOS arm64 以 `nightly-2026-11-19` 运行 `cargo ub-check full` 通过，包含 PVD 拒绝、工程并发和 DSL 用例。
- 修复提交 `fbf8a89b` 的 [Ubuntu CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48625982944) 全部适用检查通过。构建测试执行 159 项 native/QML CTest，包含原失败的 `Qml.ShellModuleLoads`。
- 同一提交的 [Nightly](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48626027626) 12 个作业全部通过。Windows 工作区与 ASan 分别执行 156 项和 145 项 native CTest，原 Fill 归档路径断言通过。Ubuntu ASan/UBSan 通过 159 项，Linux TSan 通过 77 项。macOS ASan/UBSan 与 TSan 各通过 160 项，原 Shell 用例通过。Ubuntu 全量 Miri 通过，Rust 覆盖率函数 85.29%、行 88.56%。
