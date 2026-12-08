# 166 — 注塑工程与外部文件交换路线

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[160](160-step-geometry-import.md)、[162](162-result-history-across-mesh-revisions.md)、[163](163-geometry-mesh-and-result-export.md)、[164](164-indexed-pmesh-vtu.md)、[169](169-pvd-result-series-import.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-08

## 注塑主线

首期覆盖拿到零件或型腔、设定材料与工艺、生成与运行充填网格、重开历史作业并复核结果。本文记录注塑主线的取舍和端到端验收。现有导入和导出范围、数据约束及入口以 File Exchange 架构为准，工程持久化以网格与结果资产格式为准。[File Exchange 文件交换](../architecture/file-exchange.md) · [网格与结果资产格式](../architecture/mesh-file-format.md)

| 优先级 | 数据与用途 | 支持范围 |
|---|---|---|
| 必须 | Panta 工程包 | `.panta` 连同 `.pbrep`、`.pmesh`、导入结果 `.presult` 和现有 Fill 作业归档，保证工程可搬移、重开与追溯。逐项验收产品已支持的几何、网格、材料与工艺参数、入口和边界定义、网格与作业绑定及结果帧。 |
| 必须 | 零件、型腔与表面网格交换 | STEP/STP 负责精确 CAD，STL 负责三角表面。以一个真实注塑零件核对单位、导入、划分、尺寸和回读。 |
| 必须 | 体网格与充填结果交付 | VTU 作为首选。按作业导出 `.pvd` 和 VTU 帧，让 ParaView 播放完整时间轴。选用充填率、压力及可用的温度场验证，保留点或单元关联、单位、时间和原网格修订。 [VTU 往返 164](164-indexed-pmesh-vtu.md) · [PVD 导入导出 169](169-pvd-result-series-import.md) |
| 首批补齐 | 表面结果与老工具 | VTP 用于带标量的表面，Legacy `.vtk` 用于已确定的旧工具读写。 [VTP 168](168-vtp-surface-import.md) · [Legacy VTK 165](165-legacy-vtk-exchange.md) |
| 按需 | 供应商 CAD 交换 | 优先使用 STEP/STP。仅有 IGES 的供应商使用 [IGES 167](167-iges-geometry-import.md)。 |
| 按需 | 大结果文件和并行分块 | 以 File Exchange 的实际支持范围为准。[File Exchange 文件交换](../architecture/file-exchange.md) |

体素 CT 的 `.vti`、结构化 `.vtr` / `.vts` 在相应工作流出现时立项。纤维取向、残余应力和翘曲到结构求解器的接口按用户选定的一个下游工具验证完整数据映射。输入资产与结果映射按结构分析接口单独验收。

## 验收与验证

- [x] 用注塑夹具验证 STEP 或 STL 导入、划分、配置、工程搬移重开、作业和结果绑定。
- [x] 在目标 ParaView 版本验收完整作业的 VTU/PVD。核对时间、字段关联、原网格修订及迁移后的可读性。
- [x] 支持范围随每批实际验收记录发布，涵盖后端、文件版本、单位、支持的数据类别及未支持语义的诊断。

### 本轮验收范围

在现有桌面和导出入口验证注塑夹具、求解作业、工程整组搬移与 ParaView 6.2.1 回读。按作业选定的网格比较迁移前后的标识、修订、入口、工艺、帧时间和字段。实际求解与合成测试分别记载。私有几何、求解器和作业产物只在临时目录使用。现有界面和格式契约适用，无需修改或重做 HTML 原型。

### 2026-12-08 验收结果

- macOS arm64，以 `cargo build --locked` 构建基于 `c89cf58c` 的应用。用 `panta-cli stl import <工程.panta> <来源.stl> --units millimeters` 将本地带柄杯夹具保存为工程表面。来源 STL 的坐标范围为 90 × 66 × 65 mm，与工程清单中的单位和尺寸一致。在真实窗口以 1.50 mm 全局网格边长生成并绑定 r3，得到 17,409 个节点、51,979 个 Tet4。确认工艺和浇口后运行现有本地 Fill 求解器，达到 100% 目标。作业带警告完成，日志记录有接受步到达迭代上限。
- 关闭应用，保留搬移前快照，将工程整组移到带空格的新目录并撤走临时 STL 副本。比较清单、网格资产、材料选择、确认的工艺、浇口、归档输入和 25 帧字节摘要，搬移前后均一致。r3 网格绑定、浇口及入口面与作业来源匹配。在求解器路径不可用的实窗中重开工程，核对材料选择、工艺、浇口及历史状态，切换充填率、压力和温度，从 0.000 s 播放到 2.197 s 终帧。
- 桌面材料选择与作业输入各自持久化。工艺的四项覆盖值经单位转换后与归档输入匹配。该本地 Fill 输入沿用运行配置的材料模板，目录搬移测试确认工程中的材料选择可重开。求解输入边界见[本地求解器](../architecture/solver-integration.md#请求与事件语义)。
- 对搬移后的工程执行 `panta-launcher export list <工程.panta> --results` 和 `panta-launcher export fill-series <工程.panta> <零件ID> <作业ID> <输出.pvd>`。再搬移 PVD 与其帧目录，通过官方 ParaView 6.2.1 的 `pvpython --no-mpi --disable-registry` 回读 25 帧，确认相对引用在新路径全部有效。时间轴与归档逐项相同，含 0 s 初始帧、23 个普通帧和 2.1965077790485075 s 终帧。
- ParaView 对比每一帧的原始归档与导出文件，节点和单元顺序、坐标、连接、单元类型、字段名称、关联、分量、元组数和数值均一致。样本包含七个单元场。所有导出帧的 `panta_mesh_revision=3`、`panta_mm_per_unit=1000` 和 `TimeValue` 均匹配。充填率、压力和温度标签分别为 `1`、`Pa` 和 `K`，其余四个场未提供 VTK 单位标签。
- 定向 CTest 31 项通过，覆盖 STEP/IGES 读取与诊断、工程 `.pbrep` 重开、VTU、VTP、Legacy VTK、PVTU/PVTP、PVD 及结果 `.presult` 重开，以及历史网格的结果导出。另执行 `cargo test --locked -p panta-file-exchange -p panta-cli`，56 项通过，5 项性能测试维持忽略。实际作业的外部回读使用 ParaView，独立回归夹具覆盖 Panta 的 PVD 回导。
- 用仓库盒体和纯离散 AP242 样本分别以 `.stp` 后缀执行 `panta-launcher mesh generate <工程.panta> <来源.stp> 1.5`。盒体生成网格，纯离散样本以退出码 2 返回需要单个有效闭合实体的诊断，工程清单字节未变。经源码核对的 STEP/STP 和 VTU 网格准入、Fill VTU 元数据已纳入[文件交换架构](../architecture/file-exchange.md)。
- 分领域检查复核了搬移前后摘要、ParaView 逐帧结果、测试日志，以及网格准入和求解输入的源码。最终独立评审核对完整文档差异、链接和任务索引，无阻塞发现。

## 工作记录

2026-12-06 将交换路线收敛为 Panta 工程包、STEP/STP、STL、VTK 系列及按需的 IGES。移除两项第三方结果和历史曲线交换计划。各格式入口以对应任务验收为准。

同日核对任务 164–173 的索引编号、文件名和本地链接。仓库根目录的个人调研目录由 Git 忽略。

现有 GUI File Exchange 的导入和导出共用 Rust 格式分派，并按格式拆分实现，见 [178](178-polymorphic-file-exchange.md)。后续交换格式沿用该入口。

2026-12-08，同步当前外部格式的权威文档入口。整套注塑工程搬移和完整充填作业的交换按本任务验收。[File Exchange 文件交换](../architecture/file-exchange.md)
