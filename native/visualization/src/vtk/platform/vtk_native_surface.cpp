/// 将 VTK 子 HWND 接入 Qt Quick 的 Windows 窗口。
#include "vtk_native_surface.hpp"

#include <QPointF>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtGlobal>
#include <vtkHardwareWindow.h>

#if defined(Q_OS_WIN)
#include <vtkWin32HardwareWindow.h>
// windef/winuser 是 HWND、SetWindowPos 等符号的 granular provider；伞头
// windows.h 不能删除：它按 winnt → winbase → winuser 次序装配的宏与类型
// 前提无法被拆分头重提供，单独删除后 granular 头直接编译失败（PSLIST_
// HEADER 等）。保留伞头是登记例外，见 standards/comments.md。
#include <windef.h>
#include <windows.h> // NOLINT(misc-include-cleaner)
#include <winuser.h>
#endif

namespace panta::visualization {

#if defined(Q_OS_WIN)

namespace {

// Qt winId() 以 quintptr 承载原生 HWND，VTK SetParentId 以 void* 消费；
// 两侧 API 均无类型化通道，句柄回传转换集中在此豁免性能检查。
void* qt_native_handle_to_void(quintptr handle) {
    // NOLINTNEXTLINE(performance-no-int-to-ptr)
    return reinterpret_cast<void*>(handle);
}

} // namespace

NativeHardwareWindow create_native_hardware_window(QQuickWindow* window) {
    const auto parent_handle = window != nullptr ? window->winId() : quintptr{0};
    auto* hardware = vtkWin32HardwareWindow::New();
    hardware->SetParentId(qt_native_handle_to_void(parent_handle));
    return NativeHardwareWindow{hardware};
}

bool attach_native_surface(QQuickWindow*, QQuickItem*, vtkHardwareWindow* hardware,
                           NativeSurface& surface) {
    surface.view = hardware != nullptr ? hardware->GetGenericWindowId() : nullptr;
    return surface.view != nullptr;
}

void sync_native_surface(QQuickWindow*, QQuickItem* item, vtkHardwareWindow* hardware,
                         NativeSurface& surface) {
    auto* child = static_cast<HWND>(surface.view);
    if (child == nullptr || item == nullptr || hardware == nullptr || item->window() == nullptr) {
        return;
    }
    const QPointF position = item->mapToScene(QPointF(0, 0));
    const qreal scale = item->window()->devicePixelRatio();
    const int width = qMax(1, qRound(item->width() * scale));
    const int height = qMax(1, qRound(item->height() * scale));
    hardware->SetSize(width, height);
    SetWindowPos(child, HWND_TOP, qRound(position.x() * scale), qRound(position.y() * scale), width,
                 height, SWP_NOACTIVATE | SWP_NOOWNERZORDER);
}

void set_native_surface_visible(NativeSurface& surface, bool visible) {
    if (auto* child = static_cast<HWND>(surface.view); child != nullptr) {
        ShowWindow(child, visible ? SW_SHOW : SW_HIDE);
    }
}

void detach_native_surface(NativeSurface& surface) {
    if (auto* child = static_cast<HWND>(surface.view); child != nullptr) {
        ShowWindow(child, SW_HIDE);
    }
    surface = {};
}

#else

NativeHardwareWindow create_native_hardware_window(QQuickWindow*) { return NativeHardwareWindow{}; }

bool attach_native_surface(QQuickWindow*, QQuickItem*, vtkHardwareWindow*, NativeSurface&) {
    return false;
}
void sync_native_surface(QQuickWindow*, QQuickItem*, vtkHardwareWindow*, NativeSurface&) {}
void set_native_surface_visible(NativeSurface&, bool) {}
void detach_native_surface(NativeSurface& surface) { surface = {}; }

#endif

} // namespace panta::visualization
