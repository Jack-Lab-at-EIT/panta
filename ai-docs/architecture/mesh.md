# 网格模型、Gmsh 与 Mesh IR

[架构总览](README.md)

## 注塑分析的网格类型

| Panta 选项 | 单元与几何表示 |
|---|---|
| Solid 3D | 四节点线性四面体（Tet4）填充型腔体积。每个四面体有四张三角形面，暴露在网格外表面的面可归入入口、模壁等边界组。 |
| Dual Domain | 三节点三角形（Tri3）覆盖零件外表面。相对表面上的面元进行匹配，局部厚度由两侧匹配表面之间的距离表征，用于薄壁分析。 |
| Midplane | 三节点三角形（Tri3）布置在零件的中面，以中面和厚度表示薄壁件。 |

线性三角形和四面体的维数、节点及连接关系可查阅 VTK 类参考中的 `vtkTriangle` 和 `vtkTetra`。相对表面的匹配与厚度计算见 P. K. Kennedy 的博士论文《Practical and scientific aspects of injection molding simulation》（Eindhoven University of Technology，2008），第 3 章。

STL 导入保存三角面外壳。Solid 3D 充填交接使用单型腔 `TetMesh`，同时包含体四面体和外边界三角形。Dual Domain 需要成对表面与厚度关系，Solid 3D 需要体单元连接。导入后在 `Home → Create` 的类型下拉或 Mesh Tool 中选择目标分析类型，两处共用清单 `analysis_mesh_types` 中的零件设置。STL 和适合划分的 STEP 可生成体网格，符合充填条件的 VTU 可使用已有四面体。未选择时仍可查看已导入的网格与结果。见 [Mesh Tool 分析类型](../task/172-mesh-analysis-type.md) 和 [3D 充填网格交接](../task/136-molding-solver-mesh-handoff.md)。

## 自有 Mesh IR

网格模块拥有独立于 Gmsh 和 VTK 的中间表示（Mesh IR）。基本信息包括节点坐标、单元类型与连接关系、节点/单元 ID、区域与边界分组、单位、来源几何修订及生成参数。

混合单元必须明确各单元的类型和局部节点顺序；边界面、体单元及其对应关系应可验证。索引宽度、浮点精度和内存布局在实现时依据规模确定并写入格式说明，不能依赖某个库的隐式默认值。

权威 Mesh IR、体网格校验与总体积计算由 `panta-mesh` 持有。Rust 监督网格 worker、转换网格数据并归一化边界方向。原生适配器负责 OCCT 几何准备和 Gmsh 计算。`panta-file-exchange` 读取并解码 STL，生成 `panta-mesh::SurfaceMesh`。VTK 只接收已提交快照。职责与依赖方向见 [适配边界](native-domain-boundaries.md)。

## 文件导入的内部表示

统一导入入口按实际数据决定输出资产。几何、网格和结果可以同时存在，并通过来源与修订相互关联。

| 输入携带的数据 | 工程内部数据与动作 |
|---|---|
| CAD 几何 | 保存几何资产，按需要准备显示三角化。后续由用户启动网格划分。首期 STEP / STP 见 [160](../task/160-step-geometry-import.md)。 |
| 既有表面或体网格 | 保存原有单元类型和连接关系到 Mesh 资产，保留可解释的区域和边界信息。派生外表面供显示。可用于分析的范围由内部单元模型和求解器准入共同限定。 |
| 网格和结果数组 | 一并导入网格和字段。每组结果绑定精确网格 ID、修订和摘要。保留节点/单元关联、分量、单位和可验证的时序元数据。首期 VTU 见 [161](../task/161-mesh-and-result-import.md)。 |

