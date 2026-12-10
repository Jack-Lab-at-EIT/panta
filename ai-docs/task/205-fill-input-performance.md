# 205 — Fill 网格输入与启动性能

- 状态：done
- 阶段：CAE 领域维护
- 依赖：[136](136-molding-solver-mesh-handoff.md)、[145](145-local-solver-adapter.md)、[146](146-solid-3d-gui-filling.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-10 / 2026-12-10

## 范围

桌面启动 Fill 时先读取已提交体网格的计数。按 `solid-3d-runtime` 的输入容量提前报告节点数、体单元数与限制，省去超限网格的完整读取与输入文件写入。求解器仍执行自己的网格校验。对合规输入，Panta 原位遍历已解码的网格并逐项写出 JSON，保留坐标单位、节点顺序及入口和模壁映射。网格 schema 继续由本地模板提供。

桌面正式求解用一个子进程完成初始化与时间推进，保留日志、取消、终场校验、归档及旧作业回读。CLI 保留显式预检入口。沿用现有 QML 页面、状态文案和布局，后台执行路径调整跳过 HTML 原型。求解器源码、运行包、容量上限及外部文件契约不在改动范围内。验证使用合成网格和既有示例。

## 必读

[求解器与数据交换](../architecture/solver-integration.md)、[注释](../standards/comments.md)、[仓库文件](../standards/repository-hygiene.md)、[文档](../standards/documentation.md)、[验证与评审](../standards/validation-and-review.md)。

## 验收

- [x] 两种体网格资产都能在载荷完整解码前取得节点和体单元数。达到上限允许继续，任一计数超限时给出诊断，且不写求解输入或启动进程。
- [x] JSON 输入保留单位、索引、边界和工艺，输出时不额外构造网格数组。
- [x] 桌面仅启动一次正式求解，初始化失败保留诊断，正常、取消及历史恢复继续通过回归。CLI 独立预检有效。
- [x] 记录合成负载测量和实际验证，完成独立评审。

## 验证记录

- 2026-12-10，macOS arm64、Rust 1.100.1。在仓库根执行 `cargo test-scope l1` 及 `cargo test --locked -p panta-cli --test solver_cli`。合成进程覆盖独立预检、桌面单进程运行与取消。用 1,000,001 个节点的合成索引资产验证作业在创建目录及启动前失败。
- 2026-12-10，macOS arm64、Rust release。在临时目录用同一组合成立方网格对照父提交和当前的完整输入准备。网格含 175,616 个节点、998,250 个四面体和 36,300 个边界面。交替运行各 3 次，`case.json`、`mesh.json` 均逐字节相同。输入准备中位时间约 207 ms 与 208 ms。按每次独立进程的峰值 RSS 取中位数，从 187.5 MiB 降至 166.1 MiB，降幅 11.4%。该对照包含 Panta 输入校验和写盘。
- 本机运行时用配套的 1,176 单元合成算例验证显式预检和单独正式运行。后者完成 11 个接受步，达到 5% 的充填目标。将同一算例的网格路径指向独立生成的 `.pmesh` 后，运行时在首字节报告 JSON 解析错误。
- `cargo verify-changed` 的格式、Clippy、分层、native 静态检查、qmllint 和受影响 Rust 测试通过。沙箱内 CTest 为 103/104，唯一失败的 `QtAdapter.UserSettingsStore` 无权写入随机命名的偏好文件，放行后独立复验 6/6 通过。
- 分领域与最终独立评审后补强超限回归。合成索引资产保留可读的计数前缀并破坏载荷末尾，证明桌面在完整解码前拒绝。正式子进程成功启动后才发布运行状态。`cargo test --locked -p panta-cli --test solver_cli`、两包 Clippy、`cargo build --locked` 及 3 项受影响的 Fill CTest 复验通过。终审复核无待修问题。Linux 和 Windows 未实机复验。
- 在[求解器集成说明](../architecture/solver-integration.md#solid-3d-网格容量)记录运行时上限、Panta 常量及升级时的同步检查，运行包文档链接该章节。
