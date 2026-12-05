# 169 — PVD 固定网格结果序列导入导出

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[162](162-result-history-across-mesh-revisions.md)、[163](163-geometry-mesh-and-result-export.md)、[164](164-indexed-pmesh-vtu.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 实施范围

先导出已完成的 Fill 作业，以该作业归档的网格修订与实际帧时间形成一套 `.pvd` 和 VTU 文件。索引使用相对路径，所需帧完整写出后发布索引。移动输出目录后，ParaView 可按时间轴读取结果。复用现有单帧 VTU 导出以保持字段及单位。 [ParaView PVD Reader](https://www.paraview.org/paraview-docs/latest/python/paraview.simple.__init__.PVDReader.html)

再导入固定网格的有序 VTU 帧。统一坐标单位后，确认各帧的坐标、单元连接和节点及单元的身份与顺序一致，再复用一份网格并绑定结果与时间。缺帧、越界引用以及几何、拓扑或编号变化提供可定位诊断。

## 验收

- [ ] 用同一零件的两次划分和作业验证，导出旧作业的三帧及索引。迁移输出目录后，独立 ParaView 回读帧时间、充填率、可用的压力与温度及点/单元关联。
- [ ] 回读同一固定网格的三帧并撤走来源，验证工程重开后的播放与单帧导出。增加连接不变但坐标变化、节点重排、单位无法确定的夹具，验证错误不会发布结果。覆盖缺帧、路径越界和导出中断。[资产契约](../architecture/mesh-file-format.md)

尚未实施。
