# 185 — Brooks-Health 重复目录与测试断言收口

- 状态：done
- 阶段：应用平台与验证维护
- 依赖：[184](184-architecture-performance-remediation.md)
- 优先级：P2
- 负责人：待分配
- 创建 / 更新：2026-12-07 / 2026-12-07

## 目标与背景

`/brooks-health`（`main @ 2d7f3fc2`，综合分 96）留下 2 项 Warning 和 2 项 Suggestion。本任务只收口这 4 项，不改变可见文案、对话框布局或求解行为：

- **D1 (R3)**：`THEME_TOKEN_SPECS.qml_name` 与 `qml/Themes/Theme.qml` 的 `readonly property` 没有对照测试。补测试，允许唯一的非 token 属性 `analysisLogFontFamily`。
- **D2 (R3)**：`ImportFormat` 的后缀在 QML `nameFilters`、英文错误/占位符和 Shell 中文过滤句里各写一份。由 `ImportFormat` 投影对话框英文源、glob 和不支持格式文案；QML 只翻译投影；Shell 断言投影出的后缀，不再快照整句译文。
- **Q1 (T2)**：`FillExportsAndRestoresArchivedHistoryAcrossMeshRevisions` 同时覆盖导出、色图、损坏中间帧和重开。拆成各自一个失败故事，历史归档夹具共用。
- **Q2 (T2)**：文档页签测试把悬停色写成 `#e5f1fb`、把页签 x 写成 `134`。改为相对 `Theme` 令牌。

可见字符串和布局保持不变，因此跳过 `prototypes/shell/`。原因：过滤句、占位符和错误句仍是现有英文源与中文词典；页签几何公式不变。

## 必读

- [分层与依赖方向](../standards/layering.md)
- [注释规范](../standards/comments.md)
- [验证与评审](../standards/validation-and-review.md)
- [提交规范](../standards/commits.md)
- [国际化](../modules/internationalization.md)

## 范围与非目标

- 范围：上述 4 项的测试与导入目录投影，以及为投影所必需的 FFI / ViewModel 只读属性。
- 非目标：不生成 `Theme.qml`，不改主题值，不改导入格式集合，不改 Fill 行为，不处理本次健康检查未计分的观察项。

## 涉及分组与跨组依赖

- `panta-file-exchange` 持有导入格式表。`panta-core` 已依赖该 crate，错误文案改为调用投影，不新增依赖。
- `panta-ffi` 增加只读投影函数；Bridge 的 `ProjectViewModel` 转发为常量属性。QML 仍只通过 Bridge 访问，不新增跨层依赖。

## 前置条件与待决策

- 在专用分支 `yuki/185-brooks-health-duplication-and-tests` 实施。
- 投影出的英文必须与 `resources/i18n/panta-{en,cn}.pa` 的现有 `src` 一致，否则中文词典对不上。

## 实施步骤

1. 为 `Theme.qml` 增加与 schema 的属性名和绑定对照测试。
2. 用一份格式表驱动 `ImportFormat::detect`、对话框 glob 和错误/占位/过滤英文源，并接到 QML 与 Shell 测试。
3. 拆分充填历史测试：导出、色图、损坏中间帧、重开各一个 TEST。
4. 文档页签的悬停色和槽位 x 改为读取 `Theme`。
5. 运行 `cargo format` 与 `cargo verify-changed`，再做独立只读评审。

## 预计改动

- 修改：`crates/panta-file-exchange/src/import.rs` 及其测试、`crates/panta-core/src/project/workspace.rs` 及其测试、`crates/panta-core/src/theme/tests.rs`、`crates/panta-ffi/src/lib.rs`、`crates/panta-ffi/src/project.rs`、`native/bridge/src/project_view_model.hpp`、`native/bridge/src/project_view_model.cpp`、`qml/Dialogs/ImportDialog.qml`、`tests/cpp/app/shell_module_load_test.cpp`、`tests/cpp/bridge/fill_controller_test.cpp`、`tests/qml/document_tab_bar_test.cpp`、本任务与索引。
- 不新增目录，不改 `.pa` 译文。

## 清理与兼容例外

无废弃项。无兼容例外。

## 验收标准

