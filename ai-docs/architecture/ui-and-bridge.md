# 界面、C++ 桥接与交互

[架构总览](README.md)

UI 源文案统一英文，翻译由语言字典提供，具体规划见[国际化](../modules/internationalization.md)。C++ 静态库与 QML 自动注册已落地，开发模式状态重载仍为规划，见[模块与热重载](../modules/qml-modules-and-reload.md)。

组件按原子控件、组合组件、业务面板和页面拼装；尺寸输入统一绑定 Theme，后续由分层的应用主题 DSL 提供值：`kind: variables` 管 GUI 尺寸基线，`kind: theme` 管主题覆盖。详细职责与数据流见[组件库与主题 DSL](../modules/qml-components-and-theme.md)。

## 界面构成

桌面包含顶部菜单与 Ribbon、左侧工程任务区和 Layers Dock、中央 3D 视口与文档页签，以及可展开的底部分析日志。任务区显示零件与分析设置、体网格修订和结果入口。现有工程、文档和资产身份用于关联面板与视口。后续模型、网格分支和按网格选择结果的交互见 [零件工作区 UI/UX 设计](imported-model-workspace.md)。

QML 负责布局、主题、控件和状态绑定。`CaeViewport` 是嵌入 QML 的原生渲染组件，具体渲染集成见[可视化](visualization.md)。不能让各面板直接持有或操作 OCCT 和 VTK 对象或 Gmsh 进程。

## ViewModel 契约

`QObject` 派生 ViewModel 暴露可观察属性、命令和事件。`ProjectViewModel` 提供工程创建、打开、保存、导入与网格任务等入口。`ProjectDiagnostic` 的 CXX 值携带 code、category 和 detail，code 为空才可消费结果值。ViewModel 将诊断映射为 `errorCode`、`errorCategory`、`errorDetail` 与用户摘要，QML 按稳定码翻译。保存资产异步激活失败时，文档保留对应诊断，成功或重试后清空。已接入的网格生成与预览见 [网格架构](mesh.md#生成流程)。

属性变化通过 NOTIFY 信号通知，错误以结构化错误加用户可读摘要呈现。长任务返回任务标识或提供可追踪的任务状态，不能仅用一个全局 busy 布尔值掩盖多个并发操作。按钮启用条件来自模型状态，例如没有有效几何时禁用网格生成。

共用的文件导入窗口由 C++ ViewModel 持有的 `QStateMachine` 编排，见 [Qt 交互状态机准则](../modules/qt-interaction-state-machines.md)。QML 发送意图并绑定交互状态，Rust 决定业务有效性、提交与取消终态。简单视觉状态通过 QML 绑定。

ViewModel 将命令交给应用服务，不负责文件解析、持久化事务或数值计算。属性编辑先验证，再提交领域命令；失败时恢复显示并解释原因，避免界面显示已经修改而工程模型未接受的状态。

## 线程与生命周期

几何导入、网格生成和大文件读取不能阻塞 UI 线程。结果通过适当的线程间通知回到对象所属线程；工作线程不能直接更新 QML 或操作视口渲染对象。

工程视口激活由 `ProjectViewModel` 在 GUI 线程拉取 Rust 的领域结果；10ms 轮询仅在存在 `Loading` 文档时运行。状态机与过期请求裁决由 Rust `ActivationCoordinator` 持有，Qt 负责把结果投影到视口和界面。

文件预检与确认共用 Rust 工程服务的后台入口。原生解码器以独占所有权交给读取线程，ViewModel 持有请求编号和展示属性。工程提交后，Rust 发布导入文档，ViewModel 刷新工作区快照。请求相关性、重试和资产契约见[文件交换](file-exchange.md)。

`ProjectViewModel.volumeMeshCatalog` 保存全工程的体网格目录。打开工程、提交导入、保存和体网格绑定变化等操作刷新目录，页签切换复用现有目录。消费者调用 `requestAssetCapabilities()` 后，后台查询活动零件，结果字段与作业关联随 `assetCapabilities` 一起发布。切换文档清除旧能力和请求，当前零件的已请求快照随适用的工程写入或作业归档刷新。两类读取各使用一个独立的后台线程，与工程命令和网格生成分开。已开始的能力读取可结束当前解码，目录刷新可独立完成，过期回执不会更新界面。

导入回执要求恢复时，Qt 进入 `RecoveryRequired` 并显示重新打开工程的提示。打开成功后直接投影 Rust 工作区，以保留恢复时登记的零件文档。

Qt Quick 渲染线程、GUI 线程和后台任务线程之间需要明确数据移交边界。场景更新使用快照或排队命令，并验证底层库对线程的要求。关闭工程、销毁视口或取消任务后，迟到的回调必须被任务 ID 和工程修订检查拒绝。

所有权归属需写在实现接口中：谁创建 QObject、谁释放 native 资源、任务是否持有工程快照、视口重建时哪些资源失效。跨语言对象不能靠不明确的裸指针生命周期维持。

## 交互验收

导入过程显示任务进度或不确定进度，失败后可继续操作原工程；网格任务可取消或明确显示不支持取消的阶段；选择面/边/实体时工程树与属性面板一致。错误摘要面向用户，详细诊断进入 Console/日志；不能把实现细节当作主操作流程。
