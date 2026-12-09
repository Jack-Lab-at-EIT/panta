# 几何模型与 OpenCASCADE 适配

[架构总览](README.md)

## 职责

几何模块负责 STEP 和 IGES 导入、工程几何资产、拓扑枚举、显示所需离散数据以及可被网格模块引用的几何身份。OCCT adapter 封装在 `native/geometry/src/occt/`，提供进程内 shape 仓库、摘要查询、BinTools 读写和 Netgen 复用。公共 native 接口使用自有句柄、ID 和诊断类型。

V1 先保证导入与检查闭环，不预设完整 CAD 建模、布尔编辑或自动修复能力。原始输入和派生显示数据应分开管理，不能把三角化表面当成完整 B-rep 替代品。

`panta-core` 拥有工程几何身份、发布和修订。C++ 负责 OCCT 对象生命周期。`import_step` 和 `restore_brep` 将 shape 存入进程内仓库，返回必须显式释放的临时 `ShapeId + revision`。桌面预览直接从解码的 shape 构建自有资产数据。独立的 `panta-geom` crate 仍在规划。[原生与领域适配边界](native-domain-boundaries.md)记录所有权与依赖规则。

## 几何诊断与候选

STEP 精确几何从工程内的 B-rep 读取拓扑诊断。缝合只接受一个明确的拓扑壳，使用 0.001 至 0.10 mm 的显式容差，并核对边、点和支撑面的几何约束。已有闭合壳直接转为实体，保留其裁剪曲线。适用的 STL 从工程内 `SurfaceMesh` 恢复三角面，检查闭合、连通和绕序后构造分面 B-rep。OCCT 适配器检查候选的闭合拓扑、正体积和自相交，再返回实体及显示表面。离散 STEP、多壳及不满足候选校验的输入保留原始模型。

分面 B-rep 以输入三角形平面为几何精度边界。修复结果在用户确认前只保留临时候选。确认时 Rust 按当前工程修订核对来源，提交独立的 `.pbrep` 与 `.pmesh`，并记录零件、来源和修复序号。已有几何及网格保持可读。

## 外部几何导入工程资产

STEP 适配器提供进程内 shape 仓库、摘要查询和 Netgen 复用。闭合 STEP 实体生成的体网格可持久化到工程。STEP 与 IGES 的受支持后缀和导入行为见[文件交换](file-exchange.md)。

1. 校验路径可访问性，建立后台任务并记录来源。
2. 通过独立的 OCCT STEP 或 IGES reader 转换来源快照，报告读取或转移失败。
3. 读取来源单位，将几何与包围盒统一为毫米。IGES 无法识别的单位返回诊断。
4. 为 B-rep 建立工程内几何 ID、修订和内部载荷。对归属、变换和单位已验证的原文件三角化优先复用。纯三角化输入纳入表面网格路线。显示派生数据与原始几何或网格分别保存身份。
5. 在候选资产与清单都可发布后提交工程变更。持久化后用于重开和再次划分的载荷保存在工程内。失败时保留此前有效状态。

OCCT 可读取部分 STEP 的 tessellated geometry 并携带于 `Poly_Triangulation`。它表示离散表面，分析网格需要另行确认拓扑、单元和边界信息。几何载荷格式、STEP 实体覆盖和组合输入的保真度以锁定 OCCT 版本的往返验证为准。 [OCCT STEP Translator](https://occt3d.com/dev/doc/overview/html/occt_user_guides__step.html)

两种格式共用 `geometry_asset.cpp` 生成 B-rep 和显示表面。IGES 的 OCCT 8.0.1 reader 使用临时路径，C++ 后端将 Rust 捕获的来源快照写入自动清理的临时文件。IGES 读取与传输沿用进程内 OCCT 锁。[OCCT IGES Translator](https://occt3d.com/dev/doc/overview/html/occt_user_guides__iges.html)

工程以 `.pmesh` 保存毫米坐标表面，并在同一清单事务中记录可选的 `.pbrep` 几何引用和摘要。`.pbrep` v1 封装 OCCT BinTools v4 和附着面片，精确面缺失离散数据时由临时副本补齐显示三角形。纯三角化输入只发布表面。整份 STEP 或 IGES 几何仅由一个通过 OCCT 校验的闭合实体构成时，可在 Mesh Tool 中从工程内几何恢复并划分体网格，允许单子项装配包装。重开显示使用工程表面资产。开放曲面和含游离面的混合几何保留精确 B-rep，可重新显示和导出 STEP。

大型或异常模型要支持进度反馈，必要时分阶段取消。导入单位转换必须一致影响坐标、长度参数与网格尺寸，避免界面看似正确但数值相差数量级。

## 拓扑身份与选择

至少区分实体、面、边以及显示用图元。当前 native `FaceId` 是导入 revision 内由去重拓扑遍历生成的零起 ID；常规 shape 摘要查询只复制缓存元数据，只有显式请求面级信息时才遍历并返回面边界盒。Netgen 边界分组通过拓扑对象相等性映射回同 revision 的 `FaceId`。它用于本次运行期转换，不保证跨导入或拓扑修改稳定，也不是工程持久 ID。视口拾取结果最终需要映射回 Rust 工程实体 ID，而不是保存 VTK actor 指针或 OCCT 对象地址。

重新导入或拓扑修改可能破坏原有面/边映射。没有稳定映射证据时，将相关 Study 边界选择标记为失效，要求重新确认；不能假设数组索引不变。几何修订号用于识别派生网格和缓存是否过期。

## 与网格和显示的边界

几何模块提供适合网格生成器使用的输入访问，但不负责 Netgen 参数和质量统计。几何三角化供视口显示，分析网格由[网格模块](mesh.md)拥有，两者不能因外观相似而混用。

验收使用可分发的小 STEP 和 IGES 样例，检查单位、拓扑数量、包围盒、选中映射，以及无效文件的错误恢复。源文件缺失后的工程行为由[存储策略](application-and-storage.md)决定。
