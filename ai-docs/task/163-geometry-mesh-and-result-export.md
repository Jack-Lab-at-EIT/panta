# 163 — 几何、网格与结果导出

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[138](138-vtu-mesh-inspection-export.md)、[139](139-tetrahedral-plane-section.md)、[160](160-step-geometry-import.md)、[161](161-mesh-and-result-import.md)、[162](162-result-history-across-mesh-revisions.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 目标与现状

将工程中选定的几何、网格或结果写成可交给外部工具的文件。支持指定历史网格修订、历史求解作业及其结果帧，也支持导出已导入的外部结果。

当前 `mesh export-vtu` 和 `mesh section-vtu` 能从 STEP 生成的四面体资产导出检查网格和截面。序列化在 `panta-mesh`，工程服务负责校验资产、准备数据和原子发布。结果工具栏的 **Export Results** 当前为禁用入口。 [现有命令](../../README.md#常用命令) · [写出实现](../../crates/panta-core/src/project/step_mesh.rs#L271) · [结果工具栏](../../qml/Panels/Ribbon/ResultsRibbon.qml#L277)

[External / 非本仓库] `vtk-test` 在 `0d7911c` 使用 `panta-io::{import, export}`，已有 STL、VTU、VTP、legacy VTK、OBJ 和 PLY 网格写出。参考其格式分发、可取消写出和回读夹具，结果导出按 Panta 的结果与网格契约实现。 [参考源码](https://github.com/Yuki-Nagori/vtk-test/blob/0d7911c244d9d531ad00bfb7db681d7d2be6eab1/crates/panta-io/src/export.rs)

## 命名与职责

随首个通用导出实现将 `panta-import` 更名为 `panta-file-exchange`，采用 `import` 和 `export` 两个互不依赖的模块。名称明确指向几何、网格与结果的外部文件交换。Rust `panta-core` 负责选择已提交的输入修订、后台调度、目标路径及发布裁决。`panta-mesh` 保留 Mesh IR、领域校验和内部 `.pmesh` 编解码。STEP 写出由 C++ OCCT adapter 执行，继续遵守 CXX 的所有权与错误边界。

更名与首个写出消费者一同迁移。更新目录及 package 名、workspace 依赖和 lockfile、Rust 引用、launcher 构建监听、分层白名单和 test-scope 的路径分类与 L1/L2/质量映射。迁移现有 VTU 写出实现时用同一实现承接当前检查命令的行为。新增新路径和删除旧路径的选测回归。crate 名的更改不触发工程格式迁移。

## 范围与实施顺序

| 所选资产 | 导出目标 | 保真与约束 |
|---|---|---|
| 表面网格 | STL | 写出原三角面；提示 STL 缺少单位与求解字段，并说明写出坐标单位和实际精度。 |
| 体网格 | VTU | 保留支持的单元类型和连接关系、坐标单位、区域与适用的边界及来源标识。已有检查输出和截面命令沿用其数据契约。 |
| 导入结果或已确认的历史作业帧 | 带网格的单帧 VTU | 选择具体结果与帧，再使用它绑定的网格写出节点/单元字段。保留已知字段单位、时间、缺失值和原始数值。 |
| 已持久化的 B-rep 几何 | STEP / STP | 在 [160](160-step-geometry-import.md) 的几何载荷可回读后接入 OCCT writer，核对尺寸、拓扑及明确支持的附属属性。只有网格的资产继续提供网格格式。 |

先复用现有 writer 和发布流程完成 Rust 导出接口，再接 GUI 与 CLI。GUI 可从工程树选择资产修订，从结果视图选择作业及帧。界面变更走 [HTML 原型](../../prototypes/shell/README.md)，在确定入口与覆盖确认等交互后迁移 QML。时间序列 PVD、更多格式和截图属于后续候选。

历史作业导出使用该作业自己的有效帧和网格来源。可原样交付已满足约定的归档 VTU。需要转换时保留完整拓扑和请求的结果数组。字段与目标网格的关联必须能验证。外部 VTU 结构与 OCCT STEP 写出机制于 2026-12-05 核对。 [VTK XML 格式](https://docs.vtk.org/en/v9.7.0/vtk_file_formats/vtkxml_file_format.html#unstructuredgrid) · [OCCT STEP Translator](https://occt3d.com/dev/doc/overview/html/occt_user_guides__step.html)

## 验收

- [ ] GUI 与 CLI 共用导出能力。导出不要求打开或驻留源资产的视口页签。并行换绑当前分析网格时，结果仍属于请求时选定的资产或作业。
- [ ] STL/VTU 回读核对坐标、连接、单元类型及适用字段，也用独立读取器验证。历史结果用双网格双作业夹具核对网格身份、点/单元关联与字段值。STEP/STP 用 OCCT 回读核对尺寸与拓扑。
- [ ] 取消、坏资产、格式不匹配、路径冲突或写盘失败时，现存有效输出、工程清单和内部资产保持完好。显式覆盖仅作用于已确认的导出目标。
- [ ] 既有 `mesh export-vtu` / `mesh section-vtu` 回归通过。crate 更名后 Cargo 图、构建监听、选择器和分层检查识别新名称。

## 研究与验证记录

- 2026-12-05：核对当前 VTU 和截面 CLI、结果工具栏入口及现用 crate 依赖。确认 `vtk-test` 的读写拆分和网格导出实现可供参考。导出与更名为后续实现，见[格式读写边界](../architecture/native-domain-boundaries.md#外部格式读写与工程导出)。
- 2026-12-05：macOS arm64、Rust 1.99.0，Panta 根目录的 `cargo test --locked -p panta-core generated_mesh_reopens_from_frozen_step_and_exports_older_revisions` 通过。 `vtk-test` 根目录的 `cargo test --offline --locked --target-dir /tmp/panta-study-vtk-test-target -p panta-io export::tests` 通过 16 项。两组结果覆盖现用网格写出及参考实现的回读和失败路径。
- 2026-12-05：独立评审核对了外部格式边界、首批导出范围、历史帧对旧网格的引用及更名时需更新的构建入口。任务依赖、文档链接与差异空白检查通过。
