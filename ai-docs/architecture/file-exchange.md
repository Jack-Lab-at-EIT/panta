# File Exchange 文件交换

桌面通过 `Home → File Exchange → Import / Export` 导入零件、网格与结果，或导出工程中的几何和网格。`Results → Export Results` 使用同一导出服务处理导入结果与 Fill 历史帧或序列。以下是当前支持范围与实现边界。操作命令见 [README](../../README.md)，内部资产见 [网格与结果资产格式](mesh-file-format.md)。

## 导入格式

| 输入 | 解析后端 | 工程保留的数据 |
|---|---|---|
| STL `.stl` | Rust ASCII / binary 解析器 | 表面三角网格。导入时选择毫米、厘米或英寸，工程坐标换算为毫米。 |
| STEP `.step` / `.stp` | OCCT | 精确 B-rep、表面网格或两者，取决于来源内容。精确几何存在时可选 STEP 导出。 |
| IGES `.igs` / `.iges` | OCCT | 精确 B-rep 与毫米显示网格，保留来源单位。开放曲面可显示和导出 STEP，单个合格闭合实体可划分体网格。 |
| VTU `.vtu` | VTK IOXML | Tri3、Tet4、原始节点与单元顺序、适用标签、有名的单分量点场和单元场，以及可用的时间元数据。文件缺少坐标比例时由用户选择。 |
| VTP `.vtp` | VTK IOXML | 一个 PolyData 块的 Tri3 表面，保留原始节点身份、连接顺序、适用标签和点场及单元场。沿用 VTU 的坐标比例与时间元数据约定，可导出带结果的 VTU。 |
| Legacy VTK `.vtk` | Rust `vtkio` | ASCII 或大端二进制的三角 `POLYDATA` 与 Tri3 / Tet4 `UNSTRUCTURED_GRID`，保留索引、标签、点场和单元场。缺少坐标比例时显式选择单位。 |
| PVTU `.pvtu` / PVTP `.pvtp` | Rust 并行索引与分块合并，VTK IOXML 解码单块 | PVTU 读取 VTU 的 Tri3、Tet4，PVTP 读取 VTP 的 Tri3。合并为一份索引网格和结果，保留适用标签与来源全局编号。 |
| PVD `.pvd` | Rust PVD 索引 + VTK IOXML 逐帧解码 VTU | 一份固定索引网格，每帧各自的物理时间和点场及单元场。结果面板可选帧和播放。 |

导入格式按扩展名识别，大小写等价。预览捕获来源字节，工程服务统一返回错误码、类别和详情。确认时分块逐字节复核来源并核对工程修订，再发布资产与清单。VTU、VTP 和 Legacy VTK 导入来源上限为 256 MiB。Fill 导出与归档显示复用 VTU 的来源上限。预览列出跳过的数组并保留支持字段的点或单元关联。提交前以毫米复核表面尺寸。已提交资产可以在原文件移动后重开、显示和导出。

桌面导入共享预览、确认和提交回执。预览可在没有工程时运行；确认要求已有工程，打开或创建工程会废弃此前的预览。Rust 按预览请求、来源、工程会话及修订保留准备载荷，写入队列接受请求后消费一次。准入拒绝保留仍有效的预览。工程发布成功后才登记新文档，界面刷新可独立于提交处理。

