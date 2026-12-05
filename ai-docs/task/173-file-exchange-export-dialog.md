# 173 — Home 文件交换与导出弹窗

- 状态：done
- 阶段：应用平台扩展
- 依赖：[163](163-geometry-mesh-and-result-export.md)、[172](172-mesh-analysis-type.md)
- 优先级：P2
- 负责人：Yuki
- 创建 / 更新：2026-12-06 / 2026-12-06

## 范围

- Home 的 `Import` 与 `Export` 按钮并排放在 `File Exchange`（文件交换）分组。结果导出入口位于 `Results → Export and Publish`。
- 导出弹窗按导入弹窗统一标题栏、边距和右下角按钮。左侧的 `OK` 为主按钮，右侧 `Cancel` 等宽。选择零件、资产、格式及适用的结果帧后，`OK` 打开保存对话框。取消保存时返回导出设置并保留选择。文件写入和覆盖确认沿用现有导出流程。
- 导入和导出的默认尺寸及最小尺寸共用 `Theme.fileExchangeDialog*`，由内置主题和 Rust schema 同步定义。
- 本分支代码评审覆盖导出资产选择。目录更新时按零件组织导出项，切换零件时保留各资产对应的导出索引。

## 实施与验收

- [x] 检查 [导出原型](../../prototypes/shell/imported-project/imported-project.html?file-export)的 Home 与结果入口、按钮外观、保存及取消。
- [x] 确认原型后迁移到 QML，复用应用按钮样式与导出控制器。核对中英文分组名、界面操作和 native 保存对话框。

## 验证记录

参照 [HTML 原型工作流](../../prototypes/shell/README.md)与[验证规范](../standards/validation-and-review.md)。

- 2026-12-06：在 macOS arm64 的 Chromium 验证 Home 的两个按钮、导入和导出共用的标题栏与操作按钮、结果帧切换、保存取消后的焦点和原选择保留，以及扩展名和覆盖确认。独立评审发现原型标题栏与正文边距定义分开，合并样式后复审通过。STL、STEP、VTU 导入和网格工具原型复验通过，本地文档链接与差异空白检查通过。
- 维护者确认在当前分支完成桌面实现，原型作为迁移依据。
- macOS arm64 使用 `cargo build --locked` 后，在真实窗口核对 File Exchange 分组和两个并排按钮、导入与导出弹窗的尺寸及右下角等宽 `OK`／`Cancel`。打开系统保存窗口后取消，零件、资产和格式保持选中。通过 Home 导出 STL 并检查 4 个三角面，通过 Results 导出 VTU 并确认 1 个单元及 `pressure` 单元字段。用 `lconvert` 回读编译后的 QM 确认中文「文件交换」。验收结束后退出应用。
- 共享主题尺寸改名同步更新内置主题、schema 和 QML。桌面保存的偏好只引用主题 ID，已有设置可继续读。直接使用旧尺寸键的自编主题源码需改为 `file-exchange-dialog-*`。
- 仓库根目录 `cargo verify-changed` 通过，原生和 QML 测试 105 项通过。尺寸改名后复验变更格式、Rust Clippy 和 `qmllint`。任务独立评审核对按钮、导出路径、翻译和主题映射。
- 代码复审后在 macOS 真实窗口打开四零件工程，从 STL 零件切换到 VTU 零件的分析网格。取消保存后零件、资产、格式均保留。再次保存并回读输出，确认网格修订 7，含 1 个四面体及 4 个边界三角面。用交错分布的资产验证分组前后零件顺序、资产原始索引及结果帧一致。独立复审确认按零件筛选和导出索引保持一致。
