# 147 — 工程树中的体网格修订

- 状态：implemented
- 阶段：CAE 领域模块迁移
- 依赖：[136](136-molding-solver-mesh-handoff.md)、[141](141-background-step-mesh-operations.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-01 / 2026-12-01

## 范围

工程树在来源零件下显示已绑定的 Solid 3D 网格修订。历史修订按需展开。点击网格仅预览该版本，点击零件显示来源几何。预览历史网格时，使用独立的分析绑定动作才会改变计算输入。下方 Mesh 任务显示当前分析网格的单元数量。已保存的旧工程同样可用。

沿用 [导入工程原型](../../prototypes/shell/imported-project/imported-project.html?mesh-revisions&mesh-ready)。浏览器验证了展开历史、预览 r2 时仍绑定 r3、显式绑定后更新标记和单元数。维护者确认按原型迁移。Rust 保有来源与绑定规则，Qt 在后台读取显示数据，VTK 绘制边界。复用 [网格架构](../architecture/mesh.md) 及 [验证规范](../standards/validation-and-review.md)。

## 验收

- [x] 新建及重开工程都能找到该零件的网格修订，展开历史可预览另一个修订。
- [x] 预览历史网格不影响分析绑定和浇口。显式重绑后任务行更新，原来映射到另一网格的浇口需重新确认。
- [x] 预览和绑定按来源零件验证。切换文档时按现有后台工作流丢弃过期预览。

## 实际验证

- macOS ARM64 `cargo build --locked` 后，重开已有两版网格的合成工程。直接点历史 r2，首次点击就打开零件并显示 VTK 边线，下方仍显示 r3 的分析单元数量。点击 Use r2 for analysis 后，分析标记更新为 r2，工程计划持久化新绑定。点击零件恢复原表面。
- ViewModel 回归覆盖直接打开历史网格、重开、显示与分析绑定隔离、显式切换后的单元数变化。Rust 回归覆盖历史顺序与跨零件隔离、已保存 STEP 和 STL 资产计数、错误头和摘要。计数走有界压缩前缀，预览及绑定读取完整网格。
- 266 项受影响 Rust 测试和 24 项影响范围测试通过。5 项相关 CTest 通过，冷打开修复后重跑 ViewModel 与 AnalysisPanels。Clippy、目标 clang-tidy、qmllint 和格式检查通过。独立复核确认预览不会写入绑定，复核了冷打开和过期工作处理。Windows 与 Linux 实机待验证。
