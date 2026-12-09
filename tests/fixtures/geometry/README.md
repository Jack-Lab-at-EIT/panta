# 几何导入与修复夹具

夹具由 `tests/cpp/geometry/step_import_test.cpp`、`tests/cpp/bridge/file_exchange_test.cpp` 等测试消费。修改夹具时同步更新对应断言和下表。

| 文件 | 来源 | 单位 | 预期摘要（毫米） |
|---|---|---|---|
| `box_mm.step` | `BRepPrimAPI_MakeBox(0,0,0 → 10,20,30)` 经 OCCT 8.0.1 `STEPControl_Writer`（`STEPControl_AsIs`，`write.step.unit=MM`）写出 | `SI_UNIT(.MILLI.,.METRE.)` | source_unit=Millimetre、系数 1、bbox `(0,0,0)-(10,20,30)`、solids=1、faces=6、edges=12、候选根全部转移。经 OCCT 枚举的面 ID 0–5 分别位于 `x=0`、`x=10`、`y=0`、`y=20`、`z=0`、`z=30` |
| `box_mm_worker.brep` | 使用 OCCT 8.0.1，以 `panta::geometry::prepare_step_asset` 读取同目录的合成 `box_mm.step`，原样保存其 BinTools v4 B-rep。随仓库许可证分发 | mm | 同一闭合 10 × 20 × 30 mm 实体，用于直接启动三平台安装包中的网格子进程 |
| `sewable_cube_mm.step` | OCCT 8.0.1 将边长 1 mm 的立方体壳作为 `SHELL_BASED_SURFACE_MODEL` 写出 | `SI_UNIT(.MILLI.,.METRE.)` | bbox `(0,0,0)-(1,1,1)` mm，有 6 个精确面和 1 个闭合壳，来源无实体。修复后产生一个可划分体网格的实体 |
| `box_metre.step` | 同上，尺寸 `1000×1000×1000`，`write.step.unit=M` | `SI_UNIT($,.METRE.)` | source_unit=Metre、系数 1000、bbox `(0,0,0)-(1000,1000,1000)`、solids=1、faces=6、edges=12、候选根全部转移 |
| `thin_gate_mm.step` | 合成件，OCCT 8.0.1 融合 `20×12×1.5` 的板与从 `(9,5,1.5)` 起的 `2×2×1` 浇口，简化共面边后以 `STEPControl_AsIs` 写出 | `SI_UNIT(.MILLI.,.METRE.)` | 单实体、11 个面、体积 364 mm³，浇口顶面 `z=2.5`、面积 4 mm²。由工程网格与 VTU 测试共用 |
| `narrow_annular_sector_mm.step` | 本仓库合成件。OCCT 8.0.1 以 XY 平面的半径 20 和 20.5、扫角 1.4 rad 的同心圆弧和两条径向边构面，沿 +Z 挤出 8，以 `STEPControl_AsIs` 写出。随[仓库许可证](../../../LICENSE)分发 | `SI_UNIT(.MILLI.,.METRE.)` | 1 个实体、6 个面、解析体积 113.4 mm³。验证细长的平面环带及曲面均在体网格外边界保留对应分组 |
| `narrow_splitring_mm.step` | 本仓库合成件。OCCT 8.0.1 以半径 20 和 20.01 的两组同心圆弧分别组成闭合线框，再围成带孔平面。外环分为从 0 rad 起的 4 段，内环分为从 0.23 rad 起的 5 段，沿 +Z 挤出 8，以 `STEPControl_AsIs` 写出。随[仓库许可证](../../../LICENSE)分发 | `SI_UNIT(.MILLI.,.METRE.)` | 1 个实体、11 个面、解析体积约 10.0556 mm³。用于比较 Gmsh 与 Panta 对错位分段细环的体网格划分 |
| `box_ap242_tessellated.step` | 本仓库合成几何，OCCT 8.0.1 生成 `10×20×30` 盒体，以 0.1 mm 弦高离散，将盒体在装配中平移 `(13,29,43)`，再经 `STEPControl_AsIs`、AP242、`WriteAssembly=On` 和 `WriteTessellated=On` 写出 | 毫米 | 6 个精确面和 12 个附着三角形，转换后包围盒 `(13,29,43)-(23,49,73)` |
| `triangle_ap242.step` | 本仓库合成三角形，由 OCCT 8.0.1 将单一 `Poly_Triangulation` 平面面片装入 shell，以相同 AP242 参数写出 | 毫米 | 顶点 `(17,22,0)`、`(18,24,0)`、`(16,24,0)`，无 B-rep 曲面 |
| `empty.step` | 手写零字节文件 | 无 | 导入返回 kParseFailed；只读夹具，不使用共享临时路径 |
| `invalid_text.step` | 手写纯文本（非 STEP） | 无 | 导入返回结构化失败（kParseFailed），进程不得异常退出 |

