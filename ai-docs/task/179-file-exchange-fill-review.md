# 179 — File Exchange 和 Fill 评审整改

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[174](174-fill-background-lifecycle.md)、[178](178-polymorphic-file-exchange.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-06 / 2026-12-06

## 目标与范围

- 由 `panta-file-exchange` 派发 STEP 和 Fill VTU 编码请求。Rust 项目服务负责发布事务，CXX 负责传递数据，OCCT 和 VTK 执行实际编解码。
- GUI 导入预览复用稳定的 Rust 诊断。对同样的缺失来源，STL、STEP 和 VTU 提供一致的分类与路径详情。VTU 字节上限使用同一个策略。
- 枚举导出目录时复用当前工程快照。会话重开后，分析可在网格计划就绪时开始，归档帧校验独立完成。
- 覆盖 GUI 异步导出的加载、写出和成功通知，并使 VTU 超限测试断言读取行为。
- 不改页面、控件或布局。本次调整既有后端逻辑和异步结果交付时机，无需 HTML 原型。更新 [File Exchange 现状](../architecture/file-exchange.md) 和 Fill 会话说明。

## 实施依据

[分层规则](../standards/layering.md)、[注释规范](../standards/comments.md)、[验证与评审](../standards/validation-and-review.md)、[生命周期](../standards/code-lifecycle.md)。沿用 Rust 项目、CXX Bridge、Qt、OCCT 和 VTK 的现有依赖方向。替换失效接口和测试断言，无兼容例外。

## 验收标准

- [x] 同类导入失败采用统一结构化诊断，STEP 和 Fill VTU 导出继续支持成功、取消、失败及原子发布。
- [x] 导出目录和 Fill 重开使用正确工程会话，异步任务取消、切换和销毁不产生过期结果。
- [x] GUI 异步回归验证成功信号及写出结果；VTU 超限检查发生在有效载荷 I/O 之前。
- [x] 更新现状文档，运行影响范围验证并记录独立评审。

## 验证计划与结果

环境为 macOS 27.2.1 arm64、Rust 1.99.0、仓库托管 LLVM 22.1.7，在仓库根目录执行。

- `cargo test-plan` 将本分支已有的公共构建和 CXX 变更解析为完整消费者范围。定向 Rust 单测通过，工程核心 167 项、FFI 44 项、文件交换 18 项。
- GUI STEP 回归通过实际异步加载和保存，确认 `exported` 信号并经 OCCT 回读。在临时变体中仅移除 `exported` 信号，文件仍写出，测试在完成通知断言处失败。
- 独立评审核对七项整改，以及取消、目标覆盖、错误诊断、旧归档、Fill 会话生命周期和 CXX 输入。合并前分开复核完整差异中的 Rust 与原生调用路径，未发现本次引入的可操作缺陷。
- `CTEST_PARALLEL_LEVEL=3 cargo sanitize tsan` 通过 106 项 native/QML CTest。沙箱内初次运行的 Qt 设置用例无法写入测试专用 plist，允许该测试写入后通过；真实 GPU 和 Cocoa 可选用例未启用。
- `CTEST_PARALLEL_LEVEL=3 cargo verify-changed` 退出 0。格式、Clippy、Cargo 与 CMake 分层、76 个 LLVM 翻译单元、cppcheck、qmllint、Rust 与 106 项 native/QML CTest 均通过。Rust 覆盖率通过原有门槛，函数 88.50%，行 91.54%。

## 决策与工作记录

- CXX 持有原生编码缓冲，交换层借用其字节直接写入工程临时文件。Rust 无需再复制完整的 STEP 或 Fill VTU 输出。工程服务在发布前重新检查取消和目标身份。
- 移除每个零件重新打开清单及克隆全量导入列表的路径。回归在临时移动清单后使用已打开快照枚举 Fill 历史。
- Fill 归档等待和分析准入独立。切换工程或零件时取消旧归档回执，仍在进行的 VTK 校验结束后释放数据，避免跨线程访问控制器。

## 完成摘要

七项评审整改已实现。交换文档和 Fill 会话说明已同步，独立评审及本地质量门禁均通过。
