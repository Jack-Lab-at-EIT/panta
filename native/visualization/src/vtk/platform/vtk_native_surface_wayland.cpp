/// 将 VTK Vulkan 子 surface 接入 Qt Quick 的 Wayland 顶层窗口。
#include "vtk_native_surface.hpp"
#include <QGuiApplication>
#include <QMargins>
#include <QPoint>
#include <QPointF>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSize>
#include <QtGlobal>
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <panta-viewporter-client.h>
#include <qguiapplication_platform.h>
#include <vtkHardwareWindow.h>
#include <vtkObjectFactory.h>
#include <vtkSetGet.h>
#include <vtkWaylandHardwareWindow.h>
#include <vtkWindow.h>
#include <wayland-client-core.h>
#include <wayland-client-protocol.h>

namespace {

class PantaWaylandHardwareWindow final : public vtkWaylandHardwareWindow {
  public:
    static PantaWaylandHardwareWindow* New();
    // vtkTypeMacro 生成的 NewInstance 按设计逐层遮蔽基类同名非虚方法（VTK
    // 的虚分发走 NewInstanceInternal），是 VTK 子类化惯例而非缺陷。
    // NOLINTNEXTLINE(bugprone-derived-method-shadowing-base-method)
    vtkTypeMacro(PantaWaylandHardwareWindow, vtkWaylandHardwareWindow)

        void set_qt_surface(wl_display* display, wl_compositor* compositor, wl_surface* parent) {
        DisplayId = display;
        // VTK 基类析构会释放其 Compositor 成员，Qt 的借用句柄单独保存。
        QtCompositor = compositor;
        ParentSurface = parent;
        OwnDisplay = false;
    }

    void Create() override {
        // RenderWindow 初始化时可能再次调用 Create，沿用已接入的子 surface。
        if (Surface != nullptr || DisplayId == nullptr || QtCompositor == nullptr ||
            ParentSurface == nullptr) {
            return;
        }

        Registry = wl_display_get_registry(DisplayId);
        if (Registry == nullptr) {
            return;
        }
        wl_registry_add_listener(Registry, &registry_listener, this);
        if (wl_display_roundtrip(DisplayId) < 0 || Subcompositor == nullptr) {
            Destroy();
            return;
        }

        Surface = wl_compositor_create_surface(QtCompositor);
        if (Surface == nullptr) {
            Destroy();
            return;
        }
        Subsurface = wl_subcompositor_get_subsurface(Subcompositor, Surface, ParentSurface);
        if (Subsurface == nullptr) {
            Destroy();
            return;
        }
        wl_subsurface_set_desync(Subsurface);
        if (Viewporter != nullptr) {
            Viewport = wp_viewporter_get_viewport(Viewporter, Surface);
        }
        // 让宿主 Qt Quick 处理视口输入及窗口缩放命中。
        wl_region* empty_input = wl_compositor_create_region(QtCompositor);
        if (empty_input == nullptr) {
            Destroy();
            return;
        }
        wl_surface_set_input_region(Surface, empty_input);
        wl_region_destroy(empty_input);
        Mapped = true;
    }

    void Destroy() override {
        if (Viewport != nullptr) {
            wp_viewport_destroy(Viewport);
            Viewport = nullptr;
        }
        if (Viewporter != nullptr) {
            wp_viewporter_destroy(Viewporter);
            Viewporter = nullptr;
        }
        if (Subsurface != nullptr) {
            wl_subsurface_destroy(Subsurface);
            Subsurface = nullptr;
        }
        if (Surface != nullptr) {
            wl_surface_destroy(Surface);
            Surface = nullptr;
        }
        if (Subcompositor != nullptr) {
            wl_subcompositor_destroy(Subcompositor);
            Subcompositor = nullptr;
        }
        if (Registry != nullptr) {
            wl_registry_destroy(Registry);
            Registry = nullptr;
        }
        Position = {};
        LogicalSize = {};
        Mapped = false;
    }

    [[nodiscard]] bool has_viewport() const { return Viewport != nullptr; }

    bool set_geometry(const QPoint& position, const QSize& pixel_size, const QSize& logical_size) {
        // 刻意绕过 vtkWaylandHardwareWindow::SetSize——其按基类自有 surface
        // 语义实现；本类以自管 wl_subsurface 承载几何，仅需基类尺寸簿记。
        // NOLINTNEXTLINE(bugprone-parent-virtual-call)
        vtkWindow::SetSize(pixel_size.width(), pixel_size.height());
        if (Subsurface == nullptr || Surface == nullptr) {
            return false;
        }
        // Vulkan 缓冲按实际 DPR 分配，viewporter 把它映射回 Qt 的逻辑尺寸。
        if (Viewport != nullptr && LogicalSize != logical_size) {
            wp_viewport_set_destination(Viewport, logical_size.width(), logical_size.height());
            LogicalSize = logical_size;
            wl_surface_commit(Surface);
        }
        if (Position == position) {
            return false;
        }
        wl_subsurface_set_position(Subsurface, position.x(), position.y());
        Position = position;
        return true;
    }

