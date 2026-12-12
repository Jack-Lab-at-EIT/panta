# CAE 多核计算设计

[模块导航](README.md) · [性能测试与剖析](performance.md) · [单线程与多线程基准](cpu-parallelism-benchmarks.md) · [多核性能队列](../task-index.md#多核性能队列)

更新日期：2026-12-13。本文规定后续实现的边界和验收原则。目前网格 worker、Rust 体网格质量统计和 OCCT 预览共用进程内准入。其余路径的实测数据与待证结论见[基线评审](../task/219-cpu-parallelism-review.md)。

## 目标与范围

提高单个复杂 STEP、百万级网格和长时序结果任务的处理速度，同时维持并发工程的交互、取消与内存上限。分别度量单操作扩展性、多操作吞吐和交互尾延迟。现有后台通道和子进程负责调度与隔离，新增计算并行由实际热点和测量结果驱动。各后端通过验收后默认自动并行，按输入粒度和统一预算选择有效并行度。单线程模式用于可复测基线和诊断。按 Gmsh 制品、Gmsh 算法、几何、结果缓存、Rust 网格内核、编码、文件交换与显示分别验证。

## 计算预算与所有权

- Rust 应用编排层拥有 Panta 管理的 CPU 预算。启动时结合进程可用并行度与显式上限，保留交互余量，并提供可复测的 1 线程路径。记录请求值、分配值、后端实际生效值或可核实的估计。宿主逻辑 CPU 数仅作初值，测量记录 SMT、亲和性和配额。启动配置入口、后端默认上限与小输入阈值由基准决定。
- 网格 worker、受控 Rust 计算池、zstd 和 native 算法按参与计算的线程计费，包含会占用 CPU 的调用线程。使用共享预算或固定分配加准入，使同时运行的受控工作之和留在上限内。进程级固定线程配置在首次使用前完成。同一个分块执行区中禁止再启动全量线程池。排队等待阶段不持有计算额度。协作取消请求发出后，额度保持到计算返回或者子进程退出并回收。持有工程写锁的代码避免等待额度或计算完成。
- 任务队列容量与单任务并行度分别统计。对 PVTU block、PVD frame 和大型网格中间缓冲同时设置在途项与内存上限。只有当前工程、资产修订和请求仍有效时才能发布结果。失败和取消沿用现有事务边界，回收临时数据和 worker。
- 网格 worker 按冻结的请求额度排队。体网格质量查询读取时占一份额度，从 10,000 个单元起可归还读取额度再按可用容量分配并行度，自动上限为 6。已排队的精确额度请求按顺序准入。质量结果归并保留输入顺序，平面截面仍用串行实现。参见 [四面体质量与截面基准](../task/225-parallel-mesh-kernels.md)。
- 按算法阶段选择线程数。分档时同时比较墙钟、进程 CPU 时间、峰值 RSS 和重叠操作尾延迟。收益趋平时采用已测的较低档，小输入以及资源代价超过实际墙钟收益的路径保留串行。
- yuki-kit 提供通用的队列、worker 生命周期、进程与工具原语。由实际消费者证据驱动共享原语的吞吐和调度优化。Panta 拥有各阶段的线程配额、取消与结果发布策略。
- Rust 负责领域计算和任务编排，C++ 适配器负责库对象、错误和所有权。背景线程产出不可变数据。Qt 界面、VTK 场景和窗口及 GPU 提交仍由其所属线程维护。VTK 文件交换若采用多 reader，需要验证实例隔离与共享设施。外部求解器只能通过已声明并经双方验证的进程能力接受线程预算。见[进程与生命周期](../architecture/processes.md)、[重库适配边界](../architecture/native-domain-boundaries.md)及[求解器接入](../architecture/solver-integration.md)。

## 异构 CPU 的调度

- 默认由操作系统选择逻辑 CPU。Panta 管理任务准入和并行度，沿用宿主施加的 CPU 限制，应用和库默认均不额外绑核。Windows 先用默认 QoS，只有实测显示收益时才在对应工作阶段引入调度提示。参见 [Intel 混合架构指南](https://www.intel.com/content/www/us/en/developer/articles/guide/12th-gen-intel-core-processor-gamedev-guide.html)、[Windows QoS](https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service)及 [Linux Intel HFI](https://docs.kernel.org/arch/x86/intel-hfi.html)。
- AMD Ryzen AI 的 Zen 5／Zen 5c 混合机型也采用上述调度策略。支持 CPPC preferred core 的 AMD Linux 平台可给调度器提供动态排序。对多计算芯片（CCD）的 Ryzen 单独记录共享 L3 拓扑。部分双 CCD X3D 机型存在高频与大缓存排序差异，Panta 沿用系统策略，并以连续数据分块改善缓存局部性。参见 [AMD Ryzen AI 400 规格](https://www.amd.com/content/dam/amd/en/documents/partner-hub/ryzen/ryzen-ai-400-series-product-deck.pdf#page=16)、[Linux amd-pstate](https://docs.kernel.org/admin-guide/pm/amd-pstate.html#amd-pstate-preferred-core)及 [Linux X3D 缓存与频率接口](https://github.com/torvalds/linux/blob/master/Documentation/ABI/testing/sysfs-bus-platform-drivers-amd_x3d_vcache)。
- 可由 Panta 切分的循环使用多于工作线程数的适度分块，通过动态领块减少慢核拖尾，按块号稳定归并。Gmsh、OCCT 和 VTK 的内部调度由各库负责，Panta 通过后端线程上限和操作准入控制资源。
- 网格 worker 使用 `max(1, N-1)` 的进程总预算，`N` 取进程可用逻辑 CPU 数。按 [220 的复杂 STEP 对照](../task/220-cpu-budget-and-baselines.md#复杂-step-的产品入口对照)将单作业自动并行度限制在 6，显式指定可用到进程总预算。线程额度包含调用者，不按奇偶取整。异构平台继续按定额和输入测实际并行度，覆盖低于物理核数、物理核数及使用 SMT 的档位。

## CPU 线程偏好

Settings → General → Preferences 中的线程数均可单独选择。保存后从下一次操作生效，Auto 取预设与当前可用额度的较小值。三份预设位于 `crates/panta-core/src/settings/cpu_presets/`。AMD、Intel 和 Apple Silicon 暂用同一组参考值，有对应平台的实测后可单独调整。其它设备沿用 AMD 参考值。手动保存的值超过当前设备上限时，界面显示保存值和本机上限，可选择新的档位。

| 操作 | Auto 参考值 | 依据与适用范围 |
|---|---:|---|
| Gmsh 边界 | 6 | 正式 SDK 的复杂 STEP 对照中，边、面划分有并行收益。上限按产品墙钟、重叠负载和可用额度选择。见 [220](../task/220-cpu-budget-and-baselines.md)。 |
| Gmsh 体网格 | 1 | 传统 Delaunay 在代表性单体上加线程收益有限。支持 OpenMP 时允许显式覆盖。见 [221](../task/221-gmsh-openmp-sdk.md)。 |
| OCCT 预览 | 2 | 59 面 STEP 的实际预览适配路径由 67.23 ms 降至 49.07 ms。至少 16 个待三角化精确面且 OSD 池满足条件时生效。见 [223](../task/223-occt-parallel-geometry.md)。 |
| Tet4 质量 | 6 | 已解码大网格上，6 线程消化了主要计算收益。小于 10,000 个四面体时只使用 1 线程。目前由 `panta mesh quality` 使用。见 [225](../task/225-parallel-mesh-kernels.md)。 |

`panta mesh generate` 和 `panta mesh quality` 从当前 schema 的 Qt 设置快照读取各自的线程字段，桌面启动时另行验证并加载语言、主题等界面设置。`PANTA_MESH_THREADS` 可覆盖 Gmsh 边界额度，体网格档不受该变量影响。

## 结果、身份与复现

| 对象 | 约束 |
|---|---|
| 导入、截面、质量、字段投影 | 以固定输入顺序分块，按原顺序归并。保留节点/单元编号、首个来源、首次极值、分位定义及应用层诊断顺序。比较浮点范围时明确误差依据。 |
| 网格生成 | 记录实际算法、配方版本、SDK 制品和有效线程配置。生成结果按实际产物建立独立修订，现有结果仍绑定原网格修订。搭配质量分布、边界/来源映射、区域、正体积及求解器交接验证。诊断需要复跑时记录完整输入与参数。单线程只作为对照，跨版本的字节复现需单独证明。 |
| `.pmesh` | 当前 SHA-256 校验压缩载荷字节。快哈希仅作为内存索引候选。更换编码策略需要核对相同输入的重复写入、不同线程预算下的资产复用、已有资产读取、结果引用和事务失败。任何语义指纹变更均须先定义版本及迁移边界。见[网格文件格式](../architecture/mesh-file-format.md)。 |
| 显示与时序缓存 | 拓扑和字段采用各自的身份。拓扑缓存以工程会话内完整资产引用及修订为边界，受字节预算约束。时间帧、字段与请求代次用于防止错绑和迟到刷新。度量首次、命中、超预算及跨修订切换。 |

## 库能力与启用条件

- **Gmsh。** 1D/2D 并行的粒度是不同曲线或面，HXT 为单个体提供细粒度 3D 并行。先用实际 Panta worker 对照相同 Delaunay 配方下的 OpenMP 效果，再在同一制品中分离 HXT 算法收益与线程收益。按阶段显式核对 `General.NumThreads` 和 `Mesh.MaxNumThreads{1D,2D,3D}`。Delaunay 配方 r2 的 1D/2D 阶段使用独立的边界额度。全局和 3D 上限均使用体网格额度，Auto 为 1；支持 OpenMP 时可显式覆盖。全程准入以两项最大额度计费。升级 Gmsh 或上游引入 Delaunay 单体并行时，按下文的复评条件重新验证。SDK 生产和 OpenMP 运行库交付属于外部供给，消费侧按固定发布资产及哈希升级。参见 [Gmsh 4.15.2 手册](https://gmsh.info/doc/texinfo/#Choosing-the-right-unstructured-algorithm)及[制品供给](native-dependency-supply.md)。
- **OCCT。** `IMeshTools_Parameters::InParallel` 控制三角化并行。自交检查须在实际执行前设置 `SetRunParallel`。核对两个调用在锁定 SDK 中的线程后端与计数方式。默认 `OSD_ThreadPool` 的 launcher 限制须在首次运行前设置，其作用范围以实际调用链为准。参见 [OCCT 三角化参数](https://occt3d.com/dev/doc/refman/html/struct_i_mesh_tools___parameters.html)、[几何检查](https://occt3d.com/dev/doc/refman/html/class_b_rep_algo_a_p_i___check.html)及[线程池](https://occt3d.com/dev/doc/refman/html/class_o_s_d___thread_pool.html)。
- **Rust 与 zstd。** 若基准支持 Rayon，使用有显式线程上限的受控池。分块产物局部拥有、稳定归并。zstd 的 `n_workers=0` 为调用线程压缩，启用 worker 时需计入调用侧与压缩侧。网格资产采用串行 zstd level 3，资产 ID 使用实际压缩载荷的 SHA-256。改变压缩字节的策略需要先评审资产身份迁移。参见 [网格编码基准](../task/226-mesh-asset-encoding.md)、[Rayon 线程池](https://docs.rs/rayon/latest/rayon/struct.ThreadPoolBuilder.html)及 [zstd Encoder](https://docs.rs/zstd/latest/zstd/stream/write/struct.Encoder.html#method.multithread)。
- **VTK。** 先验证预编译 SDK 可用后端和热点是否使用 SMP。若启用 STDThread，启动期串行设置并记录选中后端和线程上限。CPU 缓冲构建、VTK 数据对象写入、GPU 上传和帧提交分别计时。参见 [VTK SMP 指南](https://docs.vtk.org/en/v9.7.2/design_documents/smptools.html)及 [vtkSMPTools API](https://vtk.org/doc/nightly/html/classvtkSMPTools.html)。

### Gmsh Delaunay 升级复评

Panta 固定的 Gmsh 4.15.2 中，`Mesh.MaxNumThreads3D` 由 HXT 路径读取。传统 Delaunay 相关后处理仍读取 `General.NumThreads`。r2 同时设置两个上限。1D/2D 各自的上限优先于全局值，因此一次生成调用既能并行处理边界，也保留已有离散表面的原路径。体网格额度为 1 时保持原配方身份，显式增加后以 `-vN` 标识。

每次更新固定 Gmsh 版本，核对其[上游发行记录](https://gmsh.info/doc/texinfo/#Version-history)和[对应版本的算法手册](https://gmsh.info/doc/texinfo/#Choosing-the-right-unstructured-algorithm)。上游稳定版增加或更改单体 Delaunay 并行时，复用 [221](../task/221-gmsh-openmp-sdk.md) 的复杂 STEP 和离散闭壳，在正式 SDK 对照 1/2/4/6/8 线程。独立记录 1D/2D/3D、后处理、墙钟、CPU 时间、RSS 和重叠任务 p95，复核边界与质量分布。若采用新策略，更新配方修订及下游验收记录。开发手册已列出 Parallel Delaunay 作为单体并行候选。后续按稳定版发布记录和锁定制品的产品实测决定何时跟进。[Gmsh 开发版算法手册](https://gmsh.info/dev/doc/texinfo/#Choosing-the-right-unstructured-algorithm)

## 性能与回归验收

同机固定 Release 构建、依赖制品哈希、输入和运行参数，对比原基线与候选的 1/2/4/8 线程及机器允许的上限。报告预热、样本数、p50/p95、总墙钟、CPU 时间、峰值 RSS、结果大小及质量，列出有效参与计算的线程数或测量限制。冷/热和小/大输入分别报告。Gmsh 分离 1D/2D/3D、转换校验、压缩和发布，结果读取分离 I/O、解码、拓扑、字段、桥接和提交帧。重叠负载测排队、最新请求延迟、取消及回收，以同机对照决定可接受阈值和启用范围。

行为测试覆盖 1 线程和多线程、坏输入、取消、关闭与重复执行。对新增 C++ 并发运行实际可覆盖的 TSan 用例，明确 Rust FFI 和预编译 SDK 的插桩范围。Rust 用重复并发与确定性断言补足可观察行为。涉及显示路径的改动用真实 GPU 窗口验收。性能数据继续通过[性能入口](performance.md)记录，行为回归走[测试规范](../standards/testing.md)规定的受影响范围。
