/// 视口内浇口标记（球体 actor）的同步、屏幕恒定尺寸缩放与 CPU 射线拾取。
#pragma once

#include <array>
#include <optional>
#include <panta/visualization/render_scene.hpp>
#include <variant>
#include <vector>
#include <vtkSmartPointer.h>

class vtkActor;
class vtkCamera;
class vtkRenderWindow;
class vtkRenderer;

namespace panta::visualization {

struct GateSurfaceHit {
    std::array<double, 3> position{};
};

struct GateMarkerHit {
    int index = 0;
};

using GatePickResult = std::variant<GateMarkerHit, GateSurfaceHit>;

class ViewportGateOverlay final {
  public:
    void sync(vtkRenderer* renderer, vtkRenderWindow* render_window, bool has_mesh,
              const std::vector<GateMarker>& markers);
    void update_sizes(vtkCamera* camera, double viewport_width, double viewport_height) const;
    [[nodiscard]] std::optional<GatePickResult>
    pick_at(int x, int y, vtkRenderer* renderer, vtkActor* primitive_actor,
            const std::vector<GateMarker>& pending_markers) const;
    void clear();

  private:
    std::vector<GateMarker> applied_markers_;
    std::vector<vtkSmartPointer<vtkActor>> actors_;
};

} // namespace panta::visualization
