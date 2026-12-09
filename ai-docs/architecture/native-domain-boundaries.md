# 重库适配与 Rust 领域模块

[架构总览](README.md) · [分层规则](../standards/layering.md) · [任务 066](../task/066-native-domain-boundaries.md)

更新日期：2026-10-20。本文记录目标边界与 066 的代码审计；STL 与 Mesh IR 迁移由 [067](../task/067-rust-mesh-domain-migration.md) 实施，Mesh sidecar 持久化与按需激活由 [088](../task/088-mesh-asset-sidecar-storage.md) 实施，文档工作区权威由 [117](../task/117-rust-project-document-workspace.md) 迁入 Rust。本轮异步用例与桥接职责收尾见 [127](../task/127-rust-qt-boundary-followup.md)，其实施和验收状态以任务记录为准。

## 分层与调用

```text
QML → C++ ViewModel → CXX → Rust 应用服务 / 领域模型
                                  ↓ 通过注入的后端接口提交粗粒度操作
                              CXX → C++ adapter → OCCT / Netgen

Rust 已提交的资产 / 显示配置 → CXX → C++ RenderScene / ViewportBackend
                                             ↓
                                C++ VTK 后端 → VTK / WebGPU
                                （窗口、输入、逐帧更新在本地完成）
```

Rust 管理工程身份、单位、修订、引用、操作状态与成功提交，C++ 适配器负责实际调用重库、转换输入输出及管理 native 资源。CXX 声明受支持的类型和签名、生成胶水，不决定业务行为。调用流程不等同于 crate 依赖图；领域层通过自有后端接口接收能力，不反向依赖桥接 crate。

Qt 是体量较大的原生 GUI 框架，在这条边界中单独作为**界面与平台运行时**看待，不与 OCCT / Netgen 的几何算法适配角色混为一谈。QML / Qt Quick 继续负责界面组合、布局、输入、动画和即时显示，使用 Qt scene graph、Controls、模型视图等已有的渲染与交互能力；C++ ViewModel / Controller 负责 Qt 对象生命周期、信号属性、模型 / 委托接口、线程亲和性、平台对话框及 QML 与服务 DTO 之间的类型适配。`native/qt-adapter` 集中标准目录、系统偏好等需要选择 Qt 平台 API 或操作系统 API 的服务，并以稳定值和 Qt 属性交给上层；该 target 不依赖 Rust、Bridge 或 VTK。Qt Quick 与 VTK hardware window 紧耦合的 surface 创建和同步仍由 Visualization 管理，避免把 VTK 窗口所有权抽到通用平台层。继续使用当前 Qt 基线和其已供给的界面、绘制及平台能力，包括 Qt 已有的高性能场景图和适用的绘图 / 可视化组件；不为语言统一而在 Rust 重写 Qt 的图形、事件循环或工具能力。

Qt 边界不改变领域权威归属：工程身份与持久化、导入解析、单位 / 修订 / 引用规则、成功提交、业务任务和支持 locale/当前 locale 状态由 Rust 服务管理；QML 表达展示与用户意图，C++ ViewModel / Controller 只做 Qt 适配并转发粗粒度命令。翻译目录和 locale 校验由 Rust 提供；Bridge `Settings` 将已校验 locale 映射到构建资源命名并请求 QML 重翻译，通用 Qt adapter 管理 `QTranslator` 安装/卸载。Rust 不引入 Qt 类型、事件循环或 QM 资源 URL。Rust 服务应按用例返回拥有内存的批量快照 / DTO；C++ 可把 DTO 映射为 Qt 属性或 `QAbstractItemModel` 角色供 QML 使用，但不能让 ViewModel 通过逐行 FFI 查询拼装业务对象，也不能把 Rust 领域状态藏入 QObject 或 QML 作为第二份权威数据。跨过 CXX 边界后，传给 Qt 的数据必须由 C++ 值对象或具有明确共享所有权的不可变快照承载；不能把借用的 Rust 缓冲区直接放进排队信号。跨线程信号参数须满足 Qt queued connection 的类型和生命周期要求，并按 Qt 要求注册元类型；具体 payload 大小时，在对应任务中确定复制、移动或共享快照策略。

