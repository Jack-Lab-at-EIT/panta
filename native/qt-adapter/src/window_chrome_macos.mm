#include "panta/qt_adapter/window_chrome.hpp"
#import <AppKit/AppKit.h>
#include <QGuiApplication>
#include <algorithm>

namespace panta::qt_adapter {

namespace {

NSView* view_from_qt_window(QWindow* window) {
    // Cocoa 的 WId 编码 NSView*。ARC 禁止直接从整数转换，故通过 void* 借用 Qt 的视图。
    // NOLINTNEXTLINE(performance-no-int-to-ptr)
    auto* handle = reinterpret_cast<void*>(window->winId());
    return (__bridge NSView*)handle;
}

} // namespace

void perform_titlebar_double_click_action(QWindow* window) {
    if (window == nullptr || QGuiApplication::platformName() != QStringLiteral("cocoa") ||
        window->handle() == nullptr) {
        return;
    }

    NSView* view = view_from_qt_window(window);
    NSWindow* native_window = view.window;
    NSButton* zoom_button = [native_window standardWindowButton:NSWindowZoomButton];
    if (native_window == nil || zoom_button == nil || ![zoom_button isEnabled]) {
        return;
    }

    NSString* action =
        [[NSUserDefaults standardUserDefaults] stringForKey:@"AppleActionOnDoubleClick"];
    if ([action isEqualToString:@"Minimize"]) {
        [native_window performMiniaturize:zoom_button];
    } else if ([action isEqualToString:@"Fill"]) {
        if (window->windowStates().testFlag(Qt::WindowMaximized)) {
            window->showNormal();
        } else {
            window->showMaximized();
        }
    } else if (action == nil || [action isEqualToString:@"Maximize"] ||
               [action isEqualToString:@"Zoom"]) {
        [native_window performZoom:zoom_button];
    }
}

qreal leading_system_controls_inset(QWindow* window) {
    if (window == nullptr || QGuiApplication::platformName() != QStringLiteral("cocoa") ||
        !window->isExposed() || window->handle() == nullptr) {
        return 0;
    }

    // macOS 的 QWindow 原生句柄是其 NSView；从实际标准标题栏按钮位置计算避让，
    // 不把 safeAreaInsets 或平台固定像素当作交通灯宽度。
    NSView* view = view_from_qt_window(window);
    NSWindow* native_window = view.window;
    NSView* content_view = native_window.contentView;
    if (native_window == nil || content_view == nil) {
        return 0;
    }

    qreal left_edge = 0;
    qreal right_edge = 0;
    bool has_button = false;
    for (const NSWindowButton button_type :
         {NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton}) {
        NSButton* button = [native_window standardWindowButton:button_type];
        if (button == nil || button.superview == nil) {
            continue;
        }
        const NSRect frame = [button.superview convertRect:button.frame toView:content_view];
        const qreal button_left = static_cast<qreal>(NSMinX(frame));
        right_edge = std::max(right_edge, static_cast<qreal>(NSMaxX(frame)));
        left_edge = has_button ? std::min(left_edge, button_left) : button_left;
        has_button = true;
    }
    // 左侧窗口边缘到按钮组的间距也留在按钮组右侧，保证两侧留白对称。
    return has_button ? right_edge + left_edge : 0;
}

} // namespace panta::qt_adapter
