# 219 — CAE 多核性能基线评审与规划

- 状态：done
- 阶段：多核性能
- 依赖：[109](109-bounded-background-execution.md)、[156](156-application-performance.md)、[157](157-mesh-quality-and-asset-performance.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 范围与验收

评审 main `cf92210`、核对上游机制并登记[长期设计](../modules/cpu-parallelism.md)与实施任务。范围为文档，应用代码、SDK 配置及可见交互没有改动。验证按[文档维护](../standards/documentation.md)与[独立评审流程](../standards/validation-and-review.md)执行。

- [x] 对照实际实现及上游资料确认每项候选的边界、证据和风险。
- [x] 为预算、Gmsh、几何、结果、编码、文件交换、显示及求解器登记验收和依赖。
- [x] 验证文档和索引，完成最终独立评审。

## 评审结论

| 优先级 | 基线证据与结论 |
|---|---|
| P1，SDK 与算法分开 | 固定的 [sdk-packaging 发布配方（外部）](https://github.com/Jack-Lab-at-EIT/sdk-packaging/blob/sdk-occt-gmsh-8.0.2-4.15.2/tools/sdk/gmsh.cmake#L62) 启用 HXT、关闭 OpenMP。[worker](../../native/mesh/src/worker_entry.cpp#L235) 设置 3D 算法，[Rust 配方与回执](../../crates/panta-core/src/project/mesh_worker.rs#L47) 当前只接受 Delaunay。OpenMP 制品和 HXT 配方需要分别升级和验收。 |
| P1，区分队列与计算份额 | [Rust 执行器](../../crates/panta-core/src/execution.rs#L49) 有进程级独立读写通道。现有容量约束的是外层工作。新增 Rayon、压缩线程、native 后端或子进程计算需要统一核算。 |
| P1，先测已有缓存 | [字段切换路径](../../crates/panta-core/src/project/indexed_import.rs#L66) 已有会话内按完整 `MeshAssetRef` 缓存预算内的最近一次拓扑投影。冷路径、超预算和不同资产交替可能重做拓扑。命中时仍有字段 I/O、投影与后续显示成本。重叠缓存未命中也可能重复构建。 |
| P2，核对几何执行顺序 | [OCCT 三角化](../../native/geometry/src/occt/geometry_asset.cpp#L245) 未设置 `InParallel`。[自交检查](../../native/geometry/src/occt/geometry_repair.cpp#L145) 使用带 shape 的构造入口。实施时采用先配置后 `Perform()` 的路径，核对 SDK 后端及真实线程数。单量 STEP 读取及阶段占比待测。 |
| P2，资产摘要风险 | [表面顶点去重](../../crates/panta-mesh/src/asset/indexed_payload.rs#L14) 使用 `HashMap`。[编码](../../crates/panta-mesh/src/asset.rs#L120) 用单线程 zstd level 3 并对压缩载荷取 SHA-256。更换内部哈希需保留首次编号。压缩参数或分块变化可能产生不同的资产身份。 |
| P2，Rust 稳定归并 | [截面](../../crates/panta-mesh/src/section.rs#L54) 依输入顺序处理共享面、点和三角形。[质量统计](../../crates/panta-mesh/src/tet_quality.rs#L24) 的首次极值和精确分位必须保留。分块加速和内存代价待测。 |
| P2，文件交换分层 | [PVTU 逐块导入](../../crates/panta-core/src/project/parallel_import.rs#L32) 有顺序、来源复核和资源边界。[PVD 导入](../../crates/panta-core/src/project/series_import.rs#L12) 有帧数、来源和解码保留上限，并检查固定拓扑。多 reader 要验证隔离和累计内存。长时序另做有界读取。 |
| P2，显示按实际热点 | [表面构建](../../native/visualization/src/vtk/scene/surface_mesh.cpp#L90) 自有循环不会因选中 STDThread 自动并行。GPU 生命周期独立验收。Panta 锁定制品的 SMP 默认后端与可用后端尚未探测。 |
| 待证 | [STL](../../crates/panta-file-exchange/src/parser/stl.rs#L32) binary/ASCII 分开复测，当前无独立优化任务。外部求解器线程能力需由[求解器方](../architecture/external-moldsolver.md)确认。 |

## 用户提供的实测

8 核 Linux x86_64 云主机，官方 Gmsh 4.15.2 Python wheel（带 OpenMP），100×60×40 盒体、4 个圆孔并倒圆角。时间为用户测的阶段耗时，Panta worker 和 SDK 待复测。原始脚本、样本分布、CPU 型号和亲和性未随报告提供。

| 3D 算法 | 线程 | size | 2D | 3D | Tet4 |
|---|---:|---:|---:|---:|---:|
| Delaunay | 1 | 1.5 | 0.49 s | 3.95 s | 304,819 |
| Delaunay | 8 | 1.5 | 0.13 s | 4.01 s | 305,400 |
| HXT | 1 | 1.5 | 0.36 s | 0.58 s | 276,902 |
| HXT | 8 | 1.5 | 0.10 s | 0.40 s | 276,356 |
| HXT | 1 | 0.8 | 1.33 s | 2.84 s | 1,748,838 |
| HXT | 8 | 0.8 | 0.30 / 0.26 s | 2.08 / 1.55 s | 1,748,888 / 1,746,969 |

本样件 2D 约快 3.6–5.1 倍。size 1.5 的 3D 单线程算法对照约 6.8 倍。HXT 的 3D 线程收益约 1.4–1.8 倍，8 线程重复样本的 Tet4 数有变化。网格质量、边界以及完整工程发布耗时待验。

用户提供的历史观察为 binary STL 百万面约 34 ms、ASCII STL 50 万面约 277 ms、50 万 Tri3 字段切换约 74 ms 且约 90% 与字段无关。采样口径待补，仓库中有另一次不同口径的[字段切换基准](164-indexed-pmesh-vtu.md#字段切换基准)。本轮未收到 FxHash、zstdmt 编码数据，也未复跑性能测试。

## yuki-kit 只读复核

本地 yuki-kit 的 clean main 与 Panta 的 Cargo 锁定均为 `2a104d8`。共享执行器已经可以并发执行独立作业。提交时若 worker 数低于上限，会在持有状态锁时启动线程，worker 取完队列即退出。频繁清空队列再提交短作业时，优先检查重复创建线程和多生产者争锁。现有短空作业基准在 macOS arm64 的一组报告中，10,000 个作业约为 1.22 ms（单 worker）与 1.17 ms（四 worker）。这组历史数字只支持空载调度对照。结合稀疏/突发队列和 Panta 实际使用场景复测后，再决定是否改善临界区或复用空闲 worker。参见 [kit 有界执行器](https://github.com/Jack-Lab-at-EIT/yuki-kit/blob/2a104d85f5835bed142298024cc734b6bce26583/crates/yuki-platform/src/execution.rs#L146)及 [kit 历史性能复核](https://github.com/Jack-Lab-at-EIT/yuki-kit/blob/2a104d85f5835bed142298024cc734b6bce26583/ai-docs/task/011-dependency-and-performance-review.md)。

工具供给按归档顺序下载、校验、解包。可先为冷安装量化每阶段耗时。独立归档的下载可能受益于有界并发，同一 staging 树内的解包必须保持目标写入顺序与安装事务语义。大文件摘要先测缓冲大小和后端吞吐，保留标准 SHA-256。编译数据库已有批量读取胜过流式读取的历史对照，只有实际时间或 RSS 成为瓶颈时再立优化。进程终止、文件原子发布等平台调用从真实并发消费者衡量，暂无单独引入线程的证据。参见 [kit 制品安装](https://github.com/Jack-Lab-at-EIT/yuki-kit/blob/2a104d85f5835bed142298024cc734b6bce26583/crates/yuki-xtask/src/assets.rs#L72)及 [kit 摘要实现](https://github.com/Jack-Lab-at-EIT/yuki-kit/blob/2a104d85f5835bed142298024cc734b6bce26583/crates/yuki-xtask/src/tools.rs#L525)。

公共队列、线程和工具事务性能进入[共享库任务](231-yuki-kit-concurrency-performance.md)。CAE 粒度、跨库预算、工程取消和结果复现留在 Panta。共享库优化依赖独立证据，可以与首批 Gmsh 工作并行推进。

## 验证记录

- 2026-12-12：仓库根目录确认 `HEAD=cf92210`，只读检查 Rust 与 native 调用链。通过 `gh api` 核对固定的 `sdk-occt-gmsh-8.0.2-4.15.2` 配方，HXT 为 ON，OpenMP 为 OFF。
- 2026-12-12：交叉核对 Gmsh 4.15.2、OCCT 8.0.2、VTK SMP、Rayon 和 zstd 官方资料，参见[设计文档](../modules/cpu-parallelism.md#库能力与启用条件)。VTK SMP 指南使用 9.7.2。Cargo.lock 当前解析 zstd 0.14.3 和 Rayon 1.12.0，后者是基准依赖链的间接依赖。产品实际启用的功能由实施任务核对。
- 2026-12-12：三项独立只读领域评审完成。Gmsh 制品、配方身份、实际 VTK 后端、已有结果缓存、压缩摘要、稳定归并、PVTU/PVD 资源约束与 yuki-kit 执行器及安装事务已纳入计划。
- 2026-12-12：在 Panta 根目录运行 `cargo test-plan`，无受影响 Rust 或 native 测试目标。核对 18 份文档的本地链接与围栏、231 项任务索引及 13 项新增任务的元数据和依赖编号顺序，运行 `git diff HEAD --check`。
- 2026-12-12：最终独立评审核对完整文档变更。修订了 Gmsh 同参复用与制品共存、截面依赖、长时序支持范围、PVTP 共享路径和 VTK SMP 对照。复核通过。