VTU 的 `PointData` / `CellData` 可以同时或分别出现，也可以只有几何和单元。读取内容后再确定可展示字段。对不支持的单元或数组报告具体项，已支持的结果字段与原网格顺序保持一致。只有在独立验证节点和单元映射后才能跨数据表示重排字段。[VTK 9.7.2 XML 格式](https://docs.vtk.org/en/v9.7.2/vtk_file_formats/vtkxml_file_format.html#unstructuredgrid)

VTU 的 `.pmesh` v3 保存毫米坐标、原始节点和单元顺序及适用的区域与边界标签。`.presult` v2 按字段保存标量，记录点或单元关联、单位与时间，并绑定网格 ID、修订和摘要。单型腔 Tet4 的分析引用与导出、显示共用拓扑。索引导入时记录闭合边界的重划分资格，已有清单可按来源资产补算。重新划分时另存体网格修订，导入场继续在原始网格上显示。[网格与结果资产格式](mesh-file-format.md)

## 从 STL 到显示和计算的路线

```text
STL source asset → panta-file-exchange → panta-mesh::SurfaceMesh（Rust 权威）
                                      ├─ A. 直接显示：批量 CXX 快照 → C++ vtkPolyData → VTK
                                      ├─ B. 几何修复任务（规划）：C++ OCCT adapter → faceted B-rep
                                      │       → Rust 提交新 GeometryAsset / revision
                                      │       → OCCT 三角化 → vtkPolyData → VTK
                                      └─ C. 体网格任务：独立 worker → Gmsh C++ API
                                              → panta-mesh 体 Mesh 校验 / 提交
                                              → 外边界 vtkPolyData 与边线 → VTK
```

Rust 拥有资产身份、来源 revision、转换 / 网格任务策略、领域参数和成功提交；C++ adapter 调用 OCCT 并管理 native 所有权。Gmsh 划分和优化网格，Rust 管理交换和工程状态。VTK 负责显示对象与 GPU 生命周期。场景 A 使用单个批量快照，不让 QML 持有数组，也不将 VTK 类型穿过 Rust。当前 SurfaceMesh 以每个三角面三个 f64 顶点表示；C++ 直接生成面法线，绕过 VTK 上重复拆点 / 三角化的处理。

场景 B 从 STL 三角面重建的是离散面片构成的 faceted B-rep；这不会恢复原始 CAD 的解析曲面、参数和设计历史。需要曲面拟合或拓扑修复时，任务必须定义容差、诊断、实体有效性、失败保留旧 GeometryAsset 和映射失效行为。GeometryAsset 的 ID 与 revision 由 Rust 持有；C++ OCCT shape 是运行期 native 对象，不能当成跨 FFI 的 Rust 领域对象。

场景 C 从当前零件已提交的毫米制 `SurfaceMesh` 旁置文件读取表面，冻结来源修订和全局边长。固定 SDK 先建立几何边与三角形表面网格，再划分四面体。开放或绕序不一致的外壳被拒绝。Rust 校验并提交独立的体网格旁置文件，工程索引记录来源零件、表面修订及摘要。预览只读取该体网格的外边界三角形，内部四面体仍在工程资产中。

STEP 路径复用任务 126 的运行期 shape 仓库。任务 135 冻结 STEP 内容和生成参数，geometry adapter 从同一份字节导入一次。worker 在进程内将 `ShapeRef` 的原生几何和来源面交给 Gmsh。Gmsh 生成四面体后，Rust 校验唯一体区域、完整外边界和边界组映射，再提交 `TetMesh`。工程持久化边界组到来源面序号的映射，关联来源 SHA-256 与生成修订。每次重导入重新建立面映射，`ShapeRef` 由计算进程释放。

工程 `.panta` 保存 `mesh_assets` 索引，载荷通过工程内相对路径引用。打开工程读取索引，激活页签时加载网格。`.pmesh` v3 的表面载荷共享坐标位模式相同的节点，保留每个三角形的顺序与绕序。当前显示投影按面展开，坐标为 72 字节/面，带精确曲面法线的资产增加 36 字节/面。读取按[网格与结果资产格式](mesh-file-format.md)校验版本、摘要与载荷。新导入不复制来源 STL。

## 生成流程

首期工程级生成从 CLI 接收一个闭合单型腔 STEP，发布可追溯的网格修订。参见 [135 STEP 注塑型腔四面体网格](../task/135-step-volume-mesh-for-molding.md)。实际注射位置与目标网格修订的绑定由 [136 3D 充填求解器网格交接](../task/136-molding-solver-mesh-handoff.md) 定义。

CLI 和桌面均冻结输入修订及网格参数，再转换为 Mesh IR 并事务发布。[141](../task/141-background-step-mesh-operations.md) 记录桌面后台生成和预览。零件没有显式绑定时，分析优先使用可直接分析的导入 Tet4，否则使用最新的原始来源生成网格。用户显式选择的有效绑定会持续生效，直到再次选择。质量摘要引用已发布的网格修订。

Rust 监督完成几何准备、Gmsh 计算和候选校验的单个网格 worker，并通过版本化回执交接数据。取消与超时由监督器处理。

Gmsh 4.15.2 划分精确几何的单型腔 Tet4。worker 通过同一原生形状的面图索引绑定 Gmsh 标签，并与体域边界面集合核对。产物以来源 CAD 面序号存储边界组，来源几何修订、最大边长与后端配方一起决定已发布网格是否可复用。[进程交接](processes.md#桌面网格子进程) · [替代范围](../task/201-gmsh-mesh-backend.md)

工程树按来源零件列出当前分析网格和历史修订。目录后台核对每一修订的文件头与有界计数前缀，只有当前绑定的单元数进入 Mesh 任务。预览时才完整校验载荷。目录或预览确认资产不可读时，工程树将该修订标为不可用，保留当前视口与分析绑定。预览确认的错误保留在工程会话内，重新打开工程时重新检查。显式绑定才切换后续分析输入。参见 [147](../task/147-volume-mesh-revisions.md) 和 [208](../task/208-health-findings.md)。

最初提供全局尺寸等少量可解释参数；局部加密、曲率控制等选项在验证后逐步增加。界面显示参数单位、有效范围和预计代价，避免暴露未经封装的库内部配置。

生成期间保留当前有效网格。取消、失败或输入几何已变更时，丢弃或隔离候选输出。成功提交后刷新视口并重新评估后续分析绑定。历史结果继续引用原来的网格修订。

## 有效性与质量

至少检查连接索引范围、非有限坐标、重复/退化单元、单元方向、区域分组完整性，以及适用于目标分析的体积或面积条件。质量指标及阈值必须声明适用单元类型，不能用一个未定义的“quality”数字覆盖所有网格。

[137 四面体网格质量统计](../task/137-tetrahedral-mesh-quality.md) 对已提交网格计算最小内二面角、半径比和最差单元编号。[138 VTU 检查导出](../task/138-vtu-mesh-inspection-export.md) 可导出指定修订的四面体、外向边界三角形及其区域和分组。VTU 的 `region_id`、`boundary_group_id` 与 `source_face_id` 在对应单元有效，`-1` 表示不适用。字段数据保存网格修订、毫米换算和 32 字节来源 SHA-256。

几何到网格的边界映射是分析配置的关键资产。记录每个分组对应的几何实体和网格实体；转换后验证分组没有意外丢失。生成完成不等于适合所有求解器，还需经过求解器能力和单元支持检查。

## 显示与缓存

[139 任意平面切片](../task/139-tetrahedral-plane-section.md) 从已保存的四面体修订提取平面交截，共用相邻单元交点。切片 VTU 记录单位法向、投影区间比例、网格来源及 `source_tetrahedron_id` 和 `region_id`。这些标签可把切片三角形关联回体单元。

体网格可派生外表面用于高效显示，裁剪和截面可按需要访问体单元。[140](../task/140-resident-mesh-section-scheduling.md) 规划在网格修订激活时完整读入并校验，在相机操作和切片拖动期间复用进程内快照。显示缓存按网格修订和显示参数失效，工程网格保持权威分析输入。

验收覆盖一个简单闭合实体、失败/取消场景、边界映射和存储往返。性能指标在有代表性样例后设定，不在当前文档承诺未经测量的规模或速度。

## 工程资产导出

导出从已提交的工程资产、指定网格修订或所选结果帧取数。显示抽稀、色图平滑和当前分析网格绑定属于独立的显示或分析状态，结果文件保留源网格上选定字段的数值与关联。各入口的输出格式、单位与覆盖规则见 File Exchange。[File Exchange 文件交换](file-exchange.md)