包围盒断言为名义角点 ± 1e-6 mm：摘要报告的是含形状公差（Bnd_Box gap，
典型 `Precision::Confusion` ≈ 1e-7 mm）的保守包络，策略记录在
`geometry_import.hpp` 契约注释。

几何缝合接受一个明确的拓扑壳，也接受仅包含该壳的单层复合形状。多壳、散面集合及其他无法按该规则确认来源的几何会被拒绝。

无效样例不存在"合法 STEP 之外的部分语义"；空文件使用固定零字节夹具，避免并行测试覆盖或删除同名临时文件。

`mesh_commands_empty.panta` 是手写的 schema 5 空工程清单，修订为 0，无几何或长度单位。`App.MeshCommands` 为每个 STEP 样例复制一份，断言无效输入不改清单，有效输入生成修订 1 的网格资产。

## IGES 合成夹具

由本仓库合成，随 [仓库许可证](../../../LICENSE) 分发。锁定 OCCT 8.0.1 的 `IGESControl_Writer(unit, 1)` 写出 IGES 5.3，保留 B-rep。英寸版在 OCCT 中仍以毫米创建，写出器转换到文件单位。单根夹具的根均为目录项 D1。闭合盒体为 type 186，开放曲面为 type 510。

| 文件 | 生成几何 | 文件单位 | 预期毫米尺寸及能力 |
|---|---|---|---|
| `box_mm.igs` | `BRepPrimAPI_MakeBox(10, 20, 30)` | 毫米 | 10 × 20 × 30，6 个面、1 个实体，可划分体网格 |
| `box_in.iges` | `BRepPrimAPI_MakeBox(25.4, 50.8, 76.2)` | 英寸 | 25.4 × 50.8 × 76.2，6 个面、1 个实体，可划分体网格 |
| `cylinder_surface_mm.igs` | Z 轴圆柱半径 10，`BRepBuilderAPI_MakeFace` 裁出角度 0 到 π/2、高度 0 到 20 | 毫米 | 10 × 10 × 20，1 个曲面、0 个实体，可显示和导出 STEP |
| `cylinder_surface_in.iges` | 同一开放圆柱面 | 英寸 | 10 × 10 × 20，1 个曲面、0 个实体，可显示和导出 STEP |
| `box_with_detached_face.igs` | 同一毫米盒体与独立平面面片，面片从 `(30,0,15)` 到 `(40,5,15)`，分别加入写出器 | 毫米 | 40 × 20 × 30，2 个根、7 个面、1 个实体，可显示和导出 STEP，不能划分体网格 |
| `box_missing_shell.igs` | 将 `box_mm.igs` 的 type 186 根参数中的外部壳引用从 3 改成 0，保留所有定长记录列 | 毫米 | 转移拒绝，诊断包含源目录项 D1 |

共用的 `invalid_text.step` 也作为非 IGES 内容验证读取失败。
