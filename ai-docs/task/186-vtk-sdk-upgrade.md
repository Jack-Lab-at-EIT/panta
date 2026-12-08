# 186 — 升级 VTK 9.7.2 SDK 并验证 Panta 接入

- 状态：done
- 阶段：交付基础
- 依赖：[038](038-native-sdk-artifact-production.md)
- 优先级：P1
- 负责人：待分配
- 创建 / 更新：2026-12-08 / 2026-12-08

## 目标与范围

将独立 SDK 生产仓库升级到 VTK 9.7.2，保留现有 WebGPU 原生窗口、Dawn 和桌面支持，加入 `VTK::IOHDF` 及其内置 HDF5 依赖。继续提供现有 IOXML、IOXMLParser 和 FiltersGeometry。三平台自检通过后，以新版本标签发布归档和摘要。[SDK 生产仓库](https://github.com/Jack-Lab-at-EIT/sdk-packaging) · [VTK 9.7.2 发布说明](https://docs.vtk.org/en/v9.7.2/release_details/9.7.html)

归档和三平台摘要齐备后，更新 Panta 的 SDK 固定版本、下载清单与规范，并验证现有应用可重新构建和运行。换版完成后再执行 [任务 171](171-vtkhdf-exchange-evaluation.md) 的正式性能对照，复核字段单位、时间精度及分块交付。本任务不调整可见交互，适用 HTML 原型豁免。

换版验证涵盖新构建目录和保留旧 SDK 的增量构建。CMake 以锁定的 staging 为准解析 VTK 及同包 Dawn，Windows 构建和测试从各自的构建树取运行库路径，确保缓存中的旧版 DLL 不会抢先加载。验证发行包保留内置 HDF5 的许可证。

## 验收

- [x] SDK 发布 `sdk-vtk-9.7.2-webgpu`，包含 macOS arm64、Linux x86_64、Windows x86_64 的三份归档和各自 SHA-256。检查关键 CMake targets、许可证及压缩 VTKHDF 读写回环。
- [x] Panta 核对 sidecar 与 Release digest 后更新三个锁定资产。完成受影响的构建、native/交换回归与适用 CI；在可用平台核对 WebGPU 实窗。更新依赖说明、任务与索引。

## 工作记录

- 2026-12-08：核对 VTK 官方最新稳定版 `v9.7.2`。GitLab 上游与 Kitware GitHub 镜像解引用到 `0558d4d4e4bc86c4b4bf7af2f2488011a4de9e0f`。上游 WebGPU 文档继续指定现有 Dawn 标签 `v20260421.125655`。[VTK 下载](https://vtk.org/download/) · [上游构建选项](https://docs.vtk.org/en/v9.7.2/build_instructions/build_settings.html)
- 2026-12-08：独立复核 SDK 构建开关、许可证、三平台自检及新发布标签。macOS arm64 按新选项配置锁定的 VTK 9.7.2 源码，通过使用该源码头文件和上游同版本动态库的压缩 VTKHDF C++ 回环。推送生产提交并触发三平台发布，预期标签为 `sdk-vtk-9.7.2-webgpu`。Panta 换版等待三平台归档及摘要齐备。[SDK 提交 640f4b6](https://github.com/Jack-Lab-at-EIT/sdk-packaging/commit/640f4b6ffafb0fbe2d26b0366d9d19281ff28b3b) · [发布运行 48008018346](https://github.com/Jack-Lab-at-EIT/sdk-packaging/actions/runs/48008018346)
- 2026-12-08：上游三平台生产、自检和发布通过。下载全部归档，实算 SHA-256，与各自 sidecar 和 Release digest 一致。三平台元数据均报告相同的 VTK/Dawn 源码修订并列出 `IOHDF` 与 HDF5 许可证。[SDK Release](https://github.com/Jack-Lab-at-EIT/sdk-packaging/releases/tag/sdk-vtk-9.7.2-webgpu)
- 2026-12-08：上游 `vtkWebGPUConfiguration::Initialize` 在 adapter 请求失败后仍调用 `PopulateRequiredLimits`。保留独立 Dawn adapter 预检，用 Cocoa 原生测试覆盖正常渲染、初始化失败和资源释放。[VTK 9.7.2 源码](https://github.com/Kitware/VTK/blob/0558d4d4e4bc86c4b4bf7af2f2488011a4de9e0f/Rendering/WebGPU/vtkWebGPUConfiguration.cxx#L508-L583)

## Panta 验证

- 新建 CMake consumer 通过归档校验、解包和 required target 检查。用同一 consumer 构建目录从 fixture v1 切 v2，原供给逻辑误用旧 `<Package>_DIR` 并失败，修复后 10 组 `Build.SdkProvision` 场景均通过。Rust 回归验证 Windows 构建树的清单选中 9.7.2，跳过并存的 9.7.0。
- macOS arm64 的原构建目录以 `cargo build --locked` 增量更新。CMakeCache 内的 `VTK_DIR`、`Dawn_DIR` 同时指向 9.7.2 staging。实际 `panta.app` 显示 WebGPU 欢迎字样、方向控件和坐标轴，验收后退出。
- 使用空的 Cargo target 目录和同一托管工具根执行 `cargo build --locked --target-dir <临时构建目录>`，干净构建通过。两份 CMakeCache 的 VTK/Dawn 路径一致。
- `QT_QPA_PLATFORM=cocoa PANTA_TEST_NATIVE_VIEWPORT=1 QT_QUICK_CONTROLS_STYLE=Basic target/native/debug/app/panta_qml_viewport_module_test` 通过 13 项，跳过仅适用于 offscreen 的用例。覆盖可见像素、导航、相机、DPR 2、隐藏/恢复、跨窗重建和 WebGPU adapter 不可用时的清理。
- `target/debug/panta-launcher package <临时安装目录>` 通过。安装包的 VTK 元数据版本为 9.7.2，三份 HDF5 许可证均存在且非空。
- `cargo test-plan` 将 SDK 供给和 CMake 公共边界变更归入完整影响范围。`cargo verify-changed` 的格式、lint、分层与 Rust 包测试通过。受影响的 CTest 通过 126/127，`QtAdapter.UserSettingsStore` 尝试写 macOS Preferences 测试文件时被沙箱拒绝。用 `ctest --test-dir target/native/debug --output-on-failure -R '^QtAdapter\.UserSettingsStore$'` 单独复跑通过。
- 分领域独立检查覆盖 SDK、构建与打包、Windows 运行库及调用端、验证和文档。修订 OCCT 与 Netgen 的 Windows DLL 定位说明，使其与 CMake 导出的运行库目录一致。
- 最终独立评审复算三个归档摘要，核对 required targets、许可证、Windows 运行库路径调用端和 junction 回归的 CI 路由。修订文件交换架构中已完成的交叉回读条件。评审复核后无阻塞发现。
- PR #151 的代码提交 `7b20324e` 通过 11 项 CI。Linux 的构建、Rust、原生和 QML 测试通过。Windows 的托管编译器探测与 `yuki-platform` 全功能测试通过。[PR CI](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48025135060)
- 2026-12-08 复核：同一提交的 macOS arm64、Linux x86_64 和 Windows x86_64 Release 构建、安装树及许可证检查、可搬迁归档上传均成功。Windows 同时通过 PE manifest 检查。`7b20324e` 与合并提交 `c89cf58c` 的差异仅为任务文档。[三平台打包运行](https://github.com/Jack-Lab-at-EIT/panta/actions/runs/48025134371)

## 完成摘要

VTK 9.7.2 SDK 已锁定并随 [PR #151](https://github.com/Jack-Lab-at-EIT/panta/pull/151) 合并。三平台制品发布与 Panta 打包通过，macOS 已验证 WebGPU 实窗。Windows、Linux 的打包证据覆盖构建和安装布局，真实窗口按各自视口任务验收。
