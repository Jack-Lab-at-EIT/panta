# 135 — STEP 注塑型腔四面体网格

- 状态：ready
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

## 验收标准

- [ ] 应用命令与 CLI 生成有效四面体资产，关闭后重新打开工程仍可加载相同体单元和边界映射。
- [ ] 参数无效、输入几何不支持、工程修订变化、磁盘提交失败和取消时，上一份资产仍可加载。
- [ ] 重复生成产生可区分的网格修订，原始 STEP、旧修订及其面分组引用可追溯。

macOS arm64 本地基线用 `ctest --test-dir target/native/debug -R '^NetgenMesher\.' --output-on-failure` 通过 6 项 native 测试，包括闭合盒体的六个 CAD 面映射、尺寸细化、无效句柄和失败后重试。工程级事务待实施。