运行期 Mesh 驻留策略也属于 Rust 工程服务：`ProjectService` 持有解析后的 `SurfaceMesh`，决定缓存预算、LRU 淘汰、活动文档 pin、缓存命中和关闭释放；其 `DocumentWorkspace` 拥有打开页签、当前活动文档、关闭回退和加载状态，向 Bridge 批量报告工作区与驻留快照。ViewModel 只投影 Qt 属性，并在视口活动时持有单份 C++ 显示 DTO。激活结果的过期判断、缓存提交、attempt 收尾与工作区更新应由 core 的完整用例处理；FFI 只转换最终结果，不编排这些业务步骤。`MeshSource::mesh_snapshot()` 是本地共享指针读取，VTK / Qt Quick 的刷新与逐帧路径不得通过此 getter 调用 CXX/Rust；跨边界复制仅在导入、选中、关闭或异步激活等粗粒度状态变化时发生。C++ VTK 后端负责把活动 DTO 转成 `vtkPolyData` 和管理显示资源；不得在 ViewModel 再维护第二份按文档索引的 Mesh 缓存或自行实施预算 / LRU。

普通表面坐标在捕获的 Rust 快照存活时借用，随后复制到 C++ 拥有的显示快照。体网格预览和 VTU 结果使用紧凑点表与三角面索引，按原节点身份保留重合节点。VTU 切换同一资产的字段时，视口复用点、面与法线，只更新场数组和点或单元关联。Fill 干湿交界分别保留显示节点，使干面继续以缺失值着色。

工程命令、变量文档和网格准备通过可等待清空的 C++ 工作池交接输入和结果。Qt 窗口销毁会撤销其完成回调。导入解码由 Rust 读取线程持有，单个预览取消后不再交付结果。应用在 QML 引擎退出后等待 C++ 工作池、Rust 已接受的工程写入和仍在运行的原生解码，随后销毁 Qt 应用。

每个工程视图最多保留一个已派发的 VTU 字段读取和一个最新待处理选择。清除结果或更换文档时，旧读取完成后丢弃回执。Fill 只在显示字段时构造渲染快照，终场校验和历史恢复复用相同的网格与填充率校验。

工程、交换和显示的 CXX 声明由 `panta_ffi.h` 生成，设置、主题和路径服务由独立的 `panta_platform_ffi.h` 生成。Qt 公开头通过前向声明和私有状态隐藏生成类型；适配器实现按所用服务包含生成头。

大网格的显示准备属于粗粒度数据适配，不应占用 GUI 线程。127 的收尾契约是在服务线程捕获拥有共享所有权的 `Arc<SurfaceMesh>` 和文档身份，在后台展开坐标并构造拥有数据的 C++ 显示 DTO；最多保留一个在途显示准备，完成后以最新选择及 generation/revision 校验拒绝迟到结果，再处理最新待显示选择。该过程不移动 QObject、VTK 或 GPU 资源，不改变它们的原线程生命周期，也不建立第二套领域 Mesh 缓存。080/088 已记录的同步物化测量是迁移前基线，不能当作异步实现的性能结论。

鼠标悬停、当前行高亮和即时交互反馈属于 Qt / QML / VTK 显示状态。若用户选择的实体将影响网格操作、边界条件或工程提交，稳定实体 ID、所属修订和引用有效性由 Rust 建模与校验；Qt 保留命中反馈并把完整、粗粒度的选择意图交给服务。选择意图应携带稳定实体 ID 集合、所属修订和选择模式（如替换、追加、移除或清空）；不能只把易变化的行号、显示索引或像素位置当成领域身份。纯显示高亮则无需因此升级为 Rust 领域状态。

Qt 对象、GUI 事件循环和线程亲和性留在 C++。仅当 Rust 调用是有明确上界的内存内元数据操作、不包含文件 / 网络 I/O、格式解析、重库调用、网格生成或等待锁 / 后台任务，并且能证明在一个 GUI 帧预算内完成时，才可同步调用 Rust；默认要求在项目支持的最低配置上 p95 不超过 1 ms，未测量或超出预算时走异步路径。文件读取、格式解析、网格生成及其他不可预测耗时的用例应通过 Rust 后台任务执行，并以拥有内存的结果 DTO / 任务事件异步返回，通过 Qt 队列交付到 GUI 线程后更新 QObject/QML。GUI 线程不能同步等待长任务，后台任务不能访问 QObject；任务契约应定义取消何时生效及提交截止点，QML 只能表达取消意图，不能自行假设后台任务已停止。失败若保留旧状态，应继续暴露仍有效的旧快照 / 实体及其修订；具体由任务 / 领域服务定义，并拒绝过期修订提交。既有同步路径由对应功能任务跟踪迁移，不作为新增功能的默认模式。