清单替换返回错误时先核对原清单和候选清单。需进一步核对的工程保留候选资产并停止写入，重新打开同一工程可恢复。凭据与安全清理规则见[工程存储契约](application-and-storage.md#存储契约)。

### 已提交资产能力

Rust 从工程资产导出零件的精确几何、有无来源网格、显示能力、体网格生成与复用资格。精确 CAD 的显示剖分与来源嵌入的三角网格分开，索引网格能力根据实际拓扑和区域判定。分析网格身份由资产 ID 和修订确定。后台能力查询沿用完整体网格读取规则校验可用性，分析修订与 Fill 作业在同一次查询中按资产 ID 共用校验结果。缺失或损坏的文件标记为不可用，已知的资产与作业关联继续保留。导入字段的关联和帧时间归属原始索引资产，已归档 Fill 作业引用各自计算时的分析网格。作业身份与帧可播放性分开，缺少结果帧的作业仍可保留与网格的关联。后台能力查询核对当前会话已持久化的工程修订，原始文件移动后仍可使用工程资产查询。桌面按需读取见 [UI 与桥接](ui-and-bridge.md#线程与生命周期)。

### 体网格分析资格

- STEP/STP 的体网格生成要求有效的单个闭合精确实体。只含一个子形状时可逐层拆开装配封装。多个子形状的装配、附加游离面、开放曲面或纯三角化 STEP 不具备生成资格。
- 单一区域的 Tet4 VTU 通过网格校验后可直接选作分析网格，其外边界满足离散划分条件时也可重新划分。单一闭合 Tri3 表面可生成 Solid 3D 网格。开放表面、多区域或无法保留必要边界标签的来源给出具体的划分诊断。VTU 含 Tet4 和显式三角面时，三角面须完整且唯一地匹配四面体外边界。其他单元类型在解码时返回类型和单元编号。

PVTU/PVTP 按索引的 `Piece` 顺序读取。索引最多 16 MiB，共 4096 块，每块最多 256 MiB。累计来源和累计解码数值载荷分别限制为 1 GiB 和 512 MiB。使用索引目录树内的相对 VTU 或 VTP 路径，拒绝越界、重复引用、缺失分块及无效连接。确认时按内容摘要复核每块，工程清单记录索引来源；合并后的拓扑、编号和结果随工程保存。

合并只使用全局编号识别共享点。优先采用 `GlobalIds` 声明，也识别常用的 GlobalNode/Point 和 GlobalElement/Cell 编号数组。编号需为可由结果标量精确保存的整数（绝对值小于 2⁵³）。无全局编号的节点分别按块编号。只输出参与保留单元连接的点。同编号的点按首个普通点或参与保留单元的重复点确定位置，坐标必须相同。点场优先采用普通点的数据，即使该普通点所在块的单元均被过滤；普通点之间的点场值须一致。`vtkGhostType` 用于剔除重复或隐藏单元；保留单元不能引用隐藏点，其他 ghost 标记返回诊断。同一全局单元号只能有一个保留单元。字段顺序取自首块，其他块按关联、名称和单位对齐。所有块须具有相同的坐标比例和时间声明（允许全部缺省），缺少比例时沿用现有单位确认。

PVD 每个时刻引用一个 VTU，时间须有限且严格递增。索引最多 16 MiB，系列最多 4096 帧，VTU 累计来源和保留解码数据分别限制为 1 GiB 和 512 MiB。帧使用索引目录内可移植的相对路径，确认时以摘要复核各帧。声明的坐标比例优先，缺少比例的帧使用用户选定的长度单位。归一化为毫米后逐项核对坐标、连接、编号与网格标签。时间以 PVD 索引为准。

Imported Results 在后台读取下一帧期间保留当前画面和时间，读完后一起更新帧、字段与色阶。用户的字段选择按名称和点或单元关联保留。某帧缺少该字段时沿用同一显示几何，关闭标量着色，后续帧重新提供该字段时恢复着色。播放与单帧导出共用时间标签组件，必要时提高精度并用帧号区分重复时间。

## 导出数据

| 入口 | 选择 | 输出 |
|---|---|---|
| Home Export | 已提交的精确几何 | STEP / STP，按毫米写出 B-rep。 |
| Home Export | 零件表面 | 二进制 STL，毫米坐标以 `float32` 表示。 |
| Home Export | 导入的索引网格 | VTU 或 Legacy VTK，保留节点、单元、单位与适用网格标签。 |
| Home Export | 指定体网格修订 | VTU 或 Legacy VTK，包含四面体、边界三角形、区域及可用的来源面标识。 |
| Results Export Results | 导入结果 | VTU 或 Legacy VTK，包含关联的索引网格与所选帧的点场和单元场。 |
| Results Export Results | Fill 历史作业中的一帧 | VTU，按已归档的帧添加时间、网格修订和单位元数据。 |
| Results Export Results | 已完成的 Fill 历史作业 | PVD 与配套帧目录，保留该作业归档的网格修订和实际帧时间。 |

Legacy VTK 写出使用 4.2、大端二进制 `UNSTRUCTURED_GRID` 和毫米坐标。文件保留点、单元、字段关联、缺失值、适用标签及时间，字段单位文本仅随 VTU 写出。5.1 导入支持 `vtktypeint64` 偏移与连接。Legacy ASCII 中的 `NaN` 及 5.1 的 32 位偏移返回格式诊断。

导出从已提交的工程资产取数，目录中的结果和网格来源由同一份已打开的工程快照校验。目标扩展名须匹配所选格式，目标路径须在工程的 `assets/` 和 `runs/` 之外。工程服务在写出前及最终发布前核对目标身份。目标发生变化、转换失败或发布前收到取消时，已有文件保持有效。

PVD 写入一个新的帧目录，全部 VTU 写完后发布引用它的索引。覆盖时已有索引继续有效，直到新索引发布。旧帧目录保留，正在读取旧索引的应用可以继续访问。搬移或分享时须一并携带索引和其引用的帧目录。

Fill 导出的 VTU 保留作业帧的拓扑、场数据和关联。写出器补写毫米比例 `panta_mm_per_unit`、网格修订 `panta_mesh_revision` 和双精度 `TimeValue`。字段缺少单位标签时，写出器为 `fill_fraction`、`pressure_gauge_Pa` 和 `temperature_K` 分别补写 `1`、`Pa` 和 `K`，其余字段的单位标签沿用来源。

## 解析、导入和导出

| 职责 | 实现归属 |
|---|---|
| 解析 | [`panta-file-exchange/src/parser/`](../../crates/panta-file-exchange/src/parser) 定义各格式的解析器与共享数据契约。STL 模块直接解码字节，Legacy VTK 模块用 `vtkio` 解码并核对段声明，STEP 和 IGES 共用几何数据验证。VTU、VTP 与 Legacy VTK 共用 [`GridDataset`](../../crates/panta-file-exchange/src/parser/grid.rs) 的拓扑、字段和单位校验。PVD 索引结构、帧时间和路径规则由 `parser/pvd.rs` 定义，经 `import` 暴露读取入口。 |
| 导入 | [`panta-file-exchange::import`](../../crates/panta-file-exchange/src/import.rs) 识别格式，管理来源快照，调用解析器并提供可提交的格式数据。[`panta-core::ProjectService`](../../crates/panta-core/src/project/import.rs) 协调预览、确认、取消、工程修订和持久化。 |
| 导出 | 工程服务选择并验证资源，[`panta-file-exchange::export::write`](../../crates/panta-file-exchange/src/export.rs) 按输入类型分派。STL、索引及体网格的 VTU 和 Legacy VTK 在 Rust 按格式写出。STEP 和 Fill VTU 通过注入的编码后端写出。PVD 索引由 `export/pvd.rs` 写出，工程服务负责帧读取和发布顺序。 |
| 重库适配 | [`panta-ffi`](../../crates/panta-ffi/src/lib.rs) 接受同步 CXX 后端，由 Rust 在工作线程调用 [`FileExchangeBackend`](../../native/bridge/src/file_exchange_backend.cpp)。C++ 保有 OCCT、VTK 类型与异常，返回自有几何或文件数据。 |
| 网格与显示 | `panta-mesh` 持有网格领域类型与内部网格编解码。导入的网格结果按需读取字段块，在当前会话内复用最近网格的紧凑显示几何与原始索引映射。VTK 将点场和单元场分别绑定到相应的顶点和三角面。 |

新增外部格式时，在导入入口登记扩展名和分派，在格式解析器实现解码或数据校验，在相应写出器实现编码，沿用工程服务的资产、修订与发布接口。需要原生库时，通过现有 CXX 后端接入。回归测试覆盖来源变化、格式错配、字段关联、重开工程、取消及覆盖保护。见 [工程集成测试](../../tests/rust/project.rs)和 [桌面桥接测试](../../tests/cpp/bridge/project_view_model_test.cpp)。

## VTU、PVD 与 VTKHDF

`.vtu` 是 VTK XML 的非结构网格格式，保存点、单元和关联字段。Panta 写出的 `.pvd` 索引记载时间与各帧的相对 VTU 路径。[VTK XML 规范](https://docs.vtk.org/en/v9.7.2/vtk_file_formats/vtkxml_file_format.html#unstructuredgrid)

`.vtkhdf` 是基于 HDF5 的独立 VTK 格式，可在单一文件中保存非结构网格和多个时间步。转换 VTU 时，读取器将 XML 解码为 VTK 数据对象，再由 VTKHDF 写入器按 HDF5 布局保存。[VTKHDF 规范](https://docs.vtk.org/en/v9.7.2/vtk_file_formats/vtkhdf_file_format/index.html)

**Panta 当前通过 VTU/PVD 交付固定网格 Fill。** VTK 9.7.2 SDK 提供 IOHDF。实际 Fill 作业的单文件探针在 ParaView 6.2.1 中保留拓扑和场数值。SDK 写出的 Float32 时间轴合并 1.0 s 和 1.00000001 s。ParaView 能区分实验文件中以 Float64 保存的这两个时刻。字段单位标签在两种时间精度下都无法回读，因此 `.vtkhdf` 暂未进入 Panta 的导入和导出格式。小网格测试中，外置分块随组搬移后可读，外置时间步的主索引回读失败。[实际作业与发布条件](../task/188-vtkhdf-fixed-mesh-exchange.md) · [分块与外置时间步探针](../task/171-vtkhdf-exchange-evaluation.md)

VTP 限于三角多边形。顶点单元、线、条带和非三角多边形返回诊断。单一 VTU 或 VTP 内含多个 Piece 时返回诊断。
