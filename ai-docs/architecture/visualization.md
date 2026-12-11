# 可视化、RenderScene 与原生视口

[架构总览](README.md)

## 视口定位

UI 使用 QML，3D 视口使用 C++ native Qt Quick component。VTK 是 V1 渲染后端，但不成为应用公共 API。原生视口集中处理图形上下文、窗口尺寸、设备像素比、渲染线程及资源销毁。

VTK 采用 WebGPU render window；macOS 使用 `vtkCocoaHardwareWindow`/`vtkCocoaHardwareView` 暴露的原生 Cocoa view 与 Metal layer，再由原生视口桥接到 Qt Quick 窗口；Windows 使用 Qt Quick 原生 HWND 创建 VTK child window；Wayland 使用 Qt Quick 的 `wl_display`/`wl_compositor` 创建 `wl_subsurface`，再把该子 surface 交给 VTK。三端的 render window 均只绑定 `CaeViewport` 的原生区域，不把整个 Qt 顶层 surface 交给 VTK。三种嵌入（Cocoa 子视图、Win32 子 HWND、Wayland subsurface）都使原生渲染层位于 Qt Quick 内容之上：QML 元素无法叠放在视口区域上方，色标、工具栏等 overlay 必须避开视口矩形或另择承载方式；叠加与输入协调验证以此为前提。Qt Quick 不承载 VTK 的 OpenGL scenegraph 集成，`QQuickVTKItem` 不属于目标架构。第一里程碑的代码路径已落地，仍需在目标平台验证叠加、尺寸/高 DPI 同步和输入事件协调。

默认 Welcome 场景是 VTK 内生成的封闭立体小写 `panta` 字样，配有较浅挤出、冷暖过渡渐变和固定屏幕坐标的 `Welcome!` 文案。渐变纯属品牌装饰，不映射物理量或求解结果，也不显示结果色标；工程网格显示时 Welcome 文案隐藏。几何、装饰材质和文案集中在 `native/visualization/src/vtk/welcome/`，由 VTK 适配器管理资源并适配相机。[053](../task/053-default-panta-wordmark.md) 记录设计与真实窗口验收；圆环 STL 不接入应用。

当前适配器在 GUI 事件循环中合并场景、相机和几何刷新；重复提交相同外观不渲染。右键拖动旋转，左键点击定位六面体；方向切换以四元数插值在 260 ms 内完成。定时器只在过渡期间运行，完成、用户接管、隐藏、尺寸重置或资源销毁时停表。祖先平移只同步原生区域位置。跨窗口时释放旧 surface/GPU 资源后按最新 CPU 状态重建；析构先断开条目自身的窗口回调，避免基类析构信号访问已释放状态。原生区域当前仍按轴对齐矩形映射，不支持任意 QML 旋转/裁剪叠加。

macOS 桥接按 Qt 窗口的设备像素比将内容区转换为 backing 像素，使用该尺寸配置 VTK，再转换为 Cocoa 点来定位子视图。渲染缓冲区和 Cocoa 鼠标事件由此对齐，Qt 的附加缩放因子也生效。[任务 154](../task/154-viewport-cursor-zoom.md)

视口从应用设置接收 X 和 Y 两个反转偏好，用 C++ 分别调整右键拖动的方位角和仰角。偏好默认关闭，保存后应用到当前视口的后续拖动。[任务 155](../task/155-viewport-rotation-preferences.md)

模型视口默认透视。滚轮在透视模式调整视场角，在正交模式调整显示比例，同时偏移投影中心，让鼠标指着的位置留在原屏幕坐标。相机姿态和深度裁剪范围保持稳定。VTK 画面右侧的悬浮按钮由视口原生覆盖层绘制和命中，与 QML View 工具栏共用 C++ 相机控制器。缩放全部保留观察方向，重置恢复默认方向，两者都居中适配模型并保留投影。投影选择属于视口临时状态。[任务 153](../task/153-viewport-projection-navigation.md) · [任务 154](../task/154-viewport-cursor-zoom.md)