继续使用仓库当前固定版本已经链接的 Qt 运行时模块：Qt Core / Gui / Qml / Quick、Quick Controls、Quick Dialogs 和 Svg；Qt Quick scene graph 是界面渲染能力，当前视口的几何显示由 VTK 承担。继续使用 Qt Declarative / Tools 提供且仓库实际接入的开发工具（如 `qmllint`、`qmlformat`）。Qt Charts / Graphs、Qt 3D、WebEngine 等其他运行时模块不因属于 Qt 而默认获准；新增模块必须由实际产品任务说明能力需求、已有模块是否可满足、固定版本、构建 / 打包 / CI 成本、平台覆盖和线程 / 渲染边界。也不能只因存在 Rust 替代项就放弃适合的 Qt 实现。Rust 不依赖 Qt 类型、对象或事件循环。

Rust 服务和领域操作失败时应通过结构化错误 DTO 返回稳定错误码、类别 / 严重级别及必要上下文（例如相关实体 ID 与修订）；不得只返回供界面解析的拼接文本。C++ ViewModel 将结构化字段适配为 Qt 属性 / 模型角色，并提供适合界面的本地化消息；QML 可按稳定错误码选择交互，但不得通过拆分、匹配错误文案来推断错误类型或领域状态。若操作失败但保留了旧状态，服务应继续返回当前有效的旧快照 / 实体及其修订，让界面能同时表达失败和仍可用的数据；错误 DTO 本身不取代该状态。

“不直接链接 OCCT/Netgen”在此指 Rust 业务代码不得直接声明或调用重库 ABI、不得暴露其对象布局；桌面最终产物仍需链接重库。当前最终链接由 CMake 拥有，CXX 不消除链接和运行库部署要求。

适配器对外使用小型值 DTO、连续数组或自有 opaque 所有者。大型 B-rep 无须强行完整复制到 Rust：126 已由 C++ adapter 的进程内仓库持有并显式释放 native shape，STEP 读取返回摘要及 `ShapeRef`，Netgen 可复用同一个 shape。`ShapeId`、revision 和该 revision 的 `FaceId` 仅在当前进程有效，不是工程几何资产持久化或 Rust 几何领域模型。后续工程资产通路应由 Rust 保存稳定领域身份和修订，跨 FFI 传 ID、修订和操作结果，不泄漏裸句柄，并拒绝旧修订。

## 适配器允许做什么

| 内容 | 责任 | 不允许 |
|---|---|---|
| Qt Quick / QML 界面、窗口、输入、场景图渲染及 Qt 工具链 | Qt / QML 提供平台集成、事件循环、控件、布局、即时图形能力和开发检查工具；C++ ViewModel 适配 QObject 属性、信号和 Rust 值 DTO | Rust 依赖 Qt；ViewModel 或 QML 承担工程持久化、导入 / 几何解析、领域校验或重库算法；为迁移语言重写 Qt 已提供的图形 / 工具能力；无任务论证而新增 Qt 运行时模块 |
| STEP 与 IGES 读取、拓扑操作、几何修复、几何三角化 | C++ adapter 调用 OCCT；Rust 决定领域操作选项和是否提交，C++ 映射 OCCT 专属参数 | 适配层重写几何修复算法或自行决定领域提交 |
| 网格生成、库提供的网格优化 | C++ adapter 调用 Netgen；Rust 选择领域参数、输入修订与任务策略，C++ 映射 Netgen 参数 | 适配层维护独立于领域层的网格有效性规则 |
| 异常归一化、类型转换、数组展开、索引起点与单元节点顺序转换 | C++ adapter，属于接口语义转换 | 对外泄漏 OCCT/Netgen 类型或未声明所有权的指针 |
| 工程网格有效性、应用质量阈值、区域 / 边界引用、资产失效 | Rust 领域层；边界仍保留必要长度 / 溢出 / 范围检查 | Rust 重写重库的几何修复或网格生成算法 |
| 运行期 `SurfaceMesh` 缓存预算、LRU、驻留查询和关闭释放 | Rust `ProjectService`，其 `DocumentWorkspace` 管活动文档；C++ ViewModel 转发意图并投影批量工作区 / 驻留快照 | 在 ViewModel 按 ID 保留 Mesh 集合、计算预算、决定淘汰次序或另建活动文档权威 |
| VTK 数据对象、mapper/filter/actor、相机及显示命中、GPU 资源 | C++ 显示后端；调用 VTK 的绘制和数据处理能力 | 由 Rust 驱动逐帧导航或管理 VTK/GPU 生命周期 |
| 导入格式解析、领域网格 / 字段、显示选项与选择状态 | Rust；轻量解析 / 校验可自有实现 | 用泛型解析接口抹平不同格式的语义 |

