# 165 — 旧版 VTK `.vtk` 网格与结果导入导出

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-06

## 目标与范围

新增旧版 `.vtk` 的独立读写适配器，复用 [`.pmesh` 与 `.presult` 契约](../architecture/mesh-file-format.md)。已导入的体网格与结果可以导出为标准 `.vtu`，也可向旧工具导出 `.vtk`。 [VTK Legacy File Format](https://docs.vtk.org/en/latest/vtk_file_formats/vtk_legacy_file_format.html)

首期核对 ASCII、大端二进制、`POLYDATA` 三角表面和 `UNSTRUCTURED_GRID` Tri3 / Tet4 的兼容性。对照已有 VTU 入口保留节点和单元编号、标量关联及可识别标签，缺失坐标单位时显式确认。VTU 导出反馈需要准确说明实际输出的拓扑与结果。

Legacy 读取器和写出器分别放在交换 crate 的 `parser/vtk.rs` 和 `export/vtk.rs`。仓库锁定的 VTK 9.7 SDK 没有 `IOLegacy` 公开模块。Legacy 读写采用默认特性关闭的 Rust crate `vtkio`，STEP 的 OCCT 与 VTU 的 VTK IOXML 继续走现有原生适配器。两个索引网格格式共享工程网格和标量契约。使用独立的 VTK Legacy reader 回读输出。

Home 的 Import 与 Export 及 Results 的 Export Results 使用现有弹窗、资产选择、单位确认和原子写出流程。筛选器增加 `.vtk`，索引网格、体网格及导入结果的现有格式选择器提供 VTU、VTK。Fill 归档帧仍用 VTU。本任务增加格式可用性及其说明，沿用已确认的布局、控件和交互顺序。

## 验收与验证

- [x] 通过 ASCII、二进制夹具核对源 `.vtk` 移走后的重开和 `.vtu` 导出回读。
- [x] 从工程资产导出 `.vtk`，用独立 VTK 读取器核对单元、坐标、结果关联和可识别标签。明确写出的 Legacy 版本及编码。
- [x] 核对单元、标签、节点场及单元场。对损坏连接、未知单元和字段数量不匹配给出明确诊断。
- [x] 确认 SDK 模块、受影响测试和导入导出入口。涉及可见交互改动时按仓库原型工作流验证。

## 依赖选择

用独立 VTK 9.7.2 生成 4.2 和 5.1 的 ASCII、大端二进制夹具，在临时 Rust 工程比较。任务选用 `vtkio 0.7.0-rc2`，关闭默认 XML、压缩、异步及并行特性。它可以处理 Tri3/Tet4 与三角 POLYDATA，按源顺序保留 f64 坐标，写出接口接受 `io::Write`，可直接接入取消检查和原子发布。稳定版 0.6.3 缺少 5.1 偏移连接支持。

| 候选 | 核对结果 |
|---|---|
| [paraviz-io 0.3.4](https://crates.io/crates/paraviz-io/0.3.4) | 4 个 4.2 夹具读取成功。8 个 5.1 夹具读取失败。读取坐标转为 f32，公开写出入口接收路径，默认特性关闭后仍引入其他格式依赖。 |
| [tetraglass-io 0.3.0](https://crates.io/crates/tetraglass-io/0.3.0) | 6 个体网格夹具读取成功，覆盖 5.1 的 32 位和 64 位偏移。Legacy 只读体网格，缺少 POLYDATA 解析和 Legacy 写出。 |
| [ritk-vtk 0.5.0](https://crates.io/crates/ritk-vtk/0.5.0)、[cfd-io 0.3.0](https://crates.io/crates/cfd-io/0.3.0)、[mesh-sieve 4.0.2](https://crates.io/crates/mesh-sieve/4.0.2) | 源码复核。ritk-vtk 缺少 5.1 偏移读取，cfd-io 的 VTK 功能复用 ritk-vtk。mesh-sieve 的 Legacy 范围为 ASCII UNSTRUCTURED_GRID。 |

`vtkio` 执行格式读写。适配层补充段计数与重复段核对、二进制单元类型校验、单位确认、可识别标签和字段名称转换。读取 5.1 时支持 `vtktypeint64`。32 位偏移和 ASCII NaN 有格式诊断。Legacy 写出保留二进制缺失值、坐标尺度、时间、网格标签和标量。字段的单位文本随 VTU 写出。Fill 归档帧沿用 VTU 入口。

## 验证记录

- macOS 27.2.1 arm64、Rust 1.100.1、VTK SDK 9.7。在仓库根目录运行 `cargo test --offline --locked -p panta-file-exchange --lib`，23 项通过。新增用例覆盖 4.2 三角表面、4.2/5.1 体网格、名称转义、单位元数据、二进制缺失值、坏连接、未知单元、重复段和字段数量错误。
- Chromium 1280 × 720 渲染现有导入和导出原型。VTK 导入选择单位后显示尺寸并可确认，体网格导出选 VTK 后原生保存流程的原型使用 `.vtk` 后缀。两个脚本通过 `node --check`。
- `cargo build --locked` 后打开 macOS 实窗。Home Import 选择 VTK 9.7.2 生成的 5.1 二进制四面体，确认毫米后显示 1 × 2 × 3 mm。点场显示源字段名与单位，Home Export 保存索引网格 VTU，Results Export Results 保存 Legacy 4.2 二进制，应用显示成功。验收后退出。
- VTK 9.7.2 的独立 Legacy 读取器回读 9 个 Panta 写出文件和 GUI 写出的结果，核对原始点、Tri3 / Tet4 连接、标签、字段和缺失值。移走 GUI 导入的来源后重开工程并导出结果，独立 VTU 读取器确认结果与原网格、标签、点场、字段单位和缺失值一致。原生桥接回归依次导入 ASCII 和二进制文件，分别移走来源，重开并回读 VTU，覆盖点场与单元场。
- 独立评审发现 vtkio 会舍弃重复关联段和外层计数。补齐段声明校验与回归后，独立复核通过。复核也覆盖 Rust 经 CXX 到 QML 的格式分派、原子发布与覆盖保护。

- 撤走来源后通过 CLI 另导出同一修订的分析体网格，独立 VTK 回读一个 Tet4、四个边界 Tri3、区域和边界组标签。
- `cargo test-plan` 因 Cargo.lock 及共享 CXX 接口变化选择完整范围。`cargo verify-changed` 通过格式、Clippy、分层、native 静态检查、QML lint 和 Rust 测试，107 项 native/QML CTest 全通过。包含旧版 VTK 撤源重开回归和中文选择器的 `.vtk` 过滤断言。对复审后新增的重复单元关联用例定向复跑，交换 crate 23 项通过。
- 合并前独立终审核对 Legacy 编解码与工程入口。用 VTK 9.7.2 回读额外的全精度及极值夹具，确认坐标、拓扑、缺失值和点场与单元场。修复不支持的扩展名在中文界面回退到旧英文的问题。修复后 `cargo verify-changed` 再次通过，107 项 native/QML CTest 包含中文工程状态提示的端到端断言。`cargo audit` 通过安全公告、依赖规则、许可证与来源检查。

## 完成摘要

桌面和 CLI 共用工程导出服务。桌面可导入 Legacy `.vtk` 并按索引网格保存，导出的网格和导入结果可选 `.vtk` 或 `.vtu`。旧版写出采用 4.2 大端二进制，已通过独立 VTK 回读和撤走来源后的重开验证。
