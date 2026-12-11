/// VtkViewport 实现：在 GUI 线程管理 VTK WebGPU 与原生 surface。
///
/// Qt Quick 只负责 QQuickItem 宿主的几何和可见性；VTK 的 render window
/// 直接绘制到平台 surface，避免把 OpenGL/WebGPU 资源混入 scenegraph。
#include "vtk_viewport.hpp"

#include "mesh_source.hpp"
#include "vtk/navigation/viewport_camera.hpp"
#include "vtk/navigation/viewport_input.hpp"
#include "vtk/navigation/viewport_navigation_overlay.hpp"
#include "vtk/navigation/viewport_orientation.hpp"
#include "vtk/platform/vtk_native_surface.hpp"
#include "vtk/scene/gate_overlay.hpp"
#include "vtk/scene/primitive_scene.hpp"
#include "vtk/welcome/welcome_scene.hpp"
#include <QColor>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QList>
#include <QLoggingCategory>
#include <QMetaObject>
#include <QPoint>
#include <QPointF>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRectF>
#include <QSize>
#include <QString>
#include <QTimer>
#include <QWindow>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <QtGlobal>
#include <QtLogging>
#include <array>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <memory>
#include <optional>
#include <panta/visualization/render_scene.hpp>
#include <panta/visualization/viewport_backend.hpp>
#include <utility>
#include <variant>
#include <vector>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkCommand.h>
#include <vtkHardwareWindow.h>
#include <vtkMapper.h>
#include <vtkObject.h>
#include <vtkPolyData.h>
#include <vtkPolyDataMapper.h>
#include <vtkProperty.h>
#include <vtkWebGPUConfiguration.h>
#include <webgpu/webgpu_cpp.h>
#if defined(Q_OS_MACOS)
#include <vtkCocoaRenderWindowInteractor.h>
#elif defined(Q_OS_WIN)
#include <vtkWin32RenderWindowInteractor.h>
#else
#include <vtkGenericRenderWindowInteractor.h>
#endif
#include <vtkRenderWindowInteractor.h>
#include <vtkSmartPointer.h>
#include <vtkWeakPointer.h>
#include <vtkWebGPURenderWindow.h>
#include <vtkWebGPURenderer.h>

namespace panta::visualization {

namespace {

Q_LOGGING_CATEGORY(viewport_log, "panta.viewport", QtWarningMsg)

constexpr int kCameraTransitionDurationMs = 260;
constexpr double kModelCameraFitMargin = 1.25;
// Welcome 字标独立留出更大适配边距；导入模型继续使用标准视口边距。
constexpr double kWelcomeCameraFitMargin = 2.25;
constexpr int kGateClickDistance = 4;
constexpr int kGateClickDurationMs = 450;
constexpr std::uint64_t kAdapterProbeTimeoutNs = 2'000'000'000ULL;
// Windows 桌面视口固定使用 D3D12，避免 Dawn 探测未选用的 Vulkan backend。
#if defined(Q_OS_WIN)
constexpr wgpu::BackendType kDefaultAdapterProbeBackend = wgpu::BackendType::D3D12;
#else
constexpr wgpu::BackendType kDefaultAdapterProbeBackend = wgpu::BackendType::Undefined;
#endif

bool updates_result_frame(const SurfaceMeshSnapshot* previous, const SurfaceMeshSnapshot* next) {
    if (previous == next || previous == nullptr || next == nullptr)
        return false;
    const bool shared_geometry = previous->geometry && previous->geometry == next->geometry;
    const bool previous_scalars = previous->has_scalars();
    const bool next_scalars = next->has_scalars();
    return (previous_scalars && next_scalars) ||
           (shared_geometry && (previous_scalars || next_scalars));
}

bool same_surface_geometry(const SurfaceMeshSnapshot& previous, const SurfaceMeshSnapshot& next) {
    if (previous.geometry && next.geometry) {
        if (previous.geometry == next.geometry) {
            return true;
        }
        if (previous.geometry->geometry_id != 0 && next.geometry->geometry_id != 0) {
            return previous.geometry->geometry_id == next.geometry->geometry_id;
        }
        return previous.geometry->points == next.geometry->points &&
               previous.geometry->triangles == next.geometry->triangles;
    }
    return !previous.geometry && !next.geometry && previous.vertices == next.vertices;
}

// VTK 9.7.2 的 vtkWebGPUConfiguration::Initialize 在 RequestAdapter 失败后
// 仍对空 adapter 调用 PopulateRequiredLimits，Dawn 会空指针崩溃。预检使用
// 独立 instance，结束即释放，避免碰 VTK 稍后创建的共享 instance。
// VTK 修复 adapter 失败返回后移除，见任务 186 的上游代码核对。
bool dawn_adapter_available(wgpu::BackendType backend) {
    wgpu::InstanceDescriptor descriptor;
    const wgpu::InstanceFeatureName feature = wgpu::InstanceFeatureName::TimedWaitAny;
    descriptor.requiredFeatureCount = 1;
    descriptor.requiredFeatures = &feature;
    const wgpu::Instance instance = wgpu::CreateInstance(&descriptor);
    if (!instance) {
        return false;
    }

    wgpu::RequestAdapterOptions options;
    options.backendType = backend;
    bool available = false;
    const wgpu::Future future = instance.RequestAdapter(
        &options, wgpu::CallbackMode::WaitAnyOnly,
        [&available](wgpu::RequestAdapterStatus status, const wgpu::Adapter& adapter, const char*) {
            available = status == wgpu::RequestAdapterStatus::Success && adapter != nullptr;
        });
    const wgpu::WaitStatus wait = instance.WaitAny(future, kAdapterProbeTimeoutNs);
    return wait == wgpu::WaitStatus::Success && available;
}

} // namespace

class ViewportInteractionCommand final : public vtkCommand {
  public:
    static ViewportInteractionCommand* New() { return new ViewportInteractionCommand; }

