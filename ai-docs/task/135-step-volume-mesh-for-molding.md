# 135 — STEP 注塑型腔四面体网格

- 状态：done
- 阶段：CAE 领域模块迁移
- 依赖：[067](067-rust-mesh-domain-migration.md)、[088](088-mesh-asset-sidecar-storage.md)、[121](121-rust-gui-cli-command-layer.md)、[126](126-native-shape-repository-and-netgen-reuse.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-11-30 / 2026-11-30

## 范围

为单型腔 3D 充填建立前处理链路。首个验收入口为应用命令与 CLI。输入为一个闭合 STEP 实体和毫米制全局网格尺寸，输出为含线性四面体、区域和边界三角面的工程资产。依据见 [网格架构](../architecture/mesh.md)。

本地 `vtk-test` 在 `project/generated.rs` 实现生成来源记录、提交前取消和失败保留旧资产。复用这些事务语义以及 Panta 任务 126 已实现的单次 OCCT 导入、Netgen 调用与 face ID 映射。体网格生成沿用 Netgen CPU 路径，视口通过 VTK WebGPU 显示派生表面。[137](137-tetrahedral-mesh-quality.md) 和 [138](138-vtu-mesh-inspection-export.md) 消费本任务发布的资产。

## 实施顺序

1. 应用命令冻结工程修订、STEP 内容摘要和毫米尺寸参数。摘要对应 OCCT 实际读取的字节，避免来源文件在两次读取之间变化。Netgen 复用任务 126 的 shape 句柄生成候选网格。
2. Rust 验证体单元、区域、边界三角形与面分组，在工程写入租约内发布 sidecar 与清单。映射绑定该次来源和网格修订。失败、迟到或取消的候选不得覆盖上一份有效资产，Netgen 中途取消以适配器的安全边界为准。
3. 验收现有闭合盒体和一件带薄壁与入口面的小型注塑件。记录体积、正有向单元数、边界映射和全局网格尺寸效果。薄壁分辨率、浇口局部加密需求及质量统计交由 [137](137-tetrahedral-mesh-quality.md) 验证。

## 验证计划

首次接入覆盖正常生成、重复生成、非法输入、工程切换、边界组回读与重开工程。用 source revision 验证浇口关联和旧网格依赖失效。

135、137、138 在同一实现分支交付。先用现有 Cargo launcher 调用无窗口网格命令，复用已有 OCCT/Netgen 适配器；工程事务、质量和导出仍由 Rust 拥有。本轮只新增 CLI 行为，跳过 HTML 原型。

## 验收标准

- [x] 应用命令与 CLI 生成有效四面体资产，关闭后重新打开工程仍可加载相同体单元和边界映射。
- [x] 参数无效、输入几何不支持、工程修订变化、磁盘提交失败和取消时，上一份资产仍可加载。
- [x] 重复生成产生可区分的网格修订，原始 STEP、旧修订及其面分组引用可追溯。

## 实现与验证

- `mesh generate` 所用 STEP 字节和 SHA-256 来自同一快照。入口使用 OCCT 流读取复用 shape，Rust 比较工程会话、清单修订和磁盘修订，验证唯一体区域和完整的外向边界后提交。临时文件和 sidecar 回收复用现有工程写入流程。
- macOS arm64 本地的 `App.MeshCommands` 与 6 项 `NetgenMesher` 回归均通过。盒体体积 6000 mm³，薄壁带浇口件体积 364 mm³。双实体 STEP 被 CLI 拒绝，工程清单逐字节保持一致。
- Rust 事务测试覆盖来源变更、重开工程、两会话竞争同一磁盘修订、各类无效候选、提交裁决时取消和清单 staging 写入失败。已打包的 macOS 应用可生成、检查并导出工程网格。
- macOS arm64 的 `cargo verify-changed` 通过格式、lint、Rust 测试和 92 项 native/QML CTest。影响范围选择器包含 `mesh-cli`。独立评审复核事务、结构边界、质量和 VTU，补齐了逐边界来源面映射和双会话写入竞争回归，复验通过。
- [主分支 Nightly](https://github.com/Yuki-Nagori/panta/actions/runs/46396643992/job/141772250266) 中，两个 STEP 事务单测调用了 Miri 无法解释执行的 `ZSTD_createCCtx`。沿用任务 032 的适用范围，仅在 Miri 下忽略这两个调用原生压缩库的用例。macOS arm64 上，固定版本 `nightly-2026-09-15` 的 Miri 定向测试确认两项均按原因跳过，`cargo test --locked -p panta-core project::step_mesh::tests` 两项均通过。远端 Ubuntu Miri 待复验。
