#include "primitive_scene.hpp"

#include "surface_mesh.hpp"
#include "vtk/welcome/welcome_scene.hpp"
#include <QColor>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <panta/visualization/result_colormap.hpp>
#include <span>
#include <vector>
#include <vtkActor.h>
#include <vtkCamera.h>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkLookupTable.h>
#include <vtkMapper.h>
#include <vtkMath.h>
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
namespace {

bool configure_surface_scalars(vtkPolyDataMapper& mapper, vtkPolyData& data,
                               const SurfaceMeshSnapshot& mesh) {
    if (data.GetCellData()->GetScalars() != nullptr) {
        mapper.SetScalarModeToUseCellData();
        mapper.InterpolateScalarsBeforeMappingOff();
    } else if (data.GetPointData()->GetScalars() != nullptr) {
        mapper.SetScalarModeToUsePointData();
        mapper.InterpolateScalarsBeforeMappingOn();
    } else {
        mapper.ScalarVisibilityOff();
        return false;
    }
    mapper.SetScalarRange(mesh.scalar_range.data());
    return true;
}

} // namespace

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

bool update_primitive_scalars(vtkMapper& mapper, const SurfaceMeshSnapshot& mesh,
                              const QString& colormap_id) {
    auto* poly_mapper = vtkPolyDataMapper::SafeDownCast(&mapper);
    auto* data = poly_mapper ? poly_mapper->GetInput() : nullptr;
    if (data == nullptr) {
        return false;
    }
    update_surface_scalars(*data, mesh);
    poly_mapper->SetScalarVisibility(configure_surface_scalars(*poly_mapper, *data, mesh) &&
                                     !result_colormap(colormap_id).empty());
    return true;
}

vtkSmartPointer<vtkPolyData> filter_surface_layers(vtkPolyData& base,
                                                   const SurfaceMeshSnapshot& mesh,
                                                   std::span<const std::size_t> hidden_layers) {
    const vtkIdType triangle_count = base.GetNumberOfPolys();
    if (triangle_count <= 0 || mesh.layers.empty() || hidden_layers.empty() || mesh.has_scalars())
        return vtkSmartPointer<vtkPolyData>(&base);

    enum class LayerMembership : std::uint8_t { Unassigned, Hidden, Visible };
    std::vector<LayerMembership> membership(static_cast<std::size_t>(triangle_count));
    for (std::size_t layer_index = 0; layer_index < mesh.layers.size(); ++layer_index) {
        const bool layer_visible =
            std::ranges::find(hidden_layers, layer_index) == hidden_layers.end();
        for (const auto& range : mesh.layers[layer_index].ranges) {
            if (range.begin >= range.end ||
                range.begin >= static_cast<std::uint64_t>(triangle_count))
                continue;
            const auto end = std::min(range.end, static_cast<std::uint64_t>(triangle_count));
            for (auto triangle = range.begin; triangle < end; ++triangle) {
                auto& state = membership[static_cast<std::size_t>(triangle)];
                if (layer_visible)
                    state = LayerMembership::Visible;
                else if (state == LayerMembership::Unassigned)
                    state = LayerMembership::Hidden;
            }
        }
    }

    auto filtered = vtkSmartPointer<vtkPolyData>::New();
    filtered->ShallowCopy(&base);
    filtered->GetCellData()->Initialize();
    filtered->GetCellData()->CopyAllocate(base.GetCellData(), triangle_count);
    vtkNew<vtkCellArray> cells;
    cells->AllocateEstimate(triangle_count, 3);
    auto* source_cells = base.GetPolys();
    vtkIdType output_index = 0;
    vtkIdType cell_size = 0;
    const vtkIdType* points = nullptr;
    for (vtkIdType triangle = 0; triangle < triangle_count; ++triangle) {
        if (membership[static_cast<std::size_t>(triangle)] == LayerMembership::Hidden)
            continue;
        source_cells->GetCellAtId(triangle, cell_size, points);
        cells->InsertNextCell(cell_size, points);
        filtered->GetCellData()->CopyData(base.GetCellData(), triangle, output_index++);
    }
    filtered->SetPolys(cells);
    return filtered;
}

