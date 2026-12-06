# 分层与依赖方向

更新日期：2026-10-20。来源：维护者给定结构与任务 066、118、126、127 的边界审计，对全部任务生效；违反即评审问题。当前实现与迁移顺序见 [重库适配与 Rust 领域模块](../architecture/native-domain-boundaries.md)。

## 结构

```text
QML → C++ ViewModel / Controller → CXX → Rust 应用服务 / 领域模型
                                         ↓ 自有后端接口
                                     CXX → C++ adapter → OCCT / Netgen

Rust 资产 / 显示快照 → CXX → C++ RenderScene / ViewportBackend → VTK
                           （原生窗口与逐帧显示留在 C++）
Rust Solver Client → 进程协议 → [External] MoldSolver
```

这是目标职责，不代表五个规划领域 crate 已建立。当前 STEP shape 仓库和 Netgen 消费仍是 native 适配冒烟（126）；Netgen Mesh IR 已由 067 接入 Rust 权威模型与校验。

## 当前分层与允许方向

以下层级依据当前 `Cargo.toml` workspace dependencies、native `target_link_libraries` 与 QML module 声明核对。层号分别在 Rust 图和 Native 图内解释；Rust staticlib、CXX、Qt/QML 是显式跨边界连接，不用层号伪装成同一种依赖。表内“→”表示左侧依赖右侧。测试 target 可依赖被测 target 与测试框架，不反向进入生产依赖图。

### Rust 层级

| 层级 | 当前成员 | 允许的仓库内依赖 | 说明 |
|---|---|---|---|
| Rust L1：基础与叶子库 | `panta-foundation`、`panta-build`、`panta-dsl-core`、`panta-mesh` | 不依赖其他 workspace crate | 基础设施、构建工具、DSL 核心、网格 IR 与内部资产 |
| Rust L2：领域适配与工具入口 | `panta-file-exchange`、`panta-dslc` | `panta-file-exchange → panta-mesh`；`panta-dslc → panta-dsl-core` | 外部文件交换与 DSL 命令行工具 |
| Rust L3：应用 / 工程服务 | `panta-core` | `panta-core → panta-file-exchange, panta-mesh, panta-dsl-core, panta-foundation` | 编排工程状态、资产和领域服务 |
| Rust L4：语言边界 | `panta-ffi` | `panta-ffi → panta-core, panta-mesh, panta-foundation, panta-build` | DTO、错误、句柄转换与服务转发，不承载领域算法 |
| Rust L5：应用消费者与桌面启动组合根 | `panta-cli`、`panta-launcher` | `panta-cli → panta-core`；`panta-launcher → panta-ffi, panta-build, panta-dsl-core` | CLI 适配应用命令；launcher 组装并启动 native app |
| 测试工具（生产层外） | `panta-tests`、`tests/` | `panta-tests → panta-build`；测试可依赖被测 crate | 只作为验证消费者，不得被生产 crate 依赖 |

### Native 层级

| 层级 | 当前成员 | 允许的 Native target 依赖 | 跨语言边界 |
|---|---|---|---|
| Native L1：适配与基础服务 | `panta_foundation`、`panta_geometry`、`panta_qt_adapter`、`panta_i18n`、`panta_vtk_io`、`panta_visualization` | 各自依赖职责范围内的 Qt、OCCT、Netgen、VTK 或平台库；`panta_vtk_io` 仅链接 `VTK::IOXML` / `VTK::IOXMLParser`（无 Qt / WebGPU） | 无 Rust/C++ 依赖逆转 |
| Native L2：领域适配与 UI bridge | `panta_mesh`、`panta_bridge` / `panta::bridge`、`panta_shell` / `Panta.Shell` | Mesh → `panta::geometry`；Bridge → `panta::visualization`、`panta::vtk_io`、`panta::qt_adapter`、`panta::geometry`（STEP 预览和恢复）、`panta::mesh`（后台生成 DTO）；Shell 主题 ViewModel → Rust FFI staticlib；QML module 启用 Bridge 时 → `panta_bridge`、`panta_visualization` | `panta_mesh`、Bridge 和 Shell 主题 ViewModel 通过 Rust FFI staticlib 调用 Rust；QML 只经 ViewModel 使用服务 |
| Native L3：应用组合根 | `panta_native_app` | → `panta::foundation`、`panta::shell`、`panta_shellplugin`、`panta::i18n`、`panta::mesh`；启用 Bridge 时还 → `panta::bridge`、`panta::visualization`、Bridge/Visualization plugins | 桌面和无窗口命令共享导出适配；网格命令调用 Mesh adapter |
| 测试与性能（生产层外） | native test、benchmark targets | 可依赖被测生产 target，不进入生产依赖图 | 性能基准由单独入口运行 |

Rust/CMake/QML 的当前允许边据实际清单核对；新增边须先更新分层归属和相应任务，lint 尚未更新时不得用“当前能构建”替代架构评审。跨语言链接须登记在边界表中，不能以新增反向依赖消除构建问题。

