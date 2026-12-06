# File Exchange 文件交换

桌面通过 `Home → File Exchange → Import / Export` 导入零件、网格与结果，或导出工程中的几何和网格。`Results → Export Results` 使用同一导出服务处理导入结果与 Fill 历史帧。以下是当前支持范围与实现边界。操作命令见 [README](../../README.md)，内部资产见 [网格与结果资产格式](mesh-file-format.md)。

## 导入格式

| 输入 | 解析后端 | 工程保留的数据 |
|---|---|---|
| STL `.stl` | Rust ASCII / binary 解析器 | 表面三角网格。导入时选择毫米、厘米或英寸，工程坐标换算为毫米。 |
| STEP `.step` / `.stp` | OCCT | 精确 B-rep、表面网格或两者，取决于来源内容。精确几何存在时可选 STEP 导出。 |
| VTU `.vtu` | VTK IOXML | Tri3、Tet4、原始节点与单元顺序、适用标签、有名的单分量点场和单元场，以及可用的时间元数据。文件缺少坐标比例时由用户选择。 |

导入格式按扩展名识别，大小写等价。预览捕获来源字节，工程服务统一返回错误码、类别和详情。确认时分块逐字节复核来源并核对工程修订，再发布资产与清单。VTU 源文件上限为 256 MiB，导入、Fill 导出与归档显示复用这一策略。预览列出跳过的数组并保留支持字段的点或单元关联。提交前以毫米复核表面尺寸。已提交资产可以在原文件移动后重开、显示和导出。

## 导出数据

| 入口 | 选择 | 输出 |
|---|---|---|
| Home Export | 已提交的精确几何 | STEP / STP，按毫米写出 B-rep。 |
| Home Export | 零件表面 | 二进制 STL，毫米坐标以 `float32` 表示。 |
| Home Export | 导入的索引网格 | VTU，保留节点、单元、单位与适用网格标签。 |
| Home Export | 指定体网格修订 | VTU，包含四面体、边界三角形、区域及可用的来源面标识。 |
| Results Export Results | 导入结果 | VTU，包含关联的索引网格与其点场和单元场。 |
| Results Export Results | Fill 历史作业中的一帧 | VTU，按已归档的帧添加时间、网格修订和单位元数据。 |

导出从已提交的工程资产取数，目录中的结果和网格来源由同一份已打开的工程快照校验。目标扩展名须匹配所选格式，目标路径须在工程的 `assets/` 和 `runs/` 之外。工程服务在写出前及最终发布前核对目标身份。目标发生变化、转换失败或发布前收到取消时，已有文件保持有效。

## 解析、导入和导出

| 职责 | 实现归属 |
|---|---|
| 解析 | [`panta-file-exchange/src/parser/`](../../crates/panta-file-exchange/src/parser) 定义各格式的解析器与共享数据契约。STL 模块直接解码字节，STEP / VTU 模块检查原生后端解码后的数据。 |
| 导入 | [`panta-file-exchange::import`](../../crates/panta-file-exchange/src/import.rs) 识别格式，管理来源快照，调用解析器并提供可提交的格式数据。[`panta-core::ProjectService`](../../crates/panta-core/src/project/import.rs) 协调预览、确认、取消、工程修订和持久化。 |
| 导出 | 工程服务选择并验证资源，[`panta-file-exchange::export::write`](../../crates/panta-file-exchange/src/export.rs) 按输入类型分派。STL 和索引或体网格 VTU 在 Rust 写出，VTU 写出器共用 [`parser::vtu` 的数据契约](../../crates/panta-file-exchange/src/parser/vtu.rs)。STEP 和 Fill VTU 通过注入的编码后端写出。 |
| 重库适配 | [`panta-ffi`](../../crates/panta-ffi/src/lib.rs) 接受同步 CXX 后端，由 Rust 在工作线程调用 [`FileExchangeBackend`](../../native/bridge/src/file_exchange_backend.cpp)。C++ 保有 OCCT、VTK 类型与异常，返回自有几何或文件数据。 |
| 网格与显示 | `panta-mesh` 持有网格领域类型与内部网格编解码。VTU 结果按需读取字段块，在当前会话内复用最近网格的紧凑显示几何与原始索引映射。VTK 将点场和单元场分别绑定到相应的顶点和三角面。 |

新增外部格式时，在导入入口登记扩展名和分派，在格式解析器实现解码或数据校验，在相应写出器实现编码，沿用工程服务的资产、修订与发布接口。需要原生库时，通过现有 CXX 后端接入。回归测试覆盖来源变化、格式错配、字段关联、重开工程、取消及覆盖保护。见 [工程集成测试](../../tests/rust/project.rs)和 [桌面桥接测试](../../tests/cpp/bridge/project_view_model_test.cpp)。

## 规划中的格式

Legacy VTK `.vtk`、IGES、VTP、PVD、并行 VTK 与 VTKHDF 仍在规划。IGES 目前只有扩展名识别。