“薄适配”限制领域策略与重库算法重写，不禁止必要转换中的循环和计算。Netgen 输出索引归一化、异常封装和 native 锁是适配职责。VTK 的 C++ 模块还包含原生显示控制器；将每个鼠标事件、像素命中和相机插值搬到 Rust 不会使接口更清楚。

## 方案分析序列与网格类型

`panta-core::project` 拥有分析序列目录、默认值及按导入记录 ID 保存的选择；目录选项属于配置，执行阶段和任务生命周期才属于 FSM。CXX 传递轻量目录 / 方案快照及确认命令，`ProjectViewModel` 缓存 Qt 投影，QML 仅翻译并维护弹窗候选值。确认命令校验打开时的工程身份和修订，持久化成功后才发布新状态。127 将 GUI 的创建、打开、保存及分析序列确认统一纳入后台 I/O：begin 只表示准入，独占请求由后台 wait 消费，回到服务线程 finish 后才投影成功或失败。Qt 完成通知不依赖新增轮询器，GUI 不等待工作线程退出；CLI 的同步入口仍共用相同领域事务。

网格类型目录及导入默认值由 `panta-file-exchange` 提供，导入弹窗和 Tasks 共用 Qt 目录投影。Tasks 的当前类型来自已经保存的 `ImportRecord.mesh_type`；它表示所选类型，不证明 Midplane、Dual Domain 或体网格已生成。当前以导入记录承接方案配置，独立方案实体和求解执行链路仍待后续任务。属性 getter 与渲染更新不经 Rust；只在工程 / 导入 / 活动文档变更或用户确认时读取领域快照。实施见 [092](../task/092-plan-analysis-sequence-and-mesh-settings.md)。

导入资源提醒同样由 Rust 定义：`panta-mesh` 按实际未压缩 Mesh 资产布局提供字节估算，`panta-file-exchange::StlImportPreview` 返回 `expanded_mesh_bytes` 和 `large_mesh_warning`。GUI 与 CLI 仅展示同一预览结果，不各自计算面数公式或维护阈值。严格超过 2 GiB 只提醒，不阻止导入；估算不代表进程 RSS、来源文件大小或 GPU 内存。策略收敛与验证由 127 跟踪。

Fill 工艺设置由 `panta-core::project::FillSettings` 提供默认值、字段单位和校验，按导入记录 ID 保存到 `.panta` 的 `fill_settings` 表。`PlanSettings` 一次返回配置及确认状态；QML 只编辑打开时冻结目标的候选，C++ 适配完整 DTO 并发起后台确认。材料与工艺设置复用 Rust 元数据写入锁、工作线程和成功发布流程；校验、序列化、写盘在工作线程进行，失败保留旧工程。Qt 仅在存在待完成命令时轮询，不接入渲染热路径。切换到其他分析序列保留 Fill 配置，但当前只在 Fill 下开放工艺入口；求解执行尚未接入。实施见 [094](../task/094-fill-process-settings.md)。

Gate Location 使用 Rust 的 `GateLocationSettings` 与 `GateLocatorAlgorithm`，配置保存在 `.panta.gate_location_settings`，按导入记录隔离；设备引用与算法标识由 Rust 校验。默认值及英文源文案随 `PlanSettings` 一次投影，QML 打开时冻结目标并编辑候选，确认复用后台元数据事务。当前只支持默认设备和高级浇口定位配置，设备目录、高级参数与求解执行未接入。实施见 [095](../task/095-gate-location-process-settings.md)。