Cargo 表覆盖 workspace manifest 中声明的正常、build 与 dev 依赖；CMake 表针对自有 target 的直接链接边，QML module dependency 单独标出，第三方 imported target 按 adapter 边界归类。新增仓库内边需先判断职责归属；允许表或 lint 尚未更新时不得用“当前能构建”替代架构评审。任务 119 已实现自动边检查，任务 120 已实现测试影响范围选择。

### 应用命令层

命令 / 查询的输入、领域校验、编排、结果与稳定错误由 Qt 无关的 Rust 应用服务提供。GUI 通过 `panta-ffi`/Bridge 适配 Qt 值和展示；CLI 将参数适配为同一命令，不复制业务规则。`panta-core::ProjectService` 提供服务入口；`panta-cli project inspect <path>` 与 GUI 打开工程共用 `ProjectCommand::Open`。`panta-dslc` 仍是独立 DSL 工具 CLI；构建脚本与 CLI 共用一个解析函数不等同于应用命令复用。详见[应用命令层](../architecture/command-layer.md)及任务 121。

## 领域、适配与桥接

- Rust 拥有业务逻辑、领域数据、单位 / 引用 / 修订校验、轻量算法与任务编排。OCCT / Netgen 的几何和网格核心算法必须通过 C++ adapter 实际调用重库，不在 Rust 或 adapter 重写。
- C++ adapter 负责第三方类型转换、异常归一化、具体模板实例化、迭代器到数组、所有权和库调用次序 / 锁；不决定工程事务、材料 / 边界业务规则或分析质量阈值。索引起点、局部节点顺序和布局归一化属于转换，可进行必要计算。
- `#[cxx::bridge]` 只声明类型映射和函数签名。`panta-ffi` 的实现仅转换 DTO / 错误 / 句柄、组装并转发服务，不承载领域算法。CXX 不自动证明生命周期、线程安全或业务正确性。
- 资产激活的过期裁决、缓存提交、attempt 收尾和工作区更新属于 core 的完整用例；FFI 不把这些步骤拼成另一套提交流程。GUI 工程 I/O 通过独占请求的 begin / 后台 wait / 服务线程 finish 适配，准入与最终成功分别通知；CLI 同步入口复用相同事务。收尾实施及验证见 [127](../task/127-rust-qt-boundary-followup.md)。
- Rust 业务代码不直接链接调用重库 ABI，不手写 unsafe FFI；最终程序仍通过 native 构建链接重库。适配器对外不暴露 `TopoDS_Shape`、OCCT Handle、`netgen::Mesh`、`vtkActor` 等原始类型，包括把其 typedef 成自有名字。
- 小数据使用值语义；大对象可使用自有 opaque 所有者。接口必须说明创建、释放、跨调用有效期、借用、可否共享 / 修改、线程以及失效后的行为。只保存整数句柄时必须拒绝释放后复用导致的陈旧引用；进程句柄不能持久化为工程身份。
- 可恢复 C++ 错误在适配边界统一成结构化错误或受控 CXX Result；非标准库异常也须显式覆盖。panic 不作可恢复错误，CXX Result 不承诺捕获 Rust panic。具体约束见 [CXX](cxx.md) 与 [FFI](ffi.md)。
- 领域 crate 不依赖 Qt、VTK、CXX 或 `panta-ffi`；业务通过注入的后端接口使用 native 能力。禁止 `panta-core → panta-ffi → panta-core`，也禁止新增领域 crate 与 core 双向依赖；规划依赖图见架构文档。
- `panta-core` 内的 project/path/runtime/FSM 与存储实现保持安全 Rust。通用平台进程和文件发布原语归 `panta-foundation`，求解协议专用的作业生命周期归 `panta-core::solver`。`panta-core` 与 `panta-ffi` 通过安全接口使用平台原语。操作调度与求解边界分别见[应用与存储架构](../architecture/application-and-storage.md)和[求解器架构](../architecture/solver-integration.md)。

## Rust 导入职责（067、178）

- `panta-file-exchange` 固定来源快照，解析 STL 字节，组织预览和导入选项，并写出 STL 和 VTU。当前支持 STL、STEP / STP 与 VTU 导入。IGES 保留格式识别入口。
- `panta-mesh` 拥有表面 / 体 Mesh IR、内部资产编解码、网格领域校验及总体积摘要。
- `panta-core` 拥有工程清单、资产写入、修订和原子提交。它调用 `panta-file-exchange` 取得已验证的输入，提交成功才替换当前网格。工程包事务不由格式解析器自行完成。
- 运行期 `SurfaceMesh` 的预算、LRU、驻留 ID 和按页签关闭释放由 `panta-core::ProjectService` 管理；其 `DocumentWorkspace` 已按 117 拥有打开页签、活动 ID、加载状态、重排与关闭回退。ViewModel 转发粗粒度意图并批量投影工作区快照，只保留当前活动显示 DTO，不能另建页签选择权威或按文档维护 Mesh 缓存。
- 展开 Mesh 字节估算由 `panta-mesh` 根据编码布局提供，导入提醒策略由 `panta-file-exchange` 随预览返回；GUI / CLI 不重复公式或阈值。2 GiB 仅为非阻断提醒，不是导入或存储上限。
- `panta-file-exchange` 分发 STEP / STP 导入，C++ OCCT adapter 执行解码和几何转换。IGES reader 与 `panta-geom` 的 Shape / Face / Edge 领域身份仍在规划中。
- 依赖方向为 `panta-core → panta-file-exchange → panta-mesh`；`panta-core` 在持有网格快照时可直接依赖 `panta-mesh`。`panta-ffi → panta-core / panta-mesh` 负责跨语言 DTO。反向依赖禁止。未来 `panta-file-exchange → panta-geom` 只在 STEP / IGES 服务接入时添加。
- 公共导入结果应保留格式、数据类别、单位、来源修订与诊断；共享导入编排不抹平 STL 表面网格和 STEP / IGES B-rep 的语义。新增格式需要实际后端和端到端消费者，不为统一名称创建空 parser。

