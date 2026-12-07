# 167 — IGES 精确几何导入

- 状态：done
- 阶段：CAE 数据交换
- 依赖：[160](160-step-geometry-import.md)、[164](164-indexed-pmesh-vtu.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-05 / 2026-12-07

## 实施范围

接入 `.igs` / `.iges` 的 OCCT 读取。首批用毫米和英寸的曲面及闭合实体，分别验证 `.pbrep`、显示网格、几何能力判断和 STEP 导出。来源移走后从工程资产重开。开放曲面保留其原有能力。 [官方资料](https://occt3d.com/dev/doc/overview/html/occt_user_guides__de_wrapper.html)

## 实施边界

- `panta-file-exchange` 识别来源格式、读取冻结字节并验证共享几何数据。CXX 交接格式和自有数据。OCCT 适配器负责 STEP、IGES 的读取差异与诊断，复用解析后形状的毫米包围盒、显示离散化和 BinTools 持久化。
- 工程服务统一发布几何及显示资产，继续使用 schema 5、现有 `.pbrep` 和原子发布流程。来源格式保存为 `iges`，实体能力由保存的几何判断。复用现有 STEP 导出和已提交几何的体网格入口。
- 导入使用现有的 CAD 预览布局，文件选择增加 IGES 后缀。先检查毫米与英寸、开放曲面和闭合实体的 [HTML 原型](../../prototypes/shell/open-project/open-project.html?import&example=iges-solid)，再同步 QML。首批验证以合成几何为准。
- 补充评审修复共享的 Solid 3D 准入。盒体加游离面可导入、显示和导出，整份形状须为单个有效闭合实体才可划分体网格。合并等价的原生异常处理，将 IGES 目录项查询放到转移失败分支。本轮仅调整已确认布局的后端能力，不需要新原型。

## 验收

- [x] 登记可分发夹具、后端版本、单位与数据范围，校对来源编号及导入诊断。
- [x] 验证工程资产写入、撤源重开和现行交换格式导出回读。[资产契约](../architecture/mesh-file-format.md)
- [x] 混合 IGES 撤源重开后保留精确几何和全部拓扑，Solid 3D 入口不开放。纯实体和 IGES 转移失败的目录项诊断通过回归。

## 验证记录

- 2026-12-07 创建专用分支，检查 Task 160、164 的导入和资产边界。基线只识别 IGES 扩展名。共享几何发布、网格准入和显示预览中原先以 STEP 命名的约定需要随格式扩展收敛。
- 2026-12-07 在 Edge 以 1280 × 800 渲染原型，验证毫米曲面、英寸实体、大小写扩展名、无效格式、帮助及确认跳转。维护者确认沿用现有布局后迁移 QML。
- 2026-12-07 使用锁定 OCCT 8.0.1，两个实体和两个开放柱面均完整转移一个根。源单位换算系数为 1 和 25.4，显示三角面分别为 12 和 32。移除壳关联的负样本报告源目录项 D1。夹具生成条件、许可和预期尺寸见[几何夹具](../../tests/fixtures/geometry/README.md)。
- 同一个有效盒体经 `IGESControl_Reader::ReadStream` 返回 3（`RetFail`），经 `ReadFile` 成功转换。适配层因此用自动清理的临时文件向 OCCT 交付冻结来源。
- 2026-12-07 在 macOS arm64 上运行 `cargo build --locked`。实窗从 Home 导入 `box_in.iges` 和 `cylinder_surface_mm.igs`，预览分别显示 25.40 × 50.80 × 76.20 mm 和 10.00 × 10.00 × 20.00 mm。两件均在视口显示，开放曲面禁用实体网格类型。验收后退出应用。
- 独立评审发现共享资产阶段丢失 STEP 诊断的格式名，以及分层规范仍写作规划。保留 STEP 的原诊断、同步分层规范，并通过独立复核。
- macOS arm64 上 `cargo test-plan` 因共享 CXX 和 SDK 配置变更选择完整范围。`cargo verify-changed` 的格式、Clippy、分层、89 个翻译单元的 LLVM 检查、cppcheck、qmllint 和 Rust 测试通过。CTest 115/117 通过，包含 IGES 读取与 D1 诊断、保存 `.pbrep`、移走来源、重开两种几何、STEP 导出回读和闭合实体划分。
- 聚合测试中 `Qml.ShellModuleLoads` 发现 Rust 的错误提示键遗漏 IGES。同步提示及中英文翻译后，`cargo build --locked`、`panta-core` Clippy 检查、11 项 workspace 定向测试和 app 标签 CTest 2/2 通过。另一项 `QtAdapter.UserSettingsStore` 因沙箱限制无法保存隔离偏好，单独在沙箱外复验 6/6。Windows 与 Linux 尚待对应 CI。
- 补充评审发现含一个盒体和一个游离面的 IGES 被误判为可划分体网格。新夹具在修复前复现误判。修复后新导入结果保留 2 个根、7 个面、14 个显示三角形及精确 B-rep，重开和 STEP 导出回读均保留拓扑及禁用状态。原有纯实体划分、单件 STEP 装配和 IGES 目录项 D1 诊断通过回归。早期已保存的 STEP 导入记录在重新导入后按新规则计算能力。
- macOS arm64 上 `PANTA_TEST_CTEST_LABELS='^(geometry|bridge|mesh|mesh-cli)$' cargo test --locked -p panta-tests --test native native_and_qml_suite_passes` 通过 99 项 CTest。变更格式检查、89 个翻译单元的 native LLVM 检查、cppcheck 和分层夹具通过。独立复核确认三项评审修复及回归覆盖，无待处理发现。
- 合并前独立评审核对相对 `main` 的完整变更，覆盖来源快照、SDK 依赖、工程存储、导入界面和 STEP 回归。无合并阻断。
