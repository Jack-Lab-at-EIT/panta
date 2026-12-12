# Task 索引

各队列按编号升序排列，任务列仅显示标题链接。范围、验收、决策与证据记录在任务文件中。当前产品能力见 [README](../README.md)，规范入口见[技术规范](standards/README.md)。新增任务从[模板](task/_template.md)创建，任务状态或依赖变化时同步本页。

## 状态约定

| 状态 | 含义 |
|---|---|
| draft | 缺少范围/验收，不能开始 |
| planned | 内容已编排，依赖尚未满足 |
| ready | 依赖完成且可开始，尚无实现 |
| in-progress | 正在实施 |
| implemented | 实现和当前可用平台验收已完成；仅待任务列出的 Windows / Wayland 等跨平台实机验收，不阻塞依赖任务 |
| blocked | 有具体阻塞，记录解除条件 |
| done | 验收完成且有证据 |
| deferred | 暂不排入当前交付 |
| cancelled | 已取消，保留编号和原因 |

## 基础设施队列

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 001 | [Cargo workspace 与 Rust 工具链](task/001-cargo-config.md) | M0 | — | done |
| 002 | [平台、工具链与 native 依赖基线](task/002-dependency-baseline.md) | M0 | 001 | done |
| 003 | [CMake/Ninja 原生构建骨架](task/003-cmake-native-skeleton.md) | M0 | 002 | done |
| 004 | [Cargo 调度 CMake 与运行入口](task/004-cargo-native-orchestration.md) | M0 | 001, 003 | done |
| 005 | [Qt/QML 主窗口与 C++ ViewModel](task/005-qt-qml-shell.md) | M0 | 004 | done |
| 006 | [Rust/C++ FFI 最小契约](task/006-rust-cpp-boundary.md) | 基础平台 | 004 | done |
| 008 | [后台任务、错误与日志基础](task/008-tasks-errors-logging.md) | 基础平台 | 005, 006 | done |
| 011 | [统一测试与质量入口](task/011-test-quality-entrypoints.md) | 验证基础 | 007, 008, 010 | done |
| 012 | [CI 与依赖缓存](task/012-ci-reproducibility.md) | 验证基础 | 011 | done |
| 013 | [桌面安装布局与部署冒烟](task/013-desktop-deployment-smoke.md) | 交付基础 | 011 | deferred |
| 014 | [Python/uv 质量工具环境](task/014-python-tooling-foundation.md) | 验证基础 | 001 | done |
| 018 | [三平台 CI 基础](task/018-cross-platform-ci.md) | 验证基础 | 001, 002 | done |
| 019 | [GTest 测试配置与规则](task/019-gtest-native-testing.md) | 验证基础 | 003 | done |
| 020 | [托管引导：CMake/Ninja 二进制供给](task/020-toolchain-provisioning.md) | M0 | 004 | done |
| 031 | [预编译 native 依赖供给与 CMake package](task/031-prebuilt-native-dependencies.md) | 交付基础 | 002, 004 | done |
| 036 | [三平台 CI native 构建修复](task/036-ci-native-build-fix.md) | 验证基础 | 004, 005, 018 | done |
| 037 | [软件内增量更新基础](task/037-incremental-update-foundation.md) | 交付基础 | 005, 008, 013, 023 | planned |
| 038 | [Native SDK 制品生产与发布（外部管线）](task/038-native-sdk-artifact-production.md) | 交付基础 | 031, 020 | done |
| 039 | [CI FFI 构建链修复](task/039-ci-ffi-build-fix.md) | 验证基础 | 006, 018, 036 | done |
| 040 | [统一 Cargo 构建编排入口](task/040-cargo-build-orchestration.md) | 验证基础 | 004, 039 | done |
| 041 | [构建产物归一与第三方缓存共享](task/041-build-artifact-consolidation.md) | 验证基础 | 004, 020 | done |
| 070 | [GoogleTest 三平台 SDK 制品 CI](task/070-googletest-sdk-ci.md) | 验证基础 | 019, 031, 038 | done |
| 071 | [GoogleTest SDK 消费接入](task/071-googletest-sdk-consumption.md) | 验证基础 | 070, 031 | done |
| 083 | [Windows 开发裸启应用的 Qt 运行库部署](task/083-windows-app-runtime-deployment.md) | 应用平台扩展 | 005, 042 | done |
| 130 | [工具链目录与 PR CI 收敛](task/130-toolchain-root-and-pr-ci.md) | 验证基础 | 012, 020, 041, 120 | done |
| 133 | [Qt 6.12.1 托管工具链](task/133-qt-6-12-toolchain.md) | 验证基础 | 005, 013, 074 | done |
| 159 | [macOS 安装包暂存与发布](task/159-macos-package-staging.md) | 应用平台与交付维护 | 145, 158 | done |
| 180 | [升级到 Rust 1.100.1](task/180-rust-1-100-1.md) | 验证基础 | 001, 018 | done |

