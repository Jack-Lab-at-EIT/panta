# 170 — 并行 VTK 分块导入

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)、[168](168-vtp-surface-import.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-08

## 实施范围

首批读取 `.pvtu` 引用的 VTU 分块并验证稳定单元及字段合并。使用含共享点、故意重复坐标及 ghost 标记的两块夹具，确定身份、去重和字段顺序。`.pvtp` 在相同合并规则对表面生效后接入。拒绝缺失、越界或非法分块引用。 [官方资料](https://docs.vtk.org/en/latest/vtk_file_formats/vtkxml_file_format.html#parallel-file-formats)

- Rust 校验并行 XML 索引并按 `Piece` 顺序读取同目录树内的 VTU 或 VTP，复用 VTK IOXML 解码单块。失败诊断包含分块序号和相对路径。确认时复核索引及分块内容；提交后从工程资产读取。
- 只合并全局编号相同的点，保留不同编号的重合点。没有全局编号时，各块点编号保持独立。按块和块内顺序写入保留的单元，过滤重复及隐藏 ghost 单元。点场、单元场和标签跟随其拓扑。
- 复用索引网格预览和导出流程。先在 HTML 验证 PVTU/PVTP 文件筛选、单位和结果场预览，经确认后同步桌面导入入口。
- PR #148 的依赖审计触发了 `main` 既有 `serde_json` 版本的两条新公告。将 workspace 的最低和锁定版本更新至两条公告的首个修复版本，沿用本任务重新验证。[RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html)、[RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html)

## 验收

- [x] 登记可分发夹具、后端版本、单位与数据范围，校对来源编号及导入诊断。
- [x] 验证工程资产写入、撤源重开和现行交换格式导出回读。[资产契约](../architecture/mesh-file-format.md)

## 验证记录

- 维护者确认复用现有索引网格预览。浏览器策略限制本地文件自动渲染，使用 Node 检查两个 HTML 示例的文件后缀、单位确认按钮、毫米尺寸和结果面板跳转。
- [合成夹具](../../tests/fixtures/vtk-io/README.md)使用锁定的 VTK 9.7.0，记录了两组分块的点和单元编号、单位、包围盒和预期字段。
- 独立评审核对索引 XML、分块路径和确认时的摘要、ghost 及字段合并、工程与 FFI 分派、测试和资产回读。补齐后缀目录断言，并修复普通点所在块的单元全被过滤时可能使用重复点字段值的问题。复核确认正反分块顺序的回归覆盖和点表压缩的映射。
- macOS arm64、Rust 1.100.1 下 `cargo build --locked` 通过。实窗从同一文件选择器导入两种夹具。按英寸预览，PVTU 显示 3 个四面体和 50.80 × 25.40 × 50.80 mm，PVTP 显示 3 个三角形和 50.80 × 50.80 × 0.00 mm。视口显示 PVTU 压力场 101–303 Pa 及 PVTP 温度场 310–360 K。验收后退出应用。
- 聚焦 CTest 3/3 通过。并行网格用例核对两种格式分别保存 `.pmesh` 与 `.presult`，撤走索引和全部分块后重开工程并导出 VTU，回读点号、单元号、连接、网格标签、场顺序、单位、缺失值和时间。Rust 用例验证文件缺失、引用重复、相对路径和符号链接越界、索引连接越界及预览后替换分块。
- `cargo test-plan` 因翻译资源变更选择完整范围。`cargo verify-changed` 的格式、Clippy、分层、LLVM 检查、cppcheck、QML lint 和 Rust 测试通过。沙箱内聚合 CTest 126/127 通过，`QtAdapter.UserSettingsStore` 因无法写入 macOS 系统偏好目录失败，在沙箱外只复跑该项并通过。Linux 和 Windows 尚未运行。
- 合并前独立评审核对了相对 `main` 的完整实现与测试，无待处理发现。复跑文件交换库 36 项、工程分块导入 3 项，以及 PVTU/PVTP、VTP 和 PVD 的桥接 CTest 3 项，均通过。
- `serde_json` 更新至 1.0.157 后，`cargo audit` 的公告、依赖限制、许可证和来源检查均通过。`cargo test --offline --locked -p panta-core -p panta-file-exchange --lib` 在 macOS arm64 通过 212 项。独立复核确认只有 workspace 声明及该包的版本和校验和变化。
