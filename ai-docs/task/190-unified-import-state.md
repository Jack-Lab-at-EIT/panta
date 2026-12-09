# 190 — 统一文件导入生命周期与网格能力

- 状态：done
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

预览、等待确认、提交、完成、失败、取消和需要恢复使用统一的对外状态。分支的局部进度供状态汇总和诊断使用。进入提交阶段前接受取消时，终止导入并回收临时产物。进入提交阶段后拒绝取消，按磁盘结果交付 `Committed`、`Failed` 或 `RecoveryRequired`。工作区根据已提交资产登记和激活文档。

1. 在 `panta-core` 引入写入型导入 FSM，沿用 `.pa` 记录流程图、Rust 实现 guard 与动作的现有机制。工程会话拥有预览请求、已准备数据和确认事务。用来源标识、请求编号、工程会话及修订核对确认目标。入队拒绝时保留仍有效的预览，已入队请求只能使用同一份快照确认一次。执行失败或取消后重新预览再确认，来源或工程作用域变化时废弃快照。只读资产激活、独立检查入口和现有 CLI 行为继续有效。
2. `panta-file-exchange` 负责格式登记、解码结果、来源快照及格式选项，C++ 适配器负责 OCCT/VTK 解码及异常转换。CXX 传递统一请求和带身份的回执。复用 `ImportInteractionController` 的 `QStateMachine`，由 Qt 管理文件选择、编辑、等待、关闭与失败呈现，以 Rust 回执推进交互。工程已提交而刷新失败时只重新读取工作区快照。沿用现有后台执行边界。
3. 从已提交的资产建立统一的只读能力视图，表达精确几何、源网格拓扑、体网格资格、可用分析网格修订以及绑定到对应资产的导入字段和求解作业。复用当前资产身份及资格规则。格式只参与解码分派及必要的来源约定。Layers 和按网格 Logs 的界面消费由 [189](189-imported-mesh-display-layers.md) 实施。

发布边界发生 I/O 错误时，按 [Rust FSM 存储契约](../modules/fsm.md)区分已发布、确认未发布和结果不确定。仍无法判定时，结束本次请求并交付 `RecoveryRequired`，由显式重开工程核对清单与凭据。

本任务保持当前导入格式、已支持的单元、划分资格和交互布局。UI 迁移由 [189](189-imported-mesh-display-layers.md) 实施，VTKHDF 读写由 [188](188-vtkhdf-fixed-mesh-exchange.md) 实施，索引网格重划分由 [191](191-remesh-imported-mesh.md) 实施。优先从现有资产派生能力，保持工程清单格式。

## 验收标准

- [x] STL、STEP/IGES 和索引数据（含 PVD、并行分块）通过同一工程导入契约完成预览、确认与创建文档。确认只消费与请求、来源及工程作用域一致的预览；快速换选文件、关闭弹窗或工程切换后，旧任务的完成不能替换当前表单或写入错误工程。
- [x] 验证来源内容变化、进入提交阶段前接受取消、进入提交阶段后拒绝取消并取得终态、解码失败与提交失败。失败保留有效的工程、资产和当前显示；成功只提交一次并刷新工作区，投影刷新失败可恢复已提交的结果。并行分块和时序引用继续复核实际来源。
- [x] 在发布边界注入故障，验证未知结果先核对清单或凭据，已发布的事务能恢复展示且只发布一次。未判定前保留可能已被引用的资产，阻止再次写入。
- [x] 队列拒绝后可用未过期预览重试。重复确认不能重复发布。执行失败或取消后必须重新预览；旧请求不能重用。
- [x] PVTU/PVTP 分块与 PVD 帧沿用来源顺序，未引入阶段内并行。单分支失败或取消不发布部分资产，各格式汇合后使用同一提交状态机，文档发布与日志查看独立。
- [x] `.pa` 流程检查与 Rust 转移验证同时通过。Qt 状态机按匹配回执只推进一次，覆盖重复点击、旧请求、窗口关闭或重建，以及提交成功但显示刷新失败。
- [x] Rust 工程集成测试核对精确 STEP 与 IGES 解码载荷的等价能力，以及含来源三角面的 STEP、VTP Tri3、单区域和多区域 VTU、PVD 字段、STL 派生体网格及归档在工程重开后的能力。混合单元和仅显示剖分覆盖源网格分类，原生解码路径另由桌面文件交换测试验证。
- [x] 移除合并后重复的提交入口和已无消费者的格式专属状态。保留仍使用的 CLI 与格式选项。恢复和归档等待沿用现有提示与停止操作，未调整界面布局，跳过 HTML 原型。