## 应用平台扩展队列

设计入口：[重要模块说明](modules/README.md)。下列任务部分已实施或完成，状态以表内为准。

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 022 | [UI 英文源文案与语言字典](task/022-ui-internationalization.md) | 应用平台扩展 | 005, 034, 086 | done |
| 023 | [跨平台路径与资源引用服务](task/023-cross-platform-paths.md) | 应用平台扩展 | 005, 006 | done |
| 024 | [工程运行时上下文与变量快照](task/024-runtime-context.md) | 应用平台扩展 | 008, 023 | done |
| 025 | [变量 DSL 解析、求值与存储](task/025-variable-dsl.md) | 应用平台扩展 | 024, 034 | done |
| 026 | [C++ 静态库边界与 QML 自动注册](task/026-static-qml-modules.md) | 应用平台扩展 | 005 | done |
| 027 | [开发模式 QML 重载与状态恢复](task/027-qml-state-reload.md) | 应用平台扩展 | 007, 024, 026 | planned |
| 029 | [QML 原子组件库与 Theme 尺寸参数化](task/029-qml-component-library.md) | 应用平台扩展 | 005 | done |
| 030 | [DSL 主题配置与运行期主题切换](task/030-theme-dsl.md) | 应用平台扩展 | 025, 029 | done |
| 033 | [高 DPI 缩放与多显示屏基础](task/033-display-scaling-and-multi-monitor.md) | 应用平台扩展 | 005, 007 | planned |
| 034 | [Rust Panta Artifact 解析与 TS/QM 编译入口](task/034-rust-panta-artifact-parser.md) | 应用平台扩展 | 001 | done |
| 035 | [`.pa` 格式化器与格式校验器选型](task/035-pa-formatter-and-validator.md) | 应用平台扩展 | 034 | done |
| 047 | [崩溃信号处理与日志落地](task/047-crash-signal-logging.md) | 验证基础 | 008 | done |
| 050 | [QML 页面设计 HTML 先行复刻](task/050-qml-html-page-replica.md) | 应用平台扩展 | 028, 029 | done |
| 051 | [无边框外观与一体化窗口标题栏](task/051-integrated-window-titlebar.md) | 应用平台扩展 | 005, 029 | implemented |
| 052 | [QML 图标规范与首页布局优化](task/052-qml-icon-and-layout-polish.md) | 应用平台扩展 | 029, 050 | done |
| 054 | [顶部折叠图标与搜索框引导](task/054-titlebar-search-details.md) | 应用平台扩展 | 052 | done |
| 055 | [QML 组件评审与整理](task/055-qml-review-and-cleanup.md) | 应用平台扩展 | 052, 054 | done |
| 056 | [QML 周边 C++ 简化与性能评审](task/056-qml-native-review.md) | 应用平台扩展 | 055, 007 | done |
| 057 | [新建项目对话框与工程命令边界](task/057-new-project-dialog.md) | 应用平台扩展 | 023, 029, 055 | done |
| 059 | [打开工程后的 QML HTML 参考同步](task/059-open-project-html-reference.md) | 应用平台扩展 | 050, 052, 055, 057 | done |
| 060 | [已验收 HTML 的 QML 工程工作区同步](task/060-qml-project-workspace-reference.md) | 应用平台扩展 | 059, 057, 055 | done |
| 061 | [Home 与 Start & Learn 工具栏切换](task/061-ribbon-tab-navigation.md) | 应用平台扩展 | 060, 057 | done |
| 062 | [Ribbon 页签内容与公共渲染拆分](task/062-ribbon-tab-components.md) | 应用平台扩展 | 061, 060 | done |
| 073 | [FSM DSL 与首个异步 STL 视口资源激活](task/073-fsm-dsl-and-import-state-machine.md) | CAE 业务编排 | 008, 034, 035, 067, 072；首个消费者 080 | done |
| 074 | [Qt 交互状态机与导入交互](task/074-qt-interaction-state-machine.md) | 应用平台扩展 | 026, 063, 072 | done |
| 081 | [QML 视觉语言与图标体系统一](task/081-qml-visual-language-and-iconography.md) | 应用平台扩展 | 029, 050, 069, 078, 080 | deferred |
| 085 | [Qt reduced-motion 原生属性迁移](task/085-qt-reduced-motion-preference-migration.md) | 应用平台扩展 | 080, 086, 002 | planned |
| 086 | [Qt 平台服务适配层](task/086-qt-platform-adapter.md) | 应用平台扩展 | 002, 005, 023, 034 | done |
| 087 | [语言设置界面](task/087-language-settings-ui.md) | 应用平台扩展 | 022, 029, 086, 115, 125 | done |
| 091 | [Analysis Sequence 选择弹窗](task/091-analysis-sequence-dialog-ui.md) | 应用平台扩展 | 050, 068, 081, 090 | done |
| 093 | [材料选择弹窗与默认材料](task/093-material-selection-dialog.md) | 应用平台扩展 | 068, 081, 092 | done |
| 094 | [Fill 工艺设置与保压曲线弹窗](task/094-fill-process-settings.md) | 应用平台扩展 | 081, 092, 093 | done |
| 095 | [Gate Location 工艺设置弹窗](task/095-gate-location-process-settings.md) | 应用平台扩展 | 081, 092, 094 | done |
| 099 | [QML 组件与弹窗整理](task/099-qml-components-and-dialog-consolidation.md) | 应用平台扩展 | 029, 094, 095, 097 | implemented |
| 107 | [Rust 工程服务边界与修订耗尽修复](task/107-rust-service-boundaries-and-revisions.md) | 应用平台扩展 | 106 | done |
| 108 | [工程包写入协调与磁盘修订复核](task/108-project-write-coordination.md) | Rust 架构整理 | 107 | done |
| 109 | [Rust 后台执行容量与生命周期收敛](task/109-bounded-background-execution.md) | Rust 架构整理 | 108 | done |
| 110 | [DSL AST、解析、校验与输出模块整理](task/110-dsl-module-boundaries.md) | Rust 架构整理 | 107 | done |
| 112 | [FFI 私有单元测试归属修正](task/112-ffi-unit-test-placement.md) | Rust 架构整理 | 107 | done |
| 113 | [Tools 工具栏内容](task/113-tools-ribbon.md) | 应用平台扩展 | 050, 062, 096 | done |
| 115 | [平台应用菜单与 Settings 入口](task/115-platform-application-menu-and-settings-entry.md) | 应用平台扩展 | 051, 125 | implemented |
| 116 | [Rust 工艺参数约束统一暴露](task/116-rust-process-parameter-constraints.md) | 应用平台扩展 | 094, 095, 099 | done |
| 117 | [Rust 工程文档工作区状态](task/117-rust-project-document-workspace.md) | Rust 架构整理 | 067, 080, 107 | done |
| 118 | [实际依赖图与应用命令层设计](task/118-layering-lint-and-command-boundaries.md) | Rust 架构整理 | 106, 111 | done |
| 121 | [GUI 与 CLI 共享 Rust 命令入口](task/121-rust-gui-cli-command-layer.md) | Rust 架构整理 | 107, 118 | done |
| 122 | [Rust CLI 创建工程](task/122-rust-cli-project-create.md) | Rust 架构整理 | 057, 107, 121 | done |
| 125 | [设置服务与 Qt 持久化适配](task/125-settings-service-and-qt-adapter.md) | 应用平台扩展 | 006, 023, 030 | implemented |
| 127 | [Rust 与 Qt 职责边界收尾](task/127-rust-qt-boundary-followup.md) | Rust 架构整理 | 057, 080, 088, 092, 107, 117, 124 | done |
| 128 | [冗余代码与状态收敛](task/128-dead-code-and-redundancy-cleanup.md) | Rust 架构整理 | 008, 029, 056, 109, 117, 127 | done |
| 132 | [Rust 模块与私有测试文件布局](task/132-rust-module-test-layout.md) | Rust 架构整理 | 107, 112 | done |
| 145 | [本地求解器进程适配](task/145-local-solver-adapter.md) | CAE 领域模块迁移 | 121 | implemented |
| 146 | [桌面 Solid 3D 充填流程](task/146-solid-3d-gui-filling.md) | 应用平台扩展 | 097, 136, 145 | implemented |
| 148 | [清理仅有求解摘要的 Fill 历史恢复](task/148-retire-fill-summary-only-history.md) | 应用平台维护 | 146 | planned |
| 150 | [按 QML 收敛桌面 HTML 原型](task/150-qml-shell-prototype-alignment.md) | 应用平台维护 | 050, 060, 146, 147 | done |
| 151 | [工程会话、网格诊断与增量检查修复](task/151-health-dashboard-fixes.md) | 应用平台与验证维护 | 120, 146, 147 | done |
| 173 | [Home 文件交换与导出弹窗](task/173-file-exchange-export-dialog.md) | 应用平台扩展 | 163, 172 | done |
| 174 | [Fill 后台任务和销毁路径](task/174-fill-background-lifecycle.md) | 应用平台维护 | 109, 146 | done |
| 176 | [工程桥接的实际操作入口](task/176-project-bridge-operation-entrypoints.md) | 应用平台维护 | 080, 109, 121 | done |
| 187 | [Rust crate 边界与工程会话职责](task/187-platform-crate-boundaries.md) | Rust 架构整理 | 023, 047, 111, 117, 119, 120, 121, 170 | done |
| 193 | [分析准备检查与实际求解输入确认](task/193-analysis-readiness-and-input-review.md) | 应用平台扩展 | 093, 094, 095, 136, 145, 146 | ready |
| 198 | [窗口平台适配与分层回归](task/198-window-platform-and-regressions.md) | 应用平台与验证维护 | 119, 187 | implemented |
| 216 | [接入 yuki-kit 平台库与 Cargo 验证工具](task/216-yuki-kit-integration.md) | Rust 架构整理 | 119, 120, 187 | implemented |
| 217 | [接入 yuki-kit 工程原语与可选原生制品](task/217-yuki-kit-toolchain-consumers.md) | Rust 架构整理 | 216 | done |
| 218 | [Linux Wayland 桌面体验与宿主依赖](task/218-fedora-wayland-desktop.md) | 应用平台维护 | 051, 133, 186, 198 | done |

