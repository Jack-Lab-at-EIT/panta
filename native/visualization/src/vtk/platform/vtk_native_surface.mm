/// macOS Cocoa/Metal surface 桥接。VTK 持有 Cocoa hardware view 及其
/// CAMetalLayer；本文件只把该视图重新挂入 Qt Quick 的原生宿主视图。
#include "vtk_native_surface.hpp"

#import <Cocoa/Cocoa.h>
#include <QPointF>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtGlobal>
#include <vtkCocoaHardwareView.h>
#include <vtkCocoaHardwareWindow.h>
#include <vtkHardwareWindow.h>

namespace panta::visualization {
namespace {

NSView* qt_native_view(QQuickWindow* window) {
    if (window == nullptr) {
        return nullptr;
    }
    // Cocoa 的 WId 编码 NSView*；这里只恢复 Qt 的句柄，不计算数值地址。
    return reinterpret_cast<NSView*>(window->winId()); // NOLINT(performance-no-int-to-ptr)
}

} // namespace

NativeHardwareWindow create_native_hardware_window(QQuickWindow*) {
    return NativeHardwareWindow{vtkCocoaHardwareWindow::New()};
}

bool attach_native_surface(QQuickWindow* window, QQuickItem*, vtkHardwareWindow* hardware,
                           NativeSurface& surface) {
    auto* cocoa = vtkCocoaHardwareWindow::SafeDownCast(hardware);
    NSView* host = qt_native_view(window);
    NSView* view = cocoa != nullptr ? cocoa->GetViewId() : nullptr;
    if (cocoa == nullptr || host == nullptr || view == nullptr ||
        cocoa->GetMetalLayer() == nullptr) {
        return false;
    }

    [view removeFromSuperview];
    [view setHidden:NO];
    [view setWantsLayer:YES];
    [view setAutoresizingMask:NSViewNotSizable];
    [host addSubview:view positioned:NSWindowAbove relativeTo:nil];
    surface.host = host;
    surface.view = view;
    return true;
}

void sync_native_surface(QQuickWindow* window, QQuickItem* item, vtkHardwareWindow* hardware,
                         NativeSurface& surface) {
    auto* host = static_cast<NSView*>(surface.host);
    auto* view = static_cast<NSView*>(surface.view);
    auto* cocoa = vtkCocoaHardwareWindow::SafeDownCast(hardware);
    if (host == nullptr || view == nullptr || cocoa == nullptr || window == nullptr ||
        item == nullptr) {
        return;
    }

    // Qt 的逻辑坐标包含自己的缩放因子。经共同的 backing 像素换算到 Cocoa 点，
    // 使原生子视图、framebuffer 和鼠标事件使用同一块区域。
    const qreal scale = window->devicePixelRatio();
    const QPointF pixel_position = item->mapToScene(QPointF(0, 0)) * scale;
    const int pixel_width = qMax(1, qRound(item->width() * scale));
    const int pixel_height = qMax(1, qRound(item->height() * scale));
    const NSSize offset =
        [host convertSizeFromBacking:NSMakeSize(pixel_position.x(), pixel_position.y())];
    const NSSize size = [host convertSizeFromBacking:NSMakeSize(pixel_width, pixel_height)];
    const NSRect bounds = [host bounds];
    const CGFloat x = NSMinX(bounds) + offset.width;
    const CGFloat y = [host isFlipped] ? NSMinY(bounds) + offset.height
                                       : NSMaxY(bounds) - offset.height - size.height;

    // VTK 的 SetSize 接收 backing 像素，也可能改变 NSView frame。最后设置宿主坐标。
    cocoa->SetSize(pixel_width, pixel_height);
    [view setFrame:NSMakeRect(x, y, size.width, size.height)];
}

void set_native_surface_visible(NativeSurface& surface, bool visible) {
    if (auto* view = static_cast<NSView*>(surface.view); view != nullptr) {
        [view setHidden:visible ? NO : YES];
    }
}

void detach_native_surface(NativeSurface& surface) {
    if (auto* view = static_cast<vtkCocoaHardwareView*>(surface.view); view != nullptr) {
        // AppKit 的已排队事件可能继续持有 view；先断开反向指针，再销毁 hardware window。
        [view setHardwareWindow:nullptr];
        [view setHidden:YES];
        [view removeFromSuperview];
    }
    surface = {};
}

} // namespace panta::visualization
