# 网格模型、Netgen 与 Mesh IR

[架构总览](README.md)

## 自有 Mesh IR

网格模块拥有独立于 Netgen 和 VTK 的中间表示（Mesh IR）。基本信息包括节点坐标、单元类型与连接关系、节点/单元 ID、区域与边界分组、单位、来源几何修订及生成参数。

混合单元必须明确各单元的类型和局部节点顺序；边界面、体单元及其对应关系应可验证。索引宽度、浮点精度和内存布局在实现时依据规模确定并写入格式说明，不能依赖某个库的隐式默认值。

当前权威 Mesh IR、STL 解码、体网格校验与总体积计算在 `crates/panta-mesh/`。`native/mesh/` 调用 Netgen，将库对象转换成明确命名的 native DTO，再经 CXX 委托 Rust 校验。C++ 只保留库结果转换、安全边界检查与局部节点顺序归一化；它不再保存第二套领域校验规则或重复计算网格总体积。STL 文件读取由 `panta-import` 编排、`panta-mesh` 解码，VTK 只接收已提交快照。职责与依赖方向见 [适配边界](native-domain-boundaries.md)。

## 从 STL 到显示和计算的路线（A 已有，B/C 规划）

```text
STL source asset → panta-import → panta-mesh::SurfaceMesh（Rust 权威）
                                      ├─ A. 直接显示：批量 CXX 快照 → C++ vtkPolyData → VTK
                                      ├─ B. 几何修复任务（规划）：C++ OCCT adapter → faceted B-rep
                                      │       → Rust 提交新 GeometryAsset / revision
                                      │       → OCCT 三角化 → vtkPolyData → VTK
                                      └─ C. 体网格任务（STL 路径规划）：C++ Netgen adapter → native DTO
                                              → panta-mesh 体 Mesh 校验 / 提交
                                              → vtkUnstructuredGrid → VTK
```

Rust 拥有资产身份、来源 revision、转换 / 网格任务策略、领域参数和成功提交；C++ adapter 调用 OCCT / Netgen，将领域选项映射为库参数、转换输入输出并管理 native 所有权；VTK 只承担显示对象与 GPU 生命周期。Netgen 可执行表面和体网格生成及相应网格优化；这些能力不等同于对原始 CAD 几何做 B-rep 修复。场景 A 使用单个批量快照，不让 QML 持有数组，也不将 VTK 类型穿过 Rust。当前 SurfaceMesh 以每个三角面三个 f64 顶点表示；C++ 直接生成面法线，绕过 VTK 上重复拆点 / 三角化的处理。

场景 B 从 STL 三角面重建的是离散面片构成的 faceted B-rep；这不会恢复原始 CAD 的解析曲面、参数和设计历史。需要曲面拟合或拓扑修复时，任务必须定义容差、诊断、实体有效性、失败保留旧 GeometryAsset 和映射失效行为。GeometryAsset 的 ID 与 revision 由 Rust 持有；C++ OCCT shape 是运行期 native 对象，不能当成跨 FFI 的 Rust 领域对象。

场景 C 的 STL 路径仍按明确 `SurfaceMesh` revision 与参数快照规划。固定 SDK Netgen 6.2.2604 的 `nglib.h` 提供 `Ng_STL_NewGeometry` / `Ng_STL_AddTriangle` / `Ng_STL_InitSTLGeometry` 接收三角面、`Ng_STL_GenerateSurfaceMesh` 生成表面网格，再由 `Ng_GenerateVolumeMesh` 生成体网格的 API 路径；这证明 C++ adapter 有直接传入三角面数据的 API 边界，但不证明任意 STL 都闭合、可定向或可成功生成体网格，需通过真实失败样例验收。Netgen 只在 C++ adapter 中运行；输出经 native DTO 交 Rust `panta-mesh` 校验，再按新资产 revision 提交为体 Mesh。

STEP 路径复用任务 126 的运行期 shape 仓库。任务 135 冻结 STEP 内容和生成参数，geometry adapter 从同一份字节导入一次。Netgen 通过 `ShapeRef` 生成四面体，Rust 校验唯一体区域、完整外边界和边界组映射，并提交 `TetMesh`。工程持久化边界组到来源面序号的映射，关联来源 SHA-256 与生成修订。每次重导入重新建立面映射，`ShapeRef` 由当前进程释放。

