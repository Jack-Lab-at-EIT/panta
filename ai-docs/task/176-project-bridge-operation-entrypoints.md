# 176 — 工程桥接的实际操作入口

- 状态：done
- 阶段：应用平台维护
- 依赖：[080](080-qml-viewport-document-tabs.md)、[109](109-bounded-background-execution.md)、[121](121-rust-gui-cli-command-layer.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-06 / 2026-12-06

## 目标与范围

附件 W5、S1 指出同步桥接和测试专用 STL 入口，以及 Qt 回调对工程操作名的字符串比较。保留 CLI 使用的 Rust 服务入口，移除确无生产调用者的 CXX/Qt 入口，让 native 测试通过实际异步入口等待完成，并用现有工程操作枚举分派。

这项工作保留既有 QML 页面、布局、交互及信号契约，无需 HTML 原型。

分支评审收拢已提交导入的展示刷新。第一次刷新与失败后重试走同一投影函数，成功通知仅在刷新完成后发出一次。

## 验收与验证

- 工程创建、打开、保存、网格类型与 STL 导入通过正常异步入口完成，失败保留现有诊断和相应状态。
- 检查删除的符号无剩余声明及调用，运行受影响的格式、lint 和测试，完成独立评审。

## 工作记录

- 2026-12-06：删除同步 CXX 工程创建、打开、保存、STL 导入和分析序列桥接，移除 `ProjectViewModel::importStl`。Rust 夹具与 native MeshCommands 通过 begin、wait、finish 操作工程。桌面集成测试和性能夹具使用 `inspectPart`、`beginImportPart` 和对应完成信号。测试分别校验同步拒绝的无效单位、准入后异步失败的资产写入，以及预检后源文件变化的诊断。
- 2026-12-06：macOS arm64、Rust 1.99.0 在仓库根目录运行 `cargo test --locked --offline -p panta-ffi --lib`，44 项通过。`cargo clippy --locked --offline -p panta-ffi --all-targets -- -D warnings`、`cargo verify-changed` 及 `git diff HEAD --check` 通过。native/QML 共 105 项通过。独立评审核对删除入口的调用点与失败诊断。
- 2026-12-06：合并刷新逻辑后，持续刷新失败的回归确认同一导入只提交一次，尝试两次展示刷新并拒绝重复提交。`cargo verify-changed` 和 macOS TSan 均通过 106 项 native/QML CTest。
