# 171 — VTKHDF 大规模结果交换验证

- 状态：done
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

- [x] ParaView 6.2.1 / VTK 9.7.2 对同一网格和时序结果完成正式性能对照，核对时间、点场与单元场、精度及单位。
- [x] ParaView 6.2.1 实际回读 SDK 写出的完整 Fill 时序；复核复合数据、分块、外置时间步与整组搬移，并依据结果确认交付方案。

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

## 换版前结论

固定网格 Fill 历史采用 VTU/PVD。换版前锁定的 9.7.0 制品仅能执行 VTU 读入验证，VTKHDF 对照在 ParaView 6.2.1 中执行。独立评审使用原始样本复算了性能表和存储降幅，并复核逐帧断言、分块探针和 HDF 数据集。正式对照使用任务 186 提供的新制品。[任务 186](186-vtk-sdk-upgrade.md)

## VTK 9.7.2 SDK 复核

- 2026-12-08 在 macOS arm64 使用任务 186 提供的 VTK 9.7.2 SDK 归档；SHA-256 `b5d023b2b572218ee258d6fa3e09476ff0712dc7396734531edef21ab25569f2` 匹配。该包包含 `IOXML`、`IOXMLParser`、`IOHDF`，其 VTK 构建说明注明内置 HDF5 1.14.6。配置报告 `VTK 9.7.2 IOXML=1 IOHDF=1`，此前锁定 9.7.0 配置是 `IOHDF=0`。
- 用新 SDK 编译任务 171 的 Panta `read_vtu` 小工具，并逐帧读回同一组 16 个大型 VTU 输入。16 帧均通过字段及单位标签、关联、元组数量、压力 NaN、时间顺序和首个 Tet4 断言；每帧为 132,405 点和 737,280 单元，时间从 0 到 0.328125 秒。本次临时验证命令为 `cmake -S /private/tmp/panta171.7717S4/sdk-check-972 -B /private/tmp/panta171.7717S4/sdk-check-972/build -DVTK_DIR=/private/tmp/panta171.7717S4/sdk-9.7.2/lib/cmake/vtk-9.7 -DPANTA_ROOT=/Users/yuki/eit/panta && cmake --build /private/tmp/panta171.7717S4/sdk-check-972/build --parallel 4 && /private/tmp/panta171.7717S4/sdk-check-972/build/vtu_check /private/tmp/panta171.7717S4/fill-large/pvd/frame-*.vtu`；源码和样本都只在本次临时目录中，仓库不含可直接重放的入口或夹具。
- 使用该 SDK 编译的 C++ `vtkHDFWriter` / `vtkHDFReader` 探针成功写入并回读一组四点 Tet4：逐项断言双精度坐标、连接顺序、点温度、单元压力及 `panta_mm_per_unit=1000` 均通过。ParaView 6.2.1 对该 SDK 写出的文件读回 `vtkUnstructuredGrid`、4 点、1 单元和比例值 1000。
- ParaView 6.2.1 所带 VTK 9.7.2 重新生成同一 96 × 64 × 20 固定 Tet4 网格、16 帧样本并逐帧回读。PVD 为 17 个文件 / 89,238,093 字节，时间轴最大误差 0，三个字段单位标签为 K、1、Pa。单文件 VTKHDF 为 1 个文件 / 13,971,123 字节，逐帧拓扑、数值、精度、缺失压力和比例 / 修订元数据回读通过，但三个字段单位标签缺失，时间轴最大误差 1.4305 × 10⁻⁸ 秒。用 h5py 检查 SDK 输出：点数 132,405、单元数 737,280；`Points` 为 Float64，`Steps/Values` 为 Float32，16 帧的 `Steps/PointOffsets`、`Steps/CellOffsets` 与 `Steps/ConnectivityIdOffsets` 全为 0，`PointDataOffsets/temperature_K` 和 `CellDataOffsets/fill_fraction` 按帧增长，表示仅固定网格坐标和拓扑共享存储。SDK 输出经 ParaView 完整逐帧断言通过，大小与 ParaView 写出的 VTKHDF 相同。
- 小网格探针在 ParaView 6.2.1 / VTK 9.7.2 上重新通过：两分块的 `vtkPartitionedDataSet` 保留分块顺序和值；`UseExternalPartitions` 共 3 文件并在整组目录改名后可读取；`vtkPartitionedDataSetCollection` 与 `vtkMultiBlockDataSet` 还原类型和叶节点数据。分块及叶数据中的三个单位标签均缺失，坐标比例、修订与时间元数据被提升或不能按叶节点原层级取回。三个外置时间文件可直接读回各自拓扑、数值和 `TimeValue`，但主文件读取失败，因 `/VTKHDF/NumberOfPoints` 不存在；近邻时间 1.0 与 1.00000001 秒仍被读取为两个 1.0 秒。
- 正式性能对照每格式预热一次，随后七轮交替格式顺序；每轮由新 `pvpython` 进程测首帧、16 次切帧和 RSS 高水位。取七个进程首帧、每进程切帧中位数、RSS 中位数的中位数。VTU/PVD 首帧 104.63 ms（范围 102.20–122.43），切帧 69.50 ms（68.29–75.80），峰值 RSS 414.16 MiB（413.47–414.28）；VTKHDF 首帧 68.87 ms（68.46–80.77），切帧 39.69 ms（38.58–41.86），峰值 RSS 396.94 MiB（396.78–398.53）。该轮测量在新生成样本上完成，暖页缓存和负载会影响绝对耗时，格式排序在各轮间保持一致。相比 PVD，VTKHDF 在此样本中约少 84.3% 字节、首帧约快 34%、切帧约快 43%，RSS 约低 4.1%。
- 本次运行的临时输入、脚本与原始逐轮记录位于 `/private/tmp/panta171.7717S4`，不会随仓库提交；以上公式、网格尺寸、字段类型、缺失值和测量协议是样本说明，临时绝对路径是该次运行证据而非仓库内可复现入口。复合 / 分块 / 外置时间探针采用同一临时脚本，结果仅针对 ParaView 6.2.1。
- 已确认单文件 VTKHDF 在代表性合成工况中存储、首帧和切帧表现较好，但其单位标签和时间精度仍不满足现有交换契约，且外置时间序列主文件不可读。SDK 生成的完整 16 帧文件已由目标 ParaView 交叉回读；生产资产协议仍沿用 VTU/PVD，因此完成本任务的格式评估，不引入产品格式或 UI 变更。

2026-12-08，换版前评估文档通过 diff、链接和索引检查，其纯文档变更未触发产品测试。换版后的测试、基准及回读证据见上文与 [任务 186](186-vtk-sdk-upgrade.md)。
