# 168 — VTP 表面网格与结果导入

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 实施范围

从 XML PolyData 导入三角表面及节点、单元标量。用共享节点与同坐标独立节点夹具核对 `.pmesh`，用单位、缺失值、标签及 VTU 导出夹具核对 `.presult`。多边形三角化需验证原单元字段映射后再启用。 [官方资料](https://docs.vtk.org/en/latest/vtk_file_formats/vtkxml_file_format.html#polydata)

## 验收

- [ ] 登记可分发夹具、后端版本、单位与数据范围，校对来源编号及导入诊断。
- [ ] 验证工程资产写入、撤源重开和现行交换格式导出回读。[资产契约](../architecture/mesh-file-format.md)

尚未实施。
