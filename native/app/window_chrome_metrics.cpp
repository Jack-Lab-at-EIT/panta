#include "window_chrome_metrics.hpp"

#include <QEvent>
#include <QObject>
#include <QQuickWindow>
#include <QWindow>
#include <QtCore/qtmetamacros.h>
#include <panta/qt_adapter/window_chrome.hpp>

namespace panta {

WindowChromeMetrics::WindowChromeMetrics(QObject* parent) : QObject(parent) {}

void WindowChromeMetrics::observeWindow(QQuickWindow* window) {
    if (window_ == window) {
        return;
    }
    if (window_ != nullptr) {
        window_->removeEventFilter(this);
    }
    for (const auto& connection : windowConnections_) {
        QObject::disconnect(connection);
    }
    windowConnections_.clear();
    window_ = window;
    if (window != nullptr) {
        window->installEventFilter(this);
        const auto notify = [this] {
            emit leadingSystemControlsInsetChanged();
            emit trailingSystemControlsInsetChanged();
        };
        windowConnections_.append(connect(window, &QWindow::visibilityChanged, this, notify));
        windowConnections_.append(connect(window, &QWindow::windowStateChanged, this, notify));
        windowConnections_.append(connect(window, &QWindow::screenChanged, this, notify));
        windowConnections_.append(connect(window, &QObject::destroyed, this, [this] {
            window_ = nullptr;
            emit leadingSystemControlsInsetChanged();
            emit trailingSystemControlsInsetChanged();
        }));
    }
    emit leadingSystemControlsInsetChanged();
    emit trailingSystemControlsInsetChanged();
}

void WindowChromeMetrics::performTitlebarDoubleClickAction() {
    qt_adapter::perform_titlebar_double_click_action(window_.data());
}

bool WindowChromeMetrics::eventFilter(QObject* watched, QEvent* event) {
    if (watched == window_ &&
        (event->type() == QEvent::Expose || event->type() == QEvent::DevicePixelRatioChange ||
         event->type() == QEvent::ScreenChangeInternal)) {
        emit leadingSystemControlsInsetChanged();
        emit trailingSystemControlsInsetChanged();
    }
    return QObject::eventFilter(watched, event);
}

auto WindowChromeMetrics::leadingSystemControlsInset() const -> qreal {
    return qt_adapter::leading_system_controls_inset(window_.data());
}

auto WindowChromeMetrics::trailingSystemControlsInset() const -> qreal {
    return qt_adapter::trailing_system_controls_inset(window_.data());
}

} // namespace panta
