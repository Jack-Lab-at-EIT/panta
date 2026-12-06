#include "gate_overlay.hpp"

#include <cmath>
#include <cstddef>
#include <numbers>
#include <optional>
#include <panta/visualization/render_scene.hpp>
#include <vector>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkCellPicker.h>
#include <vtkMapper.h>
#include <vtkNew.h>
#include <vtkPolyDataMapper.h>
#include <vtkProperty.h>
#include <vtkRenderWindow.h>
#include <vtkRenderer.h>
#include <vtkSphereSource.h>

namespace panta::visualization {
namespace {

constexpr double kGateMarkerRadiusLogicalPixels = 5.0;

vtkSmartPointer<vtkActor> make_gate_actor(const GateMarker& gate) {
    vtkNew<vtkSphereSource> point;
    point->SetRadius(1.0);
    point->SetThetaResolution(16);
    point->SetPhiResolution(12);
    vtkNew<vtkPolyDataMapper> mapper;
    mapper->SetInputConnection(point->GetOutputPort());

    auto actor = vtkSmartPointer<vtkActor>::New();
    actor->SetMapper(mapper);
    actor->SetPosition(gate.center[0], gate.center[1], gate.center[2]);
    actor->UseBoundsOff();
    actor->GetProperty()->LightingOff();
    if (gate.selected) {
        actor->GetProperty()->SetColor(0.0, 0.49, 0.42);
    } else {
        actor->GetProperty()->SetColor(1.0, 0.66, 0.14);
    }
    return actor;
}

} // namespace

void ViewportGateOverlay::sync(vtkRenderer* renderer, vtkRenderWindow* render_window, bool has_mesh,
                               const std::vector<GateMarker>& markers) {
    if (has_mesh ? markers == applied_markers_ : actors_.empty()) {
        return;
    }
    for (const auto& actor : actors_) {
        if (render_window != nullptr) {
            actor->GetMapper()->ReleaseGraphicsResources(render_window);
        }
        if (renderer != nullptr) {
            renderer->RemoveActor(actor);
        }
    }
    actors_.clear();
    applied_markers_.clear();
    if (has_mesh && renderer != nullptr) {
        applied_markers_ = markers;
        for (const auto& marker : markers) {
            auto actor = make_gate_actor(marker);
            renderer->AddActor(actor);
            actors_.push_back(actor);
        }
    }
}

void ViewportGateOverlay::update_sizes(vtkCamera* camera, double viewport_width,
                                       double viewport_height) const {
    if (actors_.empty() || camera == nullptr) {
        return;
    }
    const auto* eye = camera->GetPosition();
    const auto* direction = camera->GetDirectionOfProjection();
    const auto vertical = !camera->GetUseHorizontalViewAngle();
    const double view_angle_scale = std::tan(camera->GetViewAngle() * std::numbers::pi / 360.0);
    for (const auto& actor : actors_) {
        const auto* center = actor->GetPosition();
        const double depth = (center[0] - eye[0]) * direction[0] +
                             (center[1] - eye[1]) * direction[1] +
                             (center[2] - eye[2]) * direction[2];
        const double world_per_pixel =
            camera->GetParallelProjection()
                ? 2.0 * camera->GetParallelScale() / viewport_height
                : 2.0 * depth * view_angle_scale / (vertical ? viewport_height : viewport_width);
        const bool visible = depth > 0.0 && world_per_pixel > 0.0 && std::isfinite(world_per_pixel);
        actor->SetVisibility(visible);
        if (visible) {
            actor->SetScale(kGateMarkerRadiusLogicalPixels * world_per_pixel);
        }
    }
}

std::optional<GatePickResult>
ViewportGateOverlay::pick_at(int x, int y, vtkRenderer* renderer, vtkActor* primitive_actor,
                             const std::vector<GateMarker>& pending_markers) const {
    if (renderer == nullptr || primitive_actor == nullptr || applied_markers_ != pending_markers) {
        return std::nullopt;
    }
    // 同一条 CPU 拾取射线检测表面和标记，背面的标记由前面的型腔遮挡。
    vtkNew<vtkCellPicker> picker;
    picker->PickFromListOn();
    picker->AddPickList(primitive_actor);
    for (std::size_t index = 0; index < actors_.size(); ++index) {
        if (applied_markers_[index].selectable) {
            picker->AddPickList(actors_[index]);
        }
    }
    if (picker->Pick(x, y, 0.0, renderer) == 0) {
        return std::nullopt;
    }

    auto* hit_actor = picker->GetActor();
    for (std::size_t index = 0; index < actors_.size(); ++index) {
        if (hit_actor == actors_[index].GetPointer()) {
            return GateMarkerHit{applied_markers_[index].index};
        }
    }
    if (hit_actor == primitive_actor) {
        const double* hit = picker->GetPickPosition();
        return GateSurfaceHit{{hit[0], hit[1], hit[2]}};
    }
    return std::nullopt;
}

void ViewportGateOverlay::clear() {
    actors_.clear();
    applied_markers_.clear();
}

} // namespace panta::visualization
