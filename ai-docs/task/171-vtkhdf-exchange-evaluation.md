# 171 — VTKHDF 大规模结果交换验证

- 状态：in-progress
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)、[169](169-pvd-result-series-import.md)、[186](186-vtk-sdk-upgrade.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-08

## 实施范围

用代表性瞬态注塑结果，对比固定体网格的 `.vtkhdf` 和 VTU/PVD。验证项目锁定的 VTK SDK 和目标 ParaView 版本对读写、字段、时间与分块的实际支持。先比较文件数、体积、首帧与切帧耗时、内存峰值，再决定是否提供 VTKHDF 交换入口。保留现有工程资产契约。[VTKHDF 实现状态](https://docs.vtk.org/en/latest/vtk_file_formats/vtkhdf_file_format/vtkhdf_status.html) · [ParaView 5.13.0 写出说明](https://www.paraview.org/paraview-docs/v5.13.2/cxx/md__builds_gitlab-kitware-sciviz-ci_Documentation_release_ParaView-5_813_80.html)

- 沿用任务 169 的 ParaView 6.2.1 作为目标版本。使用可复现的合成固定 Tet4 网格和多帧注塑字段，另用小数据检查分块、复合数据及独立时间文件。
- 实测锁定 SDK 的 CMake 模块，区分外部工具支持与产品可交付能力。基准单独运行。本阶段验证格式和交付边界，无可见交互改动，适用 HTML 原型豁免。

## 验收

- [ ] Task 186 完成 Panta SDK 换版后，用同一网格和时序结果执行正式性能对照，核对时间、点场与单元场、精度及单位。
- [ ] 基于换版后的回读与实测重新确认交付方案。记录 ParaView、VTKHDF 版本和复合数据、分块及独立时间步的已验收能力。

## 换版前对照的夹具与方法

- macOS 27.2.1 arm64，Apple M4，24 GiB 内存。Kitware ParaView 6.2.1 Apple Silicon 正式发布包的 SHA-256 与 Homebrew 登记一致，挂载后的 `pvpython` 签名校验通过。以 `pvpython --no-mpi --disable-registry` 在单进程运行读写，无渲染。ParaView 包内 VTK 9.7.2、HDF5 1.14.2，生成的 VTKHDF `Version` 为 2.8。[ParaView 6.2.1 文件文档](https://docs.paraview.org/en/v6.2.1/UsersGuide/dataIngestion.html)
- 合成固定体网格在 120 × 51.2 × 4 mm 的薄矩形中均布 96 × 64 × 20 个长方体，以各长方体同向体对角线拆分为 6 个 Tet4，共 132,405 节点、737,280 单元。坐标以 `Float64` 存米，`panta_mm_per_unit=1000`，网格修订为 7。16 个时刻由 `tᵢ = 0.0125i + 0.000625i²` 秒生成，`i=0…15`。
- 夹具使用解析表达式模拟推进的充填前沿。`x`、`y` 为各关联位置沿两个平面方向归一化的坐标，`s=i/15`。单元充填率为 `clip(9.5(s − x + 0.055sin(17y + 0.9i) + 0.04), 0, 1)`，单元压力为 `8.1e6 × fill × (1 − 0.61x) × (0.94 + 0.06cos(11y + s))`，首单元压力设为缺失。点温度为 `310.25 + 47exp(−2.5(x − s)²) + 5.5sin(9.5(1 + y) + i/18)`。充填率为 `Float32`，压力和温度为 `Float64`；VTK 字段单位分别为 `1`、`Pa` 和 `K`。样本未采用客户数据或求解器输出。
- 两种格式使用同一批按序生成的网格与字段，`vtkXMLUnstructuredGridWriter` 写二进制 VTU 帧和相对路径 PVD，`vtkHDFWriter` 写单文件的全部时间步。两者的压缩等级均为 6。使用 ParaView 的 PVDReader 和 VTKHDFReader 逐帧回读，精确比较坐标、连接、单元类型、关联、数值类型、有效值、缺失值与 `FieldData`，另比较读出的时间轴和 `UNITS_LABEL`。用 h5py 3.16.0 独立检查 HDF 数据集、属性和偏移。
- 每次样本启动新的 `pvpython` 进程，在加载 ParaView Python 接口后计时。首帧包含创建读取器、解码并取得数据；之后跳到末帧，依序访问其余帧并回首帧，每次复核读出的 `TimeValue`。每格式各预热一次、7 轮交替先后顺序，使用暖 OS 页缓存。切帧按每进程 16 次中位数再跨进程取中位数。峰值 RSS 取各进程 `getrusage(RUSAGE_SELF).ru_maxrss` 的中位数，包含 ParaView 进程基线。该对照不含 Panta 工程资产写入、显示投影或 GPU。

## 换版前观察到的数据边界

- macOS arm64 的锁定 VTK 9.7.0 SDK 使用 `find_package(VTK 9.7.0 EXACT CONFIG REQUIRED COMPONENTS IOXML OPTIONAL_COMPONENTS IOHDF)`，得到 `IOXML=1`、`IOHDF=0`。用该 SDK 编译现有 `panta::vtk_io::read_vtu` 后回读上述 16 帧，核对了单位、时间顺序、字段关联、元组数与压力缺失值。产品 VTU/PVD 定向 CTest 4/4 通过。Linux/Windows 的相同模块边界来自锁定的生产配置核对，未实测这两个平台的制品。[锁定 SDK 生产配置](https://github.com/Jack-Lab-at-EIT/sdk-packaging/blob/98b87b8aab0fc8a0642e4064be704a60bd0bc186/tools/sdk/vtk.cmake#L119-L130) · [IOHDF 模块声明](https://github.com/Kitware/VTK/blob/23f0a095621e91bbdbeace8451e22b950c8e5f46/IO/HDF/vtk.module)
- ParaView 单文件 VTKHDF 与 VTU/PVD 均精确还原 16 帧的拓扑和标量，保留坐标比例、网格修订、`Float64` `TimeValue` 和压力缺失值。VTKHDF 将固定网格只写一次，16 帧的点和单元偏移均为 0。VTU/PVD 保留三个结果字段的单位标签及双精度时间轴；VTKHDF 回读缺少三个 `UNITS_LABEL`，`Steps/Values` 实际存为 `Float32`，本样本轴的最大绝对误差为 `1.43 × 10⁻⁸ s`。
- 相邻时刻用 `1.0 s` 和 `1.00000001 s` 验证时，VTKHDF 读回的时间轴均为 `1.0 s`。单帧 `FieldData` 的双精度时间无法恢复读取器时间轴的区分度。

| 6.2.1 小型探针 | 输出 | 回读结果 |
|---|---:|---|
| 静态 `vtkPartitionedDataSet` | 1 文件 | 两分块的不同标量、连接和分块顺序保留。单位标签缺失，坐标比例、修订和时间归到分块数据集层。 |
| `UseExternalPartitions` 静态分块 | 3 文件 | 全组目录更名后，主文件仍能读出两分块。字段关联与分块顺序不变，单位及元数据层级与单文件分块相同。 |
| 静态 `vtkPartitionedDataSetCollection` 与 `vtkMultiBlockDataSet` | 各 1 文件 | 还原复合类型和两个有不同字段值的叶节点。叶节点数值和连接保持一致，字段单位及叶节点的坐标比例、修订和时间不可在原层级回读。 |
| `UseExternalTimeSteps` 的固定网格序列 | 4 文件 | 三个独立步文件可逐个读回拓扑、标量和各自的 `TimeValue`。主文件读回失败，其 `/VTKHDF` 缺少 `NumberOfPoints` 和 `Points`，无法取得时间轴。 |

## 换版前性能对照

| 格式 | 文件数 | 总体积 | 首帧中位数 | 切帧中位数 | 峰值 RSS 中位数 |
|---|---:|---:|---:|---:|---:|
| VTU/PVD | 17 | 89.24 MB | 97.47 ms | 64.53 ms | 413.20 MiB |
| 单文件 VTKHDF | 1 | 13.97 MB | 67.58 ms | 37.05 ms | 396.50 MiB |

体积用十进制 MB。7 轮的首帧样本范围分别为 96.83–98.77 ms 和 64.65–71.84 ms。每轮切帧中位数的范围分别为 64.20–65.35 ms 和 36.66–37.69 ms。这些数值只作为换版前对照。

## 复测安排

固定网格 Fill 历史继续交付 VTU/PVD。单文件 VTKHDF 在合成工况中节省约 84% 存储，且首帧和切帧更快。目标 ParaView 的字段单位、近邻时刻和外置时间步仍需补齐交换验证，工程资产协议沿用现行版本。[任务 186](186-vtk-sdk-upgrade.md) 跟踪 SDK 升级和 IOHDF 制品，本任务的 SDK 实测仅对应 Panta 当前锁定的 9.7.0 制品。后续采用新制品时，用目标 ParaView 和实际作业复核字段单位、时间轴精度、分块元数据层级和整组搬移。合成基准脚本和数据只在临时环境运行。

独立评审使用原始样本复算了换版前性能表和存储降幅，复核逐帧断言、分块探针、HDF 数据集及锁定 SDK 的读入证据。正式基准与结案等待任务 186。

2026-12-08，Panta 文档变更通过 `git diff --check`、相对链接和任务索引一致性检查。`cargo test-plan` 识别为纯文档变更，无受影响的 Rust 包或 native 测试。
