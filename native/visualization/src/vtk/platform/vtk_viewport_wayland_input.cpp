/// Wayland 视口从 Qt Quick 接收指针事件并转交 VTK 通用交互器。
#include "vtk/viewport/vtk_viewport.hpp"
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QSize>
#include <QWheelEvent>
#include <QtCore/qnamespace.h>
#include <QtGlobal>
#include <QtMath>
#include <vtkCommand.h>
#include <vtkRenderWindowInteractor.h>

namespace panta::visualization {

namespace {
constexpr int kWheelDeltaPerStep = 120;
constexpr int kMaxWheelStepsPerEvent = 8;
} // namespace

bool VtkViewport::forward_pointer_event(const QPointF& local_position,
                                        Qt::KeyboardModifiers modifiers, unsigned long event_id) {
    auto* interactor = pointer_interactor();
    const QSize pixels = applied_pixel_size();
    if (interactor == nullptr || pixels.isEmpty() || width() <= 0 || height() <= 0) {
        return false;
    }
    // Qt 位置以逻辑像素从上向下计数，VTK 以实际缓冲区像素从下向上计数。
    const int x = qFloor(local_position.x() * pixels.width() / width());
    const int y = qFloor(local_position.y() * pixels.height() / height());
    interactor->SetEventPosition(x, pixels.height() - 1 - y);
    interactor->SetControlKey(modifiers.testFlag(Qt::ControlModifier));
    interactor->SetShiftKey(modifiers.testFlag(Qt::ShiftModifier));
    interactor->SetAltKey(modifiers.testFlag(Qt::AltModifier));
    interactor->InvokeEvent(event_id);
    return true;
}

void VtkViewport::mousePressEvent(QMouseEvent* event) {
    const auto button = event->button();
    event->setAccepted((button == Qt::LeftButton || button == Qt::RightButton) &&
                       forward_pointer_event(event->position(), event->modifiers(),
                                             button == Qt::LeftButton
                                                 ? vtkCommand::LeftButtonPressEvent
                                                 : vtkCommand::RightButtonPressEvent));
}

void VtkViewport::mouseMoveEvent(QMouseEvent* event) {
    event->setAccepted(
        forward_pointer_event(event->position(), event->modifiers(), vtkCommand::MouseMoveEvent));
}

void VtkViewport::mouseReleaseEvent(QMouseEvent* event) {
    const auto button = event->button();
    event->setAccepted((button == Qt::LeftButton || button == Qt::RightButton) &&
                       forward_pointer_event(event->position(), event->modifiers(),
                                             button == Qt::LeftButton
                                                 ? vtkCommand::LeftButtonReleaseEvent
                                                 : vtkCommand::RightButtonReleaseEvent));
}

void VtkViewport::mouseUngrabEvent() { clear_pointer_gesture(); }

void VtkViewport::wheelEvent(QWheelEvent* event) {
    if (event->phase() == Qt::ScrollBegin || event->phase() == Qt::ScrollEnd) {
        wayland_wheel_remainder_ = 0;
    }
    const int vertical_delta = event->angleDelta().y();
    if (vertical_delta == 0 || pointer_interactor() == nullptr || applied_pixel_size().isEmpty()) {
        event->ignore();
        return;
    }
    const int total = wayland_wheel_remainder_ +
                      qBound(-kMaxWheelStepsPerEvent * kWheelDeltaPerStep, vertical_delta,
                             kMaxWheelStepsPerEvent * kWheelDeltaPerStep);
    const int steps = total / kWheelDeltaPerStep;
    wayland_wheel_remainder_ = total % kWheelDeltaPerStep;
    const auto event_id =
        steps > 0 ? vtkCommand::MouseWheelForwardEvent : vtkCommand::MouseWheelBackwardEvent;
    for (int i = 0; i < qAbs(steps); ++i) {
        forward_pointer_event(event->position(), event->modifiers(), event_id);
    }
    event->accept();
}

} // namespace panta::visualization
