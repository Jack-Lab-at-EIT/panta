/// 原生视口内悬浮的相机按钮。布局和命中共用 framebuffer 坐标。
#pragma once

#include <QRect>
#include <QSize>
#include <array>
#include <cstdint>
#include <optional>
#include <vtkSmartPointer.h>

class vtkActor;
class vtkRenderWindow;
class vtkRenderer;

namespace panta::visualization {

enum class NavigationButton : std::uint8_t { ResetView, Perspective, Orthographic };

class ViewportNavigationOverlay final {
  public:
    void attach(vtkRenderWindow* window);
    void detach(vtkRenderWindow* window);
    void update(QSize pixel_size, double pixel_ratio, bool show, bool perspective);
    [[nodiscard]] std::optional<NavigationButton> button_at(int x, int y) const;

  private:
    vtkSmartPointer<vtkRenderer> renderer_;
    std::array<vtkSmartPointer<vtkActor>, 3> faces_;
    std::array<vtkSmartPointer<vtkActor>, 3> borders_;
    vtkSmartPointer<vtkActor> selected_face_;
    vtkSmartPointer<vtkActor> selected_border_;
    QRect pixel_bounds_;
};

} // namespace panta::visualization
