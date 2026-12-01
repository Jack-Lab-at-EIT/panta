# 145 — 本地求解器进程适配

- 状态：implemented
- 阶段：CAE 领域模块迁移
- 依赖：[121](121-rust-gui-cli-command-layer.md)
- 优先级：P1
- 负责人：Yuki
- 创建 / 更新：2026-11-30 / 2026-12-01

## 范围

在 `panta-core` 提供本地求解器预检、运行和结果查询入口，由 CLI 首先接入。桌面打包可显式带上已准备好的本地求解器运行包。默认构建和公开 CI 只依赖公开仓库。私有提供者、算例和运行配置由维护者保存在忽略目录 `3rdparty/`。固定网格交接见 [136](136-molding-solver-mesh-handoff.md)，标量结果播放见 [143](143-fixed-mesh-scalar-result-playback.md)。

适用规则见[求解器边界](../architecture/solver-integration.md)、[分层规范](../standards/layering.md)、[注释规范](../standards/comments.md)、[文件规范](../standards/repository-hygiene.md)和[验证规范](../standards/validation-and-review.md)。复用既有 Rust 依赖方向。

补齐公开打包继承环境隔离的回归。安装在写入本地组件前验证配置与文件，预检失败后允许修正输入并用原安装目录重试。

## 交互复用

- `preview` 展示从 Home 和工程任务栏触发 Analyze、运行中显示状态和停止、完成后以同一次运行的日志和结果进入播放。沿用主线 [097](097-analysis-logs-dock.md) 的 `AnalysisLogPanel`、`AnalysisResultsTree` 和 `ViewportPane.logRuns`，保留按方案隔离、可选历史运行和独立的结果选中状态。
- `preview-2` 可参考后台批处理、阻止重复提交和把日志接到现存面板的交互。进程编排和资产交接使用当前 Rust 服务及 136 的接口。
- 本任务是进程与打包逻辑，QML 无可见调整。桌面接线前先在 `prototypes/shell/imported-project/` 核对 Analyze、停止、失败和切换历史运行的体验，确认后再调整 QML。以后显示进度所用的时间和填充率由实际结果提供。

## 验收

- [x] 公开构建可以在没有私有依赖的环境中执行测试。
- [x] 预检、完成、迭代上限、未完成、失败与不兼容摘要有明确结果。日志和结果位于独占的新作业目录。
- [x] CLI 可在含空格和中文的路径中启动真实本地求解器。
- [x] 桌面安装仅在显式指定本地运行包时复制可执行文件、描述及许可证。
- [x] 独立评审和验证结果已登记。

## 验证记录

- 2026-12-01，评审修复通过 launcher 的真实 CMake 安装脚本回归。合成继承环境下公开包排除本地组件，非法模板不留下安装目录，修正后可沿用原目录。分别移除环境隔离和替换旧安装脚本，确认回归均能检出。
- 2026-11-30，macOS arm64：`cargo test-plan` 将 CMake 安装规则纳入完整消费者验证。公开合成进程测试覆盖中文与空格路径、结果版本、终场存在性、日志及独占目录。
- 在只包含公开差异的临时检出目录执行 `cargo test --locked --offline -p panta-cli --test solver_cli` 通过。本地 `cargo test --locked -p panta-core -p panta-cli -p panta-launcher` 通过。
- `cargo test-scope l2` 中 Rust 和 91 项原生 / QML 用例通过。系统偏好测试的首次执行受沙盒写入限制，允许访问系统偏好后用 `ctest --test-dir target/native/debug -R '^QtAdapter[.]UserSettingsStore$'` 单独通过。
- 本地 CLI 对同一真实输入执行预检和计算，正确返回带警告完成，终场和日志可读。真实输入、配置和结果只用于本地验证。
- 独立只读评审检查作业隔离、结果验证、打包许可文件、默认打包的环境变量隔离和公开差异；合成安装命令验证了参数与环境传递。
- `cargo format --check --changed` 和 `cargo lint --check --changed` 通过。
- macOS arm64 默认安装包和显式本地安装包均通过 `codesign --verify --deep --strict`。默认调用即使继承本地变量，产物也只含 Panta。显式包中的描述、可执行文件和许可证均已核验，移动到安装目录后可通过 CLI 预检。初次签名表明代码目录不适合放描述和许可证，已调整到资源目录并重新完成整包验证。
- 2026-12-01，包含桌面浇口流程的 macOS arm64 内部包通过 `codesign --verify --deep --strict`，包内程序用桌面生成的局部浇口输入完成预检。Windows 安装规则通过合成运行包测试，覆盖显式复制、默认省略及忽略未列入的文件。Windows 实机打包待验收。

## 完成摘要

Rust 适配、公开 CLI、显式本地打包及 macOS 验收已完成。Windows 和 Linux 的桌面安装包仍待实机验证。网格交接和 GUI 分别按后续任务的边界推进。

本地打包及 CD 的操作入口统一见 [桌面打包与交付](../../package.md)。Windows 示例使用 PowerShell，运行描述仅使用合成值。
