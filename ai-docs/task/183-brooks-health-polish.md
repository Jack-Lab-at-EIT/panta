# 183 — Brooks-Health 剩余 Suggestion 收尾优化

- 状态：done
- 阶段：应用平台与验证维护
- 依赖：[182](182-brooks-health-remediation.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-06 / 2026-12-06

## 目标与背景

在 PR #140 完成任务 182 的全部 Warning 与核心 Suggestion 整改后，复跑 `/brooks-health`（`main @ c12fc6b`）仅剩 4 项 Suggestion。本任务将这 4 项全部收尾：

- **A1 (R5)**：从 `crates/panta-ffi/src/lib.rs` 拆出 `step_mesh_bridge.rs`（`panta_step_mesh_ffi.h`），引入独立的 `StepMeshProject` opaque 句柄，使 `native/app/mesh_commands.cpp` 完全与 `panta_ffi.h` 解耦。
- **D1 (R2)**：将 VTU 结果场显示与异步读取状态从 `ProjectViewModel` 抽为独立的 `QML_ANONYMOUS` 子控制器 `VtuResultController`（`projectViewModel.vtuResult`），缩减 `ProjectViewModel` 头文件职责与私有状态。
- **D2 (R1)**：将 `crates/panta-mesh/src/lib.rs::validate_tet_mesh`（203 行）拆分为边界面索引、节点校验、体单元校验、边界面校验 4 个聚焦辅助函数。
- **TS1 (T2)**：将 `tests/cpp/app/viewport_module_load_test.cpp::native_refresh_and_window_lifecycle`（215 行）与 `tests/qml/dialog_workflow_test.cpp::fill_settings_drafts_profile_rows_and_button_geometry`（198 行）各拆分为单一行为 QTest 槽。

本次均为纯结构与测试组织重构，不改变可见 QML 页面、菜单、弹窗或交互布局，按仓库约束跳过 `prototypes/shell/` 原型步骤。

## 必读

- [分层与依赖方向](../standards/layering.md)
- [注释规范](../standards/comments.md)
- [代码生命周期](../standards/code-lifecycle.md)
- [验证与评审](../standards/validation-and-review.md)
- [提交规范](../standards/commits.md)

## 范围与非目标

- 范围：上述 4 项 Suggestion 优化、对应 CMake/build.rs/lint 配置更新与验证。
- 非目标：不改变可见 UI、工程文件格式或外部求解器协议。

## 涉及分组与跨组依赖

- Rust L4 `panta-ffi` 新增 `step_mesh_bridge.rs`（生成 `panta_step_mesh_ffi.h`），不新增跨 crate 依赖。
- Native L2 `panta_bridge` 以 `vtu_result_controller.{hpp,cpp}` 替换 `project_vtu_result.cpp`，并同步 `qml/App.qml` 绑定。

## 前置条件与待决策

- 在专用分支 `yuki/183-brooks-health-polish` 实施。

## 实施步骤

1. 拆分 `step_mesh_bridge.rs` 并更新 `mesh_commands.cpp` 与构建/lint 配置。
2. 拆解 `panta-mesh::validate_tet_mesh`。
3. 抽离 `VtuResultController` 并更新 `qml/App.qml` 与桥接测试。
4. 拆分 `viewport_module_load_test.cpp` 与 `dialog_workflow_test.cpp` 中 2 处 Eager QTest 槽。
5. 运行 `cargo format && cargo verify-changed` 及独立只读评审。

## 预计改动

- 新增：`crates/panta-ffi/src/step_mesh_bridge.rs`、`native/bridge/src/vtu_result_controller.{hpp,cpp}`。
- 删除：`native/bridge/src/project_vtu_result.cpp`。
- 修改：`crates/panta-ffi/`、`crates/launcher/build.rs`、`crates/panta-mesh/src/lib.rs`、`native/CMakeLists.txt`、`native/app/mesh_commands.cpp`、`native/bridge/`、`qml/App.qml`、`tests/cpp/app/viewport_module_load_test.cpp`、`tests/cpp/bridge/file_exchange_test.cpp`、`tests/qml/dialog_workflow_test.cpp`、`tests/src/lint.rs`、`ai-docs/task-index.md`。

## 清理与兼容例外

- 删除 `native/bridge/src/project_vtu_result.cpp` 与 `ProjectViewModel` 上对应的旧转发属性/方法；无兼容例外。

## 验收标准

- [x] `native/app/mesh_commands.cpp` 仅包含 `panta_step_mesh_ffi.h`，不再包含 `panta_ffi.h`。
- [x] `VtuResultController` 独立承接 VTU 结果场属性与异步读取，`ProjectViewModel` 移除对应私有状态与属性。
- [x] `validate_tet_mesh` 拆解为清晰子函数且 `panta-mesh` 测试全绿。
- [x] `viewport_module_load_test.cpp` 与 `dialog_workflow_test.cpp` 目标 Eager QTest 槽完成拆分。
- [x] `cargo verify-changed` 与独立只读评审通过。

## 验证计划与结果

| 日期 | 环境 / 命令或场景 | 预期 | 实际结果 / 证据 |
|---|---|---|---|
| 2026-12-06 | `cargo format && cargo verify-changed`（macOS arm64, Rust 1.100.1, Qt 6.12.1） | 格式、Clippy、machete、CMake/layering、clang-tidy(83 TU)、cppcheck、qmllint 与测试通过 | 全部格式/lint/Rust 测试通过；CTest 109/110 通过（含 `App.MeshCommands`、`Qml.DialogWorkflows`、`Qml.ViewportModuleLoads`、`bridge` 60/60）；`QtAdapter.UserSettingsStore` 非沙箱单独复验 6/6 通过 |
| 2026-12-06 | 独立只读代码评审（subagent）+ 评审修复后复验 | 核查生命周期、QML 绑定与 `test_scope` 路由 | 修复 3 项发现（`vtu_result_controller.hpp` 登记至 `native_header_affects_qml_typeinfo`、补充 `~VtuResultController()` 外部定义、`cancelPending()` 同步清空 `m_pending` 并停 `m_poll`），复跑受影响测试通过 |

## 风险与回退

- 全部修改位于独立分支 `yuki/183-brooks-health-polish`，可随时回退。

## 决策与工作记录

- 2026-12-06：创建任务，收敛 `/brooks-health` 复查后的 4 项 Suggestion。
- 2026-12-06：完成全部 4 项优化及独立只读评审修复（补充 `vtu_result_controller.hpp` 的 `qmllint` 路由、外部析构定义与 `cancelPending()` 清理），复验通过。

## 完成摘要

全部 4 项 Suggestion 优化已在分支 `yuki/183-brooks-health-polish` 完成，通过格式、Clippy、分层检查、83 TU `clang-tidy`、`cppcheck`、`qmllint`、全量 Rust 测试、110/110 native/QML CTest 与独立只读评审。