    void set_viewport(VtkViewport* viewport) { viewport_ = viewport; }

    void Execute(vtkObject* caller, unsigned long event_id, void*) override {
        auto* interactor = vtkRenderWindowInteractor::SafeDownCast(caller);
        if (viewport_ != nullptr && interactor != nullptr) {
            viewport_->handle_interaction_event(event_id, interactor);
        }
    }

  private:
    VtkViewport* viewport_ = nullptr;
};

struct VtkViewport::Impl {
    RenderScene pending;
    NativeSurface native_surface;
    NativeHardwareWindow hardware_window;
    vtkSmartPointer<vtkWebGPURenderWindow> render_window;
    vtkSmartPointer<vtkWebGPURenderer> renderer;
    vtkSmartPointer<vtkRenderWindowInteractor> interactor;
    vtkSmartPointer<vtkActor> primitive_actor;
    vtkSmartPointer<vtkPolyData> base_mesh_data;
    vtkWeakPointer<vtkObject> previous_mapper;
    vtkWeakPointer<vtkObject> webgpu_configuration;
    vtkWeakPointer<vtkObject> retired_actor;
    vtkWeakPointer<vtkObject> retired_interactor;
    vtkWeakPointer<vtkObject> retired_render_window;
    vtkWeakPointer<vtkObject> retired_hardware_window;
    vtkWeakPointer<vtkObject> retired_webgpu_configuration;
    WelcomeScene welcome_scene;
    ViewportOrientation orientation;
    ViewportNavigationOverlay navigation;
    ViewportGateOverlay gate_overlay;
    std::function<bool()> adapter_probe = [] {
        return dawn_adapter_available(kDefaultAdapterProbeBackend);
    };
    QMetaObject::Connection window_visibility_connection;
    QMetaObject::Connection scene_graph_initialized_connection;
    QList<QMetaObject::Connection> ancestor_connections;
    QTimer camera_transition_timer;
    QElapsedTimer camera_transition_clock;
    ViewportCameraTransition camera_transition;
    /// 最近一次提交给 render window 的像素尺寸；空值表示尚无有效提交。
    QSize applied_pixel_size;
    bool refresh_scheduled = false;
    bool scene_dirty = true;
    bool creation_warning_emitted = false;
    bool perspective_projection = true;
    std::optional<bool> fit_reset_orientation;
    std::optional<NavigationButton> navigation_press;
    std::shared_ptr<const SurfaceMeshSnapshot> applied_mesh;
    std::vector<std::size_t> applied_hidden_layers;
    QString applied_colormap;
    std::optional<QPoint> gate_press;
    QElapsedTimer gate_click_clock;
    bool pointer_dragging = false;
    bool cube_pressed = false;
    int last_pointer_x = 0;
    int last_pointer_y = 0;
};

VtkViewport::VtkViewport(QQuickItem* parent) : QQuickItem(parent), impl_(std::make_unique<Impl>()) {
    setFlag(ItemHasContents, false);
#if defined(Q_OS_LINUX)
    setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton);
#endif
    impl_->camera_transition_timer.setInterval(16);
    impl_->camera_transition_timer.setTimerType(Qt::PreciseTimer);
    connect(&impl_->camera_transition_timer, &QTimer::timeout, this,
            &VtkViewport::advance_camera_transition);
    connect(this, &QQuickItem::windowChanged, this, &VtkViewport::bind_window);
    bind_window(window());
    watch_ancestors();
}

void VtkViewport::bind_window(QQuickWindow* new_window) {
    QObject::disconnect(impl_->window_visibility_connection);
    QObject::disconnect(impl_->scene_graph_initialized_connection);
    // 原生 surface 绑定具体窗口，换宿主或脱离窗口时必须释放旧资源。
    destroy_render_window();
    impl_->creation_warning_emitted = false;
    if (new_window == nullptr) {
        return;
    }
    impl_->window_visibility_connection = QObject::connect(
        new_window, &QWindow::visibilityChanged, this, [this](QWindow::Visibility visibility) {
            if (visibility == QWindow::Hidden || visibility == QWindow::Minimized) {
                stop_camera_transition();
            }
            impl_->scene_dirty |= visibility != QWindow::Hidden && visibility != QWindow::Minimized;
            schedule_refresh();
        });
    impl_->scene_graph_initialized_connection = QObject::connect(
        new_window, &QQuickWindow::sceneGraphInitialized, this, [this]() { schedule_refresh(); });
    schedule_refresh();
}

VtkViewport::~VtkViewport() {
    // QQuickItem 基类析构会发 windowChanged，此时 impl_ 已被销毁；先断开自回调。
    QObject::disconnect(this, nullptr, this, nullptr);
    destroy_render_window();
}

QQuickItem* VtkViewport::item() { return this; }

const void* VtkViewport::test_actor_identity() const { return impl_->primitive_actor.GetPointer(); }

bool VtkViewport::test_has_mapper() const {
    return impl_->primitive_actor != nullptr && impl_->primitive_actor->GetMapper() != nullptr;
}

bool VtkViewport::test_previous_mapper_released() const {
    return impl_->previous_mapper.GetPointer() == nullptr;
}