## 桌面 Agent 队列

收录软件内 Agent 的设计、验证和实施。[Agent 模块设计](modules/agent/README.md)

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 209 | [桌面 Agent 设计评审与路线](task/209-desktop-agent-design.md) | 桌面 Agent 设计 | — | done |
| 210 | [结果快照与最大值查询](task/210-agent-result-query.md) | Agent 只读验证 | 161, 175, 189, 209 | ready |
| 211 | [离线 Agent 运行时](task/211-agent-offline-runtime.md) | Agent 只读验证 | 210 | planned |
| 212 | [只读 Agent 桌面链路](task/212-agent-read-only-desktop.md) | Agent 只读验证 | 211 | planned |
| 213 | [Responses 提供方与数据授权](task/213-agent-responses-provider.md) | Agent 模型接入 | 212 | planned |
| 214 | [Agent 单项写入、确认与撤销](task/214-agent-confirmed-edit.md) | Agent 工程操作 | 212 | deferred |
| 215 | [Agent 后台作业与停止](task/215-agent-background-jobs.md) | Agent 工程操作 | 174, 199, 214 | deferred |

## 网格与显示队列

收录几何处理与网格生成、网格与结果资产、模型视口及结果可视化相关任务。

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 007 | [VTK WebGPU 硬件窗口原生视口](task/007-vtk-quick-viewport.md) | M0 | 005, 031, 038 | deferred |
| 009 | [OCCT 依赖与 STEP 适配冒烟](task/009-occt-adapter-smoke.md) | CAE 接入基础 | 003, 008 | done |
| 010 | [Netgen 接入与最小 Mesh IR](task/010-netgen-adapter-smoke.md) | CAE 接入基础 | 009 | done |
| 053 | [默认视口立体 panta 字样](task/053-default-panta-wordmark.md) | 应用平台扩展 | 007, 081 | done |
| 063 | [STL 导入、导入选项持久化与工程工作区](task/063-stl-import-and-mesh-workspace.md) | 应用平台扩展 | 057, 060, 062 | done |
| 064 | [VTK 视口导航、笛卡尔坐标系与六面体定位](task/064-vtk-navigation-and-orientation.md) | 应用平台扩展 | 007, 063 | implemented |
| 065 | [VTK 视口缩放、右键旋转与方向过渡](task/065-vtk-zoom-and-cube-transition.md) | 应用平台扩展 | 007, 064 | done |
| 067 | [Rust 统一 STL 解析与 Mesh IR 领域校验](task/067-rust-mesh-domain-migration.md) | CAE 领域模块迁移 | 010, 063, 066 | done |
| 068 | [QML 工程 / 任务 Dock 与 Layers Dock](task/068-qml-project-and-layers-docks.md) | 应用平台扩展 | 063, 060, 062 | done |
| 069 | [工程 / Tasks / Layers 面板整体 Review 与性能消融](task/069-project-docks-review-and-ablation.md) | 应用平台扩展 | 068 | done |
| 079 | [清理 Netgen mesh 销毁 workaround](task/079-remove-netgen-mesh-cleanup-workaround.md) | CAE 接入基础维护 | 010, 038 | done |
| 080 | [视口文档页签与 STL 按需激活](task/080-qml-viewport-document-tabs.md) | 应用平台扩展 | 007, 063, 068, 073, 086 | done |
| 088 | [Mesh 资产旁置存储与按需加载](task/088-mesh-asset-sidecar-storage.md) | CAE 领域模块迁移 | 063, 067, 073, 080 | done |
| 090 | [Mesh Tool QML 界面](task/090-mesh-tool-qml-ui.md) | 应用平台扩展 | 050, 068, 081 | done |
| 092 | [方案分析序列与网格类型接线](task/092-plan-analysis-sequence-and-mesh-settings.md) | 应用平台扩展 | 057, 067, 080, 091 | done |
| 096 | [Results 工具栏内容](task/096-results-ribbon.md) | 应用平台扩展 | 060, 081, 095 | done |
| 097 | [分析日志面板与结果目录](task/097-analysis-logs-dock.md) | 应用平台扩展 | 080, 091, 096 | done |
| 114 | [View 工具栏内容](task/114-view-ribbon.md) | 应用平台扩展 | 060, 062, 064, 080 | done |
| 123 | [Rust CLI 检查 STL](task/123-rust-cli-stl-inspection.md) | CAE 领域模块迁移 | 063, 067, 121 | done |
| 124 | [Rust CLI 导入 STL](task/124-rust-cli-stl-import.md) | CAE 领域模块迁移 | 063, 067, 073, 088, 121, 123 | done |
| 126 | [OCCT Shape 仓库与 Netgen 复用](task/126-native-shape-repository-and-netgen-reuse.md) | CAE 领域模块迁移 | 009, 010, 066, 067, 119 | done |
| 134 | [注塑模型视口几何转换优化](task/134-molding-viewport-geometry-conversion.md) | CAE 领域模块迁移 | 007, 080, 127 | done |
| 135 | [STEP 注塑型腔四面体网格](task/135-step-volume-mesh-for-molding.md) | CAE 领域模块迁移 | 067, 088, 121, 126 | done |
| 136 | [3D 充填网格交接与自动浇口](task/136-molding-solver-mesh-handoff.md) | CAE 领域模块迁移 | 135, 145 | implemented |
| 137 | [四面体网格质量统计](task/137-tetrahedral-mesh-quality.md) | CAE 领域模块迁移 | 135 | done |
| 138 | [四面体网格 VTU 检查导出](task/138-vtu-mesh-inspection-export.md) | CAE 领域模块迁移 | 135 | done |
| 139 | [四面体网格任意平面切片](task/139-tetrahedral-plane-section.md) | CAE 领域模块迁移 | 135, 138 | done |
| 140 | [驻留网格的后台切片调度](task/140-resident-mesh-section-scheduling.md) | CAE 领域模块迁移 | 088, 109, 139 | deferred |
| 141 | [桌面网格生成、预览与后台命令](task/141-background-step-mesh-operations.md) | CAE 领域模块迁移 | 135, 136 | implemented |
| 142 | [网格拾取与质量问题定位](task/142-mesh-picking-and-quality-location.md) | CAE 领域模块迁移 | 135, 137, 140 | planned |
| 143 | [固定网格的标量结果显示与播放](task/143-fixed-mesh-scalar-result-playback.md) | CAE 领域模块迁移 | 136, 140 | planned |
| 147 | [工程树中的体网格修订](task/147-volume-mesh-revisions.md) | CAE 领域模块迁移 | 136, 141 | implemented |
| 149 | [复查圆形入口的兼容映射](task/149-review-round-gate-compatibility.md) | CAE 领域维护 | 146 | planned |
| 152 | [General 中的 CFD 结果色图偏好](task/152-cfd-colormap-preferences.md) | 应用平台扩展 | 115, 125, 146 | implemented |
| 153 | [视口投影切换、缩放与重置](task/153-viewport-projection-navigation.md) | 应用平台扩展 | 064, 065, 114 | implemented |
| 154 | [视口滚轮以鼠标位置缩放](task/154-viewport-cursor-zoom.md) | 应用平台扩展 | 153 | implemented |
| 155 | [视口旋转方向偏好](task/155-viewport-rotation-preferences.md) | 应用平台扩展 | 125, 152, 154 | implemented |
| 160 | [STEP / STP 几何导入与工程资产](task/160-step-geometry-import.md) | CAE 导入扩展 | 088, 126, 135 | done |
| 161 | [预划分网格与外部结果导入](task/161-mesh-and-result-import.md) | CAE 导入扩展 | 088, 138, 146 | done |
| 162 | [重新划分网格后的历史结果加载](task/162-result-history-across-mesh-revisions.md) | 应用平台维护 | 146, 147 | done |
| 163 | [几何、网格与结果导出](task/163-geometry-mesh-and-result-export.md) | CAE 数据交换 | 138, 139, 160, 161, 162 | done |
| 164 | [索引式 `.pmesh` 与 VTU 往返](task/164-indexed-pmesh-vtu.md) | CAE 数据交换 | 088, 157, 161, 163 | done |
| 165 | [旧版 VTK `.vtk` 网格与结果导入导出](task/165-legacy-vtk-exchange.md) | CAE 数据交换 | 164 | done |
| 166 | [注塑工程与外部文件交换路线](task/166-cae-import-formats.md) | CAE 数据交换 | 160, 162, 163, 164, 169 | done |
| 167 | [IGES 精确几何导入](task/167-iges-geometry-import.md) | CAE 数据交换 | 160, 164 | done |
| 168 | [VTP 表面网格与结果导入](task/168-vtp-surface-import.md) | CAE 数据交换 | 164 | done |
| 169 | [PVD 固定网格结果序列导入导出](task/169-pvd-result-series-import.md) | CAE 数据交换 | 162, 163, 164 | done |
| 170 | [并行 VTK 分块导入](task/170-parallel-vtk-import.md) | CAE 数据交换 | 164, 168 | done |
| 171 | [VTKHDF 大规模结果交换验证](task/171-vtkhdf-exchange-evaluation.md) | CAE 数据交换 | 164, 169, 186 | done |
| 172 | [在 Mesh 中选择分析网格类型](task/172-mesh-analysis-type.md) | 应用平台扩展 | 092, 146, 147, 160, 161 | done |
| 175 | [工程会话中的 VTU 字段切换](task/175-session-vtu-display.md) | CAE 数据交换 | 088, 161, 164 | done |
| 177 | [网格显示数据与 CXX 头文件边界](task/177-mesh-display-bridge-boundaries.md) | 应用平台维护 | 080, 114, 164 | done |
| 178 | [File Exchange 的统一格式分派](task/178-polymorphic-file-exchange.md) | CAE 数据交换 | 160, 163, 164, 166, 173 | done |
| 179 | [File Exchange 和 Fill 评审整改](task/179-file-exchange-fill-review.md) | CAE 数据交换 | 174, 178 | done |
| 186 | [升级 VTK 9.7.2 SDK 并验证 Panta 接入](task/186-vtk-sdk-upgrade.md) | 交付基础 | 038 | done |
| 188 | [固定网格 Fill 的 VTKHDF 导入导出](task/188-vtkhdf-fixed-mesh-exchange.md) | CAE 数据交换 | 169, 171, 178, 186；仅导入阶段 190 | deferred |
| 189 | [统一显示导入零件、网格与结果](task/189-imported-mesh-display-layers.md) | 应用平台扩展 | 068, 161, 172, 177, 190 | done |
| 190 | [统一文件导入生命周期与网格能力](task/190-unified-import-state.md) | CAE 数据交换 | 073, 074, 117, 172, 177, 178 | done |
| 191 | [导入网格重新划分与结果修订](task/191-remesh-imported-mesh.md) | CAE 网格扩展 | 147, 162, 164, 172, 189, 190 | done |
| 192 | [STEP 几何诊断与划分前修复](task/192-geometry-repair-before-meshing.md) | CAE 网格扩展 | 126, 135, 160, 172 | done |
| 194 | [桌面网格质量摘要](task/194-desktop-mesh-quality-summary.md) | CAE 网格扩展 | 137, 147, 172 | ready |
| 195 | [结果色标范围与网格修订对照](task/195-result-scales-and-mesh-comparison.md) | 应用平台扩展 | 152, 162, 169, 189 | planned |
| 196 | [查询结果图上的位置数值](task/196-result-value-inspection.md) | 应用平台扩展 | 146, 169, 175, 189 | planned |
| 199 | [桌面网格生成子进程](task/199-mesh-generation-worker-process.md) | CAE 网格扩展 | 141, 192 | done |
| 200 | [细长 STEP 面的体网格划分](task/200-netgen-narrow-step-faces.md) | CAE 网格扩展 | 192 | done |
| 201 | [Gmsh 体网格后端接入](task/201-gmsh-mesh-backend.md) | CAE 网格扩展 | 199、200 的对照验证 | done |
| 202 | [OCCT SDK 升级](task/202-occt-sdk-upgrade.md) | CAE 接入基础维护 | 038、204 | done |
| 203 | [VTK 原模型显示优化](task/203-vtk-original-model-preview.md) | 应用平台扩展 | 160, 192 | done |
| 204 | [移除 Netgen 直接依赖](task/204-remove-netgen-backend.md) | CAE 接入基础维护 | 201 默认后端接入 | done |
| 205 | [Fill 网格输入与启动性能](task/205-fill-input-performance.md) | CAE 领域维护 | 136, 145, 146 | done |
| 206 | [Gmsh 局部细化与网格质量验证](task/206-gmsh-local-sizing-validation.md) | CAE 网格扩展 | 137, 201 | planned |

