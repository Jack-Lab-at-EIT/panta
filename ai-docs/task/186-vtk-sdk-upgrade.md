# 186 — 升级 VTK 9.7.2 SDK 并验证 Panta 接入

- 状态：in-progress
- 阶段：交付基础
- 依赖：[038](038-native-sdk-artifact-production.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-08 / 2026-12-08

## 目标与范围

将独立 SDK 生产仓库升级到 VTK 9.7.2，保留现有 WebGPU 原生窗口、Dawn 和桌面支持，加入 `VTK::IOHDF` 及其内置 HDF5 依赖。继续提供现有 IOXML、IOXMLParser 和 FiltersGeometry。三平台自检通过后，以新版本标签发布归档和摘要。[SDK 生产仓库](https://github.com/Jack-Lab-at-EIT/sdk-packaging) · [VTK 9.7.2 发布说明](https://docs.vtk.org/en/v9.7.2/release_details/9.7.html)

归档和三平台摘要齐备后，更新 Panta 的 SDK 固定版本、下载清单与规范，并验证现有应用可重新构建和运行。换版完成后再执行 [任务 171](171-vtkhdf-exchange-evaluation.md) 的正式性能对照，复核字段单位、时间精度及分块交付。本任务不调整可见交互，适用 HTML 原型豁免。

## 验收

- [ ] SDK 发布 `sdk-vtk-9.7.2-webgpu`，包含 macOS arm64、Linux x86_64、Windows x86_64 的三份归档和各自 SHA-256。检查关键 CMake targets、许可证及压缩 VTKHDF 读写回环。
- [ ] Panta 核对 sidecar 与 Release digest 后更新三个锁定资产。完成受影响的构建、native/交换回归与适用 CI；在可用平台核对 WebGPU 实窗。更新依赖说明、任务与索引。

## 工作记录

- 2026-12-08：核对 VTK 官方最新稳定版 `v9.7.2`。GitLab 上游与 Kitware GitHub 镜像解引用到 `0558d4d4e4bc86c4b4bf7af2f2488011a4de9e0f`。上游 WebGPU 文档继续指定现有 Dawn 标签 `v20260421.125655`。[VTK 下载](https://vtk.org/download/) · [上游构建选项](https://docs.vtk.org/en/v9.7.2/build_instructions/build_settings.html)
- 2026-12-08：独立复核 SDK 构建开关、许可证、三平台自检及新发布标签。macOS arm64 按新选项配置锁定的 VTK 9.7.2 源码，通过使用该源码头文件和上游同版本动态库的压缩 VTKHDF C++ 回环。推送生产提交并触发三平台发布，预期标签为 `sdk-vtk-9.7.2-webgpu`。Panta 换版等待三平台归档及摘要齐备。[SDK 提交 640f4b6](https://github.com/Jack-Lab-at-EIT/sdk-packaging/commit/640f4b6ffafb0fbe2d26b0366d9d19281ff28b3b) · [发布运行 48008018346](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48008018346)