## 验证计划与结果

### 第一阶段

Rust 保存已准备载荷并校验请求、来源、工程会话和修订，写入准入拒绝时保留预览。保留桌面无工程预览，确认需已有工程；打开或创建工程会使此前的预览失效。Qt 消费同一套回执，独立检查用的同步 CLI 入口保持原行为。

macOS arm64、Qt 6.12.1 在仓库根目录执行 `cargo test-plan`，CXX、CMake 与工作流变更触发完整范围。`cargo verify-changed` 首轮通过格式、静态检查和 Rust 测试，CTest 通过 131/136 项。修复了无工程预览回归并校正关闭时序用例。最终 `cargo test --locked --offline -p panta-core -p panta-ffi` 通过 278 项，`cargo build --locked --offline` 与 21 项相关 CTest 通过；改动范围的 Clippy、Clang-Tidy 与格式复验通过。单独放开偏好写入后，沙盒受限的 `QtAdapter.UserSettingsStore` 通过。

分领域检查及独立最终评审完成。路径错配返回来源变化诊断并保留预览。失效修订释放已准备载荷，Qt 在已请求关闭时拒绝启动写入。发布复审发现应用退出尚未等待迁移后的原生解码，修复后再次通过 278 项 Rust 测试、11 项相关 CTest、关闭 Bridge 的构建与两项 CTest。FFI 子进程回归确认等待已启动的解码，并在工程服务销毁后保全已准入的写入。独立复核无剩余阻塞发现。

### 第二阶段

复审修复覆盖工程写入冻结、链接工程根下的恢复、归档身份和结果可用性、目录查询开销及跨格式验收证据。Fill 只在写租约内登记新的独占作业目录和发布终态，已准入求解器只写自己的作业目录，冻结期间保留未归档结果。页签切换复用全工程体网格目录并清空旧零件能力，消费者按需请求活动零件能力。当前改动沿用现有布局和诊断入口。

Rust 提供基于已提交资产的零件能力快照。轻量资格与目录查询共用领域判断，拓扑和历史作业查询在后台读取。无零件所有者的独立 STEP 体网格只在绑定到该零件后进入能力快照。发布前在工程包内记录清单身份和候选凭据，错误时先核对磁盘，仍无法判定时通过现有打开工程入口重新核对。恢复使用现有错误呈现和文件入口，未新增布局，无需 HTML 原型。

macOS arm64 仓库根目录的 Rust 定向验证通过 28 项存储和导入测试、3 项能力测试、4 项 PVD 序列测试和 15 项变量文档测试。常规构建和 12 项相关 CTest 通过，覆盖未决恢复提示、重开已发布导入、保存与能力查询并发，以及 VTU、VTP、PVD 和 QML 会话。存储测试覆盖替换报告失败但候选已经发布、旧清单仍生效、读取结果未知、异常路径、损坏凭据、丢弃后台提交或打开结果后重试，以及凭据确认失败后的写入冻结。能力测试覆盖来源拓扑、几何表示、生成修订及无场结果的归档作业归属。

初轮分领域及独立最终评审复核了清单替换、工作区登记与凭据确认的先后顺序。同工程变量写入、CLI 观察和 Rust 单帧目录读取分别通过对应回归。随后复审确认了本节所列修复范围。

