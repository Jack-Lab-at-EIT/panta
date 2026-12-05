# 165 — 旧版 VTK `.vtk` 网格与结果导入导出

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 目标与范围

新增旧版 `.vtk` 的独立读写适配器，复用 [`.pmesh` 与 `.presult` 契约](../architecture/mesh-file-format.md)。已导入的体网格与结果可以导出为标准 `.vtu`，也可向旧工具导出 `.vtk`。 [VTK Legacy File Format](https://docs.vtk.org/en/latest/vtk_file_formats/vtk_legacy_file_format.html)

首期核对 VTK SDK 对 ASCII、二进制、`POLYDATA` 三角表面和 `UNSTRUCTURED_GRID` Tri3 / Tet4 的读取能力。对照已有 VTU 入口保留节点和单元编号、标量关联及可识别标签，缺失坐标单位时显式确认。VTU 导出反馈需要准确说明实际输出的拓扑与结果。

格式模块使用规范名 `stl`、`step`、`vtu`、`vtk`。`.stp` 与 `.step` 共用 `step`；文件扩展名别名在公共分流处识别。原生 STEP 与 VTK 后端继续由现有 C++ 适配层持有。Rust 在交换层需要独立的格式规则时使用同名模块。

## 验收与验证

- [ ] 通过 ASCII、二进制夹具核对源 `.vtk` 移走后的重开和 `.vtu` 导出回读。
- [ ] 从工程资产导出 `.vtk`，用独立 VTK 读取器核对单元、坐标、结果关联和可识别标签。明确写出的 Legacy 版本及编码。
- [ ] 核对单元、标签、节点场及单元场。对损坏连接、未知单元和字段数量不匹配给出明确诊断。
- [ ] 确认 SDK 模块、受影响测试和导入导出入口。涉及可见交互改动时按仓库原型工作流验证。

尚未实施。2026-12-05 已核对 VTK 官方旧版格式说明。按用户确认，导入和导出在同一任务验收。实际 SDK 验证与接口选择在实施时记录。
