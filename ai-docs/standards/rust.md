# Rust 编码与工具链

更新日期：2026-12-06。状态：workspace Clippy 已启用 warning-as-error；FFI、native 依赖接入仍按对应 task 验证。

适用于 `crates/`、launcher 和 Rust 构建辅助代码。stable 表示工具链渠道；可复现构建仍需固定实际版本。

## 官方依据

Rust 2024 edition 随 Rust 1.85.0 发布；这只是 edition 的起点，不代表本项目所有依赖的最低 Rust 版本。[Rust Edition Guide](https://doc.rust-lang.org/edition-guide/rust-2024/index.html)

跨语言接口需要明确 ABI、所有权及异常展开规则；不能假定 Rust 类型天然可供 C/C++ 使用。[Rustonomicon FFI](https://doc.rust-lang.org/nomicon/ffi.html)

## 项目规则

- 采用 edition 2024。固定编译器和组件见根 [rust-toolchain.toml](../../rust-toolchain.toml)，MSRV 见 [Cargo.toml](../../Cargo.toml) 的 `workspace.package.rust-version`，选用新版 API 的依据与验证见 [Rust 工具链升级](../task/180-rust-1-100-1.md)。编译器与依赖分别评估，不以浮动 stable 代替验证。
- crate 命名使用[分层规范](layering.md#rust-crate-命名与提取)规定的 `panta-*` 和 `yuki-*`。模块和函数用 `snake_case`，类型用 `PascalCase`。格式与 Clippy 入口见下文，warning 直接失败。第三方源码不纳入本项目 lint。
- 领域库用结构化 `Result`，在应用边界补充上下文；不在正常输入、文件读写和协议处理路径使用 `unwrap`/`expect` 代替错误处理。
- ID 使用 newtype；持久化 DTO 和内存领域对象分离。文件路径采用 `Path`/`PathBuf`，不假定操作系统路径一定能无损转成 UTF-8 字符串。
- `unsafe` 集中在边界模块，每处注明安全前提、所有者和线程条件。workspace 默认 `unsafe_code = "deny"`，例外模块见[分层规范](layering.md#平台与配置)。新增手写 `unsafe` 需专用模块并逐块写 `// SAFETY:`。不得为了通过类型检查无依据实现 `Send`/`Sync`。
- 大型数据使用明确所有者和借用/共享策略；`Arc` 解决共享所有权，不自动保证内部修改安全。异步运行时是否引入由具体任务决定，不先堆叠多套 runtime。
- panic 不作为业务错误；FFI 捕获策略依赖 panic 配置，`panic=abort` 不可由 `catch_unwind` 恢复。引擎隔离依靠外部进程，不能靠捕获 panic 承诺所有故障可恢复。
- 新建或重构多文件模块时，以 `module.rs` 作为模块入口，在同级 `module/` 放子模块与 `tests.rs`；不采用新的 `module/mod.rs` 布局。Rust 仍支持 `mod.rs`，但 `module.rs` 风格更一致，也避免编辑器中出现多个同名入口文件。[Rust Reference：模块源文件名](https://doc.rust-lang.org/reference/items/modules.html#module-source-filenames)；[Rust Book：拆分模块](https://doc.rust-lang.org/book/ch07-05-separating-modules-into-different-files.html)
- 私有单元测试注册为父模块的 `#[cfg(test)] mod tests;`，实现放在同级 `module/tests.rs`，通过子模块关系保留对父模块私有项的访问。crate 根 `lib.rs` / `main.rs` 的较大测试放 `src/tests.rs`；小型且紧贴实现的测试可保留内联。不要用 `module_tests.rs` 平铺测试文件，也不按行数阈值机械拆分；先检查测试是否形成独立职责和清晰维护边界。
- 既有 `mod.rs` 在其模块未参与职责重构时无需仅为统一风格迁移。公共 API 黑盒测试放根 `tests/rust/` 并由所属 crate 的 `[[test]]` 注册；根跨语言聚合测试放 `tests/integration/`，具体见[测试规范](testing.md)。

## 导入与领域 crate（067）

按数据和生命周期分 crate；导入、Mesh、几何、core 与 native adapter 的具体职责及实际状态见[职责审计](../architecture/native-domain-boundaries.md)。

拆 crate 时依次检查：是否需要重库、格式 / 规则是否频繁变化、消费者是否只占少数模块、逻辑与状态是否足够大。依赖重库的能力必须经独立 C++ adapter，不得放入 `panta-core`；但独立 Rust crate 本身也不直接链接重库。格式变化快、消费者少或生命周期独立时倾向独立 crate。`panta-core` 过渡期只拥有应用服务与工程存储；ID、单位和错误先留在各自的领域 crate，第二个真实消费者需要相同语义时再考虑低层契约 crate。不得为潜在复用提前创建 `panta-common` 或空领域 crate。此判断是项目模块边界准则，不是 Rust 语言的硬规则。

依赖从应用服务流向导入与领域库；领域 crate 不依赖 core / FFI。跨格式统一导入事务、来源、单位和修订语义，不强迫 B-rep、表面 Mesh 与体网格共用解析结构。工程提交成功后才发布资产；预览后来源变化须重新确认，业务代码不得用 `unsafe` 绕开 native adapter。

## 验证

`cargo fmt --all -- --check` 与 `cargo clippy --locked --workspace --all-targets -- -D warnings` 是 Rust-only 入口；跨语言日常验证使用根 `cargo format`、`cargo lint` 和 `cargo test-scope`，完整聚合测试使用 `cargo test --locked --workspace`。具体变更范围见[测试规范](testing.md)。领域测试覆盖输入修订、取消与错误转换；涉及 FFI 时按影响范围运行 native 测试。`cargo ub-check` 以固定 nightly 解释执行纯 Rust crate 测试，作为 UB/数据竞争的补充动态检测；CXX FFI 与进程类 crate 不在其语义内。
