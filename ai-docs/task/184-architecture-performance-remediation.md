# 184 — 架构、结构与性能全面优化

- 状态：done
- 阶段：应用平台与验证维护
- 依赖：[183](183-brooks-health-polish.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-06 / 2026-12-07

## 目标与背景

针对 `main @ 06fd02e` 的 `/brooks-health`（聚焦架构、结构与性能）诊断结果，系统性整改全部 9 项发现（6 Warning + 3 Suggestion）：

- **A1 (R2)**：引入窄接口 `ProjectSessionHost`（`native/bridge/src/project_session_host.hpp`），移除 `ProjectViewModel` 上的 `friend class VtuResultController`，使 `VtuResultController` 不再包含 `project_view_model.hpp` 或直访父类私有成员。
- **A2 (R5)**：将 Fill 结果的 VTU 文件读取与表面提取从 `native/visualization/src/vtk/result_surface.cpp` 迁至 `native/vtk-io`（`panta::vtk_io::{read_result_surface, validate_result_surface}`），移除 `panta_visualization` 对 `VTK::IOXML` 与 `VTK::FiltersGeometry` 的依赖，并将色标接口收敛至 `result_colormap.hpp`。
- **A3 (R2)**：在 `native/bridge/CMakeLists.txt` 中将手写 FFI 支持头目录 `crates/panta-ffi/include`（`panta/ffi.hpp`）由 `PUBLIC` 收窄为 `PRIVATE`；`${PANTA_FFI_INCLUDE_DIR}` 因 `project_view_model.hpp` 公共头使用 `rust::Box<...>` 需保留 `PUBLIC` 以提供 `<rust/cxx.h>`。
- **D1 (R4)**：为 `SurfaceMeshGeometry` 引入稳定拓扑 `geometry_id` 消除 GUI 线程 `VtkViewport::same_surface_geometry()` 的 `O(V + T)` 逐元素比较；在 `native/vtk-io/src/result_surface.cpp` 改为流式 `SetFileName` 消除整文件双拷贝，并缓存脱离 VTK 对象生命周期的不可变 `ExtractedFrameSurface`（多线程只读安全且无 VTK 静态析构顺序风险），使同帧切换 Pressure/Temperature/Fraction 直接复用提取表面与 `geometry_id`。
- **D2 (R4)**：将 `IndexedMesh::tetrahedron_boundary()` 由双重 `BTreeMap` 改为单次预分配 `HashMap`（无显式边界时对少量外表面按 `[u32; 3]` 排序保持确定性顺序）；为 `encode_payload` 中的 Zstd `Encoder` 增加 64 KiB `BufWriter` 批量写入；将 `VtuDisplayCache::projection()` 的磁盘 I/O 与投影计算移出 `Mutex` 临界区。
- **D3 (R1)**：从 `vtk_viewport.cpp` 抽离浇口标记/拾取组件 `ViewportGateOverlay`，从 `fill_controller.cpp` 抽离纯值日志格式化模块 `fill_log_formatter`，并将 `crates/panta-core/src/solver/fill_run.rs` 拆分为 `fill_run/plan.rs`、`fill_run/history.rs` 与 `fill_run.rs`。
- **T1 (T2)**：将 `tests/cpp/bridge/fill_controller_test.cpp` 中 534 行的 Eager Test 拆分为 4 个聚焦独立场景用例，复用 `FillWorkspaceFixture`。
- **T2 (T4)**：将 `VtkViewport` 中的 `fail_webgpu_device` 布尔开关替换为可注入的 `adapter_probe` 回调 seam，消除生产路径硬编码 `wgpu::BackendType::OpenGL` 的测试分支。
- **T3 (T5)**：在 `tests/performance/cpu/mesh_performance.rs` 补充 4 万四面体网格的 `indexed_tet_boundary_and_encode_cost`（`#[test] #[ignore]` 微基准）。

本次均为纯架构、性能、结构与测试重构，不改变可见 QML 页面、菜单、弹窗或交互布局，按仓库约束跳过 `prototypes/shell/` 原型步骤。

## 必读

- [分层与依赖方向](../standards/layering.md)
- [重库适配边界](../architecture/native-domain-boundaries.md)
- [注释规范](../standards/comments.md)
- [代码生命周期](../standards/code-lifecycle.md)
- [验证与评审](../standards/validation-and-review.md)

## 范围与非目标

- 范围：上述 9 项优化、对应 CMake/test_scope 更新、微基准补充与完整验证。
- Nightly 复验：修复 Windows Fill 历史用例中的求解夹具 stderr 输出与作业目录比较，保留已有诊断、导出和恢复断言。
- 非目标：不改变可见 UI、工程持久化格式或外部求解器协议。

## 涉及分组与跨组依赖

- Rust：`panta-mesh`（边界提取与编码缓冲）、`panta-core`（VTU 缓存锁粒度与 `fill_run` 子模块拆分）。
- Native：`panta_vtk_io`（承接 `result_surface` 并新增 `VTK::FiltersGeometry`）、`panta_visualization`（移除 `VTK::IOXML`/`VTK::FiltersGeometry`，新增 `geometry_id`、`ViewportGateOverlay`、`adapter_probe` seam）、`panta_bridge`（`ProjectSessionHost`、`fill_log_formatter`、收窄 `panta/ffi.hpp` 私有可见性）。
- Tests：`fill_controller_test.cpp`、`primitive_scene_test.cpp`、`mesh_performance.rs`、`tests/src/test_scope.rs`（`vtk-io` 标签补充下游 `visualization`）。

## 验收标准

- [x] `IndexedMesh::tetrahedron_boundary()` 消除双重 `BTreeMap`，`encode_payload` 使用 64 KiB `BufWriter`，`VtuDisplayCache::projection()` 不持锁执行 I/O 与投影。
- [x] `result_surface` 迁至 `native/vtk-io`，缓存不可变 `ExtractedFrameSurface`，`VtkViewport::same_surface_geometry()` 通过 `geometry_id` 实现 `O(1)` 判定。
- [x] `ProjectViewModel` 通过 `ProjectSessionHost` 移除友元直访；`panta_bridge` 收窄 `crates/panta-ffi/include` 为 `PRIVATE`。
- [x] `ViewportGateOverlay`、`fill_log_formatter` 与 `fill_run/{plan,history}.rs` 拆分完成。
- [x] `fill_controller_test.cpp` 534 行 Eager Test 拆分为 4 个聚焦用例，`VtkViewport` 改用 `adapter_probe` seam，新增 `indexed_tet_boundary_and_encode_cost` 微基准。
- [x] `cargo format && cargo verify-changed`、非沙箱 `QtAdapter.UserSettingsStore` 复验及独立只读评审通过。
- [x] Windows workspace 和 ASan 均通过 Fill 历史回归，覆盖求解诊断、归档目录查找和缺失终态。

## 验证计划与结果

| 日期 | 环境 / 命令或场景 | 预期 | 实际结果 / 证据 |
|---|---|---|---|
| 2026-12-06 | `cargo format && cargo verify-changed`（macOS arm64, Rust 1.100.1, Qt 6.12.1） | 格式、Clippy、分层检查、85 TU `clang-tidy`、`cppcheck`、`qmllint` 及受影响测试通过 | 格式、Clippy、Cargo/CMake 分层、85 TU `clang-tidy`、`cppcheck`、`qmllint` 及全量受影响 Rust 测试通过；CTest 95/96 通过（含 `bridge` 63/63、`visualization` 5/5、`vtk-io` 3/3、`qml` 15/15） |
| 2026-12-06 | `./target/native/debug/qt-adapter/panta_qt_adapter_user_settings_store_test`（非沙箱单独复验） | 6/6 通过 | 6/6 通过（91ms） |
| 2026-12-06 | `cargo test -p panta-file-exchange --release --test mesh_performance indexed_tet_boundary_and_encode_cost -- --ignored --nocapture` | 新微基准通过并输出耗时 | 通过：`tetrahedra=40000 boundary_triangles=4800 encoded_bytes=216883 surface_projection_p50_ms=2.529 encode_p50_ms=2.293` |
| 2026-12-06 | 独立只读代码评审（subagent）+ 评审修复后复验 | 核查线程安全、绕序、头文件自包含与文档一致性 | 采纳全部 4 项发现并修复（`result_surface.cpp` 改为缓存纯 C++ 不可变 `ExtractedFrameSurface` 消除 `vtkCellArray::InitTraversal` 并发竞争与 VTK 静态析构风险、修正基准中心四面体绕序、补充 `fill_log_formatter.hpp` 的 `<cstdint>`、同步任务文档 A3/T3 描述），复验通过 |
| 2026-12-07 | macOS arm64，`cargo test-plan`、`cargo verify-changed`、`git diff HEAD --check` | 验证 Windows Nightly 修复的受影响范围 | 选择 app、bridge、qml 标签。格式、两处 C++ 翻译单元的 LLVM 检查、适用 lint 和 71/71 项 CTest 通过 |
| 2026-12-07 | macOS arm64，`QT_LOGGING_RULES='*.warning=false'` 下定向运行 Fill 历史 CTest | 关闭 Qt warning 后仍能捕获夹具诊断 | 修复前 4 个诊断断言失败（包含归档恢复），修复后 1/1 项通过 |
| 2026-12-07 | 独立只读评审 | 核对诊断输出、归档路径比较、原断言覆盖与 Miri 范围 | 无需修正 |
| 2026-12-07 | [PR #143 首轮 CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47730883072) 与 [Windows 专项 Nightly](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47730887036)，提交 `c1ad939` | 复验 Ubuntu 质量门禁及原失败的 Windows 普通与 ASan 测试 | Ubuntu 构建、受影响测试、格式和 C++ lint 均通过。Windows workspace CTest 110/110，ASan 99/99，两个作业均包含并通过 Fill 历史回归 |

## 决策与工作记录

- 2026-12-06：创建分支 `yuki/184-architecture-performance-remediation` 与任务记录，完成全部 9 项优化。
- 2026-12-06：完成独立只读评审及全部评审问题修复，复跑 `cargo format && cargo verify-changed` 验证通过。
- 2026-12-07：[Nightly `47721803245`](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47721803245) 的 Windows workspace 与 ASan 各有 1 个 CTest 失败，均为 `FillExportsAndRestoresArchivedHistoryAcrossMeshRevisions`。修复范围为 C++ 测试夹具和断言，沿用本任务跳过原型的判断。
- 求解适配器捕获子进程的 stderr，Windows runner 无控制台时 Qt 可能将 `qWarning` 发给调试器。夹具直接写 stderr，归档查找统一 Qt 与 Rust 路径的分隔符后再比较完整路径。[Qt 日志实现](https://codebrowser.dev/qt6/qtbase/src/corelib/global/qlogging.cpp.html#1958)
- [12 月 6 日手动 Miri](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47640722474/job/146054261944) 的 `full` 有 251 项通过、26 项忽略。[12 月 7 日定时 Miri](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/47721803245/job/146310918696) 的 `focused` 有 12 项通过，覆盖基础库与 core 的执行器、变量文件 I/O、项目作用域取消。上海时间周日及默认手动运行使用完整范围，周一至周六的定时运行使用聚焦范围。
