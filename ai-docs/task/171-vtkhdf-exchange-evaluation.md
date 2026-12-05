# 171 — VTKHDF 大规模结果交换验证

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)、[169](169-pvd-result-series-import.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 实施范围

用代表性瞬态注塑结果，对比固定体网格的 `.vtkhdf` 和 VTU/PVD。验证项目锁定的 VTK SDK 和目标 ParaView 版本对读写、字段、时间与分块的实际支持。先比较文件数、体积、首帧与切帧耗时、内存峰值，再决定是否提供 VTKHDF 交换入口。保留现有工程资产契约。[VTKHDF 实现状态](https://docs.vtk.org/en/latest/vtk_file_formats/vtkhdf_file_format/vtkhdf_status.html) · [ParaView 5.13.0 写出说明](https://www.paraview.org/paraview-docs/v5.13.2/cxx/md__builds_gitlab-kitware-sciviz-ci_Documentation_release_ParaView-5_813_80.html)

## 验收

- [ ] 对同一网格和按时序排列的多个结果帧做回读与性能对照，核对时间、点和单元字段、精度与单位。
- [ ] 记录 ParaView 及 VTKHDF 版本、实际数据类型支持和首选交付方案。复合数据、分块及独立时间步按已验收能力发布。

尚未实施。
