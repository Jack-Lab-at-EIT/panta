# 188 — 固定网格 Fill 的 VTKHDF 导入导出

- 状态：deferred
- 阶段：CAE 数据交换
- 依赖：[169](169-pvd-result-series-import.md)、[171](171-vtkhdf-exchange-evaluation.md)、[178](178-polymorphic-file-exchange.md)、[186](186-vtk-sdk-upgrade.md)；仅导入阶段 [190](190-unified-import-state.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-08 / 2026-12-10

## 目标与背景

为固定网格的 Fill 结果增加可独立搬移的 `.vtkhdf` 文件，减少整作业交换的文件数量及重复网格。现有 SDK 提供 `VTK::IOHDF`，Panta 的格式入口尚未接入。Task 171 的 VTK 9.7.2 / ParaView 6.2.1 实测中，16 帧合成用例比现有 PVD 和 VTU 帧目录小 84.3%，字段单位标签丢失，Float32 `Steps/Values` 使相邻物理时间合并，外置时间步的主索引无法回读。

## 必读

[文件交换](../architecture/file-exchange.md)、[网格与结果资产格式](../architecture/mesh-file-format.md)、[分层](../standards/layering.md)、[注释](../standards/comments.md)、[仓库文件](../standards/repository-hygiene.md)、[文档](../standards/documentation.md)、[验证与评审](../standards/validation-and-review.md)、[提交](../standards/commits.md)。上游依据为 [VTK 9.7.2 VTKHDF 规范与支持状态](https://docs.vtk.org/en/v9.7.2/vtk_file_formats/vtkhdf_file_format/index.html)，查阅于 2026-12-08。

## 范围与非目标

1. 导出先覆盖已完成的固定网格 Fill 作业。以已归档的网格修订和真实帧时间为准，写出单个自包含的时序 `UnstructuredGrid` 文件。
2. 导出通过 ParaView 往返验收后，接入静态或固定网格时序 `UnstructuredGrid` 导入，采用统一导入、索引网格、标量字段及逐帧结果契约。单元范围沿用现有 Tri3/Tet4 校验。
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

### ParaView 兼容性

- 在 macOS 27.2.1 arm64 上以 Panta `4a7ab466` 的 `panta-launcher export fill-series` 重导实际带柄杯 Fill 作业。归档使用网格 r3，共 17,409 个节点、51,979 个 Tet4 和 25 帧。PVD 保存 0 至 2.1965077790485075 秒的完整时间轴。独立 C++ 探针链接锁定 SDK 的 `VTK::IOHDF`，读取这些 VTU，由 `vtkHDFWriter` 写入单文件，独立复制到带空格的新目录后用官方 ParaView 6.2.1 的 `pvpython --no-mpi --disable-registry` 回读。[任务 166 的样本来源](166-cae-import-formats.md)
- 对照每个原始 VTU，逐帧精确比较节点、单元类型、连接和偏移、七个单元场的名称与关联、分量、数值类型及数值。两种格式都保留 `panta_mm_per_unit=1000`、`panta_mesh_revision=3` 和每帧的 `TimeValue`。归档本身无点场和 NaN。HDF 检查确认三类网格偏移都为零，且共享的坐标及拓扑与每个原始 VTU 精确相同。
- SDK 写出的 `Steps/Values` 是 Float32。实际作业时间轴的最大绝对误差为 `1.15984 × 10⁻⁷ s`。把首末两帧赋予 1.0 s 和 1.00000001 s 时，原始 VTKHDF 把两个请求都定位到末帧。沿用规范的 `Steps/Values` 布局并将时间值重写为 Float64 后，ParaView 精确读回全作业时间轴，两个近邻时刻分别读回首帧和末帧，平均充填率分别为 0 和 1。Float64 由 h5py 3.16.0 在实验文件中写入，SDK 写出路径未经产品集成。[VTKHDF 时序规范](https://docs.vtk.org/en/v9.7.2/vtk_file_formats/vtkhdf_file_format/vtkhdf_specifications.html#temporal-data) · [VTK 时间轴读取](https://github.com/Kitware/VTK/blob/v9.7.2/IO/HDF/vtkHDFReader.cxx#L712-L727)
- VTU/PVD 回读到 `fill_fraction`、`pressure_gauge_Pa` 和 `temperature_K` 的 `UNITS_LABEL`，值分别为 `1`、`Pa` 和 `K`。SDK 的 VTKHDF 输出丢失这三个标签。给对应 HDF 数据集加 `UNITS_LABEL` 和 `units` 属性后，ParaView 仍未恢复标签。另用同一网格的两帧增加点温度场，两个时刻分别读回温度值 300 和 310，每帧均保留指定位置的一个 NaN。读取器能读回 `FieldData` 中的单位字符串，但未将它绑定到点温度数组的 `UNITS_LABEL`。[VTK 对数据集属性的映射](https://github.com/Kitware/VTK/blob/v9.7.2/IO/HDF/vtkHDFReaderImplementation.cxx#L323-L352)

### 实际作业的格式性能

Apple M4，24 GiB，macOS 27.2.1 arm64。两种格式从同一份 Panta 导出 VTU 逐帧读取并写出，压缩等级均为 6。写入耗时含来源 VTU 解码和格式写入。VTKHDF 的写入耗时及 RSS 统计 SDK 写出步骤，体积和读取指标取 Float64 实验文件。ParaView 读入耗时合计首帧和后续 25 次切帧，包括跳到末帧、依序访问 23 个中间帧并返回首帧，峰值 RSS 包含 `pvpython` 进程。两种格式在暖页缓存下交替先后，预热一轮后各测三轮，每次独立进程，下表为中位数。

| 格式 | 文件数 | 总字节 | 写入耗时 | 写入峰值 RSS | 读取耗时 | 首帧耗时 | 读取峰值 RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| VTU/PVD | 26 | 122,176,764 | 4.21 s | 26.05 MiB | 0.815 s | 38.90 ms | 317.78 MiB |
| VTKHDF | 1 | 76,299,023 | 3.22 s | 31.84 MiB | 0.543 s | 38.83 ms | 324.06 MiB |

VTKHDF 实验文件在该作业中减少 37.55% 磁盘空间。峰值内存和耗时属于格式探针，发布大小及帧数限制留待产品实现后测定。临时脚本、样本和原始日志位于本次运行的 `/private/tmp/panta188.oroAvz`，未随仓库分发。

### IOHDF 修补试验

- 在 macOS 用固定的 VTK 9.7.2 源码试验 Float64 时间轴及可选 `Units` 属性，未发布 SDK。静态和时序 SDK 自检均通过。修补后的读写器完整读回真实作业的 25 帧时轴和字段单位，也通过近邻时刻、等名点场与单元场、缺失值及单位冲突回归。
- 官方 ParaView 6.2.1 精确读回试验文件的时间轴和场数值，原数组的单位标签仍然缺失。试验表明，仅在 Panta 或其 SDK 补偿元数据，仍需外部读取器识别相同的单位约定。日志位于本次运行的 `/private/tmp/panta188-vtk-fix.6oKzD9`。

### 仓库回归与评审

- 在仓库根目录运行 `cargo test-plan`、`cargo verify-changed` 和 `git diff --check`。变更范围为文档，默认影响计划未选取代码测试。定向 `cargo test --locked -p panta-file-exchange -p panta-cli` 通过，57 项常规测试通过、5 项性能测试保持忽略，独立 `solver_cli` 测试程序通过。`ctest --test-dir target/native/debug --output-on-failure -R 'VtuImportTest|PvdPlaysSharedMesh|FillExportsArchivedFrames'` 通过 5 项，覆盖 VTU 元数据、PVD 重开和历史网格导出。
- [任务 186](186-vtk-sdk-upgrade.md) 已验证三平台 SDK 制品。本轮锁定 SDK 的 IOHDF 编译和实际读写在 macOS 完成。产品 VTKHDF 的三平台接入、统一导入、事务失败路径及窗口验收待实现。
- 分领域独立检查复核了时间与单位证据、固定网格断言及性能适用范围。补充的点场探针验证了 NaN 和单位字符串的回读差异。最终独立评审复核完整差异、探针记录、性能统计及任务状态，修正切帧次数描述后复核通过。
- 本轮修补的分领域评审覆盖 HDF 定长字符串和读写边界、SDK 自检及增量构建。按发现增加 UTF-8 校验和按补丁摘要隔离构建目录，并复验。

## 风险、回退与清理

VTKHDF 是减少文件数量和重复网格的可选增强，VTU/PVD 已覆盖固定网格 Fill 的交付需求。当前 VTK 写入器压缩时间精度，目标 ParaView 无法恢复原数组单位。为避免维护本地 SDK 补丁或 Panta 专用元数据约定，暂缓导入和导出。待 VTK 上游提供相应读写能力后，在目标 ParaView 中重新验证原字段名称与关联、单位及 1.0 s 和 1.00000001 s 的时间区分，再恢复产品接入和三平台验收。

## 决策与工作记录

- 2026-12-08：依据 Task 171 的实测与已接入的 IOHDF 登记产品化任务。
- 2026-12-10：先复核 ParaView 6.2.1 对实际 Fill 归档、双精度时间轴及字段单位的读取行为。兼容性探针不改动可见交互，适用 HTML 原型豁免。
- 2026-12-10：完成本地 IOHDF 修补试验。现有 VTU/PVD 已满足交付，决定暂缓 VTKHDF 产品接入，等待上游修复。

## 完成摘要

已记录实际作业的兼容性与性能证据。VTKHDF 产品接入暂缓，固定网格 Fill 继续通过 VTU/PVD 交换。