## 当前 VTK 审计

路径均相对于仓库根目录；审计基于 065 提交后的源码。表中已删除的符号保留为 066 的迁移依据，实际代码状态见 067。

| 现有位置 / 符号 | 结论与理由 |
|---|---|
| 066 审计时的 `native/visualization/src/vtk/stl_mesh.cpp`：`read_binary`、`read_ascii`、`finite_triangle`、`load_stl_mesh` 文件读取（该文件已随 067 删除） | 当时的建议是统一到 Rust 网格导入入口；当前实现与验收见 [067](../task/067-rust-mesh-domain-migration.md) |
| 同文件 `make_poly_data` | 保留 C++：只把 Mesh 坐标 / 连接关系转换成 `vtkPoints`、`vtkCellArray`、`vtkPolyData`，检查索引转换和缓冲区有效期 |
| `RenderScene::mesh_path`、`CaeViewport::setMeshPath`、`VtkViewport::apply_state` / `update_mesh_actor` | 067 将其改为修订化 Mesh 显示快照；工程路径解析、I/O、导入提交归 Rust。此行记录 066 审计时的基线 |
| `navigation/viewport_camera.cpp`：`ViewportCamera`、`ViewportCameraTransition` | 保留 C++：操作 VTK 相机，状态仅用于即时导航；数学虽可移植，但当前无独立 Rust 消费者，不增加每帧 FFI |
| `navigation/viewport_input.cpp`：`classify_viewport_input` | 保留 C++：把 VTK 事件映射到本地动作。若将来支持可配置按键，Rust 管理偏好数据，C++ 使用一次下发的配置 |
| `navigation/viewport_orientation.cpp`：`pick_cube_face`、`ViewportOrientation` | 保留 C++：方向控件的显示命中反馈、坐标投影和 VTK 标记同步；影响工程操作的实体 ID、修订和引用校验未来归 Rust |
| `vtk_viewport.cpp` 的 timer / refresh / camera / window 管理；`vtk_native_surface.*` | 保留 C++：Qt 线程、像素尺度、VTK/GPU 生命周期与平台窗口强耦合 |
| `welcome/welcome_scene.cpp`：`create_welcome_wordmark`、`wordmark_color`、`WelcomeScene` | 保留显示模块：Welcome 几何、品牌渐变和固定文案，不是分析网格或物理场，不抽成 Rust 领域算法；设计及验收见 053 |

两套 STL 解析存在静态可见差异：Rust ASCII 路径取 `vertex` 后前三个数而不拒绝额外字段；C++ 路径要求该行恰好四个字段。Rust 用严格 UTF-8 解码，C++ 用 `QString::fromUtf8`。这里只记录源码差异，未新增运行用例证明某个完整文件的最终结果。迁移必须定义唯一接受规则并用同一组合法 / 非法输入回归；不能把当前任一宽松实现直接当作完整 STL 规范。

提取时应让预览、导入与显示消费同一解析结果或同一内容修订的缓存，避免二次读盘后二次解析，也避免源文件变化导致预览和提交不一致。完整的读取、快照和提交方案在实施 task 中确定。

## 几何、网格与结果导入

Rust 工作区由 `panta-file-exchange` 承担统一的**导入服务契约**。请求记录格式、来源资产、用户确认的长度单位策略和工程修订。候选结果包含可提交的数据类别、来源与诊断。`panta-file-exchange` 负责格式识别、来源快照、预览和导入准备。`panta-core` 负责工程修订、失败保留旧资产和持久化。`panta-file-exchange` 的 `src/parser/` 解析 STL 与 Legacy VTK 字节，并校验 STEP 和 VTU 的原生解码结果。VTU 与 Legacy VTK 读写使用共享的索引网格数据契约。支持的格式与实现位置见 [File Exchange 文件交换](file-exchange.md)。

