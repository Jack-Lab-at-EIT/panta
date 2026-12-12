# 223 — OCCT 显示三角化与自交检查并行

- 状态：done
- 阶段：多核性能
- 依赖：[192](192-geometry-repair-before-meshing.md)、[202](202-occt-sdk-upgrade.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-13

## 目标与范围

分离 STEP 读取/翻译、三角化、自交检查与显示转换时长，再测真实 OCCT 后端的扩展性。

在 `native/geometry` 对照 InParallel 与先配置 SetRunParallel 再执行检查。核对 SDK 实际 OSD/TBB 路径和初始化时机。STEP 翻译先测量。

第一批让 STEP/IGES 工程预览经 Rust 申请最多 2 个线程，至少有 16 个待三角化精确面时尝试使用锁定 SDK 的 OSD 池。仅在池实际容量符合额度时启用，适配器现有全局锁和 shape 拷贝边界继续管理 OCCT 调用。本轮先实测预览路径，自交检查按其独立收益与诊断回归评估。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [x] 多面复杂件、单大曲面、混合精确/已有三角化和自交输入分别对照 1 与多线程。
- [x] 共享边、来源面、法线与绕序正确，自交诊断一致。相同 shape 并发、公用缓存、取消/关闭无数据竞争或迟到发布。
- [x] 记录 CPU/RSS 和 TSan 实际覆盖，依据测量决定启用阈值。

## 验证计划与结果

在 Panta 仓库根目录执行受影响检查，并在 Fedora 与固定 OCCT SDK 上做 Release 对照。下文分别记录 SDK 探针、产品适配器及 Preferences 验证。

2026-12-12 在 Fedora Linux x86_64 用当前 OCCT 8.0.2 SDK 运行了 SDK 的 `OSD_ThreadPool` 双线程能力自检，通过。SDK 配方继续使用内建线程支持，Panta 三角化和自交检查的实际线程利用率由本任务测量。

### 本机 OCCT 采样（2026-12-12）

Fedora 44 x86_64，AMD Ryzen 7 9700X，OCCT 8.0.2 Linux SDK。用 SDK 头文件和库以 `g++ -std=c++20 -O3` 编译临时 C++ 探针。当前 shell 没有 `cmake`，因此该探针直接链接 SDK，未调用 Panta 几何导入适配器。形状由 1,000 个分离的 2 × 2 × 2 盒子组成，共 6,000 个面。每个档位重建 shape，预热一次后取 6 个样本的中位数。全探针峰值 RSS 为 224,264 KiB。

| OCCT 路径 | SDK 线程额度 | 中位耗时 | 输出与诊断 |
|---|---:|---:|---|
| `BRepMesh_IncrementalMesh`，`InParallel=false` | 1 | 215.87 ms | 6,000 面，12,000 三角形 |
| 同上，`InParallel=true` | 2 | 143.96 ms | 6,000 面，12,000 三角形 |
| 同上，`InParallel=true` | 4 | 97.06 ms | 6,000 面，12,000 三角形 |
| 同上，`InParallel=true` | 8 | 93.91 ms | 6,000 面，12,000 三角形 |
| `BRepAlgoAPI_Check`，`SetRunParallel=false` | 1 | 638.41 ms | `IsValid=true` |
| 同上，`SetRunParallel=true` | 2 | 599.53 ms | `IsValid=true` |
| 同上，`SetRunParallel=true` | 4 | 620.23 ms | `IsValid=true` |
| 同上，`SetRunParallel=true` | 8 | 568.85 ms | `IsValid=true` |

探针通过 `OSD_ThreadPool::DefaultPool()->SetNbDefaultThreadsToLaunch(n-1)` 配置并行调用额度，OCCT 的 Launcher 将当前调用线程计入总数。测量支持在多面形状上对三角化取得显著收益，并显示自交检查在该输入上的收益较小、随线程数不稳定。当前实现未启用并行；探针没有核对三角形逐项绕序和法线，也没有覆盖单个巨大曲面、已有三角化混合、真实自交和并发调用/缓存。224,264 KiB 是三角化和自交检查共用线程池的整个探针峰值，不能归因到单一路径。

未调用 `STEPControl_Reader`，因此 STEP 翻译与总导入占比仍未知。尚未对 Panta 原生调用增加 `InParallel` 或 `SetRunParallel`，也未跑 TSan。任务的共享边、来源面、法线、绕序与真实 shape 并发验收仍待完成。

### 正式复杂 STEP 对照（2026-12-12）

沿用 [221](221-gmsh-openmp-sdk.md) 的 59 面复杂件 `rounded-pocket-and-bore-block.step`，由 OCCT 8.0.2 正式 Linux SDK 临时探针直接读取 STEP、三角化或运行 `BRepAlgoAPI_Check`。使用 `g++ -std=c++20 -O3` 链接 SDK，当前环境无 CMake，因此未通过 Panta 的 `step_reader.cpp` 或 `geometry_asset.cpp`。每档创建新 reader 和 shape，4 次运行的首轮作为预热，表中为其余 3 轮中位数。STEP 读取和后续操作分别计时。线程数由 `OSD_ThreadPool::DefaultPool()->SetNbDefaultThreadsToLaunch(n-1)` 控制。探针整个进程峰值 RSS 为 51,612 KiB。

| 线程 | STEP 读取 ms | 三角化 ms | 已三角化面 / 三角形 | 自交检查 ms | 检查结果 |
|---:|---:|---:|---:|---:|---|
| 1 | 18.99 | 15.30 | 59 / 3,284 | 21.39 | 有效，0 故障 |
| 2 | 19.27 | 5.80 | 59 / 3,284 | 14.97 | 有效，0 故障 |
| 4 | 19.44 | 5.80 | 59 / 3,284 | 14.76 | 有效，0 故障 |
| 6 | 19.82 | 6.08 | 59 / 3,284 | 14.88 | 有效，0 故障 |

在这个 STEP 上，SDK 三角化从 1 到 2 线程约快 2.6 倍，继续加线程没有进一步收益。自交检查约快 1.45 倍，2 至 6 线程用时接近。STEP 翻译保持约 19 ms，未随后续线程设置变化。候选提示三角化的分面并行对该模型有效。此探针只比较面数、三角形数和检查诊断，没有比较三角形逐项绕序、法线、边界来源，也没有 Panta 调用链并发、缓存竞态或 TSan 覆盖。

### 产品预览接入

STEP/IGES 解码通过 Rust 共享预算弹性申请 1 或 2 个线程，等额度取消时不进入原生解码。OCCT 外层调用继续由同一把锁串行化，三角化只修改本次复制的 shape。在至少 16 个待三角化精确面且 OSD 内建池实际容量为 2 时开启分面并行，已初始化的较大池会走串行。锁定 SDK 的 `OSD_Parallel::For` 启动器可能显式指定工作项数量，因此用池的实际容量限制线程，避免只依赖默认 launcher 值。较早 SDK 探针表中的额度为请求设置，未观测实际活跃线程数。参见 [OCCT ThreadPool](https://occt3d.com/dev/doc/refman/html/class_o_s_d___thread_pool.html)。

在同一 59 面 STEP 上，用 Release Panta 适配器执行快照解码、预览三角化、法线和几何资产构造。每档三组独立进程、各组预热后九轮，报告组中位数的中位数。单线程／两线程的完整适配器墙钟为 67.23／49.07 ms，进程 CPU 为 67.09／70.46 ms，峰值 RSS 为 48.8／56.1 MiB。两档均生成 7,508 个预览三角形。SDK 单测表的离散化参数与产品预览不同。16 面是首批保守阈值，其它复杂度及 CPU 拓扑需通过任务 220 继续测量。

- 自交检查另用内建池容量固定为 1/2/4 的 SDK Release 探针，每档预热后九次。60 个分离盒中位数为 23.23/22.76/22.84 ms，均无故障。30 对相交盒的中位数为 45.45/37.76/33.67 ms，各档均报告 780 条故障。低收益的有效输入预计占正常修复入口的大部分，因此自交检查继续串行，现有自交拒绝回归继续覆盖实际修复诊断。
- Linux TSan 单独构建自有 native adapter 和测试。混合精确/离散面同时发起两个预览，核对共享形状的边界形状、三角形逐项顺序、角法线、来源图层区间及 B-rep 数据。大球面与实际 Faceted repair 自交拒绝也通过。锁定 OCCT 共享库及 Rust 未插桩，这些运行验证自有调用边界，不替代 OCCT 库内部的 TSan。

最终用 CTest 的 geometry 标签分别验证常规和 TSan 构建，均通过 45 项。完整应用的来源快照、工作区切换和取消继续走现有队列。终稿保留低收益自交路径，产品改动集中在大型 CAD 显示预览。并行收益以锁定制品和实际产品入口测得的 CPU、RSS、墙钟为准。

### 独立线程设置

Settings → General → Preferences 分别展示 Gmsh 边界、Gmsh 体网格、OCCT 预览和 Tet4 质量统计的线程设置。Auto 的参考值依次为 6、1、2、6。Gmsh 构造体网格时先划分边和表面；Delaunay 体网格也允许显式改档，Auto 采用 1，因为代表性单体的体填充提速有限。OCCT 预览支持 1、2 和 Auto，设置在下一次 STEP/IGES 预览生效。每项可选单线程关闭并行。单核可用环境只提供有效档位。先完成 [设置 HTML 原型](../../prototypes/shell/application-menu/settings-dialog.html) 验收并取得确认，再迁移 QML 和持久化。共享预算仍按可用能力执行。

Firefox HTML 原型复验通过，覆盖四项独立选档、页面切换保留草稿、保存、重新打开、取消和恢复 Auto。Fedora 本机的 Rust core 单测通过 243 项，1 项安装包测试按条件跳过，FFI 单测通过 43 项。CTest 中 `QtAdapter.UserSettingsStore`、`Qml.SettingsLanguageSwitch` 和 `App.MeshCommands` 通过，`Qml.ShellModuleLoads` 的 Preferences 子用例通过。后者仍复现 [218](218-fedora-wayland-desktop.md) 记录的 Offscreen Ribbon 几何断言。

结构评审同步修复用户截图中的线程标签截断。四项共用一份 QML 行布局，给标签留出换行空间，选择框最多占所在行的一半。跨机器的超上限提示移到可换行的说明中。继续沿用已确认的左右布局、选项和操作。Firefox 原型的几何和交互检查通过；Qt Offscreen 的 Preferences 子用例验证标签和下拉框分开、跨机器档位提示，以及四项独立保存。

最终 `cargo build --locked`、`cargo format --changed --check` 和 `cargo lint --changed --check` 通过。设置持久化、语言切换、网格 CLI 和 Preferences 交互的聚焦用例通过。