## 多核性能队列

设计入口见 [CAE 多核计算](modules/cpu-parallelism.md)。先建立同机 Release 基线与计算预算，再按实际热点推进。共享库性能复核可独立开展。

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 219 | [CAE 多核性能基线评审与规划](task/219-cpu-parallelism-review.md) | 多核性能 | 109, 156, 157 | done |
| 220 | [CPU 预算与 Release 扩展性基线](task/220-cpu-budget-and-baselines.md) | 多核性能 | 048, 109, 217 | in-progress |
| 221 | [Gmsh OpenMP 制品与 worker 线程限制](task/221-gmsh-openmp-sdk.md) | 多核性能 | 199, 201, 220 | in-progress |
| 222 | [Gmsh HXT 配方与质量对照](task/222-gmsh-hxt-evaluation.md) | 多核性能 | 221 | in-progress |
| 223 | [OCCT 显示三角化与自交检查并行](task/223-occt-parallel-geometry.md) | 多核性能 | 192, 202, 220 | in-progress |
| 224 | [结果拓扑缓存与字段切换](task/224-result-display-cache.md) | 多核性能 | 162, 164, 220 | in-progress |
| 225 | [截面与四面体质量计算并行](task/225-parallel-mesh-kernels.md) | 多核性能 | 139, 157, 220 | done |
| 226 | [网格资产编码热点与摘要契约](task/226-mesh-asset-encoding.md) | 多核性能 | 157, 164, 220 | done |
| 227 | [PVTU 有界并行解码](task/227-bounded-parallel-vtk-import.md) | 多核性能 | 170, 220 | in-progress |
| 228 | [长时序结果的有界读取与发布](task/228-bounded-result-series.md) | 多核性能 | 169, 220, 224 | in-progress |
| 229 | [显示缓冲与 VTK SMP 热点验证](task/229-vtk-display-cpu-scaling.md) | 多核性能 | 177, 186, 218, 220 | in-progress |
| 230 | [外部求解器线程能力与预算接入](task/230-solver-thread-capability.md) | 多核性能 | 145, 174, 220 | deferred |
| 231 | [yuki-kit 共享执行器与工具路径性能](task/231-yuki-kit-concurrency-performance.md) | 多核性能 | 217 | done |