- [x] `Theme.qml` 的只读属性名等于 schema 的 `qml_name` 加上 `analysisLogFontFamily`，token 属性绑定 `ThemeViewModel.tokens.<name>`。
- [x] 导入后缀、对话框 glob 和不支持格式英文源只由 `ImportFormat` 的格式表生成；QML 不再手写后缀列表。
- [x] Shell 文件对话框测试比较投影出的 glob，不再比较整句中文过滤条件。
- [x] 充填色图、损坏中间帧和重开分别是独立 TEST；导出历史仍覆盖跨网格修订的帧导出。
- [x] 文档页签测试的悬停色和槽位 x 来自 `Theme`，不再写死 `#e5f1fb` 和 `134`。
- [x] `cargo verify-changed` 与独立只读评审通过，结果记入本任务。

## 验证计划与结果

| 日期 | 环境 / 命令或场景 | 预期 | 实际结果 / 证据 |
|---|---|---|---|
| 2026-12-07 | macOS，仓库根。`cargo format` 后 `cargo verify-changed` | 格式、受影响 lint 和 L1/L2 测试通过 | 通过。`cargo format` 退出码 0。`cargo verify-changed` 退出码 0，日志 `call-2e5e42f0-d953-4418-9b2a-cb7bdf789fc0-70.log`。变更文件格式检查通过；分层夹具通过；LLVM 90 个自有翻译单元；qmllint 通过。`panta-core` 173 项通过，含 `qml_facade_matches_token_schema`。`panta-file-exchange` 32 项通过，含 `dialog_projection_uses_the_detect_catalog`。native/QML 99/99 通过：充填导出 6.44s、色图 2.46s、损坏中间帧 3.41s、重开 8.43s，`Qml.DocumentTabs` 1.46s，`Qml.ShellModuleLoads` 7.03s。此前同一分支上，clang-tidy 因 `QLatin1Char` 缺少直接头文件失败，qmllint 因占位符里未限定的 `projectModel` 失败；分别改为 `QStringLiteral(" ")` 和 `dialog.projectModel` 后已包含在这次通过结果中。 |
| 2026-12-07 | macOS，仓库根。合并前评审修复后再次 `cargo format` 与 `cargo verify-changed` | 充填夹具的 Qt 等待失败能离开测试，其余检查仍通过 | 通过。退出码 0，日志 `call-ed24bc33-2ceb-4328-b8cd-073cc76d6f3e-102.log`。native/QML 仍为 99/99：充填导出 6.50s、色图 2.50s、损坏中间帧 3.28s、重开 8.50s。 |

## 风险与回退

- 英文投影若与词典 `src` 差一个字符，中文导入提示会退回英文。词典对照测试负责拦住。
- 充填测试拆分会重复求解夹具，耗时变长；失败时各 TEST 只指向一个故事。
- 全部修改在分支 `yuki/185-brooks-health-duplication-and-tests`，可整支丢弃。

## 决策与工作记录

- 2026-12-07：创建任务。不生成 `Theme.qml`，因为门面仍要保留分段注释；对照测试即可堵住名单漂移。大小写 glob 由小写后缀做 ASCII 大写，保持现有「先全部小写、再全部大写」顺序，避免 Qt 区域设置把 `i` 转成非 ASCII。
- 2026-12-07：独立只读评审对照工作区相对 `HEAD` 的完整 diff。工具不能指定评审模型，因此使用当前默认模型，未使用 `gpt-6.1-sol`。评审确认四项补救与分层方向相符，并提出一处建议：归档夹具不再检查无效输入、验证中停止和写出后失败这三条现场日志，以及后两条的 `final.vtu`。已把原测试中的这些 `EXPECT` 放回 `prepare_archived_fill_history`。导出和重开都会执行它们。
- 2026-12-07：合并前最终评审没有行为缺陷。一处建议是夹具里的 `QTRY_*` 失败只会返回辅助函数，`HasFatalFailure()` 接不住。调用处改为 `prepare_archived_fill_history_or_abort`，用 `QTest::ThrowOnFailEnabler` 让这次失败以异常离开测试。复验通过。

## 完成摘要

四项健康检查发现已收口，可见文案、页签布局和充填行为保持不变。`Theme.qml` 与 token schema 由对照测试锁住。导入对话框的后缀、glob 和英文源由 `ImportFormat` 的格式表投影，QML 只翻译。充填历史拆成导出、色图、损坏中间帧和重开四个 TEST，现场失败日志仍由共用夹具检查。文档页签的悬停色和槽位 x 改为读取 `Theme`。合并前评审的等待失败路径已用 throw-on-fail 收口，`cargo format` 与 `cargo verify-changed` 通过。
