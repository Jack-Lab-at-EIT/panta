# 164 — 索引式 `.pmesh` 与 VTU 往返

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[088](088-mesh-asset-sidecar-storage.md)、[157](157-mesh-quality-and-asset-performance.md)、[161](161-mesh-and-result-import.md)、[163](163-geometry-mesh-and-result-export.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-05

## 目标与范围

把工程中的网格拓扑统一落盘为索引式 `.pmesh`，以现有 VTU 导入、重开、显示和导出入口验证完整闭环。结果独立绑定到网格修订，切换字段只读所选字段。提供前后对照的 Release 基准。

保留 STEP 的精确几何资产与现有 STL、STEP、Fill 作业入口。新的交换组合（例如 STL 导出三角化 STEP）留待后续任务。本次不调整可见布局、控件或操作流程，适用 HTML 原型豁免。

## 数据与接口契约

- `panta-mesh` 拥有 `.pmesh` v3 二进制编解码，使用固定小端字段、毫米坐标、Zstandard 压缩与载荷 SHA-256。表面资产用 `f64` 节点和 `u32` 三角连接，重建时保持面顺序和绕序。生成的体网格仍保留区域、边界及共享节点。
- 索引网格保留原始节点及 Tri3 / Tet4 的顺序和连接，以及区域、边界、来源面标签。相同坐标的不同原始节点各自保留。导入的可用单区 Tet4 与显示、导出共用一份拓扑载荷；重划分发布独立修订。
- `.presult` v2 的有界目录和独立数值块分别校验。目录绑定网格 ID、修订和摘要，记录字段名称、单位、节点或单元关联、缺失值及可用时间信息。单字段访问只读取所需数值块。
- native VTU reader 负责外部文件解码。`panta-file-exchange` 提供 VTU 数据集与 writer，`panta-core` 负责归一化、版本与身份校验、结果读取和原子发布。VTU 导出从已提交的索引网格及所选结果读取，导出的节点、单元与字段顺序和来源一致。
- 工程索引对已导入的索引网格关联通用结果资产。`.presult` 的绑定、校验与数值读取由 `mesh_results` 持有，与外部适配器分开。旧版 `.vtk` 的适配范围由 [165](165-legacy-vtk-exchange.md) 记录。
- 独立评审跟进：从索引网格派生分析体网格时复用同一次外边界提取。工程清单以资产类别验证索引载荷及结果引用，导入来源格式用于解析分流和追溯。

## 版本与清理

工程 schema 升为 5，当前读写器只支持 schema 5、`.pmesh` v3 与 `.presult` v2。旧版与未知未来版本显式拒绝，旧工程文件保持可由原版本打开。不加入 v2 `.pmesh` 与 JSON `.pgrid` / `.presult` 读取、自动迁移或未来版本回退。STEP `.pbrep` 和外部交换文件参数继续沿用各自现有契约。

## 验收

- [x] 完成文件和服务接口契约，记录字段、单位、顺序、完整性和版本边界。
- [x] VTU 导入后撤走原文件，重开工程并导出。native 回归核对节点、单元、点场、单元场与缺失值，索引网格往返测试核对原始顺序与标签。
- [x] 可用的导入体网格能读取为分析网格并重划分，导入结果继续引用原网格。旧版、坏摘要及错配场均有诊断覆盖。
- [x] 按同一合成网格、字段数量和 Release 环境记录单字段切换耗时及磁盘字节。覆盖 STL、STEP、VTU 和导出回归。
- [x] 完成独立 diff 评审，记录验证结果并同步索引。

## 验证依据

[分层](../standards/layering.md)、[代码生命周期](../standards/code-lifecycle.md)、[验证与评审](../standards/validation-and-review.md)、[性能测试](../modules/performance.md)、[字节布局和交换接口](../architecture/mesh-file-format.md)。

### 字段切换基准

macOS arm64 Apple M4、Rust 1.99.0。基线 `bc79e53` 与任务分支在相同机器上用同一基准源码执行 `cargo run --offline --locked --release -p panta-core --example vtu_field_performance`。移走来源后重开工程，计时读取一个字段并生成 Rust 显示快照，各取 7 次暖缓存中位数。资产体积合计 `.pmesh`、`.pgrid`、`.presult`，单位为十进制 MB。

| 合成网格 | 结果场数 | 基线读取 | 新版读取 | 基线资产 | 新版资产 |
|---|---:|---:|---:|---:|---:|
| 500,000 Tri3 | 1 | 105.30 ms | 47.98 ms | 32.08 MB | 6.28 MB |
| 500,000 Tri3 | 8 | 317.57 ms | 48.72 ms | 97.07 MB | 34.28 MB |
| 93,750 Tet4 | 1 | 59.02 ms | 24.27 ms | 6.22 MB | 1.19 MB |
| 93,750 Tet4 | 8 | 97.97 ms | 24.12 ms | 18.41 MB | 6.44 MB |

四组新版工程均无 `.pgrid`。最终构建复测的 8 场单字段中位数为 Tri3 45.34 ms、Tet4 23.92 ms，资产字节与上表一致。计时不含外部文件解析、FFI、Qt 和 GPU。图形帧率、冷盘及真实生产模型留待相应场景测量。

### 2026-12-05 验证结果

- `cargo verify-changed` 在仓库根目录通过格式、Clippy、分层、native 静态检查、QML lint 和 Rust 检查。Cargo.lock 变更使 `cargo test-plan` 升级为完整测试范围。聚合 CTest 103/104 通过，唯一失败的 `QtAdapter.UserSettingsStore` 在沙箱外对随机命名的隔离偏好项复验通过。另一次聚焦 CTest 中，STEP 撤源重开、VTU 撤源重开并按字段导出、应用网格命令 3/3 通过。
- VTU native 回归确认首次导入只写一份 `.pmesh`，原体网格可直接导出为分析网格。重划分产生第二个修订，切回原导入结果仍显示原单元压力。回读导出的 VTU 确认节点温度缺失值、压力值、单位和单元连接。
- 独立评审核对了完整 diff 及后续 `mesh_results` 分离，未发现新增正确性问题。完整 VTU 网格或结果导出保留源单元顺序与标签，分析体网格导出继续使用既有的归一化区域和边界编号。

### 评审修复复验

- 使用字段切换基准中的 93,750 Tet4 合成网格，测量从内存解码 `.pmesh` 并派生等价 `TetMesh` 的 Release 耗时。预热一次后取九次样本中位数，从 43.93 ms 降到 25.57 ms。预生成体网格载荷解码对照约为 5 ms。索引载荷与体网格的连接和标签结果相同，计时不含磁盘 I/O、Qt 或求解。
- `cargo test --offline --locked -p panta-mesh -p panta-file-exchange -p panta-core --lib` 通过 206 项。新增断言覆盖混合单元外边界的顺序、外向绕序、标签、缺面和重复面，以及移走来源后按资产类别重开、激活、读分析网格和读取结果。
- macOS arm64 下 `cargo verify-changed` 全部通过，含格式、Clippy、分层、native 静态检查、QML lint、Rust 和 native/QML 测试，CTest 104/104。重建后聚焦复跑 STEP、VTU 和网格 CLI，CTest 3/3。
- 独立复审验证了边界派生、索引资产及其分析引用，并发现普通页签激活遗漏 `indexed` 资产类别。统一清单和激活入口的准入规则后，复审确认此路径已修复。
