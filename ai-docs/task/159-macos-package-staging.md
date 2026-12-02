# 159 — macOS 安装包暂存与发布

- 状态：done
- 阶段：应用平台与交付维护
- 依赖：[145](145-local-solver-adapter.md)、[158](158-health-remediation.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-12-02 / 2026-12-02

## 范围

macOS 启动记录确认打包首次失败后的目标路径留下了不完整的 `panta.app`。Qt 部署在工作区直接修改应用时遇到权限错误，载入器缺少包内 `QtCore`。同一 Release 经系统临时目录部署、依赖扫描及验签后可启动。将该流程接回 Cargo 打包入口，先完成并校验包，再发布到最终目录。

## 验收

- 本地和 CI 的既有 macOS 打包入口先在系统临时目录完成依赖部署、依赖扫描和签名验证。
- 部署失败时，交付路径没有新半成品，既有完整包和目录内其他文件保持可用。
- 成功安装替换完整应用包，支持含空格路径以及显式随包的本地求解器。保留 Windows/Linux 当前入口、外部求解器实现和 QML 界面布局。
- 定向回归、独立评审及真实 Release 带求解器打包通过，校验成品应用签名、启动与预检。

## 实施与验证记录

- macOS 启动记录记录为 `DYLD Library missing`，缺失文件为 `panta.app/Contents/Frameworks/QtCore.framework/Versions/A/QtCore`。首次日志显示 Qt 部署直接修改交付目录时复制和签名操作被系统拒绝。
- macOS Cargo 入口在系统临时目录安装。CMake 在全部资源、Qt 部署和动态库检查之后进行严格验签。launcher 将完成的应用包移到输出卷，并在同一安装目录内锁定发布与回滚。成功替换整个应用包，保留同目录文件。跨卷使用 ditto 保留 Framework 符号链接和 macOS 元数据。
- `cargo test --locked -p panta-launcher package_tests` 通过 2 项。真实 CMake 夹具在部署写入部分内容后主动失败，验证原有包和新输出路径，修复后同目录重试成功。覆盖显式随包求解器、含空格路径及额外文件的保留。
- `cargo test-plan` 选择完整范围。`cargo verify-changed` 通过，97 项 CTest 全部通过。独立只读评审检查了发布锁、备份恢复、`DESTDIR`、跨卷移动和验签时序。跨卷和强制终止场景采用代码复核。
- macOS arm64 用 `cargo panta-run --locked --release -p panta-launcher -- package <目录> --solid-3d-solver 3rdparty/solid-3d-runtime` 生成真实本地包。成品与 ZIP 解包后的应用都通过严格验签。从成品启动欢迎页后正常退出。清除开发运行库环境变量后，包内程序可读取工程；包内求解器对狭缝算例预检返回 `input_checked`。
