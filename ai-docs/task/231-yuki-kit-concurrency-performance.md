# 231 — yuki-kit 共享执行器与工具路径性能

- 状态：done
- 阶段：多核性能
- 依赖：[217](217-yuki-kit-toolchain-consumers.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

与 Panta 的 CAE 内核分开度量共享执行器、制品供给和编译数据库。实际共性热点由 [External / 非本仓库] yuki-kit 持有。

用锁定的 `2a104d8` 对照 kit 既有基准，先验证短任务和空闲间隔下的启动/调度成本，再验证真实消费者。只有实测需要时评估 worker 短暂复用或改善临界区。下载与提取作为独立工具负载。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。另见[共享库评审](219-cpu-parallelism-review.md#yuki-kit-只读复核)。

## 验收标准

- [x] 覆盖突发与稀疏队列、1/2/4/8 worker、多生产者及真实 Panta 调用。记录参与执行的线程 ID 数、吞吐、队列 p50/p95、RSS、空闲 CPU 和关闭延迟。
- [x] 若调整执行器，保留总在途准入、启动失败回滚、panic 回执、关闭排空和 worker 自等待保护。以两个实际消费者的测量支撑新公共抽象。
- [x] 分开比较冷下载、缓存命中、SHA-256、解包和发布。单资产摘要保持标准 SHA-256，同一目标树的覆盖顺序与原子发布保持一致。仅在独立归档和明确资源预算下试验并发下载。

## 验证计划与结果

Panta 同步固定 `yuki-platform` 与 `yuki-xtask` 到 `b6f6eaa`，Cargo 依赖图仅变化这两个 Git 来源。执行器复用原工作队列、回执与关闭协议，公共 API 保持原形。冷下载、解包和发布维持现有串行事务。

2026-12-12，yuki-kit 在 `b6f6eaa` 合并短时空闲 worker 复用。三平台默认与全 feature 测试及 Linux Miri 通过。准入、关闭、空闲回收和 panic 的行为证据见 kit 任务 012。 [kit PR](https://github.com/Jack-Lab-at-EIT/yuki-kit/pull/5) · [kit CI](https://github.com/Jack-Lab-at-EIT/yuki-kit/actions/runs/48974192279)

### 执行器与 Panta 消费者

Fedora 44，Ryzen 7 9700X，Rust 1.100.0。分别用 `rustc --edition=2024 -O` 构建两个修订的同一执行器夹具。每档 4 个生产者，各提交 24 批。稀疏负载每批 1 个作业、间隔 4 ms。突发负载每批 32 个作业、连续提交。每档预热一次后测 5 次，表内为样本中位数。线程 ID 统计实际执行基准回调的 worker，是创建线程数的可观测下界。

| worker | 稀疏 p50 / p95，µs，旧 → 新 | 稀疏线程 ID 数，旧 → 新 | 突发总耗时，ms，旧 → 新 |
|---:|---:|---:|---:|
| 1 | 27.84 / 56.97 → 3.04 / 10.83 | 42 → 1 | 1.17 → 0.86 |
| 2 | 18.59 / 35.89 → 3.06 / 8.04 | 67 → 2 | 1.13 → 0.96 |
| 4 | 17.93 / 45.25 → 3.75 / 12.48 | 63 → 4 | 1.31 → 1.01 |
| 8 | 19.85 / 50.40 → 3.58 / 15.15 | 70 → 4 | 1.53 → 1.14 |

突发档每轮执行 3,072 个作业。4 worker 档从约 234 万增到 304 万作业/s，排队 p95 从 469.87 降至 364.52 µs。夹具进程峰值 RSS 为 3,408 → 3,236 KiB。各档空闲 120 ms 的 CPU 时间中位数均低于一次 Linux 计时 tick，随后关闭等待的中位数均小于 1 µs。该关闭测量在工作已排空后进行，带在途任务的关闭语义由 kit 回归验证。

以 Panta `054ab4d` 与仅更新 kit 固定值的版本构建 `cargo build --locked --release -p panta-core --example background_execution`，交替运行各五次。50 万 Tri3 的 8 个并发预检请求整批中位数为 61.84 → 58.79 ms，64 请求为 448.13 → 455.02 ms。解析负载收益混合，本次接入的可归因收益是短作业调度与线程复用。

### 工具路径

在本地 tmpfs 临时安装根使用 kit 的安装事务与标准 SHA-256 验证，计时拆分 HTTPS 或 `file://` 传输、摘要、`tar`、完成标记及原子发布、已完成目录命中。固定正式 Linux Gmsh 7.8 MB 与 OCCT 35.0 MB 归档。HTTPS 3 次，本地路径各 5 次，记录中位数。此处从干净的应用缓存启动，文件系统页缓存及 HTTPS CDN 缓存保持操作系统和服务的默认行为。

| 制品与来源 | 传输 ms | SHA-256 ms | 解包 ms | 发布 ms | 命中 ms |
|---|---:|---:|---:|---:|---:|
| Gmsh HTTPS | 1,217.08 | 3.76 | 44.68 | 0.038 | 0.007 |
| Gmsh 本地归档 | 4.92 | 3.61 | 43.32 | 0.029 | 0.006 |
| OCCT 本地归档 | 10.16 | 15.90 | 249.95 | 0.032 | 0.007 |

已完成目录命中未进入安装闭包。以上 HTTPS 仅测单归档，不能推断同源下载并发吞吐。对已生成的 Panta 编译数据库调用 kit 的读取入口，524,537 字节、243 条命令的热数据解析中位数为 0.127 ms，p95 为 0.168 ms。当前保留顺序下载、解包、摘要和编译库读取策略。

### 接入验证

在 Panta 根目录运行 `cargo metadata --offline --locked` 和 `cargo test-plan`，确认两个依赖的固定版本和完整受影响范围。`cargo verify-changed` 的格式、Clippy、分层及 92 个 native 翻译单元静态检查通过，进入 Rust 测试后遇到 `/tmp` 配额。换用 NVMe 临时目录后重跑 `cargo test-scope l2`，Rust 测试通过。CTest 157/159 通过，`Qml.RibbonPanels` 和 `Qml.ShellModuleLoads` 复现 [218](218-fedora-wayland-desktop.md) 登记的 Fedora offscreen 工具栏几何偏差。独立终审通过，锁文件仅有两个 Git 固定值变更。