## 显示与数据

- QML 表达用户意图，经 ViewModel / 原生视口提交；不得直接操作重库。ViewModel 负责 Qt 属性、信号与参数转换，不解析几何 / 网格文件或实现工程提交。
- VTK C++ 后端负责渲染对象缓存、投影与控件命中、相机插值、输入、定时器、窗口和 GPU 资源；Rust `ProjectService` 管领域 `SurfaceMesh` 缓存。`MeshSource::mesh_snapshot()` 只返回本地活动显示 DTO；导入、激活等粗粒度状态变化才跨 CXX 获取数据，渲染刷新与逐帧路径不得形成 QML → C++ → Rust → C++ → VTK 往返。
- Rust 管理可持久化的显示配置、字段语义、选择引用及工程相机书签；C++ `RenderScene` 是显示快照和可恢复 CPU 状态，不成为第二份工程领域模型。临时鼠标导航留在 C++，确需保存时提交快照。
- 几何解析与资产提交不放进 VTK 显示后端；067 已删除 VTK STL parser，STL 由 Rust 文件交换模块解码，VTK 只构造显示对象。历史差异与审计依据见 066 / 067。
- 数据按资产 / 修订批量跨边界，不逐点、逐单元调用 FFI。借用缓冲区必须证明有效期；异步工作拥有快照，先确保所有权再按测量优化复制。第三方缓冲区和借用不能逃逸到 QML。
- 大 Mesh 显示准备应先捕获 `Arc<SurfaceMesh>` 及其身份，在后台展开并构造拥有式 C++ DTO；最多一个在途准备，完成时按最新选择与 generation/revision 丢弃迟到结果。GUI 只发布有效快照，Qt / VTK / GPU 对象仍在原线程创建和释放，不新增完成轮询器。旧同步路径的历史性能记录不能替代 127 的异步路径验收。
- 长任务不阻塞 GUI。每个 native 操作明确线程、串行 / 并行与取消阶段；不能为跨线程转移句柄盲目声明 Send/Sync。工程关闭或修订改变后拒绝迟到结果，失败 / 取消不覆盖有效资产。

## 平台与配置

- `qml/Themes/Theme.qml` 是 QML 唯一视觉 token 门面；`.pa` 的 variables / theme 按“基线 → 覆盖 → 校验 → C++/QML 快照”发布，不由 QML 直接解析。
- `native/qt-adapter` 集中 Qt 封装的系统服务与操作系统 API（例如标准目录发现、系统偏好）；Bridge/ViewModel 消费稳定的 Qt 值/属性并对接 QML 或 Rust DTO，不直接承载 AppKit、Win32、D-Bus 等平台查询。该 target 不依赖 Rust、Bridge 或 VTK。
- locale 支持集、校验和当前选择由 Rust 服务拥有；Qt adapter 管理 `QTranslator`，Bridge `Settings` 将 Rust locale 选择与 Qt resource 加载、QML 重翻译协调起来。Rust 不接触 Qt 类型、QML/Qt 事件循环或 QM resource URL；QML 不维护第二份 locale 列表。
- surface 坐标、窗口尺寸、设备像素以及 Wayland/Win32/Cocoa 对象归 C++ 平台适配层，不搬入主题 token 或 Rust 逐帧路径。
- Qt Quick 与 VTK hardware window 生命周期紧密耦合的原生 surface 代码归 `native/visualization`，不得为了平台 API 归类而让通用 Qt adapter 反向依赖 VTK。
- 用户设置由 Rust 定义 schema、默认值与校验；C++ Qt adapter 通过单个版本化 QSettings 快照值负责平台存取，Bridge 暴露状态给 QML。QML 与 Rust core 不直接依赖 `QSettings`。设置服务与持久化边界见[任务 125](../task/125-settings-service-and-qt-adapter.md)，界面和菜单入口分别见 087 与 115。
- 手写 unsafe 仅在登记的边界模块（当前 `panta-foundation::crash`），逐块说明安全前提；CXX 的 unsafe 声明与生成胶水按 FFI 规则审查，不扩散到业务调用方。
- External MoldSolver 只经进程协议接入，不链接其 ABI。

## 例外登记

新增例外须在本节登记或链接实际任务，不接受隐式例外。当前无新增例外；存量实现与目标差距在 066 架构审计中明确标记，不代表已完成迁移。
