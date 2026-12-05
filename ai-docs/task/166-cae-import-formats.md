# 166 — 注塑工程与外部文件交换路线

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[160](160-step-geometry-import.md)、[162](162-result-history-across-mesh-revisions.md)、[163](163-geometry-mesh-and-result-export.md)、[164](164-indexed-pmesh-vtu.md)、[169](169-pvd-result-series-import.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 注塑主线

首期覆盖拿到零件或型腔、设定材料与工艺、生成与运行充填网格、重开历史作业并复核结果。外部读取器只负责交换语义，工程资产负责持久化。[网格与结果资产格式](../architecture/mesh-file-format.md)

| 优先级 | 数据与用途 | 支持范围 |
|---|---|---|
| 必须 | Panta 工程包 | `.panta` 连同 `.pbrep`、`.pmesh`、导入结果 `.presult` 和现有 Fill 作业归档，保证工程可搬移、重开与追溯。逐项验收产品已支持的几何、网格、材料与工艺参数、入口和边界定义、网格与作业绑定及结果帧。 |
| 必须 | 零件、型腔与表面网格交换 | STEP/STP 负责精确 CAD，STL 负责三角表面。以一个真实注塑零件核对单位、导入、划分、尺寸和回读。 [Moldflow CAD 入口](https://help.autodesk.com/cloudhelp/2025/ENU/MoldflowInsight-CLC-NewUser/files/Import-and-Export/Supported-model-import-formats/MoldflowInsight_CLC_NewUser_Import_and_Export_Supported_model_import_formats_Autodesk_Moldflow_Design_Link_html.html) · [Moldex3D CAD 入口](https://www.moldex3d.com/products/software/moldex3d/) |
| 必须 | 体网格与充填结果交付 | VTU 作为首选。按作业导出 `.pvd` 和 VTU 帧，让 ParaView 播放完整时间轴。选用充填率、压力及可用的温度场验证，保留点或单元关联、单位、时间和原网格修订。 [VTU 往返 164](164-indexed-pmesh-vtu.md) · [PVD 导入导出 169](169-pvd-result-series-import.md) |
| 首批补齐 | 表面结果与老工具 | VTP 用于带标量的表面，Legacy `.vtk` 用于已确定的旧工具读写。 [VTP 168](168-vtp-surface-import.md) · [Legacy VTK 165](165-legacy-vtk-exchange.md) |
| 按需 | 注塑软件数据交接 | 两款软件之间优先交换 STEP/STL。只有 IGES 源的供应商使用 [IGES 167](167-iges-geometry-import.md)。需要外部结果对比时，从带可验证网格编号的 [Moldflow XML 171](171-moldflow-results-import.md) 或 [历史曲线 CSV 172](172-molding-history-csv.md) 开始。 |
| 按需 | 大结果文件和并行分块 | [并行 VTK 170](170-parallel-vtk-import.md) 用于实际提供多个网格分块的来源。[VTKHDF 173](173-vtkhdf-exchange-evaluation.md) 在客户数据和目标 ParaView 版本上与 VTU/PVD 比较后选用。 |

体素 CT 的 `.vti`、结构化 `.vtr` / `.vts` 在相应工作流出现时立项。纤维取向、残余应力和翘曲到结构求解器的接口按用户选定的一个下游工具验证完整数据映射。Moldflow 与 Moldex3D 都提供结构分析接口，其输入资产与结果映射独立于通用求解器文件读取。 [Moldflow → Abaqus](https://help.autodesk.com/cloudhelp/2026/ENU/MoldflowInsight-CLC-NewUser/files/Import-and-Export/About-exporting-models-and-files/MFLO_ABOUT_INTERFACING_TO_ABAQUS_FOR_3D_MESHES.html) · [Moldex3D FEA Interface](https://www.moldex3d.com/products/software/moldex3d/solution-add-on/fea-interface/)

## 验收与验证

- [ ] 用注塑夹具验证 STEP 或 STL 导入、划分、配置、工程搬移重开、作业和结果绑定。
- [ ] 在目标 ParaView 版本验收完整作业的 VTU/PVD。核对时间、字段关联、原网格修订及迁移后的可读性。
- [ ] 支持范围随每批实际验收记录发布，涵盖后端、文件版本、单位、支持的数据类别及未支持语义的诊断。

2026-12-05 按注塑流程收敛范围，保留 STL、STEP/STP、VTK 系列和有明确用途的 CAD、结果或曲线交接。泛 CAE 导入候选草案移出任务队列。独立新入口以各任务验收为准。