## 验证与质量扩展队列

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 032 | [跨语言测试质量门禁与行为契约](task/032-cross-language-quality-gates.md) | 验证基础 | 011, 018, 019 | deferred |
| 042 | [三平台自有 C++ 统一 LLVM/Clang 工具链](task/042-unified-llvm-toolchain.md) | 验证基础 | 018, 020 | implemented |
| 043 | [根目录质量入口与测试聚合](task/043-root-quality-runner.md) | 验证基础 | 011, 032 | done |
| 044 | [Windows CI 停滞诊断与修复](task/044-windows-ci.md) | 验证基础 | 018, 042 | done |
| 045 | [Windows CI 分支代码审查与收敛](task/045-branch-code-review.md) | 验证基础 | 044 | done |
| 046 | [CI 触发拆分与缓存预算](task/046-ci-trigger-split-cache-budget.md) | 验证基础 | 018, 012 | done |
| 048 | [性能基线与性能测试体系](task/048-performance-testing.md) | 验证基础 | 011 | done |
| 049 | [CI 修复：Netgen Linux 制品 ISA 基线与 Windows ASan 链接](task/049-ci-mesh-sigill-windows-asan.md) | 验证基础 | 038, 042, 010 | done |
| 058 | [项目包提交后的 CI 回归修复](task/058-ci-regression-after-project-package.md) | 验证基础 | 057, 032, 043 | done |
| 075 | [CI 修复：Windows GoogleTest ABI 与 Qt benchmark lint](task/075-ci-windows-gtest-and-qt-lint.md) | 验证基础 | 070, 071, 046 | done |
| 076 | [Cargo 测试与质量 runner 维护](task/076-panta-tests-runner-maintenance.md) | 验证基础 | 011, 043 | done |
| 078 | [QML 性能基准登记规范](task/078-qml-performance-benchmark-policy.md) | 文档维护 | 069, 048 | done |
| 082 | [CI 修复：VTK benchmark moc 前置与标题条焦点滚动](task/082-ci-vtk-benchmark-moc-and-focus-scroll.md) | 验证基础 | 048, 076, 029 | done |
| 089 | [CI 修复：STL benchmark RSS 头文件识别](task/089-ci-stl-benchmark-rusage-include.md) | 验证基础 | 048, 080 | done |
| 098 | [工艺确认跨平台 CI 修复](task/098-ci-metadata-confirmation.md) | 质量与构建 | 094, 095, 097 | done |
| 100 | [tests 整体整理与性能入口统一](task/100-tests-consolidation.md) | 验证基础 | 048, 099 | done |
| 102 | [弹窗 GUI 与文档页签读屏验收](task/102-gui-and-screen-reader-acceptance.md) | 验证基础 | 091, 092, 094, 095, 096, 080 | done |
| 103 | [macOS 工程文件选择器打开状态复查](task/103-macos-project-open-dialog.md) | 验证基础 | 063, 102 | done |
| 104 | [Windows 工程选择器路径回归修复](task/104-ci-project-dialog-paths.md) | 验证基础 | 103 | done |
| 105 | [CI 静态检查与模块文档修正](task/105-ci-and-module-documentation-fixes.md) | 验证基础 | 014, 021, 042 | done |
| 119 | [Rust 与 CMake 分层依赖 lint](task/119-rust-cmake-layering-lint.md) | Rust 架构整理 | 118 | done |
| 120 | [PR 按影响范围选择测试](task/120-pr-affected-test-selection.md) | 验证基础 | 100, 118 | done |
| 131 | [影响范围选择器的质量域路由](task/131-test-scope-domain-routing.md) | 验证基础 | 119, 120 | done |
| 144 | [CI 与 Nightly 耗时优化](task/144-ci-nightly-optimization.md) | 验证基础 | 012, 042, 120 | done |
| 156 | [桌面与 CAE 主链性能测试及优化](task/156-application-performance.md) | 性能验证 | 040, 048, 100, 135, 146 | done |
| 157 | [网格质量分位数与资产读取性能复测](task/157-mesh-quality-and-asset-performance.md) | 性能验证 | 088, 137, 156 | done |
| 158 | [整体健康检查整改与回归](task/158-health-remediation.md) | 应用平台与验证维护 | 042, 119, 141, 151, 157 | done |
| 181 | [Nightly Diagnostics 失败修复](task/181-nightly-diagnostics-failures.md) | 验证基础 | 019, 042, 133, 174 | done |
| 182 | [Brooks-Health 架构、技术债与测试质量整改](task/182-brooks-health-remediation.md) | 应用平台与验证维护 | 119, 120, 158, 178 | done |
| 183 | [Brooks-Health 剩余 Suggestion 收尾优化](task/183-brooks-health-polish.md) | 应用平台与验证维护 | 182 | done |
| 184 | [架构、结构与性能全面优化](task/184-architecture-performance-remediation.md) | 应用平台与验证维护 | 183 | done |
| 185 | [Brooks-Health 重复目录与测试断言收口](task/185-brooks-health-duplication-and-tests.md) | 应用平台与验证维护 | 184 | done |
| 207 | [Linux 和 Windows 安装包历史工程验收](task/207-legacy-project-package-validation.md) | 验证与质量扩展 | 201, 202, 204 | planned |
| 208 | [修复网格与测试健康检查发现](task/208-health-findings.md) | 应用平台与验证维护 | 127, 189, 190, 191 | done |

