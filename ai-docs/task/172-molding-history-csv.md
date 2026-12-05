# 172 — 注塑历史曲线 CSV 交换

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[162](162-result-history-across-mesh-revisions.md)、[163](163-geometry-mesh-and-result-export.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 实施范围

从已选定的 Panta 历史作业导出已有的时间曲线。首期支持明确位置的一条压力或温度曲线，记录时间、测点身份、字段名称与单位。在获得样例后，核对 Moldex3D 历史曲线 CSV 的列、单位和测点标识，接入可明确解释的子集。Moldflow XY 文本用作曲线语义对照。曲线用于试模和工况比较，空间结果继续用 VTU/PVD。[Moldex3D 曲线导出](https://www.moldex3d.com/blog/tips-and-tricks/simple-xy-plot-in-moldex3d-to-view-key-property-variation-throughout-molding-cycle/) · [Moldflow XY 曲线导出](https://help.autodesk.com/cloudhelp/2026/ENU/MoldflowInsight-CLC-Tutorials/files/General-concept-tutorials/Post-process-options-tutorial/LM_CREATE_XY_PLOT_TUTORIAL.html)

## 验收

- [ ] 用同一测点两次作业验证 CSV 时间、数值和单位，切换分析网格后仍可导出旧作业曲线。
- [ ] 用授权样例或合成夹具核对列映射，以及缺值、缺单位和未知格式的诊断。可在 ParaView 或表格工具中独立读出。

尚未实施。
