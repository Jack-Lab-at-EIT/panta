# Panta `.pa` DSL 规则

更新日期：2026-12-08。parser 和 formatter 支持 language、variables、theme 和 fsm（任务 034、035、073）。

`.pa` 是面向人读写的源码。语言字典在构建期由 Rust 生成临时 Qt TS，再由锁定的预编译 QtTools 生成 QM。桌面主题的加载见[主题模块](../modules/qml-components-and-theme.md#theme-与-dsl-的单向数据流)，FSM 的生成见[本页 FSM 域](#fsm-域)。

## 设计原则

- `.pa` 统一使用 UTF-8、LF 换行和两格缩进；禁止 Tab。文件末尾保留一个换行，格式化输出稳定且可复现。
- 语法借鉴 YAML 的层级和 `key: value` 可读性，但不是通用 YAML。不得出现 `---`/`...` 多文档、anchor、alias、tag、flow collection、隐式类型推断或任意 YAML 扩展。
- 值默认是不带引号的行尾标量。首个结构分隔符只解释当前声明的 `:`；值中的 `:`、`#` 和 URL 保持字面意义。注释使用 `//`，不使用 `#`。
- 关键字、kind、locale、变量名和 Theme key 使用 ASCII；变量/Theme 业务标识统一采用 kebab-case（短横线 `-`）。语言条目使用短 ID 作为键，`src` 保存 English 基线，允许点号、短横线和下划线以承接 Qt 现有条目。locale 按标准允许 `zh-CN` 或 `en_US`，并支持 `.pa` 内的 `cn` 简写；文法关键字永远不随 UI 语言切换。
- 语言 catalog 使用 `[Context]` 分组；Context 是 Qt 调用上下文，不是注释，注释使用条目内的 `comment`/`extra` 字段。每个 `.pa` 文件只对应一个目标 locale，同一 context 内 ID 唯一，`src` 是 Qt 的 source 节点。源文本兼容索引按 `src` 构建，不把人工 ID 当作用户可见文案；同一 context 的重复 source 必须报错，不同且等长的 source 可以共存。
- 解析、格式化和校验共享 034 的 Rust AST；不能用正则或第二套 YAML parser 在任务模块里旁路处理。

## 推荐形状

语言字典采用 TS 兼容的 catalog：每个 `.pa` 文件保存一个 `language`、context、条目 ID、English source 和该 locale 的 translation；Artifact 引擎聚合多个 locale 文件后生成独立 TS/QM。头部写 `language: zh_CN` 时使用 `tr:`，`cn` 是同义简写：

```text
version: 1
kind: language
language: zh_CN
sourcelanguage: en

[FileMenu]
open:
  src: Open
  tr: 打开
  comment: 菜单项：打开

files-selected:
  src: "%n file(s) selected"
  numerus: true
  tr: ["已选择 %n 个文件"]

"menu.file.exit":
  src: Exit
  tr: 退出

[Settings]
theme:
  src: Theme
  tr: 主题

// source-text 兼容索引仍按 src 长度匹配
```

变量域：

```text
version: 1
kind: variables

values:
  divisions: int = 24
  scale: real = 0.5
  mesh: resource = project:/assets/mesh.vtu
```

Theme 域沿用 `values:`，由 Theme schema 解释键名、类型、范围和默认值：

```text
version: 1
kind: theme

values:
  spacing-small: int = 8
  control-height: int = 32
```

`[Context]` 后的短 ID 是条目键，`src` 是 English 基线；双引号只在 ID 或值包含结构字符时使用。每个语言 `.pa` 文件只声明一个 `language`，其中 `tr:` 就是该文件 locale 的译文；Artifact 引擎负责聚合多个语言文件。`cn` 是 `.pa` 的简写，编译器归一化为 `zh-CN` 并在 TS 中输出 `zh_CN`。`st: unfinished`、`st: vanished`、`oldsrc`、`comment`、`extra`、`numerus` 和数组译文分别承接 Qt TS 的状态、旧 source、注释、复数元数据和 plural forms。每个 context 内 ID 必须唯一，每个 locale 最多一个 translation；变量/Theme 的 `type = expression` 是受限表达式，不把 `=` 后的数字或资源路径当成 YAML 的隐式 bool/number。多行文本、复杂集合、函数和脚本不在 V1；换行和保留行尾空白使用反斜杠转义。

Qt 运行时按 context + ID 或 source 精确查 QM，不做隐式全局字符串替换。生成 TS 时将 `.pa` 的 context 与条目 ID 组合成全局唯一的 `context.id`，避免 Qt `lrelease` 因不同 context 重复 ID 丢弃消息；source-text 查找仍使用 context + `src`。需要兼容 source-text 查找时，在同一 context 中采用最长 `src` 优先：`ok ok` 覆盖 `ok`，重复 source 在校验阶段失败；不同且等长的 source 不会同时匹配同一个输入。单词边界和是否允许子串匹配由调用方明确选择，不能由 formatter 猜测。

## 规范化与校验

`panta-dslc check file.pa` 只读校验公共文法及 DSL 域规则，失败时提供诊断和源码位置。通过 DSL 检查的主题仍须满足[桌面主题 schema](../modules/qml-components-and-theme.md#theme-与-dsl-的单向数据流)。`panta-dslc format file.pa` 写回规范形式，`panta-dslc format --check file.pa` 在文件需要格式化时返回非零并保留源码。

根目录 `cargo format` 会用同一 CLI 格式化 `crates/`、`resources/` 与 `qml/Themes/` 中的 `.pa` 源文件；扫描会跳过名为 `fixtures` 的测试夹具目录，以保留刻意非规范的输入样本。`cargo format --changed` 也会检查这些目录内有改动的 `.pa` 文件。`cargo format --check` 检查生产源文件是否已规范化，并作为 CI 格式门禁的一部分。

格式化会规范化空白与缩进，并保留值声明顺序；不会重排 Theme token。Theme 的 `values` 当前不支持条目间空行或行内注释，因此需要分组时按颜色、字号、尺寸等顺序排列声明；例如 `dark.pa` 将颜色放在字号和尺寸之前。写回使用临时文件、fsync/替换和失败保留策略；不能把格式化失败当成校验通过。formatter 不补引号、不把 Unicode 转义成 `\\u`，也不重排变量声明来改变诊断顺序。

## 安全与演进

解析器限制字节数、token 数、嵌套深度、声明数和表达式操作量；禁止 import、文件访问、网络、shell、eval、任意 XML 或代码执行。未知必需版本和未知 kind 直接拒绝，不保留未登记兼容分支。新增域先增加 schema、夹具和格式化规则，再扩展公共 grammar。

### FSM 域

`kind: fsm` 遵循 [FSM 设计](../modules/fsm.md)，已由 [073](../task/073-fsm-dsl-and-import-state-machine.md) 随首个真实消费者（panta-core 的 open-saved-stl 只读激活）实施。以下为该域的约束，语法细节与消费者布局见设计文档与 `panta-dsl-core::fsm`：

- 复用公共 `.pa` 冒号与两格缩进约定，独立 flow schema 入口；不引入内联对象数组方言。
- 只声明状态、初态、终态、事件边与命名 guard，不声明表达式、动作、entry / exit、脚本或 I/O；未知字段必须拒绝。FSM 的 graph / terminal 标记不证明业务正确性。
- `.pa` 是流程结构的唯一声明，Rust 是规则与副作用的唯一实现；测试验证两者一致。转移元数据必须保留 guard 对应边的关系。
- FSM 只作构建期输入，生成文件留在 `OUT_DIR`，不写源码树、不进入运行期加载或 Qt 解释路径。具体生成和失败策略遵守设计文档与仓库文件规范。