## 仓库与文档维护

| 编号 | 任务 | 阶段 | 依赖 | 状态 |
|---|---|---|---|---|
| 015 | [文档入口与一致性整理](task/015-documentation-structure.md) | 文档维护 | — | done |
| 016 | [忽略规则与通用开发规范](task/016-repository-conventions.md) | 仓库维护 | — | done |
| 017 | [代码生命周期与 commit 一致性规范](task/017-code-lifecycle-and-commits.md) | 仓库维护 | — | done |
| 021 | [重要模块说明与后续任务规划](task/021-important-module-planning.md) | 文档维护 | — | done |
| 028 | [QML 原子组件与主题 DSL 规划](task/028-qml-theme-planning.md) | 文档维护 | — | done |
| 066 | [重库适配边界与 Rust 领域模块规划](task/066-native-domain-boundaries.md) | 架构与规范 | 065 | done |
| 072 | [FSM DSL 与 Rust 状态机方案评估](task/072-flow-state-machine-planning.md) | 架构与文档准备 | 008, 066, 067 | done |
| 077 | [进行中任务状态盘点](task/077-active-task-status-audit.md) | 文档维护 | — | done |
| 084 | [进行中任务状态复查（2026-09-28）](task/084-active-task-status-followup.md) | 文档维护 | — | done |
| 101 | [进行中任务 CI 验收复查](task/101-active-task-ci-acceptance.md) | 文档维护 | — | done |
| 106 | [Rust 代码结构与职责边界评审](task/106-rust-architecture-review.md) | 架构与文档准备 | 066, 067 | done |
| 111 | [构建供给与质量命令模块整理](task/111-build-and-quality-module-boundaries.md) | Rust 架构整理 | 107 | done |
| 129 | [仓库文档去重与实现对齐](task/129-repository-docs-alignment.md) | 仓库与文档维护 | 128 | done |
| 197 | [规范去重与实际入口对齐](task/197-standards-alignment.md) | 仓库与文档维护 | 017, 019, 030, 129, 130 | done |
