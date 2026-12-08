# 166 — 注塑工程与外部文件交换路线

- 状态：planned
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

- [ ] 用注塑夹具验证 STEP 或 STL 导入、划分、配置、工程搬移重开、作业和结果绑定。
- [ ] 在目标 ParaView 版本验收完整作业的 VTU/PVD。核对时间、字段关联、原网格修订及迁移后的可读性。
- [ ] 支持范围随每批实际验收记录发布，涵盖后端、文件版本、单位、支持的数据类别及未支持语义的诊断。

2026-12-06 将交换路线收敛为 Panta 工程包、STEP/STP、STL、VTK 系列及按需的 IGES。移除两项第三方结果和历史曲线交换计划。各格式入口以对应任务验收为准。

同日核对任务 164–173 的索引编号、文件名和本地链接。仓库根目录的个人调研目录由 Git 忽略。

现有 GUI File Exchange 的导入和导出共用 Rust 格式分派，并按格式拆分实现，见 [178](178-polymorphic-file-exchange.md)。后续交换格式沿用该入口。

2026-12-08，同步当前外部格式的权威文档入口。整套注塑工程搬移和完整充填作业的交换按本任务验收。[File Exchange 文件交换](../architecture/file-exchange.md)
