# 141 — 桌面网格生成、预览与后台命令

- 状态：implemented
- 阶段：CAE 领域模块迁移
- 依赖：[135](135-step-volume-mesh-for-molding.md)、[136](136-molding-solver-mesh-handoff.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-11-30 / 2026-12-01

## 范围

桌面先接现有 Mesh Tool 的 Mesh 与 Preview。Mesh 使用当前打开的 Solid 3D 零件在工程内已保存的 STL 表面和全局尺寸，后台生成并绑定四面体资产。生成完成后显示三角形外边界和网格线，Preview 切换已绑定资产的预览。沿用已确认的 Mesh Tool 入口及布局，状态写入现有状态栏。完成后可在同一零件上运行浇口定位。其余诊断、导出和切片入口仍按下面的阶段推进。

Rust 冻结工程及来源表面修订，使用已有后台命令完成入口发布。C++ 在后台调用网格适配器，VTK 使用生成体网格的外边界。每次成功生成一个单独的 `.pmesh` 修订，并在工程索引关联零件及来源表面。显式绑定按项目修订选择，重生成失败或提交前取消保留原有效资产。

取消在原生调用返回后的发布边界生效。切换文档后，过期后台预览不更新当前视口。生成期间禁用 Analyze 及浇口编辑，提交后刷新当前方案修订及体网格绑定。

Ubuntu CI 修复明确使用已构造的后台网格请求获取取消句柄，保留启动失败回收路径。

后续诊断与导出入口复用 [137](137-tetrahedral-mesh-quality.md)、[138](138-vtu-mesh-inspection-export.md) 和 [140](140-resident-mesh-section-scheduling.md) 的已绑定修订。参考 `vtk-test` 016、022、023 的阶段进度与协作取消。相应可见命令按 [HTML 原型工作流](../../prototypes/shell/README.md) 实施。

## 实际验证

- 2026-12-01，PR #109 首轮 Ubuntu CI 的构建与测试通过，原生 lint 在后台网格请求的 `optional` 解引用报错。改用 `emplace()` 返回的请求，独立评审确认任务提交和错误回收行为保持一致。macOS arm64 构建、该编译单元的 clang-tidy 和 11 项网格、充填、CLI 定向 CTest 通过。
- macOS ARM64 `cargo build --locked` 后使用真实窗口测试合成闭合盒体。原始 STL 移走后，Preview 在无体网格时显示提示。Mesh 以 0.8 mm 全局边长后台生成，成功后显示 VTK 三角边线。工程清单与旁置文件保存两个独立修订。重开工程读取当前绑定的 28,227 个四面体和 7,536 张边界三角形，同一网格可通过领域入口生成 3 个有效浇口候选。
- 工程 ViewModel 回归覆盖生成后方案修订刷新、立即切换 Gate Location、预览切换和重开后回读。Rust 回归覆盖来源摘要、毫米制、取消保留、旧资产回读和手动绑定覆盖。8 项 Netgen CTest 覆盖 STEP、闭合 STL、开放外壳拒绝和失败后重试，并通过 macOS ASan/UBSan。
- 266 项受影响 Rust 测试、24 项影响范围测试通过。最终 13 项网格、ViewModel、QML 和 CLI CTest 通过。Clippy、目标 clang-tidy、qmllint 和格式检查通过。独立评审发现的提交后方案修订未刷新已修复并补回归。Windows 与 Linux 实机、长时间生成的取消延迟待验证。
