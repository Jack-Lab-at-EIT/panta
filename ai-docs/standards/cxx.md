# CXX：Rust ↔ C++ 首选桥接方案

官方资料查阅日期为 2026-09-16，项目实现状态更新日期为 2026-12-06。项目使用 CXX 1.0.202。Rust 服务 DTO、错误与句柄通过桥接供 native 应用使用，三平台构建和测试已接入 CI。具体接口与剩余边界见[职责审计](../architecture/native-domain-boundaries.md)。

## 适配本项目的判断

CXX 用一个 `#[cxx::bridge]` 模块声明双向边界，并生成两侧桥接代码。它适合项目服务这种数量有限、可明确所有权的接口；不是读取任意 C++ 头文件就自动生成完整 SDK 的工具。其安全设计仍依赖 C++ 实现满足声明的约束。[CXX upstream](https://github.com/dtolnay/cxx)、[Core concepts](https://cxx.rs/concepts.html)

本项目优先采用下列位置，Qt 元对象与 CAE 库适配继续由 C++ 负责：

```text
QML → QObject ViewModel → CXX → Rust 应用服务 / 领域模型
                                  ↓ 自有后端接口
                              CXX → C++ adapter → OCCT / Netgen
Rust 资产 / 显示快照 → CXX → C++ RenderScene / VTK 后端
```

这是目标职责，当前接入情况与 crate 依赖见 [边界审计](../architecture/native-domain-boundaries.md)。`#[cxx::bridge]` 内仅声明映射和签名；模块外的胶水仅做转换、组装与转发，领域实现留在 Rust 业务模块。先写小而稳定的服务桥接，不尝试暴露整个 OCCT、VTK 或 QObject 继承体系，也不为每帧渲染往返 Rust。

## 类型与所有权

CXX 提供共享结构体、opaque 类型，以及字符串、Vec、slice、Box、UniquePtr 等内建映射，但每种映射有限制，例如 `CxxString` 不支持按值传递，`Box<T>` 与 `UniquePtr<T>` 对 opaque 类型归属要求不同。[Shared types](https://cxx.rs/shared.html)、[Built-in bindings](https://cxx.rs/bindings.html)

项目规则：

- 小 DTO 用共享结构体；Rust 服务由 opaque Rust 类型与 `Box` 持有；需要 C++ 所有权时用受支持的 opaque C++ 包装和 `UniquePtr`。
- Qt 字符串、容器及第三方句柄在 adapter 转成受支持类型，不把它们的二进制布局直接暴露给 Rust。
- 借用 slice 仅在明确有效期内使用；后台任务不得保存调用结束后可能失效的缓冲区。大型数据的复制次数与生命周期单独验证。
- 不假定所有泛型容器、继承、回调方向或 async 函数可直接映射。新接口逐项检查绑定支持，必要时用请求/响应、句柄或事件轮询简化。
- `unsafe extern "C++"` 的声明是需要人工保证的安全契约，不意味着生成代码替开发者证明了 C++ 对象线程安全。

## 错误与 panic

CXX `Result<T>` 表示可恢复的调用错误。C++ 调用 Rust 函数时，Rust 的 `Err` 表现为 C++ 的 `rust::Error` 异常。Rust 调用桥接声明为 `Result` 的 C++ 函数时，默认异常处理捕获 `std::exception`，转换为 Rust 的 `Err(cxx::Exception)`。未声明 `Result` 的 C++ 函数若抛出异常会 terminate。即使签名声明了 `Result`，Rust panic 到达导出的 CXX 边界也会 abort。[Result binding](https://cxx.rs/binding/result.html)

项目规则：可恢复错误使用显式结果；要求保留机器可读错误码时定义错误 DTO，不能仅依赖异常消息。adapter 按实际桥接签名和实现归一化错误，显式覆盖适用的非标准库异常；不得假定任意异常都会成为 `Err`。CXX 异常不能越过 Qt 事件回调。panic 是缺陷路径，不承诺恢复。

## Cargo / CMake 集成

官方支持通过 `cxxbridge-cmd` 生成 C++ 头/源码供其他构建系统编译；生成器必须与 Rust `cxx` 使用相同 release。使用 C++ 最终链接时，文档建议以一个 Rust `staticlib` 汇总 Rust 子系统，而不是直接链接 rlib。[Other build systems](https://cxx.rs/build/other.html)

Cargo 驱动桥接生成，CMake 管理 Qt 应用的构建与最终链接。

1. `panta-ffi` 的 Cargo 构建脚本通过锁定版本的 `cxx-build` 生成 C++ 头和桥接源文件，将桥接代码编译进供 native 链接的 Rust staticlib。
2. 工程、网格、充填与交换的桥接声明发布为 `panta_ffi.h`。路径、主题与用户偏好的桥接声明发布为 `panta_platform_ffi.h`。发布时保留字节相同的头文件，避免 Ninja 因时间戳变化而重编译消费者。
3. QObject、ViewModel 和 Controller 的公开头通过前向声明或私有实现持有桥接对象。调用 Rust、读取 DTO 字段或销毁句柄的实现文件包含对应生成头，Qt 元对象生成和其他消费者依赖手写契约。
4. launcher 的 Cargo 构建脚本把生成头目录和 staticlib 的路径交给 CMake。launcher 运行 CMake 构建的桌面应用。

Rust staticlib、CXX runtime 与 C++ adapter 的双向符号需要通过最终链接验证。

## 任务 006 的最低验证

- C++ 调 Rust 与 Rust 调 C++ 各一条最小路径，覆盖共享 DTO、opaque 所有权和显式错误。
- 非 ASCII 文本、空 slice、重复创建/销毁、非法输入的行为有证据。
- CMake 最终链接，干净/增量构建及配置切换通过，生成器版本完全匹配。
- 明确线程/回调支持范围；异步关闭与取消在任务 008 补齐。

CXX 当前主分支 README 的编译器要求不应等同于未来锁定 release 的要求；任务 001/006 应以实际选用版本确认 Rust 最低版本，不能只依赖 edition 2024 的最低线。

## 066 补充：重库边界与所有权

2026-09-23 复核在线官方文档；仓库依赖仍为锁定的 CXX 1.0.202，新接口落地须以该版本编译验证。

- 自有 C++ opaque wrapper 可通过 `UniquePtr` 管理，禁止直接绑定 OCCT / Netgen / VTK 原始类型。需要自定义库释放操作时，由 wrapper 析构执行；CXX 当前仅支持使用默认 deleter 的 `std::unique_ptr`。[UniquePtr](https://cxx.rs/binding/uniqueptr.html)
- CXX 的签名静态校验不证明线程和借用安全；opaque C++ 类型不会自动具有 Send/Sync，业务层不得为转移线程盲目补 unsafe 实现。[extern C++](https://cxx.rs/extern-c%2B%2B.html)
