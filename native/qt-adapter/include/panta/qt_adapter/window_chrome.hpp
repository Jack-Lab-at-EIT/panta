#pragma once

#include <QWindow>

namespace panta::qt_adapter {

/// 返回标题栏起始侧系统按钮所需的 Qt 逻辑像素，无有效原生窗口时返回零。
[[nodiscard]] qreal leading_system_controls_inset(QWindow* window);

/// 返回标题栏结束侧系统按钮所需的 Qt 逻辑像素，无有效原生窗口时返回零。
[[nodiscard]] qreal trailing_system_controls_inset(QWindow* window);

/// 在窗口线程按宿主偏好执行标题栏双击动作；空窗口无操作。
void perform_titlebar_double_click_action(QWindow* window);

} // namespace panta::qt_adapter