Netgen API 依据：[v6.2.2604 `nglib.h`](https://github.com/NGSolve/netgen/blob/v6.2.2604/nglib/nglib.h)。最终能否对特定输入直接体网格化，仍由未来网格任务的封闭性、方向、容差及失败诊断测试决定。

Mesh IR 的旁置持久化和页签按需读取由 [088](../task/088-mesh-asset-sidecar-storage.md) 实施：schema 4 的 `.panta` 保存 `mesh_assets` 索引，Mesh payload 以工程内相对路径引用，打开工程不把网格读入内存。`panta-mesh` 定义与 VTK / Netgen 无关的 sidecar v2 编解码，显式写入 Mesh 类型、毫米单位、元素数量、f64 坐标 / 连接字段、Zstandard codec 和压缩 payload SHA-256；损坏、未知版本 / codec、摘要错误或越出工程根的引用会失败。SurfaceMesh sidecar 保留当前三角面 IR 的完整 f64 顶点语义；解码流式构造领域 Mesh，不分配完整的未压缩 payload 副本。展开数据约 72 字节 / 面，文件压缩率随输入而变。Mesh 格式版本与索引不一致时拒绝作为当前资产使用。当前开发阶段不读取或迁移旧 schema；新导入不复制来源 STL。

## 生成流程

首期工程级生成从 CLI 接收一个闭合单型腔 STEP，发布可追溯的网格修订。参见 [135 STEP 注塑型腔四面体网格](../task/135-step-volume-mesh-for-molding.md)。实际注射位置与目标网格修订的绑定由 [136 3D 充填求解器网格交接](../task/136-molding-solver-mesh-handoff.md) 定义。

当前 CLI 冻结输入修订和网格参数，由 Netgen 适配器生成输出，再转换为 Mesh IR、检查有效性并一次性提交网格资产。[141](../task/141-background-step-mesh-operations.md) 规划桌面后台生成、诊断和导出，复用同一事务。质量摘要引用已发布的网格修订。

最初提供全局尺寸等少量可解释参数；局部加密、曲率控制等选项在验证后逐步增加。界面显示参数单位、有效范围和预计代价，避免暴露未经封装的库内部配置。

生成中不能覆盖当前有效网格。取消、失败或输入几何已变更时，丢弃或隔离候选输出；成功提交才触发视口刷新、工程 dirty 状态和旧 Study/结果的依赖失效检查。

## 有效性与质量

至少检查连接索引范围、非有限坐标、重复/退化单元、单元方向、区域分组完整性，以及适用于目标分析的体积或面积条件。质量指标及阈值必须声明适用单元类型，不能用一个未定义的“quality”数字覆盖所有网格。

[137 四面体网格质量统计](../task/137-tetrahedral-mesh-quality.md) 对已提交网格计算最小内二面角、半径比和最差单元编号。[138 VTU 检查导出](../task/138-vtu-mesh-inspection-export.md) 可导出指定修订的四面体、外向边界三角形及其区域和分组。VTU 的 `region_id`、`boundary_group_id` 与 `source_face_id` 在对应单元有效，`-1` 表示不适用。字段数据保存网格修订、毫米换算和 32 字节来源 SHA-256。

几何到网格的边界映射是分析配置的关键资产。记录每个分组对应的几何实体和网格实体；转换后验证分组没有意外丢失。生成完成不等于适合所有求解器，还需经过求解器能力和单元支持检查。

## 显示与缓存

[139 任意平面切片](../task/139-tetrahedral-plane-section.md) 从已保存的四面体修订提取平面交截，共用相邻单元交点。切片 VTU 记录单位法向、投影区间比例、网格来源及 `source_tetrahedron_id` 和 `region_id`。这些标签可把切片三角形关联回体单元。

体网格可派生外表面用于高效显示，裁剪和截面可按需要访问体单元。[140](../task/140-resident-mesh-section-scheduling.md) 规划在网格修订激活时完整读入并校验，在相机操作和切片拖动期间复用进程内快照。显示缓存按网格修订和显示参数失效，工程网格保持权威分析输入。

验收覆盖一个简单闭合实体、失败/取消场景、边界映射和存储往返。性能指标在有代表性样例后设定，不在当前文档承诺未经测量的规模或速度。