bool VtkViewport::test_interaction_observers_registered() const {
    if (impl_->interactor == nullptr) {
        return false;
    }
    return impl_->interactor->HasObserver(vtkCommand::LeftButtonPressEvent) &&
           impl_->interactor->HasObserver(vtkCommand::RightButtonPressEvent) &&
           impl_->interactor->HasObserver(vtkCommand::MouseMoveEvent) &&
           impl_->interactor->HasObserver(vtkCommand::LeftButtonReleaseEvent) &&
           impl_->interactor->HasObserver(vtkCommand::RightButtonReleaseEvent) &&
           impl_->interactor->HasObserver(vtkCommand::MouseWheelForwardEvent) &&
           impl_->interactor->HasObserver(vtkCommand::MouseWheelBackwardEvent);
}

bool VtkViewport::test_previous_window_resources_released() const {
    return impl_->retired_actor.GetPointer() == nullptr &&
           impl_->retired_interactor.GetPointer() == nullptr &&
           impl_->retired_render_window.GetPointer() == nullptr &&
           impl_->retired_hardware_window.GetPointer() == nullptr &&
           impl_->retired_webgpu_configuration.GetPointer() == nullptr;
}

bool VtkViewport::test_camera_transition_active() const {
    return impl_->camera_transition.active();
}

bool VtkViewport::test_camera_transition_timer_active() const {
    return impl_->camera_transition_timer.isActive();
}

std::array<double, 3> VtkViewport::test_camera_position() const {
    const auto* position = impl_->renderer->GetActiveCamera()->GetPosition();
    return {position[0], position[1], position[2]};
}

QSize VtkViewport::applied_pixel_size() const { return impl_->applied_pixel_size; }

QColor VtkViewport::test_pixel(const QPoint& pixel) const {
    const int x = pixel.x();
    const int y = pixel.y();
    std::unique_ptr<unsigned char[]> pixels(
        impl_->render_window->GetRGBACharPixelData(x, y, x, y, 0));
    return pixels ? QColor(pixels[0], pixels[1], pixels[2]) : QColor{};
}

void VtkViewport::test_left_button(const QPoint& pixel, bool pressed) {
    impl_->interactor->SetEventPosition(pixel.x(), pixel.y());
    impl_->interactor->InvokeEvent(pressed ? vtkCommand::LeftButtonPressEvent
                                           : vtkCommand::LeftButtonReleaseEvent);
}

void VtkViewport::test_rotate(const QPoint& from, const QPoint& to) {
    impl_->interactor->SetEventPosition(from.x(), from.y());
    impl_->interactor->InvokeEvent(vtkCommand::RightButtonPressEvent);
    impl_->interactor->SetEventPosition(to.x(), to.y());
    impl_->interactor->InvokeEvent(vtkCommand::MouseMoveEvent);
    impl_->interactor->InvokeEvent(vtkCommand::RightButtonReleaseEvent);
}

void VtkViewport::test_zoom(const QPoint& pixel, bool zoom_in) {
    impl_->interactor->SetEventPosition(pixel.x(), pixel.y());
    impl_->interactor->InvokeEvent(zoom_in ? vtkCommand::MouseWheelForwardEvent
                                           : vtkCommand::MouseWheelBackwardEvent);
}

QPointF VtkViewport::test_model_center_on_screen() const {
    const auto* center = impl_->primitive_actor->GetCenter();
    impl_->renderer->SetWorldPoint(center[0], center[1], center[2], 1.0);
    impl_->renderer->WorldToDisplay();
    const auto* display = impl_->renderer->GetDisplayPoint();
    return {display[0], display[1]};
}

bool VtkViewport::test_render_resources_absent() const {
    return impl_->render_window == nullptr && impl_->hardware_window == nullptr &&
           impl_->interactor == nullptr && impl_->renderer == nullptr &&
           impl_->native_surface.view == nullptr;
}

void VtkViewport::test_fail_webgpu_device_initialization() {
    impl_->adapter_probe = [] { return false; };
}

void VtkViewport::test_start_camera_transition() {
    if (impl_->renderer == nullptr || impl_->primitive_actor == nullptr) {
        return;
    }
    const double* center = impl_->primitive_actor->GetCenter();
    if (impl_->camera_transition.start(impl_->renderer->GetActiveCamera(),
                                       CameraFrame{{1.0, 0.0, 0.0}, {0.0, 0.0, 1.0}},
                                       {center[0], center[1], center[2]})) {
        impl_->camera_transition_clock.restart();
        impl_->camera_transition_timer.start();
    }
}

void VtkViewport::apply_state(const RenderScene& state) {
    if (state.revision < impl_->pending.revision) {
        return;
    }
    const auto& previous_mesh = impl_->pending.mesh;
    const bool geometry_changed = state.mesh != previous_mesh;
    // 交互命令跨越同一几何的连续结果帧，坐标和连接顺序都参与比较。
    if (geometry_changed && (impl_->navigation_press || impl_->fit_reset_orientation) &&
        (!updates_result_frame(previous_mesh.get(), state.mesh.get()) ||
         !same_surface_geometry(*previous_mesh, *state.mesh))) {
        impl_->navigation_press.reset();
        impl_->fit_reset_orientation.reset();
    }
    const bool markers_changed = state.gate_markers != impl_->pending.gate_markers;
    const bool previous_edges_visible =
        impl_->pending.mesh_edges_visible.value_or(previous_mesh && previous_mesh->draw_edges);
    const bool next_edges_visible =
        state.mesh_edges_visible.value_or(state.mesh && state.mesh->draw_edges);
    const bool layers_changed = state.hidden_mesh_layers != impl_->pending.hidden_mesh_layers;
    impl_->scene_dirty |= state.background != impl_->pending.background ||
                          state.primitive_visible != impl_->pending.primitive_visible ||
                          state.neutral_geometry != impl_->pending.neutral_geometry ||
                          state.result_colormap_id != impl_->pending.result_colormap_id ||
                          geometry_changed || layers_changed || markers_changed ||
                          previous_edges_visible != next_edges_visible;
    if (!state.gate_picking || geometry_changed || markers_changed) {
        impl_->gate_press.reset();
    }
    impl_->pending = state;
    schedule_refresh();
}

