# 跨语言边界与 Python binding 预留

官方资料查阅日期：2026-09-16；项目实现状态更新日期：2026-10-20。Rust/C++ 使用 CXX；服务 DTO、错误转换和 native 消费已实现，业务边界以[职责审计](../architecture/native-domain-boundaries.md)为准。Python binding 仍为后续候选。

适用于 Rust↔C++，以及后续 Python bindings；不适用于外部求解器，后者继续走进程协议。任务 006 的 `panta-ffi` 已提供最小 CXX DTO、错误与 opaque 句柄（`rust::Box` 所有权）示例，不能据此推断业务服务边界已经完成。

## 官方依据

Rust FFI 需要匹配表示与 ABI，明确回调生命周期以及外部异常/Rust panic 的展开边界。[Rustonomicon FFI](https://doc.rust-lang.org/nomicon/ffi.html)

pybind11 文档区分持有/释放 GIL 的执行环境，释放 GIL 的 native 代码不能任意使用 Python 对象。[pybind11 Miscellaneous](https://pybind11.readthedocs.io/en/stable/advanced/misc.html)

## 项目规则

- 当前使用 [CXX](cxx.md) 生成 Rust/C++ 桥接；修改跨语言契约时按实际 consumer 运行 Rust 与 native 验证。若更换工具，记录不兼容边界与替代方案。
- 桥接接口保持纯安全签名：DTO 用受支持的安全类型，调用方两侧都不写 unsafe。`unsafe extern` 声明与生成胶水内部的 unsafe 是 FFI 固有的信任边界与 ABI 成本，作为评审审查点保留，不作为清理目标。
- 边界接口先定义所有者、销毁方、有效期、线程和错误契约。字符串约定编码和长度，数组约定元素布局/对齐/数量，句柄约定失效行为。
- 不直接共享 `std::string`、Rust `String`、QObject 或第三方库对象的内存布局；需要共享时由工具生成的受支持桥接或显式 ABI 适配负责。
- 分配方提供对应释放入口；不能跨 allocator 随意释放内存。释放后句柄不能复用为另一个仍可被旧回调访问的对象。
- 外部 ABI 必须明确错误表示及异常/展开边界；不要承诺恢复 Rust panic、段错误或其他进程级故障。CXX 错误语义见 [CXX 错误与 panic 规则](cxx.md#错误与-panic)。
- 回调注销与任务结束有明确时序，关闭工程后拒绝旧修订事件。大数据先采用简单明确的所有权，再引入借用或零拷贝。
- Python binding 是后续单独任务：释放 GIL 前确认不访问 Python 状态，回调 Python 时重新获取必要执行上下文；不把 GIL 当作 native 全局互斥锁。

## 重库服务边界

2026-09-23 项目约定：OCCT / Netgen / VTK 通过自有 C++ adapter 接入；Rust 不直接声明重库 ABI。自有领域类型与桥接 DTO 分离，值、借用或 opaque 句柄的选择须写明所有权和线程。领域 crate 不依赖 `panta-ffi`，native 后端通过窄接口注入，避免依赖循环；大数据按快照批量传递。完整规则见 [分层](layering.md)，现有代码差距见 [边界审计](../architecture/native-domain-boundaries.md)。

## 验证

成功返回只是最小检查；任务 006 还需验证错误转换、非 ASCII 文本、空数组、大长度拒绝和重复创建/释放。任务 008 再验证异步取消和关闭时回调，不把同步 FFI 测试当成线程安全证明。
