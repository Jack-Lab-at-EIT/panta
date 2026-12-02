#include "primitive_scene.hpp"

#include "surface_mesh.hpp"
#include "welcome/welcome_scene.hpp"
#include <QColor>
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <memory>
#include <panta/visualization/result_surface.hpp>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkLookupTable.h>
#include <vtkMapper.h>
#include <vtkNew.h>
#include <vtkPointData.h>
#include <vtkPolyData.h>
#include <vtkPolyDataMapper.h>
#include <vtkPolyDataNormals.h>
#include <vtkProperty.h>
#include <vtkRenderWindow.h>
#include <vtkSmartPointer.h>
#include <vtkType.h>
#include <vtkWebGPURenderer.h>

namespace panta::visualization {
void apply_result_colormap(vtkMapper& mapper, const QString& id, vtkRenderWindow* window) {
    if (window != nullptr) {
        // VTK 9.7 的 WebGPU mapper 在 LUT 布局不变时可能沿用上一帧的纹理绑定。
        // 让下一帧重建图形资源，保留 mapper 的 CPU 几何、标量和相机。
        mapper.ReleaseGraphicsResources(window);
    }
    const auto stops = result_colormap(id);
    if (stops.empty()) {
        mapper.ScalarVisibilityOff();
        return;
    }
    vtkNew<vtkLookupTable> colors;
    colors->SetNanColor(0.75, 0.76, 0.77, 1.0);
    // 每两个样点间插入 16 个等长区间，查找表保留全部原始样点。
    constexpr std::size_t intervals = 16;
    const auto last = (stops.size() - 1) * intervals;
    colors->SetNumberOfTableValues(static_cast<vtkIdType>(last) + 1);
    colors->Build();
    for (std::size_t index = 0; index <= last; ++index) {
        const auto segment = index / intervals;
        const auto from = QColor::fromRgb(stops[segment]);
        const auto to = QColor::fromRgb(stops[std::min(segment + 1, stops.size() - 1)]);
        const float ratio = static_cast<float>(index % intervals) / intervals;
        colors->SetTableValue(static_cast<vtkIdType>(index),
                              std::lerp(from.redF(), to.redF(), ratio),
                              std::lerp(from.greenF(), to.greenF(), ratio),
                              std::lerp(from.blueF(), to.blueF(), ratio));
    }
    colors->BuildSpecialColors();
    mapper.SetLookupTable(colors);
    mapper.ScalarVisibilityOn();
}

// 按视口宽高比和调用者边距适配透视相机，窄窗口也能容纳完整几何。
void configure_default_camera(vtkWebGPURenderer* renderer, vtkActor* actor, double aspect,
                              double fit_margin) {
    if (actor->GetMapper() == nullptr) {
        return;
    }
    double bounds[6];
    actor->GetBounds(bounds);
    constexpr double view_angle = 30.0;
    constexpr double half_angle_radians = 0.2617993877991494;
    const double half_width = (bounds[1] - bounds[0]) / 2;
    const double half_height = (bounds[3] - bounds[2]) / 2;
    const double half_depth = (bounds[5] - bounds[4]) / 2;
    const double distance =
        fit_margin * std::max(half_height, half_width / aspect) / std::tan(half_angle_radians) +
        half_depth;
    vtkCamera* camera = renderer->GetActiveCamera();
    const double* center = actor->GetCenter();
    camera->SetPosition(center[0], center[1], center[2] + distance);
    camera->SetFocalPoint(center);
    camera->SetViewUp(0, 1, 0);
    camera->SetViewAngle(view_angle);
    renderer->ResetCameraClippingRange();
}

void replace_primitive_geometry(vtkActor* actor, vtkRenderWindow* window,
                                const std::shared_ptr<const SurfaceMeshSnapshot>& mesh,
                                bool show_welcome, const QString& result_colormap_id) {
    auto* previous_mapper = actor->GetMapper();
    if (previous_mapper != nullptr && window != nullptr) {
        // 页签切换会替换整条 mapper 管线；先显式释放旧窗口的图形资源，
        // 不依赖 mapper 析构来回收 WebGPU buffers。
        previous_mapper->ReleaseGraphicsResources(window);
    }
    if (!mesh && !show_welcome) {
        actor->SetMapper(nullptr);
        return;
    }

    const bool imported_mesh = mesh != nullptr;
    const auto geometry = imported_mesh ? make_surface_poly_data(*mesh) : create_welcome_wordmark();
    vtkNew<vtkPolyDataMapper> mapper;
    if (imported_mesh) {
        mapper->SetInputData(geometry);
        if (geometry->GetPointData()->GetScalars() == nullptr) {
            mapper->ScalarVisibilityOff();
        } else {
            apply_result_colormap(*mapper, result_colormap_id, nullptr);
            mapper->SetScalarModeToUsePointData();
            mapper->InterpolateScalarsBeforeMappingOn();
            mapper->SetScalarRange(mesh->scalar_range.data());
        }
    } else {
        vtkNew<vtkPolyDataNormals> normals;
        normals->SetInputData(geometry);
        normals->SetFeatureAngle(45.0);
        normals->ConsistencyOn();
        normals->SplittingOn();
        mapper->SetInputConnection(normals->GetOutputPort());
        mapper->SetColorModeToDirectScalars();
        mapper->SetScalarModeToUsePointData();
    }
    actor->SetMapper(mapper);
    if (imported_mesh) {
        actor->SetOrientation(0.0, 0.0, 0.0);
    } else {
        actor->SetOrientation(16.0, -18.0, -4.0);
    }
    auto* material = actor->GetProperty();
    material->SetEdgeVisibility(imported_mesh && mesh->draw_edges);
    material->SetInterpolationToPhong();
    material->SetAmbient(0.22);
    material->SetDiffuse(0.78);
    material->SetSpecular(0.28);
    material->SetSpecularPower(28.0);
    if (imported_mesh) {
        style_surface_material(*actor, false);
    }
}

void style_surface_material(vtkActor& actor, bool neutral) {
    if (neutral) {
        actor.GetProperty()->SetColor(0.75, 0.76, 0.77);
        actor.GetProperty()->SetEdgeColor(0.31, 0.33, 0.35);
    } else {
        actor.GetProperty()->SetColor(0.72, 0.82, 0.94);
        actor.GetProperty()->SetEdgeColor(0.16, 0.27, 0.40);
    }
}

} // namespace panta::visualization