bool VtkViewport::perspective_projection() const { return impl_->perspective_projection; }

void VtkViewport::set_perspective_projection(bool enabled) {
    if (impl_->perspective_projection == enabled) {
        return;
    }
    stop_camera_transition();
    impl_->perspective_projection = enabled;
    impl_->scene_dirty = true;
    schedule_refresh();
    emit perspectiveProjectionChanged();
}

void VtkViewport::fit_view(bool reset_orientation) {
    if (!impl_->pending.mesh) {
        return;
    }
    stop_camera_transition();
    impl_->fit_reset_orientation = reset_orientation;
    impl_->scene_dirty = true;
    schedule_refresh();
}

void VtkViewport::geometryChange(const QRectF& new_geometry, const QRectF& old_geometry) {
    QQuickItem::geometryChange(new_geometry, old_geometry);
    // 零尺寸时 surface 被隐藏；恢复到相同像素尺寸也需要重新提交 buffer。
    impl_->scene_dirty |= old_geometry.isEmpty();
    schedule_refresh();
}

void VtkViewport::itemChange(ItemChange change, const ItemChangeData& value) {
    QQuickItem::itemChange(change, value);
    if (change == ItemParentHasChanged) {
        watch_ancestors();
    } else if (change == ItemVisibleHasChanged) {
        // 隐藏立即撤下 surface；恢复显示时补帧，Wayland 据此重新映射 buffer。
        if (!isVisible()) {
            stop_camera_transition();
            set_native_surface_visible(impl_->native_surface, false);
        }
        impl_->scene_dirty = true;
        schedule_refresh();
    } else if (change == ItemDevicePixelRatioHasChanged) {
        schedule_refresh();
    }
}

void VtkViewport::watch_ancestors() {
    for (const auto& connection : impl_->ancestor_connections) {
        QObject::disconnect(connection);
    }
    impl_->ancestor_connections.clear();
    // 原生 surface 使用 scene 坐标；祖先平移不会触发本条目的 geometryChange。
    for (auto* ancestor = parentItem(); ancestor != nullptr; ancestor = ancestor->parentItem()) {
        impl_->ancestor_connections.append(
            connect(ancestor, &QQuickItem::xChanged, this, &VtkViewport::schedule_refresh));
        impl_->ancestor_connections.append(
            connect(ancestor, &QQuickItem::yChanged, this, &VtkViewport::schedule_refresh));
        impl_->ancestor_connections.append(
            connect(ancestor, &QQuickItem::parentChanged, this, &VtkViewport::watch_ancestors));
    }
    schedule_refresh();
}