| 输入 | Rust 领域归属 | 实际读取 / 算法 | 输出契约 |
|---|---|---|---|
| STL | `panta-file-exchange` 解析，`panta-mesh` 持有领域网格 | Rust STL reader 解码 binary / ASCII 表面三角网格 | `SurfaceMesh`、原始单位解释、摘要与解析诊断 |
| STEP / STP | `panta-file-exchange` 识别格式并读取来源快照，`panta-core` 提交 `.pbrep` 几何和 `.pmesh` 表面 | C++ OCCT STEP reader / translator；当前保留精确几何与附着面片 | 按内容返回 B-rep 几何、表面网格或两者，附单位、来源与诊断。纯三角化数据按表面网格保存。 |
| IGES / IGS | `panta-file-exchange` 读取来源快照，`panta-core` 复用几何及表面资产发布 | C++ OCCT IGES reader 将坐标归一为毫米，转移失败报告源目录项 | 精确 B-rep 与显示表面，保留来源单位。开放曲面和单个闭合实体沿用各自的操作能力。 |
| VTU | `panta-file-exchange` 校验来源网格与字段，`panta-core` 发布网格、结果和绑定 | C++ VTK IOXML 解码；Fill reader 继续负责作业帧显示 | 保留 Tet4、Tri3 及适用的边界，点和单元标量绑定原网格。入口、限制与验证见 [161](../task/161-mesh-and-result-import.md) |
| VTP | 复用 VTU 的索引拓扑校验、结果绑定和工程发布 | C++ VTK IOXML 解码一个 PolyData 块，沿用原编号 | 保留 Tri3、原节点与单元标量，复用索引结果显示与 VTU 导出。见 [168](../task/168-vtp-surface-import.md) |
| Legacy VTK | `panta-file-exchange` 按格式读写，`panta-core` 发布网格与结果 | Rust `vtkio` Legacy codec | 保留原点、原单元、点与单元标量及适用网格标签。 |

跨格式共享导入编排和工程资产元数据。STEP/IGES 的 B-rep 由 C++ adapter 的 native shape 所有者管理并释放，Rust 保存稳定领域 ID、修订、来源和持久化引用。跨 FFI 通过 ID 寻址，修订不匹配则拒绝操作。可视化三角化是派生数据，精确几何有独立载荷。STL 作为表面网格直接显示，也可由独立的 Netgen 任务生成体网格。

从 STL 派生显示和生成体网格已有桌面入口。表中的几何修复为规划。

| 阶段 | Rust 权威 | C++ / 重库适配 | 提交结果 |
|---|---|---|---|
| 读取 STL | `panta-file-exchange` 读取来源快照并解析为 `panta-mesh::SurfaceMesh` | 无格式解析或业务选择 | 原始 source asset 与 Surface Mesh revision 分别标识 |
| A. 直接显示 | 选择活动 Mesh revision，返回拥有内存的批量快照 | C++ 将三角面转换为 `vtkPolyData`，VTK 管 renderer / WebGPU 生命周期 | 无工程写入，仅显示派生数据 |
| B. 修复为几何 | 决定是否启动转换任务、领域操作选项和来源 revision；校验并提交新 `GeometryAsset` | C++ adapter 将领域选项映射到 OCCT 参数，重建 faceted B-rep、执行范围明确的 B-rep 修复并返回诊断 | 新几何 ID / revision 与来源 Mesh revision 关联；原 Mesh 保留 |
| C. 生成体网格 | 选择 `SurfaceMesh` revision、领域网格参数和任务语义；`panta-mesh` 校验 `TetMesh` 并提交 | C++ adapter 调用 Netgen 的 STL 几何入口与适用的表面 / 体网格优化步骤，转换输出 DTO，不持有 Rust 领域规则 | 新 Volume Mesh ID / revision 与来源 Mesh 和参数关联 |