`cargo test --locked --offline -p panta-core -p panta-ffi -p panta-cli` 通过 311 项测试。`cargo test-plan` 因 CXX 变更选择完整范围，`cargo verify-changed` 的格式、静态检查和 Rust 测试通过，首轮 CTest 通过 136/139 项。分开目录任务与展示任务的测试提交入口后，包含原失败用例的 7 项定向 CTest 和 3 个受影响 C++ 编译单元的 Clang-Tidy 复验通过。`QtAdapter.UserSettingsStore` 因沙盒限制无法写入随机命名的测试 plist，单独运行并放开对应写入后通过。

本轮复审修复在 macOS arm64、Qt 6.12.1、仓库根目录验证。`cargo format --changed --check`、分层和 native 静态检查通过。写租约的重试分类保持在 Rust 内部，修正后通过 `cargo clippy --locked --offline -p panta-core --all-targets -- -D warnings` 和既有 CLI 错误类型回归。`CARGO_NET_OFFLINE=true cargo test-scope all` 的 Rust 测试与 qmllint 通过，其中 `panta-core` 通过 200 项。CTest 在沙盒内通过 139/140 项，唯一失败项 `QtAdapter.UserSettingsStore` 在放行测试偏好文件后单独通过。

存储故障注入覆盖清单替换结果不可观察、候选目录已被清理和链接工程根。Fill 回归覆盖未决期间禁止登记、归档延后和停止等待。Qt 回归覆盖凭据阻止准入、重开恢复、同工程切换页签复用目录，以及保存或切工程时丢弃旧能力查询。分领域检查及独立最终复核发现的剩余问题均已修复并复验，未留下阻塞项。

Brooks 复审补充工程包内资产目录链接的恢复，以及 FSM 和 README 的回执与打开语义。恢复核对沿用包内路径规则，校验规范化目标、旧清单引用和候选摘要。越界目录与候选文件链接仍拒绝清理。

在 macOS arm64 重跑原对照夹具，普通目录和包内链接目录均正常恢复并清理候选及凭据。新增仓库回归确认越界目录链接、候选文件链接和摘要不匹配均保留目标与凭据。`cargo test --locked --offline -p panta-core -p panta-ffi -p panta-cli`、`cargo clippy --locked --offline -p panta-core --all-targets -- -D warnings`、`cargo format --changed --check`、桌面构建及 4 项相关 CTest 通过。分领域和独立最终评审完成，无剩余发现。

后续 Brooks 复审补充旧清单经路径别名仍引用候选文件时的显式重开测试，按字节核对旧清单、旧资产和凭据，并检查恢复诊断。macOS arm64 上，`cargo test --locked --offline -p panta-core --lib` 通过 202 项，仓库模块定向测试通过 21 项，Clippy 和变更格式检查通过。隔离副本移除旧引用拒删检查后，新增用例按预期失败。分领域检查和独立最终复核通过。

本轮复审修复两个边界。旧 Fill 作业缺少终态记录且来源不可读时，已有求解摘要的历史项保留诊断并禁用播放；已写入但损坏的终态记录同样保留诊断。注册中的空目录和明确要求终态记录的未归档作业继续隐藏。活动零件能力读取与全工程体网格目录使用独立的有界后台队列；旧查询仍在执行时，目录刷新可以完成，过期回执继续丢弃。

在 macOS arm64、Qt 6.12.1 上从仓库根目录运行 `cargo test --locked --offline -p panta-core -p panta-ffi -p panta-cli`，320 项通过。桌面构建及 14 项定向 CTest 通过，覆盖 Fill 历史、切换工程时的目录刷新、按需能力读取和过期回执丢弃。新目录隔离用例重复 5 次通过。Clippy、`cargo format --changed --check` 和 `cargo lint native --changed --check` 通过。