  protected:
    PantaWaylandHardwareWindow() = default;
    ~PantaWaylandHardwareWindow() override { Destroy(); }

  private:
    static void registry_global(void* data, wl_registry* registry, uint32_t name,
                                const char* interface, uint32_t version) {
        auto* self = static_cast<PantaWaylandHardwareWindow*>(data);
        if (self->Subcompositor == nullptr &&
            std::strcmp(interface, wl_subcompositor_interface.name) == 0) {
            self->Subcompositor = static_cast<wl_subcompositor*>(wl_registry_bind(
                registry, name, &wl_subcompositor_interface, std::min(version, 1u)));
        } else if (self->Viewporter == nullptr &&
                   std::strcmp(interface, wp_viewporter_interface.name) == 0) {
            self->Viewporter = static_cast<wp_viewporter*>(
                wl_registry_bind(registry, name, &wp_viewporter_interface, 1u));
        }
    }

    static void registry_global_remove(void*, wl_registry*, uint32_t) {}

    inline static const wl_registry_listener registry_listener = {
        &PantaWaylandHardwareWindow::registry_global,
        &PantaWaylandHardwareWindow::registry_global_remove,
    };

    wl_compositor* QtCompositor = nullptr;
    wl_surface* ParentSurface = nullptr;
    wl_subcompositor* Subcompositor = nullptr;
    wl_subsurface* Subsurface = nullptr;
    wp_viewporter* Viewporter = nullptr;
    wp_viewport* Viewport = nullptr;
    QPoint Position;
    QSize LogicalSize;
};

vtkStandardNewMacro(PantaWaylandHardwareWindow);

} // namespace

namespace panta::visualization {

NativeHardwareWindow create_native_hardware_window(QQuickWindow* window) {
    // nativeInterface<T>() 的兼容约束按接收者静态类型解析：QCoreApplication*
    // 不满足 QWaylandApplication 的要求，必须落在 QGuiApplication 上。
    auto* application = static_cast<QGuiApplication*>(QGuiApplication::instance());
    auto* wayland = application != nullptr
                        ? application->nativeInterface<QNativeInterface::QWaylandApplication>()
                        : nullptr;
    // winId() 在 Wayland 上承载 wl_surface 指针；Qt 未提供类型化入口，整型
    // 中转是平台句柄契约而非值语义转换。
    const auto parent_handle = window != nullptr ? window->winId() : quintptr{0};
    // NOLINTNEXTLINE(performance-no-int-to-ptr)
    auto* parent_surface = reinterpret_cast<wl_surface*>(parent_handle);
    auto* hardware = PantaWaylandHardwareWindow::New();
    hardware->set_qt_surface(wayland != nullptr ? wayland->display() : nullptr,
                             wayland != nullptr ? wayland->compositor() : nullptr, parent_surface);
    return NativeHardwareWindow{hardware};
}

bool attach_native_surface(QQuickWindow*, QQuickItem*, vtkHardwareWindow* hardware,
                           NativeSurface& surface) {
    auto* wayland = PantaWaylandHardwareWindow::SafeDownCast(hardware);
    surface.view = wayland != nullptr ? wayland->GetWindowId() : nullptr;
    surface.host = wayland != nullptr ? wayland->GetDisplayId() : nullptr;
    // 缺少 viewporter 时直接渲染逻辑尺寸，避免分数 DPR 违反 buffer scale 的整除约束。
    surface.logical_size_buffer = wayland != nullptr && !wayland->has_viewport();
    return surface.view != nullptr && surface.host != nullptr;
}

void sync_native_surface(QQuickWindow* window, QQuickItem* item, vtkHardwareWindow* hardware,
                         NativeSurface& surface) {
    auto* wayland = PantaWaylandHardwareWindow::SafeDownCast(hardware);
    if (wayland == nullptr || window == nullptr || item == nullptr) {
        return;
    }
    const QPointF position = item->mapToScene(QPointF(0, 0));
    const QMargins frame = window->frameMargins();
    const qreal scale = surface.render_scale(window->devicePixelRatio());
    const bool moved = wayland->set_geometry(
        QPoint(qRound(position.x()) + frame.left(), qRound(position.y()) + frame.top()),
        QSize(qMax(1, qRound(item->width() * scale)), qMax(1, qRound(item->height() * scale))),
        QSize(qMax(1, qRound(item->width())), qMax(1, qRound(item->height()))));
    if (moved) {
        // 子 surface 的位置在宿主 surface 下次提交时生效。
        window->update();
    }
}

void set_native_surface_visible(NativeSurface& surface, bool visible) {
    // 隐藏经 attach(null)+commit 取消映射；重新显示不在此实现——由
    // VtkViewport 在可见分支强制 Render() 重新提交 swapchain buffer 完成
    // 重映射（该耦合需在真实 Wayland 环境持续验证，见任务 007 验证表）。
    auto* view = static_cast<wl_surface*>(surface.view);
    if (view == nullptr || visible) {
        return;
    }
    wl_surface_attach(view, nullptr, 0, 0);
    wl_surface_commit(view);
}
void detach_native_surface(NativeSurface& surface) { surface = {}; }

} // namespace panta::visualization
