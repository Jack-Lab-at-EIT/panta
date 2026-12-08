# 198 — 窗口平台适配与分层回归

- 状态：implemented
- 阶段：应用平台与验证维护
- 依赖：[119](119-rust-cmake-layering-lint.md)、[187](187-platform-crate-boundaries.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-09 / 2026-12-09

## 范围

Win32 标题栏 DPI 指标与 macOS 标准按钮和双击偏好由 Qt 平台适配层提供。Shell 保留现有 QML 接口、窗口观察和布局，关闭 Bridge 的诊断构建仍可使用窗口适配。同步修正 VTK 文件交换与视口的架构说明，并在 PVD 工程重开测试检查中间帧逐点结果。

窗口度量与动作保持现有契约，无可见布局变更，无需 HTML 原型。APT 归档缓存回归归 [144](144-ci-nightly-optimization.md)。

## 验收

- [x] Shell 标题栏类只适配 Qt 属性、信号与窗口事件，平台调用只在 `qt-adapter`；分层与受影响范围同步。
- [x] 正常构建和关闭 Bridge 的诊断构建保持窗口适配可用，现有组件验证通过。
- [x] 架构总览定位无头 VTK I/O 和 VTK 视口；PVD 工程重开断言中间帧节点顺序。

## 验证

macOS arm64 常规 Cargo 构建通过。独立构建目录执行 `cargo build --locked --offline --no-default-features` 通过，选择 `QtAdapter.WindowChrome` 与 `Qml.ShellModuleLoads` 的 CTest 两项通过。macOS 平台编译覆盖 ARC 下的 Cocoa 借用转换。真实窗口交互与其他平台运行待验。

PVD 工程重开测试和 Rust 回归通过，验证源数据节点顺序及映射到显示几何后的值顺序。分领域检查与独立最终评审核对了 macOS 标题栏、Win32 DPI、分层和关停 Bridge 的构建配置，无剩余阻塞发现。