void VtkViewport::ensure_render_window() {
    if (impl_->render_window != nullptr) {
        return;
    }
    if (window() == nullptr) {
        return;
    }
    // QML 几何在原生窗口显示前就可用；在该阶段创建平台 surface 会让它
    // 铺满宿主视图，或对接到不完整的 Cocoa/Wayland 窗口层级。
    if (!window()->isVisible() || window()->visibility() == QWindow::Minimized || !isVisible()) {
        return;
    }
    if (width() <= 0 || height() <= 0) {
        return;
    }
    // 创建会在后续几何/可见性事件里重试；告警每实例一次，避免不支持平台
    // 在每次重试时重复输出同一诊断。
    const auto warn_once = [this](const char* message) {
        if (!impl_->creation_warning_emitted) {
            impl_->creation_warning_emitted = true;
            qWarning("%s", message);
        }
    };
    if (QGuiApplication::platformName() == QStringLiteral("offscreen")) {
        warn_once("VtkViewport: offscreen 平台没有原生 surface，跳过 WebGPU 视口初始化");
        return;
    }

    impl_->hardware_window = create_native_hardware_window(window());
    if (impl_->hardware_window == nullptr) {
        warn_once("VtkViewport: 当前 Qt 平台没有可用的 VTK hardware window");
        return;
    }

    const qreal scale = window()->devicePixelRatio();
    const int pixel_width = qMax(1, qRound(width() * scale));
    const int pixel_height = qMax(1, qRound(height() * scale));
    impl_->hardware_window->SetShowWindow(false);
    impl_->hardware_window->SetSize(pixel_width, pixel_height);
    impl_->hardware_window->Create();

    if (!attach_native_surface(window(), this, impl_->hardware_window.get(),
                               impl_->native_surface)) {
        warn_once("VtkViewport: 无法把 VTK 原生 surface 接入 Qt Quick 窗口");
        impl_->native_surface = {};
        impl_->hardware_window->Destroy();
        impl_->hardware_window.reset();
        return;
    }

    // 失败时不能调用 render window Initialize：锁定的 VTK 会在空 adapter 上崩溃。
    if (!impl_->adapter_probe || !impl_->adapter_probe()) {
        warn_once("VtkViewport: VTK WebGPU device 初始化失败");
        destroy_render_window();
        return;
    }

    impl_->render_window = vtkSmartPointer<vtkWebGPURenderWindow>::New();
    impl_->render_window->SetShowWindow(false);
    impl_->render_window->SetHardwareWindow(impl_->hardware_window.get());
    const qreal render_scale = impl_->native_surface.render_scale(scale);
    impl_->render_window->SetSize(qMax(1, qRound(width() * render_scale)),
                                  qMax(1, qRound(height() * render_scale)));
    impl_->renderer = vtkSmartPointer<vtkWebGPURenderer>::New();
    impl_->primitive_actor = vtkSmartPointer<vtkActor>::New();

    update_mesh_actor();
    impl_->renderer->AddActor(impl_->primitive_actor);
    impl_->render_window->AddRenderer(impl_->renderer);

#if defined(Q_OS_WIN)
    // 让预检与 VTK 实际初始化使用同一 backend；只约束预检仍会让 VTK 再次探测 Vulkan。
    auto configuration = vtkSmartPointer<vtkWebGPUConfiguration>::New();
    configuration->SetBackend(vtkWebGPUConfiguration::BackendType::D3D12);
    impl_->render_window->SetWGPUConfiguration(configuration);
#endif

#if defined(Q_OS_MACOS)
    impl_->interactor = vtkSmartPointer<vtkCocoaRenderWindowInteractor>::New();
#elif defined(Q_OS_WIN)
    // 子 HWND 是原生窗口，鼠标消息由 Win32 消息泵送达；Win32 interactor
    // 自装 WndProc 把 WM_* 翻译成交互事件。Generic 变体不接入任何平台
    // 消息流，仅适合测试进程内手动 InvokeEvent 的场景。
    impl_->interactor = vtkSmartPointer<vtkWin32RenderWindowInteractor>::New();
#else
    impl_->interactor = vtkSmartPointer<vtkGenericRenderWindowInteractor>::New();
#endif
    impl_->interactor->SetRenderWindow(impl_->render_window);
    impl_->interactor->SetHardwareWindow(impl_->hardware_window.get());
    impl_->interactor->SetEnableRender(false);
    impl_->hardware_window->SetInteractor(impl_->interactor);
    auto interaction_command = vtkSmartPointer<ViewportInteractionCommand>::New();
    interaction_command->set_viewport(this);
    impl_->interactor->AddObserver(vtkCommand::LeftButtonPressEvent, interaction_command);
    impl_->interactor->AddObserver(vtkCommand::RightButtonPressEvent, interaction_command);
    impl_->interactor->AddObserver(vtkCommand::MouseMoveEvent, interaction_command);
    impl_->interactor->AddObserver(vtkCommand::LeftButtonReleaseEvent, interaction_command);
    impl_->interactor->AddObserver(vtkCommand::RightButtonReleaseEvent, interaction_command);
    impl_->interactor->AddObserver(vtkCommand::MouseWheelForwardEvent, interaction_command);
    impl_->interactor->AddObserver(vtkCommand::MouseWheelBackwardEvent, interaction_command);
    impl_->render_window->Initialize();
    impl_->orientation.attach(impl_->render_window);
    impl_->navigation.attach(impl_->render_window);
    impl_->interactor->Initialize();
    impl_->webgpu_configuration = impl_->render_window->GetWGPUConfiguration();

    if (impl_->render_window->GetGenericContext() == nullptr) {
        warn_once("VtkViewport: VTK WebGPU device 初始化失败");
        destroy_render_window();
        return;
    }

    emit sceneInitialized();
}

void VtkViewport::schedule_refresh() {
    // QWindow 状态信号在 Qt 尚未完成原生窗口切换时发出，窗口级
    // 信号在同一次切换里也可能多次触发；排队一次延迟尝试，既等切换回到
    // 事件循环，又把重复信号折叠成一次。
    if (impl_->refresh_scheduled) {
        return;
    }
    impl_->refresh_scheduled = true;
    QTimer::singleShot(0, this, [this]() {
        impl_->refresh_scheduled = false;
        if (window() != nullptr && window()->isVisible()) {
            ensure_render_window();
            sync_native_surface();
        }
    });
}

bool VtkViewport::update_mesh_actor() {
    if (impl_->primitive_actor == nullptr) {
        return false;
    }

    vtkMapper* previous_mapper = impl_->primitive_actor->GetMapper();
    const auto& scene = impl_->pending;
    const auto& previous_mesh = impl_->applied_mesh;
    const bool layers_changed = scene.hidden_mesh_layers != impl_->applied_hidden_layers;
    const bool already_applied =
        scene.mesh == previous_mesh && !layers_changed &&
        (scene.mesh || scene.primitive_visible == (previous_mapper != nullptr));
    const bool updated_scalars =
        !layers_changed && previous_mapper != nullptr &&
        updates_result_frame(previous_mesh.get(), scene.mesh.get()) &&
        scene.mesh->draw_edges == previous_mesh->draw_edges &&
        same_surface_geometry(*previous_mesh, *scene.mesh) &&
        update_primitive_scalars(*previous_mapper, *scene.mesh, scene.result_colormap_id);
    if (already_applied || updated_scalars) {
        impl_->primitive_actor->GetProperty()->SetEdgeVisibility(
            scene.mesh && scene.mesh_edges_visible.value_or(scene.mesh->draw_edges));
        if (previous_mapper != nullptr && scene.mesh && scene.mesh->has_scalars() &&
            scene.result_colormap_id != impl_->applied_colormap) {
            apply_result_colormap(*previous_mapper, scene.result_colormap_id, impl_->render_window);
            impl_->applied_colormap = scene.result_colormap_id;
        }
        impl_->applied_mesh = scene.mesh;
        impl_->applied_hidden_layers = scene.hidden_mesh_layers;
        return false;
    }
    if (scene.mesh == previous_mesh && layers_changed && scene.mesh && !scene.mesh->has_scalars() &&
        impl_->base_mesh_data && previous_mapper != nullptr) {
        if (auto* mapper = vtkPolyDataMapper::SafeDownCast(previous_mapper)) {
            const auto visible_geometry = filter_surface_layers(*impl_->base_mesh_data, *scene.mesh,
                                                                scene.hidden_mesh_layers);
            mapper->SetInputData(visible_geometry);
            impl_->primitive_actor->GetProperty()->SetEdgeVisibility(
                scene.mesh_edges_visible.value_or(scene.mesh->draw_edges));
            impl_->applied_hidden_layers = scene.hidden_mesh_layers;
            return false;
        }
    }
    impl_->previous_mapper = previous_mapper;
    replace_primitive_geometry(impl_->primitive_actor, impl_->render_window, scene.mesh,
                               scene.primitive_visible, scene.result_colormap_id,
                               &impl_->base_mesh_data, scene.hidden_mesh_layers);
    impl_->primitive_actor->GetProperty()->SetEdgeVisibility(
        scene.mesh && scene.mesh_edges_visible.value_or(scene.mesh->draw_edges));
    impl_->applied_mesh = scene.mesh;
    impl_->applied_hidden_layers = scene.hidden_mesh_layers;
    impl_->applied_colormap = scene.result_colormap_id;
    return true;
}

