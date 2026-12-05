# 167 — IGES 精确几何导入

- 状态：planned
- 阶段：CAE 数据交换
- 依赖：[160](160-step-geometry-import.md)、[164](164-indexed-pmesh-vtu.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 实施范围

接入 `.igs` / `.iges` 的 OCCT 读取。首批用毫米和英寸的曲面及闭合实体，分别验证 `.pbrep`、显示网格、几何能力判断和 STEP 导出。来源移走后从工程资产重开。开放曲面保留其原有能力。 [官方资料](https://occt3d.com/dev/doc/overview/html/occt_user_guides__de_wrapper.html)

## 验收

- [ ] 登记可分发夹具、后端版本、单位与数据范围，校对来源编号及导入诊断。
- [ ] 验证工程资产写入、撤源重开和现行交换格式导出回读。[资产契约](../architecture/mesh-file-format.md)

尚未实施。
