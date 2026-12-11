# 217 — 接入 yuki-kit 工程原语与可选原生制品

- 状态：done
- 阶段：Rust 架构整理
- 依赖：216
- 优先级：P1
- 负责人：项目维护
- 创建 / 更新：2026-12-11 / 2026-12-11

## 目标与验收

锁定 [yuki-kit PR #4](https://github.com/Jack-Lab-at-EIT/yuki-kit/pull/4) 的合并提交 `2a104d85f5835bed142298024cc734b6bce26583`。Panta 消费命令诊断、目录安装、编译数据库和有界执行器；保持选测、工程审批与读写策略在产品边界。LLVM 与 Qt 通过明确启用的工程命令获取，可把返回的安装根用于本地构建。默认构建沿用已配置的供给路径与 CI 缓存。纯构建与逻辑改动，跳过 HTML 原型。

- [x] 保留命令错误与工作区工具缓存的调用语义。验证编译数据库、工程作业、路径分类和相关集成用例。
- [x] 核对默认构建与显式 LLVM / Qt 选择。验证外部根的输入追踪、真正匹配的 Qt 与编译器路径及缺失目录错误。
- [x] 完成依赖审计、范围验证与独立评审。

## 实施范围

- 共享安装事务用于两个显式 SDK 预设。Panta 默认工具仍用原有的精简布局与 CI 缓存路径。
- `panta-build` 复用 kit 的 SHA-256 文件校验。工作区 SHA-256 实现统一到 kit 使用的 0.11 系列，持久化 `sha256:` 标识维持原有小写定宽格式。
- 显式 LLVM 根使用安装树的 `bin`，只检查执行权限。切换 LLVM 或 Qt 根时重新生成 CMake 缓存，测试和部署复用选定的根。
- macOS 的 CMake 标准库选项同时应用于 C++ 和 Objective-C++，与 Rust CXX 桥接使用同一套 Xcode SDK libc++。完整 LLVM 可以提供编译器和工具，同时保留系统标准库 ABI。

## 实际验证

- `cargo test-plan` 将锁文件和工具链入口变更扩为全范围。全部 feature 上的 cargo-deny 通过，公告、版本、许可和来源检查均通过。
- macOS 实际回用两个 kit 预设缓存，分别启用 `llvm` 与 `qt` 并执行 Panta 安装入口。用返回的完整 LLVM 和 Qt 根完成 `cargo build --locked`、工具链核对和桌面链接。编译数据库中的 Objective-C++ 使用完整 LLVM 和 Xcode SDK libc++ 头文件，程序动态链接系统 `/usr/lib/libc++.1.dylib`。
- 同一构建目录验证切换 LLVM、单独切换 Qt 和恢复默认制品。核对 Qt package、`lrelease`、`macdeployqt` 与 `qmlpreview` 同时切换，LLVM 相对路径与不存在的 Qt 根按预期报错。
- `cargo verify-changed` 通过变更格式、lint、L1/L2 Rust 测试和 160 项 native/QML 测试。
- 独立 Rust、构建与最终复审通过。正式制品在 kit 的三宿主验收中完成冷安装、热缓存和最小编译链接。
- 终审补查了显式 LLVM 与系统 CMake/Ninja 旁路并用。CMake 的版本校验与 macOS libc++ 策略以实际编译器来源为准。
- macOS 同时启用 kit LLVM、Qt 与 `PANTA_USE_SYSTEM_TOOLS=1` 完成桌面构建。CMake 和 Ninja 来自 Homebrew；编译数据库显示 Objective-C++ 使用 kit Clang 与 Xcode SDK libc++，链接产物仍使用系统 `libc++.1.dylib`。全 feature 的 `panta-build` 和 `panta-xtask` 测试及变更格式检查通过。