void VtkViewport::update_gate_actors() {
    impl_->gate_overlay.sync(impl_->renderer, impl_->render_window, impl_->applied_mesh != nullptr,
                             impl_->pending.gate_markers);
}

void VtkViewport::update_gate_actor_sizes() {
    if (impl_->renderer == nullptr) {
        return;
    }
    impl_->gate_overlay.update_sizes(impl_->renderer->GetActiveCamera(), width(), height());
}

void VtkViewport::pick_gate_at(int x, int y) {
    if (!impl_->applied_mesh || impl_->applied_mesh != impl_->pending.mesh) {
        return;
    }
    const auto hit = impl_->gate_overlay.pick_at(x, y, impl_->renderer, impl_->primitive_actor,
                                                 impl_->pending.gate_markers);
    if (!hit) {
        return;
    }
    if (const auto* marker = std::get_if<GateMarkerHit>(&*hit)) {
        emit gateMarkerPicked(marker->index);
    } else if (const auto* surface = std::get_if<GateSurfaceHit>(&*hit)) {
        emit surfacePicked(surface->position[0], surface->position[1], surface->position[2]);
    }
}

void VtkViewport::handle_interaction_event(unsigned long event_id,
                                           vtkRenderWindowInteractor* interactor) {
    if (impl_->renderer == nullptr || impl_->primitive_actor == nullptr ||
        impl_->render_window == nullptr || interactor == nullptr || window() == nullptr) {
        return;
    }

    const int* event_position = interactor->GetEventPosition();
    const int* render_size = impl_->render_window->GetSize();
    if (event_position == nullptr || render_size == nullptr || render_size[0] <= 0 ||
        render_size[1] <= 0) {
        return;
    }

    const int x = event_position[0];
    const int y = event_position[1];
    const int width = render_size[0];
    const int height = render_size[1];
    const auto action = classify_viewport_input(event_id, impl_->pointer_dragging);
    const QPoint cursor(x, y);
    const int click_limit = qRound(
        kGateClickDistance * impl_->native_surface.render_scale(window()->devicePixelRatio()));
    const bool single_point =
        !interactor->GetShiftKey() && !interactor->GetControlKey() && !interactor->GetAltKey();
    if (impl_->gate_press &&
        ((cursor - *impl_->gate_press).manhattanLength() > click_limit || !single_point ||
         action == ViewportInputAction::BeginRotation || action == ViewportInputAction::ZoomIn ||
         action == ViewportInputAction::ZoomOut)) {
        impl_->gate_press.reset();
    }
    if (action == ViewportInputAction::ZoomIn || action == ViewportInputAction::ZoomOut) {
        stop_camera_transition();
        auto* camera = impl_->renderer->GetActiveCamera();
        ViewportCamera::zoom(camera, action == ViewportInputAction::ZoomIn, 2.0 * x / width - 1.0,
                             2.0 * y / height - 1.0);
        impl_->scene_dirty = true;
        schedule_refresh();
        return;
    }

    if (action == ViewportInputAction::PressCube) {
        impl_->gate_press.reset();
        impl_->navigation_press = impl_->navigation.button_at(x, y);
        if (impl_->navigation_press) {
            impl_->cube_pressed = false;
            impl_->pointer_dragging = false;
            return;
        }
        impl_->cube_pressed = impl_->orientation.contains_cube(x, y, width, height);
        if (impl_->pending.gate_picking && !impl_->cube_pressed && !impl_->pointer_dragging &&
            impl_->applied_mesh && single_point) {
            impl_->gate_press = cursor;
            impl_->gate_click_clock.start();
        }
        impl_->pointer_dragging = false;
        return;
    }

    if (action == ViewportInputAction::BeginRotation) {
        impl_->last_pointer_x = x;
        impl_->last_pointer_y = y;
        impl_->cube_pressed = false;
        impl_->navigation_press.reset();
        impl_->pointer_dragging = true;
        stop_camera_transition();
        return;
    }

    if (action == ViewportInputAction::MoveRotation) {
        const int delta_x = x - impl_->last_pointer_x;
        const int delta_y = y - impl_->last_pointer_y;
        if (delta_x != 0 || delta_y != 0) {
            auto* camera = impl_->renderer->GetActiveCamera();
            const double azimuth = static_cast<double>(delta_x) * 0.5;
            const double elevation = static_cast<double>(delta_y) * 0.5;
            camera->Azimuth(impl_->pending.invert_rotation_x ? azimuth : -azimuth);
            camera->Elevation(impl_->pending.invert_rotation_y ? -elevation : elevation);
            camera->OrthogonalizeViewUp();
            impl_->renderer->ResetCameraClippingRange();
            impl_->orientation.update(camera);
            impl_->scene_dirty = true;
            impl_->last_pointer_x = x;
            impl_->last_pointer_y = y;
            schedule_refresh();
        }
        return;
    }

    if (action == ViewportInputAction::EndRotation) {
        impl_->pointer_dragging = false;
        impl_->cube_pressed = false;
        return;
    }
    if (action != ViewportInputAction::ReleaseCube) {
        return;
    }

    if (const auto pressed = std::exchange(impl_->navigation_press, std::nullopt)) {
        if (pressed == impl_->navigation.button_at(x, y)) {
            switch (*pressed) {
            case NavigationButton::ResetView:
                fit_view(true);
                break;
            case NavigationButton::Perspective:
                set_perspective_projection(true);
                break;
            case NavigationButton::Orthographic:
                set_perspective_projection(false);
                break;
            }
        }
        return;
    }

    const bool short_gate_click =
        impl_->gate_press.has_value() && impl_->gate_click_clock.elapsed() <= kGateClickDurationMs;
    impl_->gate_press.reset();
    if (short_gate_click && !impl_->orientation.contains_cube(x, y, width, height)) {
        pick_gate_at(x, y);
    } else if (impl_->cube_pressed) {
        const auto direction = impl_->orientation.cube_direction(x, y, width, height);
        if (direction.has_value()) {
            const double* center = impl_->primitive_actor->GetCenter();
            const std::array focal_point = {center[0], center[1], center[2]};
            double direction_vector[3] = {0.0, 0.0, 1.0};
            double view_up[3] = {0.0, 0.0, 1.0};
            switch (*direction) {
            case CubeDirection::PositiveX:
                direction_vector[0] = 1.0;
                direction_vector[2] = 0.0;
                break;
            case CubeDirection::NegativeX:
                direction_vector[0] = -1.0;
                direction_vector[2] = 0.0;
                break;
            case CubeDirection::PositiveY:
                direction_vector[1] = 1.0;
                direction_vector[2] = 0.0;
                break;
            case CubeDirection::NegativeY:
                direction_vector[1] = -1.0;
                direction_vector[2] = 0.0;
                break;
            case CubeDirection::PositiveZ:
                view_up[1] = 1.0;
                view_up[2] = 0.0;
                break;
            case CubeDirection::NegativeZ:
                direction_vector[2] = -1.0;
                view_up[1] = 1.0;
                view_up[2] = 0.0;
                break;
            }
            auto* camera = impl_->renderer->GetActiveCamera();
            const CameraFrame target_frame{
                {direction_vector[0], direction_vector[1], direction_vector[2]},
                {view_up[0], view_up[1], view_up[2]}};
            if (impl_->camera_transition.start(camera, target_frame, focal_point)) {
                // 从相机当前实姿态开始采样，连续点击会平滑重定向而不跳帧。
                impl_->camera_transition_clock.restart();
                impl_->camera_transition_timer.start();
            } else {
                stop_camera_transition();
            }
        }
    }
    impl_->pointer_dragging = false;
    impl_->cube_pressed = false;
}