读取 / 解析、OCCT 修复和 Netgen 网格生成都是不可预测耗时操作，应在 Rust 后台任务中编排并支持取消 / 过期结果拒绝。固定 SDK Netgen 6.2.2604 的 [`nglib.h`](https://github.com/NGSolve/netgen/blob/v6.2.2604/nglib/nglib.h) 暴露 STL 几何、表面网格和体网格入口；其具体优化步骤与输入要求由对应 adapter / 网格任务验证，不据此推断 Netgen 执行 B-rep 修复。Rust 保存领域操作选项和提交策略，C++ adapter 负责映射到底层库参数并执行调用。CXX 只声明快照 / DTO 与受控适配调用，不存领域策略。Mesh sidecar 和 `.panta` 索引见 [088](../task/088-mesh-asset-sidecar-storage.md)；该格式仅持久化 Surface / Volume Mesh IR，不持久化 OCCT B-rep。

格式分发以显式声明或扩展名为入口，再由实际解析器验证内容；扩展名本身不保证格式有效。各格式返回结构化错误，公共流程只决定是否提交，不吞掉 OCCT / STL 的专门诊断。新的导入格式在有端到端使用者时才加入路由、bridge 和测试；若新增本构、网格生成或格式修复算法，仍调用相应重库或另立明确的轻量功能任务。

异步 FSM 的职责见 [FSM 与 Rust 状态机](../modules/fsm.md)。只读视口激活由 [080](../task/080-qml-viewport-document-tabs.md) 落地；STL 后台导入由 [063](../task/063-stl-import-and-mesh-workspace.md) 接入 `panta-core`，协调来源校验、Mesh sidecar 与清单提交。Rust 校验工程代次、记录身份和迟到结果，C++/QML 消费关联回执。FSM parser 复用 `panta-dsl-core`，生成产物不进入运行期解析。

## 外部格式读写与工程导出

[163](../task/163-geometry-mesh-and-result-export.md) 将格式入口更名为 `panta-file-exchange` 并接入工程导出。`import` 负责识别、来源快照和选项，`export` 负责 STL、VTU 和 VTU 截面写出，两者共享 VTU 数据契约。`panta-mesh` 拥有领域网格和内部资产编解码。

`panta-core` 按资产 ID、网格修订或作业帧捕获已保存数据，负责取消、目标路径和原子发布。GUI 与 CLI 共用 Rust 服务及 native 转换适配。`panta-file-exchange` 按输入类型选择注入的编码能力。C++ OCCT 读取已保存的 B-rep 并转换成 STEP，VTK 按归档原始拓扑和数组写出 Fill 帧并补充单位和时间。

依赖方向为 `panta-core → panta-file-exchange → panta-mesh`。核心也可直接使用领域 crate。Cargo 图、构建监听、分层规则和影响范围选择器使用实际 crate 名称。

## OCCT / Netgen 当前边界

- `native/geometry/src/occt/step_reader.cpp` 的 `import_step` 一次读取 STEP、生成摘要并保存同一个 `TopoDS_Shape`。native 仓库返回的 `ShapeId + revision` 只是在当前进程中寻址的句柄，不是工程资产身份；调用方显式释放。该仓库负责 OCCT 对象的运行期所有权，不取代未来 Rust `panta-geom` 的资产与修订模型。
- `native/mesh/src/netgen/netgen_mesher.cpp` 的 `generate_tet_mesh` 从 geometry 仓库借用 shape 构造 Netgen OCC 几何，不再重复解析 STEP。借用期间持有 OCCT 串行锁；Netgen 面通过拓扑对象映射到导入 revision 的 `FaceId`，Mesh DTO 的连续边界组另带组到 FaceId 的映射。压缩组序号本身不作为几何身份。
- 桌面体网格任务在计算子进程的 shape 仓库中恢复已保存的 B-rep。进程监督、回执验证和工程发布归 Rust，原生 worker 入口负责恢复几何、调用 Netgen 和转换 DTO。公开 STEP 网格 CLI 仍直接调用现有适配器并发布到工程。参见 [199](../task/199-mesh-generation-worker-process.md)。
- 067 已将校验与总体积计算迁入 `panta-mesh`。`native/mesh/include/panta/mesh/mesh_ir.hpp` 的 `Native*Dto` 和 `validate_native_mesh_with_rust` 只是 CXX 适配输入与结果，不是第二套 Mesh IR 领域模型；native mesh 保留 Netgen 转换、为满足 Rust 契约而调整节点顺序及必要的数组长度检查。私有 geometry→mesh shape 访问契约只供 native adapter 内部使用，不进入安装头文件或 CXX。Netgen 资源释放仍遵循 010/038 的版本特定清理约定。

## Rust crate 划分

五个领域名称可以采用，按实际功能逐步建立。`panta-file-exchange` 是已落地 STL 消费者的跨格式导入入口，负责来源快照和解析分发，不代替领域数据 crate。`geom` 表示几何领域，`bc` 明确表示 boundary conditions；公共文档和接口注释使用完整含义。

| crate | 拥有的内容 | 领域依赖上限 | 创建触发条件 |
|---|---|---|---|
| `panta-file-exchange`（067、178） | 外部格式的来源识别、解码或解码验证和导出 | `panta-mesh` | 已接入 STL 字节解析、STEP、IGES 和 VTU 的原生解码结果验证及 STL、VTU、Legacy VTK 写出。工程资产由 `panta-core` 持有 |
| `panta-geom`（规划） | Shape/Face/Edge ID、几何修订、单位、导入请求与摘要、拓扑引用有效性、后端操作契约 | 无 | 实现 STEP 导入到工程资产的完整通路；不存 `TopoDS_Shape` |
| `panta-mesh`（067） | 表面 / 体 Mesh IR、连接关系、分组、来源几何修订、体网格校验与总体积摘要 | `panta-geom`，仅当实际需要来源几何契约时 | 提供 STL 导入后的网格模型及显示数据，并承接 Netgen DTO 校验 |
| `panta-material`（规划） | 材料定义、属性及单位、来源版本、表格数据和校验 | 无 | 首次材料编辑 / 持久化功能；不实现外部求解器的本构计算 |
| `panta-bc`（规划） | 边界条件定义、目标实体 / 分组引用、参数单位、修订与客户端校验 | `panta-geom` / `panta-mesh`，仅当实际需要目标引用契约时 | 首次 Study 边界配置；不负责组装方程或施加数值边界 |
| `panta-visualization`（规划） | 后端中立显示配置、字段关联与范围策略、实体选择语义、可保存相机书签 | `panta-geom` / `panta-mesh`，仅当实际需要显示来源契约时 | 首次字段显示 / 选择 / 显示配置持久化的真实消费者；不含 VTK/GPU/Qt 或逐帧导航 |

网格区域到材料的分配、边界条件与网格版本的组合由 Study 应用模型拥有；材料库不依赖网格，网格也不依赖材料或边界条件。VTK 收到已解析的显示快照，不理解求解器参数。

### 编译依赖方向

以下是目标上限，只有实际使用类型才添加依赖：

```text
panta-ffi（组装后端实现、DTO 转换） → Rust 应用服务
Rust 应用服务（当前 panta-core） → import / mesh；未来 → geom / material / bc / visualization
import → mesh；后续独立几何领域 crate 落地后 → geom（规划）
mesh → geom（仅来源几何契约）
bc → geom / mesh（仅目标引用契约）
visualization → geom / mesh（仅显示来源契约）
geom、material → 无其他上述领域 crate
```

当前 `panta-core` 拥有工程应用服务、路径与运行时、工程存储和操作编排；它不是底层共享类型库，领域 crate **不得反向依赖 `panta-core`**。ID、单位和错误等类型留在各自拥有者中；出现第二个实际消费者且语义一致时才考虑抽出低层契约 crate。禁止为将来可能复用而提前建立 `panta-common`。后续只在真实消费关系要求时拆分服务模块。

`panta-ffi` 当前依赖 `panta-core`，因此不能让 core 再依赖 ffi 来调用重库。规划做法是在领域 / 服务层声明窄后端接口，ffi 的组装层实现该接口并注入服务；CXX 模块只声明绑定，组装函数只转发与转换。编译依赖无环，运行时服务仍可请求 native 工作。具体接口、线程和最终链接须在首个实现任务验证。

## 实施顺序与门槛

1. [067](../task/067-rust-mesh-domain-migration.md) 已统一 Rust STL 解析并返回表面 Mesh，通过一次批量快照交付给 C++ VTK 转换；Rust `panta-mesh` 拥有体网格 IR、规则校验和总体积计算，native Netgen DTO 不重复承载领域规则。
2. 工程内保存的 STEP 与 IGES 几何通过同一 native shape 仓库交给 Netgen。稳定的工程几何引用和取消、失败保留旧资产与过期修订拒绝由 `panta-core` 管理。更广的拓扑编辑和引用能力按需要引入几何领域 crate。
3. 随材料 / Study 边界和字段显示功能分别建立余下三个 crate。每次迁移包含实现、旧代码删除、测试、构建和规则同步，不保留双权威模型或空包装层。
