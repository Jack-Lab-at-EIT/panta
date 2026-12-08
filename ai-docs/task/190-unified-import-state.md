# 190 — 统一文件导入生命周期与网格能力

- 状态：in-progress
- 阶段：CAE 数据交换
- 依赖：[073](073-fsm-dsl-and-import-state-machine.md)、[074](074-qt-interaction-state-machine.md)、[117](117-rust-project-document-workspace.md)、[172](172-mesh-analysis-type.md)、[177](177-mesh-display-bridge-boundaries.md)、[178](178-polymorphic-file-exchange.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-08 / 2026-12-09

## 目标与实施前状态

让所有格式使用同一份工程导入生命周期，并让 Mesh Tool、结果视图和 Layers 从已发布的资产读取能力。现有 `ImportFormat`、Qt 导入弹窗状态机和 `commit_surface_import` 已统一格式登记、交互流程及最终工程提交。剩余的分支集中在两个边界。

1. **预览与确认的所有权。** STL 预览和待确认数据由 Rust `ProjectService` 持有；其余格式走 ViewModel 的线程池、future、取消句柄和预览对象，通过 Rust `NativeImportScope` 绑定工程会话与修订。确认分别走 `begin_stl_import` 和 `begin_native_import`，两者共用提交与完成通道。纯 Rust 解析的 Legacy VTK 也走第二条路，分界来自历史入口。变更工程或来源时，两个请求入口各自负责何时判过期，新增格式须选择一条生命周期。见 [STL 预览](../../crates/panta-core/src/project/preview.rs)、[预览作用域](../../crates/panta-core/src/project/native_import.rs)、[ViewModel 导入](../../native/bridge/src/project_import.cpp)和[原子提交](../../crates/panta-core/src/project/import.rs)。
2. **导入完成后的资产语义。** `mesh_source` 从格式、资产类别、`mesh_type` 字符串与体网格来源判断能否生成或复用。对于合格的 STEP 和单一区域 Tet4，`mesh_type` 都可写成 `solid-3d`，分别表示可生成体网格和复用已有网格。VTK 视口同时有零件表面、体网格预览和结果场几何。Layers 需要知道正在显示的资产及其拓扑，单靠导入格式或 `mesh_type` 无法决定是否显示边线。见[分析网格资格](../../crates/panta-core/src/project/analysis_mesh_type.rs)、[索引网格发布](../../crates/panta-core/src/project/indexed_import.rs)和[视口快照选择](../../native/bridge/src/project_view_model.cpp)。

## 必读

[文件交换](../architecture/file-exchange.md)、[零件工作区 UI/UX 设计](../architecture/imported-model-workspace.md)、[网格与结果资产格式](../architecture/mesh-file-format.md)、[应用命令层](../architecture/command-layer.md)、[Rust FSM](../modules/fsm.md)、[Qt 交互状态机](../modules/qt-interaction-state-machines.md)、[分层](../standards/layering.md)、[注释](../standards/comments.md)、[文档](../standards/documentation.md)、[验证与评审](../standards/validation-and-review.md)、[仓库文件](../standards/repository-hygiene.md)、[提交](../standards/commits.md)。

## 范围与实施顺序

每次导入的主流程按顺序推进。分叉限定在同一阶段，格式分派为每个来源选择对应解码器。PVTU/PVTP 的分块或 PVD 的帧等独立工作可在既有资源限制内并行，按原始顺序汇总。汇合、整体校验和工程发布仍串行。

```mermaid
flowchart LR
    A[选择来源并建立快照] --> B{按格式解码与预检}
    B --> C[STL 表面网格]
    B --> D[STEP 或 IGES 几何]
    B --> E[索引网格与结果]
    C --> F[汇合为同一预览状态]
    D --> F
    E --> F
    F --> G[用户确认并复核来源及工程]
    G --> H[按载荷准备资产并整体校验]
    H --> I[一次提交并发布工程文档]
```

预览、等待确认、提交、完成、失败和取消使用统一的对外状态。分支的局部进度只供状态汇总和诊断使用。任一必要分支失败或在进入不可取消的提交阶段前接受取消时，终止该次导入并回收临时产物。进入提交阶段后，拒绝取消并交付最终成功或失败。只有所有必要输出通过校验并提交后，工作区才接收完整文档和资产能力。Logs 可展示诊断，文档的激活和显示根据已提交资产推进。

1. 在 `panta-core` 引入写入型导入 FSM，沿用 `.pa` 记录流程图、Rust 实现 guard 与动作的现有机制。工程会话拥有预览请求、已准备数据和确认事务。用来源标识、请求编号、工程会话及修订核对确认目标。入队拒绝时保留仍有效的预览，已入队请求只能使用同一份快照确认一次。执行失败或取消后重新预览再确认，来源或工程作用域变化时废弃快照。只读资产激活、独立检查入口和现有 CLI 行为继续有效。
2. `panta-file-exchange` 负责格式登记、解码结果、来源快照及格式选项，C++ 适配器负责 OCCT/VTK 解码及异常转换。CXX 传递统一请求和带身份的回执。复用 `ImportInteractionController` 的 `QStateMachine`，由 Qt 管理文件选择、编辑、等待、关闭与失败呈现，以 Rust 回执推进交互。工程已提交而刷新失败时只重新读取工作区快照。沿用现有后台执行边界。
3. 从已提交的资产建立统一的只读能力视图，表达精确几何、源网格拓扑、体网格资格、可用分析网格修订及各网格所绑定的导入结果和求解作业。复用当前资产身份及资格规则，在读取现有工程时导出一致的能力。格式只参与解码分派及必要的来源约定。Layers 和各网格的 Logs 消费已发布的文档与资产快照。

发布边界发生 I/O 错误时，先按 [Rust FSM 存储契约](../modules/fsm.md)区分已发布、确认未发布和结果不确定。核对期间保持提交中并冻结同工程写入、重试与候选资产清理。仍无法判定时，通过明确的恢复入口核对清单及提交凭据后再决定终态。

本任务保持当前导入格式、已支持的单元、划分资格和交互布局。UI 迁移由 [189](189-imported-mesh-display-layers.md) 实施，VTKHDF 读写由 [188](188-vtkhdf-fixed-mesh-exchange.md) 实施，索引网格重划分由 [191](191-remesh-imported-mesh.md) 实施。优先从现有资产派生能力，保持工程清单格式。

## 验收标准

- [x] STL、STEP/IGES 和索引数据（含 PVD、并行分块）通过同一工程导入契约完成预览、确认与创建文档。确认只消费与请求、来源及工程作用域一致的预览；快速换选文件、关闭弹窗或工程切换后，旧任务的完成不能替换当前表单或写入错误工程。
- [x] 验证来源内容变化、进入提交阶段前接受取消、进入提交阶段后拒绝取消并取得终态、解码失败与提交失败。失败保留有效的工程、资产和当前显示；成功只提交一次并刷新工作区，投影刷新失败可恢复已提交的结果。并行分块和时序引用继续复核实际来源。
- [ ] 在发布边界注入故障，验证未知结果先核对清单或凭据，已发布的事务能恢复展示且只发布一次。未判定前保留可能已被引用的资产，阻止再次写入。
- [x] 队列拒绝后可用未过期预览重试。重复确认不能重复发布。执行失败或取消后必须重新预览；旧请求不能重用。
- [ ] 如阶段内部采用并行，测试分支完成顺序与来源顺序不同时的确定性、单分支失败和取消。只有汇合及整体校验成功才发布完整快照。各格式的成功、失败和取消走相同状态序列，文档发布与日志查看独立。
- [x] `.pa` 流程检查与 Rust 转移验证同时通过。Qt 状态机按匹配回执只推进一次，覆盖重复点击、旧请求、窗口关闭或重建，以及提交成功但显示刷新失败。
- [ ] 新建与重开工程时，对 STL 源三角面、纯 CAD、带来源三角网格的 CAD、Tri3、单区域及多区域 Tet4、固定网格结果和已生成体网格返回相符的能力。跨格式等价资产给消费者相同的能力，体网格生成、复用及显示资格各自可判定。
- [x] 移除合并后重复的提交入口和已无消费者的格式专属状态。保留仍使用的 CLI 与格式选项。纯状态及接口调整不改可见布局或交互，跳过 HTML 原型。

## 验证计划与结果

本次先实施统一预览与确认。Rust 保存已准备载荷并校验请求、来源、工程会话和修订，写入准入拒绝时保留预览。保留桌面无工程预览，确认需已有工程；打开或创建工程会使此前的预览失效。Qt 消费同一套回执，独立检查用的同步 CLI 入口保持原行为。当前工程格式、显示布局和网格资格保持既有口径，无需 HTML 原型。

macOS arm64、Qt 6.12.1 在仓库根目录执行 `cargo test-plan`，CXX、CMake 与工作流变更触发完整范围。`cargo verify-changed` 首轮通过格式、静态检查和 Rust 测试，CTest 通过 131/136 项。修复了无工程预览回归并校正关闭时序用例。最终 `cargo test --locked --offline -p panta-core -p panta-ffi` 通过 278 项，`cargo build --locked --offline` 与 21 项相关 CTest 通过；改动范围的 Clippy、Clang-Tidy 与格式复验通过。单独放开偏好写入后，沙盒受限的 `QtAdapter.UserSettingsStore` 通过。

分领域检查及独立最终评审完成。路径错配返回来源变化诊断并保留预览。失效修订释放已准备载荷，Qt 在已请求关闭时拒绝启动写入。发布复审发现应用退出尚未等待迁移后的原生解码，修复后再次通过 278 项 Rust 测试、11 项相关 CTest、关闭 Bridge 的构建与两项 CTest。FFI 子进程回归确认等待已启动的解码，并在工程服务销毁后保全已准入的写入。独立复核无剩余阻塞发现。资产能力视图及无法确定是否发布时的持久化恢复仍属后续阶段。

## 风险、清理与回退

合并路径时保留会话标识与工程修订限制、快照所有权、大文件读写边界、取消到原子提交之间的顺序。优先复用当前的清单和资产结构，避免工程迁移。无兼容例外。

## 决策与工作记录

- 2026-12-08：从现有导入实现追踪预览、提交和显示边界，登记状态归并。Task 189 的 QML 迁移随后消费这一契约。
- 2026-12-09：工程导入使用 `import-part.pa` 的转移表。统一请求预览、确认与取消。Rust 在写入准入失败时恢复预览，并在成功提交后发布文档。分领域评审补上跨线程旧回执、提交门槛和 Qt 准入前关闭的确定性回归。
- 2026-12-09：发布前复审补齐原生解码迁移后的宿主退出边界。退出先销毁 QML 引擎并取消预览，再等待仍在运行的解码和已接受的工程写入；关闭单个弹窗不等待解码。

## 完成摘要

已收拢桌面导入预览与确认。资产能力视图、发布结果无法确定时的恢复入口以及对应端到端验收仍待实施。
