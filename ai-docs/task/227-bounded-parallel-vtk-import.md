# 227 — PVTU 有界并行解码

- 状态：in-progress
- 阶段：多核性能
- 依赖：[170](170-parallel-vtk-import.md)、[220](220-cpu-budget-and-baselines.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-12 / 2026-12-12

## 目标与范围

降低大 PVTU 的读入时长，保留声明顺序和严格校验。

涉及 `panta-core`、`panta-file-exchange`、`native/vtk-io`。每个在途块独立 reader，先核实实际 SDK 下 reader 实例和全局设施的线程安全。以块数、解码字节与工作额度限制在途数据，声明顺序合并。

遵循[多核计算设计](../modules/cpu-parallelism.md)、[性能测试与剖析](../modules/performance.md)及[验证与评审](../standards/validation-and-review.md)。

## 验收标准

- [ ] 串并结果的节点/单元/场顺序、全局 ID、ghost 和冲突诊断一致，重复块及坏块路径覆盖。共享入口的 PVTP 路径同时回归顺序、ghost、取消与错误处理。
- [ ] 块失败、来源替换或取消可回收资源，保持源校验和原子发布。报告读取、解码、合并各耗时及 RSS。
- [ ] 1/2/4/8 worker 在小块、多块和大块不均匀场景有数据，记录 VTK/TSan 可覆盖范围。

## 验证计划与结果

### reader / CXX 边界检查及原生并发样本（2026-12-12）

- `vtk_io::read_vtu` / `read_vtp` 每次调用在函数栈内创建自己的 `vtkCallbackCommand`、XML reader 与结果对象。测试夹具下，8 个独立 reader 并发重复读取互不相同的 VTU，返回的点数、单元数、首单元连接、ID 数组名和字段数均与串行读取一致，七轮未发生错误。由于 SDK 的 VTK dylib 未启用 TSan 且 VTK reader 文档/实现没有给本调用链的全面并发保证，这只证明当前锁定 Linux 9.7.2 制品下的小型无头输入运行稳定，不替代全局 VTK 线程安全证明。
- bridge 暴露的 CXX `FileExchangeBackend` 在 `crates/panta-ffi/src/lib.rs` 仅对 Rust 标记 `Send`，没有 `Sync`。当前 PVTU/PVTP 导入只把一个 `&FileExchangeBackend` 捕获进 `FnMut` 解码闭包，不能在并行作用域共享此引用。桌面端由 `project_import.cpp` 将一个 `std::make_unique<NativeFileExchangeBackend>()` 移交本次操作。若做 piece 并行，CXX 边界须按 worker 独占一个 backend；可给 C++ adapter 增加无 Qt 的 backend factory，由各 Rust worker 获取唯一实例，或者把 piece 工作委派给拥有 backend 生命周期的 C++ runner。先做 `Send + !Sync` 的编译断言和跨层停止/析构检查。
- Release 原生 harness 直接调用锁定的 `panta::vtk_io::read_vtu`，预先读入 8 个 VTU 字节缓冲，各含 20,000 Tet4、80,000 个点、全局点/单元 ID 和一个单元场。总计 160,000 Tet4、8 块和 18,677,908 源字节。每档一轮预热，之后 6 次计时各处理相同 8 块，独立 worker 从输入序号动态取块，执行结果数和字段身份断言。Fedora 44、Linux x86_64、Ryzen 7 9700X、VTK 9.7.2、`-O3 -DNDEBUG`；输入文件预读后计时，不含磁盘读取与 `ParallelGrid` 合并。该轮采样期间主机负载较轻。其他运行在同时负载较高时整体更慢，故此合成小样本主要用来确认趋势及 reader 实例可独立运行。

| reader worker | 8 块解码墙钟 p50 | 进程 CPU 时间均值 | 说明 |
|---:|---:|---:|---|
| 1 | 148.98 ms | 149 ms | serial reader 基线 |
| 2 | 79.43 ms | 156 ms | 1.88× |
| 4 | 45.99 ms | 179 ms | 3.24× |
| 8 | 41.25 ms | 289 ms | 相对 4 worker 缩短 4.74 ms |

- 整次程序峰值 RSS 为 128,684 KiB。它运行了所有四档，每档顺序重用 8 个输入，不能解释为某个 worker 档单次解码驻留；计时回合内同时最多 8 块。源码结构上，每块仍可声明 10,000,000 点、10,000,000 单元与 32,000,000 个 field scalar 值；按当前 Rust 输出槽位估算，坐标约 240 MB、`IndexedCell` 约 200 MB、`Option<f64>` 标量约 512 MB，合计约 952 MB，尚未计 native VTK 数组、源快照与转移重叠。旧的 696 MB 粗算按每个标量 8 字节计，少算了 Rust 可空字段槽位。此组合是逻辑输出载荷容量，不代表进程峰值；当前串行预检只用确认必然保留的数据计算超限下界。512 MiB 总解码限额在解码完成后累计检查，不能防止瞬时峰值超预算。未来并行实现仍需按 XML 声明和 VTK 暂存估计峰值 reservation，并同时计入来源字节和 Rust 输出拷贝；额度允许时才启动下一块，无法估算或额度不足时顺序解码或拒绝超限输入。计时结果未测读取及顺序合并，不主张该倍数是 PVTU 整体加速比。

- 复测夹具为临时程序 `/tmp/panta-task227-bench/generate.py`、`build.py`、`bench.cpp` 及 `pieces/`。VTU 使用 20,000 个线性四面体逐块、明确的全局 ID 和压力单元场。先执行 `python3 /tmp/panta-task227-bench/generate.py` 生成 fixture，再执行 `python3 /tmp/panta-task227-bench/build.py`，它使用仓库 Release `compile_commands.json` 编译并链接现有 `panta_vtk_io` 与锁定 VTK SDK。运行命令为 `flock /tmp/panta-quick-wins-perf.lock env LD_LIBRARY_PATH="$PWD/.toolchain/deps/sdk/vtk/9.7.2/linux-x86_64/lib" /usr/bin/time -f 'max_rss_kib=%M wall=%e user=%U system=%S' /tmp/panta-task227-bench/bench /tmp/panta-task227-bench/pieces`。单次结果和完整命令记录在 `/tmp/panta-task227-bench/final.log`。夹具没有放进仓库，也没有启用生产并行导入。

### 串行预算预检实现验证（2026-12-12）

- `cargo test --locked -p panta-core parallel_import --lib`：4 项通过，覆盖来源检查和剩余额度向 decoder 传递。
- `cargo test --locked -p panta-ffi --lib`：43 项通过，CXX backend 与 Rust budget 参数链路通过编译和链接。
- Release `panta_vtk_io_xml_import_test`：预算恰好 211 / 212 字节的 VTU 边界、重复名称字段回退；Release `VTP` fixture 的 347 / 348 字节边界均通过。重复名称输入由 VTK 保留首个数组，预检跳过此类不确定声明，没有提前拒绝。
- 小/中 PVTU 片段串行微基准：预热后 15 轮交错配对，源数据预读，包含 piece decoder，不含磁盘读取或 merge；中样本 8 × 20,000 Tet4（18.7 MB）预算路径 p50 比普通读取低 0.78%，小样本 4 × 500 Tet4（188 KB）高 0.37%，变化在运行噪声范围内。预检复用正式 reader 的 `UpdateInformation()` 结果，无第二次 reader metadata parse。

本次实施只增加串行解码前的保守输出下界检查，并复用正式解码 reader：VTK 在 `UpdateInformation()` 后、`Update()` 前检查声明的点数、单元数，以及名称唯一、单分量的 `Float32` / `Float64` 点场和单元场元组数；Rust 传入最终输出中坐标、单元和 `Option<f64>` 字段槽位的大小。重复字段名或无法可靠计数时跳过提前拒绝，正式解码和现有解码后限额继续负责兼容行为。仅当已解码块的实际载荷加当前块必需输出下界超过现有 512 MiB 逻辑载荷限额时提前拒绝。这不是进程峰值内存估算，也不证明 reader 可并发调用。相关实现位于 `native/vtk-io/src/xml_grid_import.cpp`、`native/bridge/src/file_exchange_backend.*`、`crates/panta-ffi` 与 `crates/panta-core/src/project/parallel_import.rs`。原生小样本覆盖预算边界；并行解码仍未启用。

预算路径与普通读取路径使用相同的 VTK reader，额外工作只扫描一次已解析的 PointData / CellData 声明。Release 构建上以 15 轮交错配对、预热后测量预读字节的串行解码：4 块 × 500 Tet4（约 188 KB）普通路径 p50 1.747 ms，预算路径 1.754 ms（+0.37%）；8 块 × 20,000 Tet4（约 18.7 MB）普通路径 148.783 ms，预算路径 147.618 ms（-0.78%，视为测量噪声范围）。该测量不含文件读取及并行合并，不是多线程收益。复用 `/tmp/panta-task227-bench/pieces` 大样本；小样本由同目录生成器改为 4 块 × 500 Tet4，输出在 `/tmp/panta-task227-bench-small/pieces`。二者均直接调用锁定 SDK 的 `panta::vtk_io`，使用 24 / 20 / 16 字节的点、单元及字段槽位预算。

后续才可实现块间并行：为每个 worker 创建独占 CXX backend，并在所有分块解码完成后严格按 PVTU/PVTP 声明序号执行 `ParallelGrid::append/finish`。固定索引来源解析、拒绝重复 canonical path、源总字节累计、来源 hash 与二次校验，取消，PVTP 三角面校验及按最早块号选择错误都需保留。共享点/单元 ID、ghost 过滤、重复值冲突和字段重排由串行 merge 保留原语义。当前测试还未比较串行与并行归并结果；也没有不均衡大块、取消/worker panic 回收、并发峰值 RSS 或 native TSan 证据。三项原验收均未完成，本任务保持 in-progress。
