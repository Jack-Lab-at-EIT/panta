# 178 — File Exchange 的统一格式分派

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[160](160-step-geometry-import.md)、[163](163-geometry-mesh-and-result-export.md)、[164](164-indexed-pmesh-vtu.md)、[166](166-cae-import-formats.md)、[173](173-file-exchange-export-dialog.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-06 / 2026-12-06

## 目标与范围

GUI 的 File Exchange 保持 Import 和 Export 两个操作入口。Rust 按已选格式和数据类型分派，读取器放在 `panta-file-exchange/src/parser/`，写出器按格式放在同一 crate 的 `src/export/`。STL 在 Rust 解析。Rust 通过 CXX 调用 OCCT 适配器解码和编码 STEP/STP，通过同一后端调用 VTK 适配器解码 VTU 和编码 Fill 帧。工程服务继续处理事务、资产、修订和原子写入。

本次覆盖已有格式及数据种类，同时保留 CLI 行为。Legacy VTK 由 [165](165-legacy-vtk-exchange.md) 接入。本次不改可见页面、控件、文件选择器或交互布局，无需 HTML 原型。

维护 [File Exchange 文件交换](../architecture/file-exchange.md) 作为当前格式与实现边界的入口。

分支评审补查来源复核的职责与资源成本。将 STL、STEP 和 VTU 的逐字节复核收拢到交换层，改用固定大小缓冲并保持取消、来源状态和诊断语义。VTU 预检只计算摘要，直接遍历显示外表面，省去完整展开三角形的临时缓冲。

VTU 确认时校验毫米坐标的表面跨度。使用相距极远的两个三角面覆盖单个坐标仍有限但包围盒溢出的情况，拒绝提交并保留可重开的原清单。

导入与 Fill 帧导出均在读取前应用 VTU 源文件上限，避免为原生转换必然拒绝的输入分配整文件缓冲。

桥接入口按原生导入职责命名。STEP 和 VTU 直接生成 CXX 共用的预览数据，清理桥接层未使用的格式专属预览类型。

读取 VTU 时直接将来源快照交给 VTK 的等价字节入口，省去构造第二份输入字符串。

## 验收与验证

- GUI 的现有入口覆盖 STL、STEP/STP、VTU 导入和已有导出组合。格式大小写、别名、未知格式、数据与格式不匹配、取消与失败保留稳定诊断。
- 格式专属代码归属于对应模块。Rust 层统一处理分派，C++ 只适配实际 native reader / writer，消除两层重复识别。
- 以 Cargo 选择器验证新模块路径及消费者闭包，运行各格式行为与原子发布回归。记录独立评审和验证结果。

## 验证记录

- 后续将 `parser/` 提到 `src/`，导入分派和 VTU 写出共用格式数据契约与字段校验。目录调整后，`cargo test --offline --locked -p panta-file-exchange` 通过 16 项，`panta-tests` 的范围选择器通过 28 项。文件交换 crate 的 Rust 格式和全部 target 的 Clippy 检查通过。最终 `cargo test-scope all` 的 Rust 与 105 项 native/QML CTest 均通过。权威文档的 11 个本地链接均有效。

- macOS 27.2.1 arm64、Rust 1.99.0。在仓库根目录运行 `panta-file-exchange` 16 项、`panta-mesh` 28 项、`panta-core` 库 165 项、CLI 14 项及影响范围选择器回归，全部通过。迁移后的 `mesh_performance` Release 测试已执行。
- `cargo build --locked` 通过。真实 macOS 窗口从 Home 的 File Exchange 导入 `box_mm.step`，预览显示 10 × 20 × 30 mm，工程提交到修订 1。经同一工具栏导出 STEP，窗口显示成功，输出含完整 ISO 10303-21 首尾标记。验收结束后关闭应用。
- 最终构建的真实窗口导入含点场和单元场的单四面体 VTU，通过 Results 的 Export Results 导出。回读文件确认四个点、一个单元、温度点场及缺失值、压力单元场 125。验收后退出应用。`cargo verify-changed` 与 macOS TSan 各 105 项 native/QML 用例通过。
- 独立评审核对 STL 解析迁移、格式分派、原生调用、取消、覆盖与数据所有权。权威架构文档的本地链接逐一核对，文中直接指向现有界面、源码和测试。
- 分支评审复现两个有效三角面在比例 2 的换算后整体跨度溢出，旧实现提交 `null` 并导致重开失败。新用例核对失败诊断、原清单字节、工程修订及重开。来源测试覆盖跨 256 KiB 块的内容变化、缩短、附加、取消、重试和 VTU 超限。128 MiB 来源的独立进程最大驻留内存由 258.23 MiB 降到 130.22 MiB，测量只覆盖快照确认。
- macOS arm64、Rust 1.99.0，使用 `cargo run --locked --release -p panta-core --example vtu_field_performance` 对同一已解码拓扑取 7 个样本的中位数。500,000 个 Tri3 面的摘要由 8.244 ms 降至 3.790 ms，减少 36,000,000 B 临时坐标。93,750 个 Tet4 的摘要为 19.398 ms 与 19.628 ms，减少 540,000 B；计时范围为 Rust 摘要计算。
- 分支评审后，交换层 18 项、工程核心库 166 项、网格库 30 项通过。`cargo verify-changed` 与 macOS TSan 均通过 106 项 native/QML CTest，涵盖 STEP 和 VTU 的同一预览契约与工程重开。独立评审核对来源、缓存、桥接契约及关闭路径。
- 原生 VTU 字节入口改动后，`cargo verify-changed` 和 macOS TSan 各通过 106 项。其中 VTU 桌面集成回归通过实读、预览、导入、重开、切场与导出。
