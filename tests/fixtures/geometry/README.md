# geometry STEP 冒烟夹具（任务 009）

断言值见 `native/geometry/CMakeLists.txt` 消费的测试
`tests/cpp/geometry/step_import_test.cpp`；修改夹具必须同一 commit 同步测试与下表。

| 文件 | 来源 | 单位 | 预期摘要（毫米） |
|---|---|---|---|
| `box_mm.step` | `BRepPrimAPI_MakeBox(0,0,0 → 10,20,30)` 经 OCCT 8.0.1 `STEPControl_Writer`（`STEPControl_AsIs`，`write.step.unit=MM`）写出 | `SI_UNIT(.MILLI.,.METRE.)` | source_unit=Millimetre、系数 1、bbox `(0,0,0)-(10,20,30)`、solids=1、faces=6、edges=12、候选根全部转移 |
| `box_metre.step` | 同上，尺寸 `1000×1000×1000`，`write.step.unit=M` | `SI_UNIT($,.METRE.)` | source_unit=Metre、系数 1000、bbox `(0,0,0)-(1000,1000,1000)`、solids=1、faces=6、edges=12、候选根全部转移 |
| `thin_gate_mm.step` | 合成件，OCCT 8.0.1 融合 `20×12×1.5` 的板与从 `(9,5,1.5)` 起的 `2×2×1` 浇口，简化共面边后以 `STEPControl_AsIs` 写出 | `SI_UNIT(.MILLI.,.METRE.)` | 单实体、11 个面、体积 364 mm³，浇口顶面 `z=2.5`、面积 4 mm²。由任务 135/137/138 的工程网格与 VTU 测试共用 |
| `box_ap242_tessellated.step` | 本仓库合成几何，OCCT 8.0.1 生成 `10×20×30` 盒体，以 0.1 mm 弦高离散，将盒体在装配中平移 `(13,29,43)`，再经 `STEPControl_AsIs`、AP242、`WriteAssembly=On` 和 `WriteTessellated=On` 写出 | 毫米 | 6 个精确面和 12 个附着三角形，转换后包围盒 `(13,29,43)-(23,49,73)` |
| `triangle_ap242.step` | 本仓库合成三角形，由 OCCT 8.0.1 将单一 `Poly_Triangulation` 平面面片装入 shell，以相同 AP242 参数写出 | 毫米 | 顶点 `(17,22,0)`、`(18,24,0)`、`(16,24,0)`，无 B-rep 曲面 |
| `empty.step` | 手写零字节文件 | 无 | 导入返回 kParseFailed；只读夹具，不使用共享临时路径 |
| `invalid_text.step` | 手写纯文本（非 STEP） | 无 | 导入返回结构化失败（kParseFailed），进程不得异常退出 |

包围盒断言为名义角点 ± 1e-6 mm：摘要报告的是含形状公差（Bnd_Box gap，
典型 `Precision::Confusion` ≈ 1e-7 mm）的保守包络，策略记录在
`step_import.hpp` 契约注释。

无效样例不存在"合法 STEP 之外的部分语义"；空文件使用固定零字节夹具，避免并行测试覆盖或删除同名临时文件。

`mesh_commands_empty.panta` 是手写的 schema 5 空工程清单，修订为 0，无几何或长度单位。`App.MeshCommands` 为每个 STEP 样例复制一份，断言无效输入不改清单，有效输入生成修订 1 的网格资产。
