# 188 — 固定网格 Fill 的 VTKHDF 导入导出

- 状态：ready
- 阶段：CAE 数据交换
- 依赖：[169](169-pvd-result-series-import.md)、[171](171-vtkhdf-exchange-evaluation.md)、[178](178-polymorphic-file-exchange.md)、[186](186-vtk-sdk-upgrade.md)；仅导入阶段 [190](190-unified-import-state.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-08 / 2026-12-08

## 目标与背景

为固定网格的 Fill 结果增加可独立搬移的 `.vtkhdf` 文件，减少整作业交换的文件数量及重复网格。现有 SDK 提供 `VTK::IOHDF`，Panta 的格式入口尚未接入。Task 171 的 VTK 9.7.2 / ParaView 6.2.1 实测中，16 帧合成用例比现有 PVD 和 VTU 帧目录小 84.3%，字段单位标签丢失，Float32 `Steps/Values` 使相邻物理时间合并，外置时间步的主索引无法回读。

## 必读

[文件交换](../architecture/file-exchange.md)、[网格与结果资产格式](../architecture/mesh-file-format.md)、[分层](../standards/layering.md)、[注释](../standards/comments.md)、[仓库文件](../standards/repository-hygiene.md)、[文档](../standards/documentation.md)、[验证与评审](../standards/validation-and-review.md)、[提交](../standards/commits.md)。上游依据为 [VTK 9.7.2 VTKHDF 规范与支持状态](https://docs.vtk.org/en/v9.7.2/vtk_file_formats/vtkhdf_file_format/index.html)，查阅于 2026-12-08。

## 范围与非目标

1. 导出先覆盖已完成的固定网格 Fill 作业。以已归档的网格修订和真实帧时间为准，写出单个自包含的时序 `UnstructuredGrid` 文件。
2. 确认同一文件可被目标 ParaView 版本正确打开后，接入静态或固定网格时序 `UnstructuredGrid` 导入，采用统一导入、索引网格、标量字段及逐帧结果契约。单元范围沿用现有 Tri3/Tet4 校验。当前 `ready` 适用于可独立开展的导出阶段。
3. 首版范围限于单文件、固定拓扑。动态网格、复合数据集、外置分块、外置时间步不开放。保留现有 VTU/PVD 入口和工程资产格式。

## 涉及分组、预计改动与前置条件

格式分派及领域验证归 `panta-file-exchange`，工程快照、归档读取、取消和发布归 `panta-core` 工程服务。原生 `VTK::IOHDF` 调用限定在 C++ 文件交换适配器，通过 `panta-ffi` 的 CXX 契约传递文件及校验所需数据。使用 SDK 已有 IOHDF，不增加新的领域跨组依赖。界面入口和支持范围文档随实际实现更新，若调整可见导出选项，先走 HTML 原型确认。

先用实际 Fill 归档与可区分的近邻时间测试样本，确认目标 ParaView 版本能按上游兼容的方式读取双精度时间及字段单位。若当前读写器无法达到要求，记录上游限制，继续提供 VTU/PVD。记录大数据样本、峰值内存和磁盘占用后再确定可发布的大小与帧数限制。

## 验收标准

- [ ] Panta 导出实际 Fill 作业，单文件移到新目录后在目标 ParaView 版本打开。逐帧比较坐标比例、节点、单元、字段名称、点或单元关联、单位、数值及缺失值，核对历史网格修订元数据。
- [ ] 验证 1.0 s 与 1.00000001 s 可各自定位。字段单位或可区分时刻无法完整交换时，不发布该导出能力。
- [ ] Panta 导入静态网格与已验证时序，移动来源后重开工程，核对结果字段、时间和逐帧显示。拒绝不支持的单元、拓扑变化与外置引用，并返回可定位的诊断。
- [ ] 测试准备后来源变化、取消、覆盖目标变化、不完整或超限载荷。失败保留已有工程资产与目标文件，清理本次临时产物。
- [ ] 对同一实际工作负载记录 VTU/PVD 与 VTKHDF 的文件大小、读写耗时和峰值内存。重跑受影响的导入导出回归、验证三平台 SDK 接入并登记独立评审。

## 验证计划与结果

实施后运行 `cargo test-plan` 和 `cargo verify-changed`，执行实际 ParaView 往返、搬移及规模验证。Task 171 的数据是接入依据。本任务尚未执行产品级验证。

## 风险、回退与清理

上游 reader/writer 可能无法同时满足物理时间精度和单位元数据。验证失败时保留现有 VTU/PVD 路径，不暴露不完整的格式能力。无废弃项与兼容例外。

## 决策与工作记录

- 2026-12-08：依据 Task 171 的实测与已接入的 IOHDF 登记产品化任务。

## 完成摘要

未完成。