分领域检查和独立终审通过。终审确认旧作业缺少摘要时应保留原有诊断，已将缺文件诊断收拢到共享归档读取并补充回归。修复后重跑 320 项 Rust 测试、桌面构建及 Fill 归档重开和导出用例，均通过。

取消裁决移到持久恢复凭据发布前。写入阶段可准备候选清单和凭据内容。取消先获受理时，旧清单与旧资产继续有效，本次导入不会发布恢复凭据。提交先获准时，服务继续接收已发布、确认未发布或需要恢复的终态。

存储与导入、Fill 与资产能力、桌面与跨语言接口分别完成只读审查。新增取消门槛回归在旧顺序下失败，调整后通过。晚取消回归核对门槛前无凭据、成功发布后凭据等待工作区确认，以及回执只能消费一次。

Fill 与资产能力分块发现两个待修边界，并在隔离副本复现。非空但损坏的体网格旁置文件仍被标记为可用，实际读取失败。旧 Fill 作业的来源和终态摘要可验证时，移除终场文件会让能力视图丢失作业与网格修订的关联，历史列表仍保留诊断。独立终审确认这两项，取消修复未发现回归。

macOS arm64、Qt 6.12.1 在仓库根目录执行 `CARGO_NET_OFFLINE=true cargo verify-changed`。格式、静态检查、Rust 套件（其中 `panta-core` 203 项）和 qmllint 通过。沙盒内 CTest 通过 140/141 项。唯一失败项 `QtAdapter.UserSettingsStore` 的测试偏好文件写入受限，放开写入后单独重跑通过。

本轮补齐能力投影的两个契约。分析网格与归档作业共用已提交体网格读取校验，缺失或损坏的文件标为不可用并保留已知资产身份。一次能力查询按资产 ID 复用校验结论。旧 Fill 作业使用可验证的来源和终态摘要确定归属，缺失结果帧时保留作业关联和历史诊断。

两条新增回归在修改前的隔离副本分别复现了错误的可用标记和缺失的作业归属。修复后，macOS arm64、Qt 6.12.1 仓库根目录的 `cargo test --locked --offline -p panta-core -p panta-ffi -p panta-cli` 通过 323 项，桌面构建及 14 项导入恢复、目录和 Fill 定向 CTest 通过。Clippy、分层、变更格式及 diff 检查通过。导入来源与分析别名可以共用同一文件，两者分别校验；同一分析资产在快照中只完整读取一次。体网格可用性、Fill 历史及测试与文档三个分块复审通过，完整差异的独立终审未发现剩余问题。

## 风险、清理与回退

合并路径时保留会话标识与工程修订限制、快照所有权、大文件读写边界、取消到原子提交之间的顺序。优先复用当前的清单和资产结构，避免工程迁移。旧 Fill 归档兼容沿用 [148](148-retire-fill-summary-only-history.md) 的移除条件。

## 决策与工作记录

- 2026-12-08：从现有导入实现追踪预览、提交和显示边界，登记状态归并。Task 189 的 QML 迁移随后消费这一契约。
- 2026-12-09：工程导入使用 `import-part.pa` 的转移表。统一请求预览、确认与取消。Rust 在写入准入失败时恢复预览，并在成功提交后发布文档。分领域评审补上跨线程旧回执、提交门槛和 Qt 准入前关闭的确定性回归。
- 2026-12-09：发布前复审补齐原生解码迁移后的宿主退出边界。退出先销毁 QML 引擎并取消预览，再等待仍在运行的解码和已接受的工程写入；关闭单个弹窗不等待解码。
- 2026-12-09：落地已提交资产能力和未决发布恢复。后台读取在打开前后核对恢复凭据，服务在普通提交或恢复打开登记文档后确认凭据。文件级保证沿用工程存储规则。

## 完成摘要

桌面导入共享预览、确认和提交回执。已提交资产提供统一能力，未决清单发布通过显式重开工程恢复。Layers 的交互迁移、VTKHDF 读写与重新划分沿用各自任务。
