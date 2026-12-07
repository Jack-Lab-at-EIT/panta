# 168 — VTP 表面网格与结果导入

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[164](164-indexed-pmesh-vtu.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-07

## 实施范围

从 XML PolyData 导入三角表面及节点、单元标量。用共享节点与同坐标独立节点夹具核对 `.pmesh`，用单位、缺失值、标签及 VTU 导出夹具核对 `.presult`。多边形三角化需验证原单元字段映射后再启用。 [官方资料](https://docs.vtk.org/en/latest/vtk_file_formats/vtkxml_file_format.html#polydata)

## 实施边界

- 首批支持一个非空 `Piece` 的 `.vtp`，保留源节点、三角单元及绕序。拒绝含顶点单元、线、条带或非三角多边形的来源。并行分块由任务 170 承接。
- C++ `vtk-io` 解码冻结的 XML 来源并复用 VTU 的读入边界。Rust 复核点和单元字段与拓扑的对应关系、统一到毫米，并使用已有的索引资产和结果事务。VTP 表面可显示和导出带字段的 VTU，不开放体网格操作。
- 导入预览复用索引网格布局，新增 VTP 文件筛选和示例。先验收 [HTML 原型](../../prototypes/shell/open-project/open-project.html?import&example=vtp)，再同步 QML。

## 验收

- [x] 登记可分发夹具、后端版本、单位与数据范围，校对来源编号及导入诊断。
- [x] 验证工程资产写入、撤源重开和现行交换格式导出回读。[资产契约](../architecture/mesh-file-format.md)

## 验证记录

- 2026-12-07 在 Edge 检查现有索引网格布局的 VTP 原型。选择英寸前确认按钮禁用，选择后显示 50.8 × 25.4 × 0 mm。确认后可在 Imported Results 选择点场及单元场，表面件的分析网格类型保持禁用。维护者确认复用布局后迁移 QML。
- 使用锁定 VTK 9.7.0。`cargo build --locked` 通过后在 macOS arm64 实窗从 Home 导入合成 VTP。英寸预览显示 50.80 × 25.40 × 0.00 mm，在视口验证温度点场与压力单元场切换及 Solid 3D 禁用。验收后退出应用。
- 聚焦 CTest 7/7 通过。VTP 测试核对 6 个原始节点、3 个三角单元、共享边、重合独立节点和原编号，拒绝非三角单元、越界索引、字段元组错配和多块。工程测试验证 `.pmesh` 与 `.presult`、撤源重开、字段显示、VTU 导出回读的单位、缺失值、标签与时间。原有 VTU 及 Fill XML 回归通过。样例见 [夹具说明](../../tests/fixtures/vtk-io/README.md)。
- 独立评审覆盖 XML 边界、索引事务、显示及导出、VTU 与 Fill 回归和影响范围选择，未发现阻断。
- macOS arm64 上 `cargo test-plan` 因共享 CXX 声明变更选择完整范围。`cargo verify-changed` 的格式、Clippy、分层、90 个翻译单元的 LLVM 检查、cppcheck、qmllint 和 Rust 测试通过。同步中文文件筛选与错误文案断言后，`Qml.ShellModuleLoads` 复验通过。沙箱内聚合 CTest 121/122 通过，剩余 `QtAdapter.UserSettingsStore` 因系统偏好写入受限，在沙箱外定向复验通过。Linux 与 Windows 尚未运行。

## 专项评审

- 性能建议。单块三角 VTP 的通用单元访问会惰性构建 `vtkPolyData` 全局单元索引。确认仅含 `Polys` 后，可直接读取连接表并保留三角长度与节点越界检查。macOS arm64、锁定 VTK 9.7.0、`clang++ -O2` 下，合成 1,002,528 个三角形的中位时间从 4.47 ms 降至 3.23 ms，VTK 对象少分配 7,833 KiB。两路连接校验结果一致。计时仅覆盖 XML 解码完成后的连接读取与索引校验，参照为一次预热后交替测量的 7 组样本。
- 冗余评审。VTU/VTP 共用 XML 读取和 DTO 映射。Legacy VTK 与 XML 路径分别定义保留单元标签的规则是既有维护负担，后续可收敛至文件交换层。
- 架构与目录结构评审。共享索引资产、CXX 边界、QML 入口和受影响范围映射未见新增问题。分层表遗漏现有 `VTK::FiltersGeometry` 链接项属于基线文档差异。

## 评审修复

- 直接遍历 VTP 的多边形连接，沿用索引校验并保留原绕序及字段顺序。将 XML 与 Legacy VTK 的单元标签分类收敛到共享索引数据契约，同步 `vtk-io` 的直接链接与导入职责。此次只改后端和文档，沿用已验收布局。
- macOS arm64 使用锁定 VTK 9.7.0 和 `clang++ -O2` 复测实际 C++ 适配器。预热后交替测量 7 次，1,002,528 个三角形的 XML 解码与 DTO 转换中位耗时为修复前 217.50 ms、修复后 215.29 ms，点坐标、连接与单元类型逐项一致。跳过的全局单元索引在前述局部基准占 7,833 KiB。
- 按 `cargo test-plan --ci` 选定五个受影响 Rust 包及 native 标签。Rust 316 项及 native/QML CTest 101 项通过。调整连接校验参数顺序后，重建并复跑 VTP、VTU、Legacy VTK 与 Fill XML 相关 CTest，9 项全通过。变更格式、Clippy、分层、LLVM、cppcheck 及 QML lint 检查通过。独立复核确认三项修复和同名点场回归覆盖，无待处理发现。
- 合并前独立评审核对相对 `main` 的完整改动，覆盖 XML 解码、共享资产与导出回读、原型与 QML、三项复核修复及回归保护。未发现合并阻断，`cargo format --check` 通过。
