# 182 — Brooks-Health 架构、技术债与测试质量整改

- 状态：done
- 阶段：应用平台与验证维护
- 依赖：[119](119-rust-cmake-layering-lint.md)、[120](120-pr-affected-test-selection.md)、[158](158-health-remediation.md)、[178](178-polymorphic-file-exchange.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-06 / 2026-12-06

## 目标与背景

根据 `main @ aef1dec` 的 `/brooks-health` 全量健康仪表盘诊断结果，本次集中整改全部 7 项扣分发现（6 项 Warning、1 项 Suggestion）及 1 项配套测试观察：

- **A1 (R5)**：`native/visualization/src/vtk/vtu_import.cpp` 将无头 VTU XML 读写放在依赖 `Qt6::Quick` / `VTK::RenderingWebGPU` 的 `panta_visualization` 中；提取为独立无头目标 `panta_vtk_io`（仅链接 `VTK::IOXML` / `VTK::IOXMLParser`），移除 `panta_visualization` 的 `vtu_import.cpp` 与 `VTK::IOXMLParser` 依赖（`VTK::IOXML` 仍由 `result_surface.cpp` 消费），并补充 `tests/cpp/vtk-io/vtu_import_test.cpp`（覆盖 `read_vtu` 与 `write_fill_vtu`）。
- **A2 (R5)**：`crates/panta-ffi/src/lib.rs` 的单一 `#[cxx::bridge]` 聚合 36 个结构体与 121 个函数到 `panta_ffi.h`；沿用 `platform_bridge.rs` 模式拆分 `mesh_bridge.rs`（`panta_mesh_ffi.h`）、`export_bridge.rs`（`panta_export_ffi.h`）、`fill_bridge.rs`（`panta_fill_ffi.h`），各 native 模块仅包含所需桥接头。
- **D1 (R2)**：`native/bridge/src/project_view_model.cpp`（1,611 行）按领域职责拆分为 `project_view_model.cpp`、`project_import.cpp`、`project_plan_settings.cpp`、`project_vtu_result.cpp`、`project_workspace.cpp` 与共享池头 `project_view_model_pools.hpp`（与既有 `project_volume_mesh.cpp` 一致），保持既有 QML 接口不变。
- **D2 (R1)**：`crates/panta-dsl-core/src/{parser.rs,fsm/mod.rs,evaluation.rs}` 存在 210–442 行、7–8 层缩进的长函数；抽取状态结构体（`ParserState`、`FsmParser`）与按阶段/规则分派的辅助方法降低认知负荷。
- **D3 (R3)**：`native/bridge/src/` 多处匿名命名空间重复实现 Rust/Qt UTF-8 字符串转换；收敛至共享私有头 `native/bridge/src/ffi_string_convert.hpp`。
- **TS1 (T2)**：`tests/cpp/app/shell_module_load_test.cpp` 中 348 行的 `loads_shell_module` 与 244 行的 `settings_pages_register_and_dialog_actions_work` 拆分为 6 个单一行为 QTest 槽，并补充清晰语义的 `QVERIFY2` 失败说明。
- **TS2 (T1)**：将 `tests/cpp/bridge/project_view_model_test.cpp`（3,019 行）中的 STEP/VTU/FileExport 测试与 FillController 测试拆出到 `tests/cpp/bridge/file_exchange_test.cpp`、`tests/cpp/bridge/fill_controller_test.cpp` 及共享辅助 `tests/cpp/bridge/bridge_test_helpers.hpp`。

本次全部为结构、边界与测试组织重构，不改变可见 QML 页面、菜单、弹窗或交互布局，按仓库约束跳过 `prototypes/shell/` 原型步骤。

## 必读

- [分层与依赖方向](../standards/layering.md)
- [注释规范](../standards/comments.md)
- [仓库文件规范](../standards/repository-hygiene.md)
- [代码生命周期](../standards/code-lifecycle.md)
- [测试规范](../standards/testing.md)
- [验证与评审](../standards/validation-and-review.md)
- [提交规范](../standards/commits.md)

## 范围与非目标

- 范围：上述 A1、A2、D1、D2、D3、TS1、TS2 整改，配套更新 `native/cmake/layering.cmake`、`native/cmake/tests/layering/CMakeLists.txt`、`tests/src/test_scope.rs`、`ai-docs/standards/layering.md` 及对应测试。
- 非目标：不改变产品可见 UI、工程文件格式或外部 MoldSolver 协议；不重写 `fill_run.rs`、`theme_schema.rs` 或 `vtk_viewport.cpp` 等未计入本次扣分的模块。

## 涉及分组与跨组依赖

- Native L1 新增无头目标 `panta_vtk_io`（别名 `panta::vtk_io`，仅链接 `VTK::IOXML` / `VTK::IOXMLParser`），`panta_bridge` 改由 `panta::vtk_io` 消费 VTU 读写；`panta_visualization` 移除 `vtu_import.cpp` 与 `VTK::IOXMLParser` 依赖。
- Rust L4 `panta-ffi` 按领域拆出独立 CXX 桥接头（`panta_mesh_ffi.h`、`panta_export_ffi.h`、`panta_fill_ffi.h`），不新增跨 crate 依赖。
- 同步更新 `native/cmake/layering.cmake`、`tests/src/test_scope.rs` 与 `ai-docs/standards/layering.md`。

## 前置条件与待决策

- 在专用分支 `yuki/182-brooks-health-remediation` 实施。
- 所有改动均保持现有 QML 属性名与行为不变，不保留死代码或冗余兼容层。

## 实施步骤

1. 提取 `native/vtk-io`（`panta_vtk_io`），移除 `panta_visualization` 的 VTU 文件交换职责并补齐 `vtu_import_test.cpp`。
2. 拆分 `crates/panta-ffi` CXX 桥接头并更新 native 消费端、`build.rs`、`crates/launcher/build.rs` 与 `tests/src/lint.rs`。
3. 提取 `native/bridge/src/ffi_string_convert.hpp` 并按领域拆分 `project_view_model.cpp`。
4. 重构 `crates/panta-dsl-core` 长函数与深层嵌套。
5. 拆分 `shell_module_load_test.cpp` 的 Eager QTest 槽与 `project_view_model_test.cpp` 的 Fill/FileExchange 测试。
6. 更新 `tests/src/test_scope.rs`、分层检查与文档，执行全套验证并完成独立评审与修复。

## 预计改动

- 新增：`native/vtk-io/`、`tests/cpp/vtk-io/vtu_import_test.cpp`、`crates/panta-ffi/src/{mesh_bridge,export_bridge,fill_bridge}.rs`、`native/bridge/src/{ffi_string_convert,project_view_model_pools}.hpp`、`native/bridge/src/project_{import,plan_settings,vtu_result,workspace}.cpp`、`tests/cpp/bridge/{bridge_test_helpers.hpp,file_exchange_test.cpp,fill_controller_test.cpp}`。
- 修改：`native/CMakeLists.txt`、`native/visualization/CMakeLists.txt`、`native/bridge/`、`native/mesh/`、`native/app/`、`native/cmake/`、`crates/panta-ffi/`、`crates/launcher/build.rs`、`crates/panta-dsl-core/`、`tests/src/{lint.rs,test_scope.rs,test_scope/tests.rs}`、`tests/cpp/app/shell_module_load_test.cpp`、`tests/cpp/ffi/boundary_test.cpp`、`ai-docs/standards/layering.md`、`ai-docs/task-index.md`。

## 清理与兼容例外

- 删除 `native/visualization/src/vtk/vtu_import.cpp`、`native/visualization/include/panta/visualization/vtu_import.hpp` 以及桥接文件中重复的 `from_rust` / `fromRustString` 实现。
- 无兼容例外。

## 验收标准

- [x] `panta_visualization` 不再包含 `vtu_import` 或链接 `VTK::IOXMLParser`；`panta_vtk_io` 独立通过原生测试（含 `read_vtu` 与 `write_fill_vtu`）。
- [x] `panta-ffi` 拆出独立 CXX 桥接头，`native/mesh/src/mesh_ir.cpp`、`native/app/file_export_commands.cpp` 与 `native/bridge/src/fill_controller.cpp` 仅包含各自所需桥接头。
- [x] `project_view_model.cpp` 按领域完成拆分，桥接字符串转换收敛至 `ffi_string_convert.hpp`。
- [x] `panta-dsl-core` 目标长函数完成结构化拆分且全部测试通过。
- [x] `shell_module_load_test.cpp` Eager QTest 槽与 `project_view_model_test.cpp` 完成拆分。
- [x] 格式、分层、lint、全量受影响测试与独立代码评审全部通过。

## 验证计划与结果

| 日期 | 环境 / 命令或场景 | 预期 | 实际结果 / 证据 |
|---|---|---|---|
| 2026-12-06 | `cargo format && cargo verify-changed`（macOS arm64, Rust 1.100.1, Qt 6.12.1） | 格式、Clippy、machete、CMake/layering、clang-tidy(83 TU)、cppcheck、qmllint 与测试通过 | 全部格式/lint/Rust 测试通过；CTest 109/110 通过（含 `vtk-io` 3/3、`bridge` 60/60、`Qml.ShellModuleLoads`）；唯一失败项 `QtAdapter.UserSettingsStore` 系沙箱禁止写入 `~/Library/Preferences` |
| 2026-12-06 | `target/native/debug/qt-adapter/panta_qt_adapter_user_settings_store_test`（非沙箱） | `UserSettingsStoreTest` 6/6 通过 | 6 passed, 0 failed (81ms) |
| 2026-12-06 | 独立只读代码评审（subagent）+ 评审修复后复验 | 无生产回归；修复评审指出的 `private slots:` 静态辅助函数位置、机械 `QVERIFY2` 复述与任务文档范围描述 | 3 项发现全部修复，复跑受影响测试与格式/lint 门禁通过 |

## 风险与回退

- CMake 分层检查与 `tests/src/test_scope.rs` 强校验 native target 与路径归属；已同步更新全部清单并添加 `vtk_io_changes_select_vtk_io_and_downstream_native_labels` 回归测试。
- 全部修改位于独立分支 `yuki/182-brooks-health-remediation`，可随时按文件或分支回退。

## 决策与工作记录

- 2026-12-06：创建任务，基于 `main @ aef1dec` 的 `/brooks-health` 结果启动全量整改。
- 2026-12-06：完成 A1/A2/D1/D2/D3/TS1/TS2 整改；独立只读评审发现 3 项改进点（`shell_module_load_test.cpp` 中静态辅助函数移至 `private:`、清理机械 `QVERIFY2` 回声、对齐任务文档范围描述），均已修复并复验通过。

## 完成摘要

全部 7 项 `/brooks-health` 发现及配套 `vtu_import` 测试观察均已在分支 `yuki/182-brooks-health-remediation` 完成整改，并通过格式、Clippy、CMake/Rust 分层、83 TU `clang-tidy`、`cppcheck`、`qmllint`、全量 Rust 测试、110/110 native/QML CTest 与独立只读评审。无未解决阻塞或后续兼容债。