void VtkViewport::advance_camera_transition() {
    if (impl_->renderer == nullptr || impl_->primitive_actor == nullptr ||
        impl_->render_window == nullptr || !impl_->camera_transition_clock.isValid() ||
        !impl_->camera_transition.active()) {
        stop_camera_transition();
        return;
    }

    const qint64 elapsed = impl_->camera_transition_clock.elapsed();
    auto* camera = impl_->renderer->GetActiveCamera();
    ViewportCamera::apply(camera, impl_->camera_transition.pose_at(static_cast<double>(elapsed),
                                                                   kCameraTransitionDurationMs));
    impl_->renderer->ResetCameraClippingRange();
    impl_->orientation.update(camera);
    impl_->scene_dirty = true;
    schedule_refresh();
    if (elapsed >= kCameraTransitionDurationMs) {
        stop_camera_transition();
    }
}

void VtkViewport::stop_camera_transition() {
    impl_->camera_transition_timer.stop();
    impl_->camera_transition_clock.invalidate();
    impl_->camera_transition.cancel();
}

void VtkViewport::sync_native_surface() {
    if (impl_->hardware_window == nullptr || window() == nullptr ||
        impl_->native_surface.view == nullptr) {
        return;
    }
    // Qt Quick 的 item 在宿主最小化后仍可能保持 visible。
    const bool visible = window()->isVisible() && window()->visibility() != QWindow::Minimized &&
                         isVisible() && width() > 0 && height() > 0;
    set_native_surface_visible(impl_->native_surface, visible);
    if (!visible || impl_->render_window == nullptr) {
        stop_camera_transition();
        impl_->navigation_press.reset();
        // 文档可能在视口隐藏期间关闭，立即释放上一场景的 CPU 与 VTK 数据。
        if (impl_->render_window != nullptr && update_mesh_actor()) {
            impl_->welcome_scene.detach();
            update_gate_actors();
            impl_->applied_pixel_size = {};
        }
        return;
    }
    ::panta::visualization::sync_native_surface(window(), this, impl_->hardware_window.get(),
                                                impl_->native_surface);
    qCDebug(viewport_log) << "surface synchronized";
    const qreal scale = impl_->native_surface.render_scale(window()->devicePixelRatio());
    const QSize pixel_size(qMax(1, qRound(width() * scale)), qMax(1, qRound(height() * scale)));
    const auto& next_mesh = impl_->pending.mesh;
    const auto& previous_mesh = impl_->applied_mesh;
    const bool result_frame_changed = updates_result_frame(previous_mesh.get(), next_mesh.get());
    std::array<double, 6> previous_bounds{};
    if (result_frame_changed) {
        impl_->primitive_actor->GetBounds(previous_bounds.data());
    }
    const bool geometry_changed = update_mesh_actor();
    bool refit_camera = geometry_changed;
    if (result_frame_changed) {
        std::array<double, 6> next_bounds{};
        impl_->primitive_actor->GetBounds(next_bounds.data());
        // 连续结果帧的范围一致时保留交互后的相机，避免播放中重新构图。
        refit_camera = previous_bounds != next_bounds;
    }
    // 按构图所用的几何判定清除旧交互，让它们跨越同范围的标量结果帧。
    if (refit_camera) {
        impl_->navigation_press.reset();
        impl_->fit_reset_orientation.reset();
    }
    update_gate_actors();
    const bool resized = pixel_size != impl_->applied_pixel_size;
    if (!impl_->scene_dirty && !geometry_changed && !resized) {
        return;
    }
    // ResetCameraClippingRange 只计算可见 prop；恢复网格时先更新 actor 可见性。
    impl_->primitive_actor->SetVisibility(impl_->pending.primitive_visible);
    if (impl_->pending.mesh) {
        style_surface_material(*impl_->primitive_actor, impl_->pending.neutral_geometry);
    }
    // 欢迎页覆盖整个第二渲染层；导入场景时移除它，避免遮挡导航覆盖层。
    impl_->welcome_scene.sync(impl_->render_window, impl_->pending.primitive_visible,
                              impl_->pending.mesh != nullptr);
    if (resized) {
        impl_->render_window->SetSize(pixel_size.width(), pixel_size.height());
        if (impl_->interactor != nullptr) {
            impl_->interactor->UpdateSize(pixel_size.width(), pixel_size.height());
        }
    }
    auto* camera = impl_->renderer->GetActiveCamera();
    ViewportCamera::set_parallel_projection(camera, !impl_->perspective_projection);
    const auto requested_fit = std::exchange(impl_->fit_reset_orientation, std::nullopt);
    if (resized || refit_camera || requested_fit) {
        stop_camera_transition();
        fit_primitive_camera(
            impl_->renderer, impl_->primitive_actor,
            static_cast<double>(pixel_size.width()) / pixel_size.height(),
            impl_->pending.mesh == nullptr ? kWelcomeCameraFitMargin : kModelCameraFitMargin,
            requested_fit.value_or(refit_camera || impl_->applied_pixel_size.isEmpty()));
    }
    update_gate_actor_sizes();
    impl_->orientation.update(camera);
    impl_->navigation.update(pixel_size, scale, impl_->applied_mesh != nullptr,
                             impl_->perspective_projection);
    impl_->renderer->SetBackground(impl_->pending.background.redF(),
                                   impl_->pending.background.greenF(),
                                   impl_->pending.background.blueF());
    const auto submitted_revision = impl_->pending.revision;
    impl_->render_window->Render();
    qCDebug(viewport_log) << "frame submitted" << pixel_size;
    impl_->applied_pixel_size = pixel_size;
    impl_->scene_dirty = false;
    emit frameSubmitted(submitted_revision);
}

