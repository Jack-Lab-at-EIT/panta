#include "panta/qt_adapter/window_chrome.hpp"

#include <QWindow>
#include <QtCore/qtpreprocessorsupport.h>
#ifndef Q_OS_MACOS
#include <QtCore/qnamespace.h>
#endif
#ifdef Q_OS_WIN
#include <QtCore/qt_windows.h>
#endif

namespace panta::qt_adapter {

#ifndef Q_OS_MACOS
qreal leading_system_controls_inset(QWindow* window) {
    Q_UNUSED(window);
    return 0;
}
#endif

qreal trailing_system_controls_inset(QWindow* window) {
#ifdef Q_OS_WIN
    if (window == nullptr || !window->isExposed() || window->handle() == nullptr) {
        return 0;
    }

    const HWND handle = reinterpret_cast<HWND>(window->winId());
    const UINT dpi = GetDpiForWindow(handle);
    if (dpi == 0) {
        return 0;
    }

    // Qt 6.11.2 按 (缩放边框 + 标题栏高度) × 1.5 计算每个按钮的绘制和命中宽度。
    // 这里用 Windows 当前 DPI 的系统指标复用同一几何，避免 SafeArea.right 为零或
    // 另行维护固定像素；Qt 升级时需复核该平台实现是否改变。
    const int title_bar_height = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) +
                                 GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) +
                                 GetSystemMetricsForDpi(SM_CYCAPTION, dpi);
    const int button_width = static_cast<int>(title_bar_height * 1.5);
    return button_width > 0 ? 3.0 * button_width / window->devicePixelRatio() : 0;
#else
    Q_UNUSED(window);
    return 0;
#endif
}

#ifndef Q_OS_MACOS
void perform_titlebar_double_click_action(QWindow* window) {
    if (window == nullptr) {
        return;
    }
    if (window->windowStates().testFlag(Qt::WindowMaximized)) {
        window->showNormal();
    } else {
        window->showMaximized();
    }
}
#endif

} // namespace panta::qt_adapter
