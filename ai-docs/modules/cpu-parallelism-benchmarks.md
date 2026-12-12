# CAE 单线程与多线程基准

[模块导航](README.md) · [CPU 预算设计](cpu-parallelism.md) · [复测入口](performance.md) · [实施任务](../task-index.md#多核性能队列)

更新日期为 2026-12-12。除另有说明，数据均来自 Fedora 44 Linux x86_64、AMD Ryzen 7 9700X（8 个物理核、16 个逻辑 CPU、单 CCD）上的同机 Release 运行。表里的数字表示线程档位，中位数取各场景独立计时。产品默认采用操作系统调度。单逻辑 CPU 对照另行标明。表内的空白档位用「未测」表示。

## 同一输入的线程档位

| 被计时的路径 | 1 线程 | 2 线程 | 4 线程 | 6 线程 | 8 线程 | 口径 |
|---|---:|---:|---:|---:|---:|---|
| Gmsh Delaunay 2D | 0.201 s | 0.110 s | 0.057 s | 未测 | 0.044 s | 候选 OpenMP SDK，四孔盒 |
| Gmsh Delaunay 3D | 2.464 s | 2.464 s | 2.418 s | 未测 | 2.440 s | 同输入、同算法 |
| Gmsh HXT 3D | 0.266 s | 0.204 s | 0.153 s | 未测 | 0.149 s | 同一 SDK，HXT 候选 |
| Gmsh HXT 总划分，约 174 万 Tet4 | 2.720 s | 未测 | 1.170 s | 0.989 s | 1.007 s | 1D 至 3D，四孔盒，九轮 |
| 四面体质量内核，149 万 Tet4 | 472.25 ms | 259.57 ms | 139.05 ms | 97.85 ms | 91.21 ms | 1 线程为原串行实现，其余为候选，完整质量报告一致 |
| 平面截面，149 万 Tet4，输出 65,188 个三角形 | 30.24 ms | 未测 | 23.11 ms | 24.09 ms | 23.30 ms | 有界分块候选，输出顺序一致 |
| OCCT 三角化，正式 59 面 STEP | 15.30 ms | 5.80 ms | 5.80 ms | 6.08 ms | 未测 | OCCT 8.0.2 SDK，STEP 读取另占约 19 ms |
| OCCT 三角化，6,000 面 | 215.87 ms | 143.96 ms | 97.06 ms | 未测 | 93.91 ms | OCCT 8.0.2 SDK，1,000 个分离盒 |
| OCCT 自交检查，6,000 面 | 638.41 ms | 599.53 ms | 620.23 ms | 未测 | 568.85 ms | 同一 SDK 探针，检查结果一致 |
| 8 个 VTU 块解码，16 万 Tet4 | 148.98 ms | 79.43 ms | 45.99 ms | 未测 | 41.25 ms | VTK 9.7.2 独立 reader，输入预读 |
| VTK 表面提取，5 万 Tet4 | 7.314 ms | 7.044 ms | 6.502 ms | 未测 | 6.468 ms | STDThread 后端，合成线性网格 |

Gmsh 四孔盒表中各阶段使用候选 OpenMP 共享库，2D 提速约 4.6 倍，Delaunay 的 3D 阶段变化约 1%。HXT 的主要收益来自算法，算法和线程数变化会影响单元数与质量分布。当前 Panta 仍使用 Delaunay。OCCT、独立 VTU reader 和 VTK 表面提取行均为 SDK 或适配器探针。OCCT 精确几何预览的产品适配路径另见下文；VTU 分块并行和 VTK SMP 仍在评估。VTK 表面提取计时截至 CPU filter 返回，GPU 提交和呈现另测。[Gmsh 221](../task/221-gmsh-openmp-sdk.md) · [HXT 222](../task/222-gmsh-hxt-evaluation.md) · [OCCT 223](../task/223-occt-parallel-geometry.md) · [内核 225](../task/225-parallel-mesh-kernels.md) · [PVTU 227](../task/227-bounded-parallel-vtk-import.md) · [VTK 229](../task/229-vtk-display-cpu-scaling.md)

正式 Linux SDK 的 59 面 STEP 在 1D/2D 固定 6 线程、最大边长 2.0 mm 时，3D 配置从 6 降为 1，五轮交错中位数如下。全局和 3D 上限同时调整。

| 3D 额度 | 2D 墙钟 | 3D 墙钟 | 整次生成墙钟 | 进程用户 CPU |
|---:|---:|---:|---:|---:|
| 6 | 74.76 ms | 1.906 s | 2.325 s | 2.78 s |
| 1 | 74.84 ms | 1.812 s | 2.284 s | 2.68 s |

## 实际产品路径

| 场景 | 对照 | 时间变化 | 结果 |
|---|---|---:|---|
| 59 面 STEP 的 Panta 原生预览 | 1／2 线程 | 67.23／49.07 ms | 含 STEP 读取、三角化、法线与资产构造，7,508 个三角形 |
| 复杂 STEP 生成，最大边长 1.1 mm，约 149 万 Tet4 | Gmsh 4 / 6 / 8 线程 | 22.775 / 22.004 / 22.149 s | 同一 Delaunay 配方，覆盖预检、生成、校验、编码与提交 |
| 同一工程的 Tet4 质量查询 | 新版单逻辑 CPU / 默认自动 | 1.14 / 0.54 s | 五轮交错，整条 Release CLI，输出一致 |
| 同一工程的 Tet4 质量查询 | 修改前 / 修改后默认自动 | 1.19 / 0.49 s | 七轮交错，含去除重复体积校验和质量并行，输出逐字节一致 |
| 两个 PVD 资产交替，单资产 15 帧、每帧 15 万 Tri3 | 单条缓存 / 多条 LRU | 11.60 / 1.08 ms | 调用 Panta 读实际工程结果 sidecar 并生成 Rust 快照，交替读取的中位数 |
| yuki-kit 稀疏队列，4 worker | 原执行器 / 复用执行器 | 45.25 / 12.48 µs | 排队 p95，4 个生产者 |

复杂 STEP 的 Gmsh 自动线程上限为 6。在此输入上，6 线程稍快于 4，8 线程没有继续改善。网格质量统计从 10,000 个 Tet4 起自动申请最多 6 个线程，并与同一进程内的 Gmsh worker 共用预算。149 万 Tet4 的并行质量内核在 6 和 8 线程分别约 98 和 91 ms。平面截面在另一个低输出方向从 14.60 ms 变为 14.17 ms，百万单元全切中的 6 线程候选峰值 RSS 从 460 升到 580 MiB，因此产品保留串行截面。STL 预检的 8 请求整批中位数从 61.84 到 58.79 ms，64 请求从 448.13 到 455.02 ms。[CPU 与复杂 STEP 220](../task/220-cpu-budget-and-baselines.md) · [快照 224](../task/224-result-display-cache.md) · [质量与截面 225](../task/225-parallel-mesh-kernels.md) · [执行器 231](../task/231-yuki-kit-concurrency-performance.md)

## 压缩、内存及线程争用

- zstd level 3 的 50 万高共享 Tri3 压缩从串行 24.83 ms 到 4 worker 的 16.82 ms，低共享 Tri3 从 27.63 到 13.41 ms。两类大样本的压缩 SHA-256 均改变。2,000 个 Tri3 的高共享输入则从 0.095 到 0.327 ms，资产继续使用串行编码。[编码 226](../task/226-mesh-asset-encoding.md)
- PVD 准备态探针每帧 27 万点、90,000 Tri3，共 40 帧。相同单位时，字段暂存使进程峰值 RSS 从 185.7 降至 78.5 MiB，准备时间从 97.54 增至 114.88 ms。3 帧小样本的准备时间为 11.44／11.79 ms。数据来自注入的解码帧，真实 VTU I/O、发布和系统总内存另测。[时序 228](../task/228-bounded-result-series.md)
- 约 174 万 Tet4 的 HXT 探针在 6／8／12／15 线程的划分中位数为 0.989／1.007／0.959／1.824 s，重叠 60 Hz CPU 探针的 p95 对应 0.264／0.429／0.854／1.726 ms。六线程在这个负载上兼顾墙钟和前台余量。Intel P/E、AMD Zen/Zen c 与双 CCD、真实窗口的尾延迟仍待测。[线程档位 220](../task/220-cpu-budget-and-baselines.md#ryzen-7-9700x-线程档位)

## 启用策略

自动并行按算法、阶段和输入大小配置。墙钟、进程 CPU 时间、峰值 RSS 及重叠操作尾延迟共同决定线程档位。8 个 PVTU reader 比 4 个多省约 4.7 ms，进程 CPU 时间均值却从 179 升到 289 ms。4 个 reader 作为后续有界导入的首选对照。

Delaunay r2 中，1D 和 2D 使用边界选项，`General.NumThreads` 和 `Mesh.MaxNumThreads3D` 使用体网格选项，Auto 为 1。历史 r1 网格可读，r2 的同参生成使用新配方身份。HXT 的细粒度 3D 并行继续单独评估。[Gmsh 分阶段策略](../task/221-gmsh-openmp-sdk.md) · [升级复评规则](cpu-parallelism.md#gmsh-delaunay-升级复评)

## 复测边界

使用同一输入、相同配方、固定 SDK 与 Release 工具链。以独立工程或验证 worker 实际运行排除网格复用，预热后交错各档。原始任务记录包含输入 SHA-256、阶段时间、样本数量和内存口径。用以下已有入口补充本机对照，其中 `PANTA_MESH_THREADS` 优先于保存的 Gmsh 边界档。生成整条单线程基线时，同时在 Preferences 将 Gmsh 体网格选为单线程或 Auto。质量内核单逻辑 CPU 测量在 Linux 使用宿主亲和性。

```sh
cargo build --locked --release
PANTA_MESH_THREADS=1 target/native/release/app/panta mesh generate /path/to/one-thread.panta /path/to/source.step 1.1
PANTA_MESH_THREADS=6 target/native/release/app/panta mesh generate /path/to/six-threads.panta /path/to/source.step 1.1
target/native/release/app/panta mesh quality /path/to/six-threads.panta mesh-step-r1
cargo run --locked --release -p panta-core --example background_execution
```

两套 Gmsh 命令各使用新工程，记录实际生效线程数及配方回执。每次测试补充最小规模和代表性大输入。纯内核、完整产品命令和真实 GPU 帧分别报告，避免由局部倍数推断端到端收益。