#if defined(Q_OS_LINUX)
vtkRenderWindowInteractor* VtkViewport::pointer_interactor() const {
    return impl_->interactor.GetPointer();
}
#endif

void VtkViewport::clear_pointer_gesture() {
    impl_->pointer_dragging = false;
    impl_->cube_pressed = false;
    impl_->navigation_press.reset();
    impl_->gate_press.reset();
}

void VtkViewport::destroy_render_window() {
#if defined(Q_OS_LINUX)
    wayland_wheel_remainder_ = 0;
#endif
    stop_camera_transition();
    impl_->applied_pixel_size = {};
    impl_->scene_dirty = true;
    clear_pointer_gesture();
    impl_->retired_actor = impl_->primitive_actor;
    impl_->retired_interactor = impl_->interactor;
    impl_->retired_render_window = impl_->render_window;
    impl_->retired_hardware_window = impl_->hardware_window.get();
    impl_->retired_webgpu_configuration = impl_->webgpu_configuration.GetPointer();
    impl_->webgpu_configuration = nullptr;
    if (impl_->interactor != nullptr) {
        impl_->interactor->Disable();
        impl_->interactor->SetRenderWindow(nullptr);
    }
    if (impl_->hardware_window != nullptr) {
        impl_->hardware_window->SetInteractor(nullptr);
    }
    impl_->welcome_scene.detach();
    impl_->orientation.detach();
    impl_->navigation.detach(impl_->render_window);
    if (impl_->render_window != nullptr) {
        impl_->render_window->Finalize();
        impl_->render_window = nullptr;
    }
    if (impl_->native_surface.view != nullptr) {
        detach_native_surface(impl_->native_surface);
    }
    impl_->renderer = nullptr;
    impl_->interactor = nullptr;
    impl_->primitive_actor = nullptr;
    impl_->base_mesh_data = nullptr;
    impl_->applied_mesh.reset();
    impl_->applied_hidden_layers.clear();
    impl_->gate_overlay.clear();
    if (impl_->hardware_window != nullptr) {
        impl_->hardware_window->Destroy();
        impl_->hardware_window.reset();
    }
}

std::unique_ptr<ViewportBackend> create_vtk_viewport_backend() {
    return std::make_unique<VtkViewport>();
}

} // namespace panta::visualization