void fit_primitive_camera(vtkWebGPURenderer* renderer, vtkActor* actor, double aspect,
                          double fit_margin, bool reset_orientation) {
    if (actor->GetMapper() == nullptr) {
        return;
    }
    double bounds[6];
    actor->GetBounds(bounds);
    const std::array extents = {(bounds[1] - bounds[0]) / 2.0, (bounds[3] - bounds[2]) / 2.0,
                                (bounds[5] - bounds[4]) / 2.0};
    if (std::ranges::any_of(extents,
                            [](double extent) { return !std::isfinite(extent) || extent < 0.0; })) {
        return;
    }

    vtkCamera* camera = renderer->GetActiveCamera();
    std::array<double, 3> backward{0.0, 0.0, 1.0};
    std::array<double, 3> up{0.0, 1.0, 0.0};
    if (!reset_orientation) {
        camera->GetViewPlaneNormal(backward.data());
        camera->GetViewUp(up.data());
    }
    std::array<double, 3> right{};
    vtkMath::Cross(up.data(), backward.data(), right.data());
    vtkMath::Normalize(right.data());
    vtkMath::Cross(backward.data(), right.data(), up.data());
    const auto half_extent_along = [&extents](const std::array<double, 3>& axis) {
        return extents[0] * std::abs(axis[0]) + extents[1] * std::abs(axis[1]) +
               extents[2] * std::abs(axis[2]);
    };
    constexpr double view_angle = 30.0;
    const double box_radius = std::hypot(extents[0], extents[1], extents[2]);
    const double radius = box_radius > 0.0 ? box_radius : 1.0;
    const double half_height =
        std::max(fit_margin * std::max(half_extent_along(up), half_extent_along(right) / aspect),
                 radius * 0.01);
    // 近面也需完整入画，且相机绕焦点旋转时始终留在包围球外。
    const double distance =
        std::max(2.0 * radius, half_extent_along(backward) +
                                   half_height / std::tan(vtkMath::RadiansFromDegrees(15.0)));
    const double* center = actor->GetCenter();
    camera->SetPosition(center[0] + backward[0] * distance, center[1] + backward[1] * distance,
                        center[2] + backward[2] * distance);
    camera->SetFocalPoint(center);
    camera->SetViewUp(up.data());
    camera->SetWindowCenter(0.0, 0.0);
    camera->SetViewAngle(view_angle);
    camera->SetParallelScale(half_height);
    renderer->ResetCameraClippingRange();
}

void replace_primitive_geometry(vtkActor* actor, vtkRenderWindow* window,
                                const std::shared_ptr<const SurfaceMeshSnapshot>& mesh,
                                bool show_welcome, const QString& result_colormap_id,
                                vtkSmartPointer<vtkPolyData>* base_mesh,
                                std::span<const std::size_t> hidden_layers) {
    auto* previous_mapper = actor->GetMapper();
    if (previous_mapper != nullptr && window != nullptr) {
        // 页签切换会替换整条 mapper 管线；先显式释放旧窗口的图形资源，
        // 不依赖 mapper 析构来回收 WebGPU buffers。
        previous_mapper->ReleaseGraphicsResources(window);
    }
    if (!mesh && !show_welcome) {
        if (base_mesh != nullptr)
            *base_mesh = nullptr;
        actor->SetMapper(nullptr);
        return;
    }

    const bool imported_mesh = mesh != nullptr;
    const auto geometry = imported_mesh ? make_surface_poly_data(*mesh) : create_welcome_wordmark();
    if (base_mesh != nullptr)
        *base_mesh = imported_mesh ? geometry : nullptr;
    vtkNew<vtkPolyDataMapper> mapper;
    if (imported_mesh) {
        const auto visible_geometry = filter_surface_layers(*geometry, *mesh, hidden_layers);
        mapper->SetInputData(visible_geometry);
        if (configure_surface_scalars(*mapper, *geometry, *mesh)) {
            apply_result_colormap(*mapper, result_colormap_id, nullptr);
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
