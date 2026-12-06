# 156 — 桌面与 CAE 主链性能测试及优化

- 状态：done
- 阶段：性能验证
- 依赖：[040](040-cargo-build-orchestration.md)、[048](048-performance-testing.md)、[100](100-tests-consolidation.md)、[135](135-step-volume-mesh-for-molding.md)、[146](146-solid-3d-gui-filling.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-02 / 2026-12-02

## 目标与范围

在当前 macOS arm64 环境采集桌面与 CAE 主链性能基线。用仓库现有 CPU、GPU、DSL、工程和网格基准覆盖已交付场景，并补测可运行的 STEP 及结果检查操作。按实测定位热点，以相同机器、输入及构建配置复测改动。本轮范围限于 Panta 的桌面和本地工程、几何、网格及显示路径，外部求解器明确排除。图形测量取决于可用会话，其他平台留作单独实机验证。

## 规范与边界

遵循[性能模块](../modules/performance.md)、[验证与评审](../standards/validation-and-review.md)、[注释](../standards/comments.md)和[仓库文件](../standards/repository-hygiene.md)规范。按热点所属模块修改，不新增跨组依赖。预计改动为内部性能优化，若保持可见布局与行为，跳过 HTML 原型。

## 验收标准

- 记录机器、构建配置、输入规模、测量口径及实际覆盖限制。
- 至少一处由测量支持的优化有同条件前后数据，保持调用方行为与输出语义。
- 运行受影响检查并完成独立评审，按照验证结果更新任务与索引。

## 实施范围

补充手动 Release 基准，以正式生成的体网格旁置文件分别测量 Mesh IR 校验、质量统计和切片。校验索引只跟踪需要匹配的边界面，保留拓扑诊断、结果和文件格式。原生 Mesh IR 转换基准同时包含 CXX 逐元素写入，每次 `push_back` 经多次 FFI 调用；改为 Rust 一次准备定长缓冲，C++ 直接填充。使用两种公开 STEP 夹具重复测量生成，以及对同一已保存网格执行质量和 VTU 命令。

Release 原生路径与 Rust 微基准的耗时差异较大。基线 CMake 链接了 launcher 构建依赖产出的未优化 Rust 静态库。用同一实现切换 Cargo profile 后确认影响，随后在根 `Cargo.toml` 将 Release 的构建依赖设为 `opt-level = 3`、`codegen-units = 16`。桌面 Release 构建和打包使用该配置。参考[构建、开发与部署](../architecture/build-and-development.md)和 [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html#build-dependencies)（2026-12-02）。

## 验证与评审

### 环境与口径

- 2026-12-02，从 `f4c79ba` 建立基线。仓库根目录，MacBook Air Mac16,12 / Apple M4 / 24 GiB，macOS 27.2.1 arm64，rustc 1.99.0、LLVM 22.1.7、Qt 6.12.1、VTK 9.7.0（Metal）、OCCT 8.0.1、Netgen 6.2.2604。
- 发布性能使用 Release 产物，文件读取使用暖系统页缓存。CPU 和硬件 GPU 套件分别用 `cargo run --locked --release -p panta-tests -- performance cpu --samples 31` 和 `performance gpu --samples 31`。默认 STL 工程由公开工程服务生成，包含 10,000 和 20,000 个合成三角面。
- `cargo performance all --samples 31` 的 Debug CPU 路径通过，GPU 在沙盒中报告无可用屏幕。Release GPU 在实际 macOS 图形会话中通过，记录离屏完成和硬件时间戳。
- 启动采样从创建 Release 进程计至 `panta.viewport.debug` 首条 `frame submitted`，预热 2 次，采样 11 次，首帧像素 2174 × 1250。此口径止于 VTK 提交。
- 原始日志及本地 CLI 对照脚本在 `target/performance/task-156/`。对照分别使用基线和当前 Release 二进制，按样本交换执行顺序。生成使用新工程，质量与导出共用同一已保存资产。用 macOS `/usr/bin/time -l` 采集单次进程峰值 RSS。

### 软件基线

| 场景 | Release 实测 |
|---|---:|
| 桌面启动至首次 VTK 提交 | p50 747.0 ms / p95 794.8 ms |
| QML 同时构造两个 Dock，1,000 条任务 | p50 5.21 ms / p95 5.73 ms |
| QML 两个 Dock 离屏帧完成，1,000 条任务 | p50 0.340 ms / p95 0.377 ms |
| 工程清单打开 / 原子保存 | p50 0.276 / 4.016 ms |
| STL 20,000 面首次激活到 DTO / 暖页缓存重载 | 22.52 ms / p50 22.31 ms |
| STL 文档缓存切换到 ready | p50 0.719 ms / p95 1.354 ms |
| STL 20,000 面首次激活到 VTK 队列完成 | 34.02 ms |
| STL 20,000 面换件到 VTK 队列完成 | p50 16.61 ms / p95 17.50 ms |
| STL 20,000 面视口场景更新至 VTK 队列完成 | p50 8.60 ms / p95 9.02 ms |
| 500,000 面 STL 的 64 个并发预检请求 | 整批 219.15 ms / 请求 p95 212.85 ms |
| DSL 夹具解析 / 工程工作区快照（Criterion `--quick`） | 16.92 μs / 337.74 ns |

加载两份 STL 文档后，DTO 合计约 2.06 MiB。CPU 基准进程后续峰值 59.42 MiB，Metal 工程视口基准进程峰值 230.73 MiB；后者含渲染后端和系统分配。

### 网格前后对照

`thin_gate_mm.step` 的最大尺寸取 0.5 mm，生成 15,148 个四面体。`box_mm.step` 分别取 1.2 mm 和 0.55 mm，生成 12,448 和 239,533 个四面体。密网格包含 44,663 个节点、16,708 个边界三角面和 3,303,298 字节的 v2 sidecar。初始 Release 小夹具生成中位数为 0.79 s 和 0.67 s，包含进程、OCCT、Netgen、校验和提交。[STEP 夹具](../../tests/fixtures/geometry/README.md)

| Release 网格微基准 | 基线 | 逐项优化后 |
|---|---:|---:|
| Rust 校验，10,000 个分离四面体 | 0.98 ms | 0.88 ms |
| Rust 校验，12,448 个连通四面体 | 1.34 ms | 0.81 ms |
| Rust 校验，15,148 个连通四面体 | 1.71 ms | 0.86 ms |
| Rust 校验，239,533 个连通四面体 | 38.22 ms | 8.53 ms |
| C++ DTO 转换、CXX 交接和 Rust 校验，10,000 个四面体 | 23.66 ms | 21.65 ms（网格改动）/ 1.04 ms（含 Release profile） |

每一状态重复三组，每组 21 个计时样本，表内为各组中位数的中位数。Rust 体网格基准用 `PANTA_BENCH_VOLUME=<asset.pmesh> cargo test --locked --release -p panta-file-exchange --test mesh_performance tetrahedron_validation_cost -- --ignored --nocapture`。独立测得密网格质量计算约 62–68 ms、截面提取约 4–5 ms。网格本身已在计时前解码。

| 239,533 个四面体，CLI 暖页缓存 | 耗时 p50 前 → 后 | 单次进程峰值 RSS 的 p50 前 → 后 |
|---|---:|---:|
| 网格质量 | 1,640.8 → 252.4 ms | 102.22 → 75.41 MiB |
| 全网格 VTU | 1,017.0 → 263.3 ms | 98.64 → 71.81 MiB |
| 截面 VTU，法向 `[1,1,1]`，50% | 2,154.5 → 409.3 ms | 100.56 → 73.58 MiB |

每种 CLI 操作按相反顺序交替执行基线与最终 Release 产物，预热 2 对并保留 11 对正式样本，使用同一个 `mesh-step-r1`。体积、质量分布、最差单元编号及两类 VTU 的 SHA-256 逐一一致。命令延迟含进程启动、工程打开、资产读取及正式操作。表中端到端收益包含 Release 构建依赖优化和网格实现两部分。

### 桌面复测

- 最终版本通过 Release CPU 和 Metal 离屏 GPU 套件。相同合成负载下，20,000 面 STL 暖页缓存重载的墙钟 p50 为 22.31 → 12.51 ms，进程 CPU p50 为 14.40 → 3.42 ms。该模型的首次激活到 VTK 队列完成单次测值为 34.02 → 22.14 ms。
- 最终版本使用 `PANTA_BENCHMARK_PRESENTATION=1` 执行真实窗口工程视口基准，两个模型各完成 31 个换件样本。20,000 面从场景更新至 VTK 提交的 p50/p95 为 33.34/33.51 ms。离屏队列完成和窗口提交分别记账。
- 独立启动批次的负载差异较大。复制相同 `.app` 布局并替换对应二进制后交错启动，预热 2 对并保留 11 对。系统 1 分钟负载约 52–60，旧版和新版的 p50/p95 分别为 1,782.9/2,174.1 ms 和 1,779.2/2,251.5 ms。中位数相近，样本不足以确定尾延迟变化。
- `cargo build --locked` 后用 `cua.getApp` 绑定 Debug `.app`，截图确认欢迎页、VTK 字样、方向标记和坐标轴已渲染。退出后应用清单显示进程已关闭。本次改动落在内部计算和构建路径，适用 HTML 原型豁免。

### 独立评审

独立只读评审核对了诊断顺序、边界匹配、重复识别、CXX 数组长度和分配失败传播。60,000 个固定种子模型的旧、新拓扑诊断对照一致。修复其发现的空截面基准限制，并复查压缩后的匹配、重复标记状态。

增量评审核对 Release profile 配置和实际 CMake 链接路径，确认编译命令启用优化。按其建议注明 launcher 按修改时间选择静态归档，构建依赖与普通依赖的实例均可能被选中。

提交前按 Brooks-Lint PR Review 复核完整暂存差异。核对域校验诊断、CXX 定长缓冲写入、Release 配置传播及回归保护，未发现需要修复的问题。`cargo test --locked -p panta-mesh -p panta-ffi` 与 `ctest --test-dir target/native/debug -R '^MeshIr[.]' --output-on-failure` 通过，后者为 8 项跨语言网格校验用例。

### 回归验证

- `cargo build --locked` 与 `cargo build --locked --release` 通过。Release CMakeCache 指向已用 `-C opt-level=3` 编译的 `panta-ffi` 归档。首次启用优化的实验构建耗时 1m49s，复用该产物的仓库配置构建通过。此次复用数据无法量化洁净构建的额外成本。
- `cargo test-plan` 将根 profile 配置判定为公共构建边界。最终 `cargo verify-changed` 退出码为 0，格式、Clippy、依赖与分层、72 个 LLVM 翻译单元、Cppcheck、QML 检查及 Rust 回归均通过。原生 / QML CTest 97/97 通过。
- 首次常规沙盒验证有一个 Qt 原生设置测试因系统偏好写入权限失败。该用例在桌面会话权限下单独复跑并通过，最终完整验证也通过。
- `git diff HEAD --check` 与任务链接检查通过。网格文件格式和诊断行为由既有回归及固定资产对照验证。旧的逐标量桥接写入与体单元全量面索引已移除。

## 完成摘要

已为 macOS arm64 上的 Panta 建立桌面、工程、STL 和 STEP 主链基线，并完成边界匹配索引、CXX 批量缓冲及 Release 构建依赖优化。密网格的质量查询中位数下降约 85%，进程峰值 RSS 中位数下降约 26%。输入以合成 STL 和仓库 STEP 夹具为主。Windows / Linux 实机、生产规模模型与结果播放性能留作后续测量，外部求解器按用户指定范围排除。