`native/visualization/src/vtk/` 按职责组织。平台窗口、原生 surface 与 Wayland 输入转发位于 `platform/`；`viewport/` 负责 GUI 定时器和刷新编排；`scene/` 管理视口的模型、网格和浇口标记；`navigation/` 集中相机姿态、输入映射和方向标记。相机与命中计算在 CPU 执行，WebGPU 执行场景绘制。无窗口测试验证相机不变量和实际面投影命中；开发侧 CPU 消融基准见 [性能模块](../modules/performance.md)，不能据此推断 GPU 帧率。

## RenderScene 契约

[`RenderScene`](../../native/visualization/include/panta/visualization/render_scene.hpp) 接收修订化表面快照、色图 ID、背景、欢迎图形可见性及浇口标记。快照可携带用于点或单元着色的标量。Fill 历史和外部结果的字段、时间步和资产选择由各自的会话控制器负责。视口已支持浇口编辑处的模型表面和候选标记拾取。通用实体拾取与桌面交互剖切仍为规划。

Rust 规划的 `panta-visualization` 拥有后端中立的显示配置、字段和选择语义；C++ RenderScene 消费 `MeshSource` 提供的拥有内存快照并重建显示状态。VTK 只将点坐标转换为 VTK 数据对象，不读文件、不解析 STL、不执行网格领域规则；具体函数审计与依赖方向见 [适配边界](native-domain-boundaries.md)。相机插值、方向控件命中、GUI 定时器与 GPU 生命周期留在 C++。

[140](../task/140-resident-mesh-section-scheduling.md) 规划从驻留网格异步计算交互截面，只提交当前修订的最新结果。相机导航使用已提交的几何，视角变化不触发资产 I/O。边界拾取和最差单元定位见 [142](../task/142-mesh-picking-and-quality-location.md)。

接口参数使用 Mesh/Field ID、自有选项和结果类型；不暴露 `vtkActor`、`vtkDataSet` 或 Qt Quick 内部对象。VTK 适配器负责转换与缓存，未来更换渲染后端时尽量保持应用和 QML 调用语义稳定，但不承诺无需任何迁移。

## 字段与显示

原模型以工程内显示面片渲染，STEP 缺失的显示面片由几何适配器生成，STL 复用源三角形。新导入的精确曲面可带每个角点的 CAD 法线，视口将它们交给 VTK 作 Phong 着色。相邻面可在同坐标保留不同法线，因此浅锐边仍存在。缺少 CAD 法线的角点使用三角形法线。相机缩放只改变投影。

字段至少记录名称、单位、分量数、节点/单元关联、网格修订和时间步。标量上色前检查数组长度和关联关系；向量显示或分量提取应显式指定。NaN、缺失值和无效区域采用独立显示策略，不能伪装为零值。

色标需展示单位、范围和映射方式。区分自动范围、固定范围及跨时间步统一范围，避免时间动画中颜色相同却表示不同数值。裁剪只改变显示，默认不修改工程网格或求解数据。

Fill 结果的压力、温度和填充率分别以 `coolwarm`、`inferno` 和 `Blues` 显示。在 General 中修改某个字段的应用偏好后，设置预览、QML 色标与 VTK 查找表使用相同的 RGB 色表。预览左端和竖向色标底端均表示低值。切换色图仅改变标量到颜色的映射。[任务 152](../task/152-cfd-colormap-preferences.md)

合成数据可使用简单位置函数生成压力/温度样例，但必须标为“演示/合成数据”，附带单位与生成规则，不能冒充求解结果。

## 选择与生命周期

拾取结果应返回实体 ID、命中位置和选择类型，并处理逻辑坐标与物理像素转换。几何面/边选择与网格单元选择是不同模式，需保留各自映射关系。

后台线程可准备 CPU 数据，图形资源的创建和释放必须遵守 VTK WebGPU 与 Cocoa view/layer 的线程约束。检查窗口缩放、最小化、原生 view/layer 重建、工程关闭和连续加载，防止旧场景资源或回调访问已释放对象。

## V1 验收

空视口启动 → 简单测试网格 → 几何显示 → 表面/体网格 → 拾取高亮 → 相机操作 → 裁剪 → 合成标量与色标。[143](../task/143-fixed-mesh-scalar-result-playback.md) 规划固定网格的单帧验证、按时间步加载与有界驻留。播放和 GPU 资源复用以实际求解结果和目标硬件的测量为依据。
