# 161 — 预划分网格与外部结果导入

- 状态：done
- 阶段：CAE 导入扩展
- 依赖：[088](088-mesh-asset-sidecar-storage.md)、[138](138-vtu-mesh-inspection-export.md)、[146](146-solid-3d-gui-filling.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 目标与现状

导入已划分网格时保留其连接关系、单元类型和可识别的区域/边界。导入已有结果的文件时，直接读取文件携带的网格与结果场。转成可随工程搬移和重开的内部资产。首期入口为 `.vtu`。

Panta 可导出 Tet4 VTU，也能从本地 Fill 作业的 VTU 读取指定场进行外表面显示。已有 reader 按 Fill 语义要求 `fill_fraction`，它只返回显示快照。普通导入尚没有接受任意 VTU 网格与结果场的持久化入口。

[External / 非本仓库] `vtk-test` 的 `panta-io` 在提交 `0d7911c` 实现 VTU/VTP/VTK、OBJ/PLY，以及 PVD、部分 OpenFOAM/CGNS 的网格和结果路线。VTU reader 将拓扑和 `PointData` / `CellData` 转成 `RawGrid`，工程层可发布 `.pmesh` 和以网格摘要绑定的 `.presult`。支持范围受实现限制，例如独立 VTU reader 只收一个 `Piece`，PVD 时间序列要求固定拓扑。参考其夹具、数组校验和发布次序，重新核对 Panta 的领域结构和依赖图。 [VTU reader](https://github.com/Yuki-Nagori/vtk-test/blob/0d7911c244d9d531ad00bfb7db681d7d2be6eab1/crates/panta-io/src/import/formats/vtk_xml.rs) · [结果提交](https://github.com/Yuki-Nagori/vtk-test/blob/0d7911c244d9d531ad00bfb7db681d7d2be6eab1/crates/panta-core/src/project/import.rs#L276) · [PVD 播放](https://github.com/Yuki-Nagori/vtk-test/blob/0d7911c244d9d531ad00bfb7db681d7d2be6eab1/ai-docs/task/033-playback-time-series-results.md)

## 范围与实施顺序

1. 以 Panta 锁定的 VTK IOXML adapter 和 `vtk-test` 的 Rust VTU reader 做短验证，按编码/压缩、点和单元顺序、资源上限和依赖边界确定一条长期读取路径。现有 VTK SDK 已提供 IOXML。参考 VTK 9.7.0 的 VTU 拓扑与属性规范，查阅日期为 2026-12-05。 [VTK XML 格式](https://docs.vtk.org/en/v9.7.0/vtk_file_formats/vtkxml_file_format.html#unstructuredgrid)
2. 首期闭环支持保留现有领域契约能表达的单型腔 Tet4 和三角表面；对更广的单元和混合网格列出样例与诊断，再验证需要的内部数据模型。只有满足求解网格、区域、边界和入口约束的资产才允许绑定 Solid 3D。显示派生三角化不改变求解用连接关系。没有单位时保留未知状态或由用户明确确认。保留文件已声明且可解释的坐标单位与区域/边界标签。
3. 网格写入内部 Mesh 资产。存在结果数组时生成与精确 mesh ID / revision / digest 关联的版本化结果资产。首期支持节点和单元标量，保留名称、关联、分量、字段单位及缺失值语义。缺少元数据、未知数组或场长度不符时给出诊断，未支持的数据不被默认为 Fill。一般 VTU 结果只具备文件内已有的场数据，只有输入明确给出时间、边界或材料等信息时才保存其语义。文件路径保留为来源信息。
4. 在工程层同时校验、发布 mesh 与可用结果后提交清单。复用已发布资产、自包含重开、后台和取消语义。外部结果独立于 Panta 运行作业与分析网格绑定。结果入口走 [HTML 原型](../../prototypes/shell/README.md)，实际加载不启动求解器。

后续候选为 `.vtp`、legacy `.vtk`、固定网格的 `.pvd` 系列及其他有明确数据需求的求解器格式。时间步、截面场及渲染性能与 [143](143-fixed-mesh-scalar-result-playback.md) 协调。求解续跑、变化网格时间序列和并行 `.pvtu` 另立验证范围。

[163](163-geometry-mesh-and-result-export.md) 负责将这里发布的网格及结果重新写成可交换文件，并与导入建立回读验收。

## 验收

- [x] 无字段 VTU 的体/表面连接关系可在导入后核对。有效 Tet4 保留单元数、体积和可识别分组，导入时不触发 Netgen。
- [x] 含节点标量和单元标量的 VTU 可直接选场显示。值与原节点/单元对应。非填充率场也可加载。源文件移走后重开仍可加载内部资产。
- [x] 文件损坏、未支持单元或字段、数组长度错误、越界与写入失败有明确诊断。禁止发布缺失拓扑或字段错配的资产。失败保留原工程；允许导入其余有效字段时明确列出跳过项。
- [x] 用 [138](138-vtu-mesh-inspection-export.md) 实际导出的 Tet4 VTU 和独立构造的标量夹具分别验收，并核对当前 Fill 作业结果播放和 STL 导入回归。

## 研究与验证记录

- 2026-12-05：核对 Panta 的 [Fill 专用 reader](../../native/visualization/src/vtk/result_surface.cpp) 与 [工程网格存储](../architecture/application-and-storage.md)，以及 `vtk-test` 的 VTU 拓扑、字段读入和结果持久化路径。导入后的资产关系写入[网格架构](../architecture/mesh.md)。
- 2026-12-05：macOS arm64、Rust 1.99.0，在 `vtk-test` 根目录执行 `cargo test --offline --locked --target-dir /tmp/panta-study-vtk-test-target -p panta-io`，72 项通过，包含原生单元、VTU 节点和单元字段、PVD 拓扑一致性及异常输入。该结果验证参考 checkout 的读写能力。
- 2026-12-05：独立评审核对了参考仓库的结果持久化、当前 Fill reader 的输入限制及两者与规划的边界。

## 2026-12-05 实施

- macOS arm64 使用工程冻结的 VTK 9.7.0 对同一合成 Tet4 网格执行内存写出和读回。ASCII、内联二进制、附加 Base64、附加原始二进制均保持节点顺序、四面体连接和节点/单元标量。选用现有 VTK IOXML 做外部解码，Rust 校验并发布工程资产。
- [VTU 导入原型](../../prototypes/shell/open-project/open-project.html?import&example=vtu)展示网格类型、原文件结果场与未知单位确认。[已导入的结果原型](../../prototypes/shell/imported-project/imported-project.html?external-result)供切换节点场与单元场。两者仅使用合成数据，确认后迁移 QML。
- 用户已确认原型。QML 保留显式单位确认、可识别场清单和零件下的“导入结果”。原型逻辑验证覆盖已有单位、缺单位、纯网格、结果跳转和 STEP 路径。
- 首期读取独立 VTU 的一个 `Piece`。可识别的网格为 Tri3、Tet4，以及同时提供完整外边界三角形的 Tet4。保留原始索引网格、`region_id`、`boundary_group_id` 和 `source_face_id`，支持点和单元标量。暂不支持的数组在预览中列出，包括多分量、未命名和超过精确浮点表示范围的整数数组。当前读取限制为 256 MiB 源文件、1000 万点、1000 万单元和 3200 万个场数组值。
- 存储使用 `.pgrid` v1、绑定网格身份的 `.presult` v1，以及用于显示和适用分析的 `.pmesh`。未知坐标单位由用户选择，工程坐标保存为毫米。分析绑定变化和显式重划分保留已导入的结果网格。
- macOS 真实窗口直接导入 Panta 工具生成的检查 VTU，识别 125 个 Tet4 和文件的毫米单位；另导入合成标量 VTU，切换节点温度和单元压力，实际色标分别显示 290–320 和 125。验收窗口已关闭。
- macOS arm64 的 Cargo 构建通过。`cargo test --locked -p panta-import -p panta-core -p panta-ffi --lib` 通过 204 项。托管 CTest 的 VTU 撤源重开和重划分回归、STEP 导入回归、`Qml.ShellModuleLoads` 均通过。另用合成数据复验四种编码以及过短和过长的场数组、非法索引和不支持的单元。
- 独立评审发现首次导入的体网格与显示表面同修订时重开失败，且原网格作显式再划分的准入与界面不一致。两项均修复并复核通过。重划分保留原字段与原始网格，拾取入口一致恢复零件几何。
