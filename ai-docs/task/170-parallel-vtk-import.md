# 170 — 并行 VTK 分块导入

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)、[168](168-vtp-surface-import.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 实施范围

首批读取 `.pvtu` 引用的 VTU 分块并验证稳定单元及字段合并。使用含共享点、故意重复坐标及 ghost 标记的两块夹具，确定身份、去重和字段顺序。`.pvtp` 在相同合并规则对表面生效后接入。拒绝缺失、越界或非法分块引用。 [官方资料](https://docs.vtk.org/en/latest/vtk_file_formats/vtkxml_file_format.html#parallel-file-formats)

## 验收

- [ ] 登记可分发夹具、后端版本、单位与数据范围，校对来源编号及导入诊断。
- [ ] 验证工程资产写入、撤源重开和现行交换格式导出回读。[资产契约](../architecture/mesh-file-format.md)

尚未实施。
