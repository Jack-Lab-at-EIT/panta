#include "surface_mesh.hpp"

#include "mesh_source.hpp"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <numeric>
#include <span>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkDataSetAttributes.h>
#include <vtkDoubleArray.h>
#include <vtkFloatArray.h>
#include <vtkMath.h>
#include <vtkNew.h>
#include <vtkPointData.h>
#include <vtkPoints.h>
#include <vtkPolyData.h>
#include <vtkSmartPointer.h>
#include <vtkType.h>

namespace panta::visualization {

namespace {

template <typename Array>
bool set_triangle_connectivity(vtkCellArray& cells, const SurfaceMeshGeometry* geometry,
                               vtkIdType corner_count) {
    vtkNew<Array> connectivity;
    connectivity->SetNumberOfValues(corner_count);
    if (corner_count > 0) {
        using Id = typename Array::ValueType;
        auto* ids = connectivity->GetPointer(0);
        if (geometry == nullptr) {
            std::iota(ids, ids + corner_count, Id{0});
        } else {
            for (const auto& triangle : geometry->triangles) {
                if (std::ranges::max(triangle) >= geometry->points.size()) {
                    return false;
                }
                ids = std::ranges::transform(triangle, ids, [](std::uint32_t id) {
                          return static_cast<Id>(id);
                      }).out;
            }
        }
    }
    // 固定三个点的单元可用仿射偏移，VTK 无需为每个三角面分配偏移项。
    return cells.SetData(3, connectivity);
}

std::array<float, 3> triangle_normal(std::span<const std::array<double, 3>> points,
                                     std::array<std::size_t, 3> triangle) {
    const auto& a = points[triangle[0]];
    const auto& b = points[triangle[1]];
    const auto& c = points[triangle[2]];
    double ab[3]{b[0] - a[0], b[1] - a[1], b[2] - a[2]};
    double ac[3]{c[0] - a[0], c[1] - a[1], c[2] - a[2]};
    double normal[3]{};
    vtkMath::Cross(ab, ac, normal);
    const double length = std::hypot(normal[0], normal[1], normal[2]);
    if (length <= 0.0 || !std::isfinite(length)) {
        return {};
    }
    return {static_cast<float>(normal[0] / length), static_cast<float>(normal[1] / length),
            static_cast<float>(normal[2] / length)};
}

void set_scalar_array(vtkDataSetAttributes& attributes, std::span<const double> values,
                      vtkIdType tuple_count) {
    if (tuple_count == 0 || values.size() != static_cast<std::size_t>(tuple_count)) {
        attributes.SetScalars(nullptr);
        return;
    }
    vtkNew<vtkDoubleArray> scalars;
    scalars->SetNumberOfValues(tuple_count);
    std::ranges::copy(values, scalars->GetPointer(0));
    attributes.SetScalars(scalars);
}

} // namespace

void update_surface_scalars(vtkPolyData& data, const SurfaceMeshSnapshot& mesh) {
    set_scalar_array(*data.GetPointData(), mesh.point_scalars, data.GetNumberOfPoints());
    set_scalar_array(*data.GetCellData(), mesh.cell_scalars, data.GetNumberOfPolys());
}

vtkSmartPointer<vtkPolyData> make_surface_poly_data(const SurfaceMeshSnapshot& mesh) {
    const auto* geometry = mesh.geometry.get();
    std::span<const std::array<double, 3>> vertices = geometry ? geometry->points : mesh.vertices;
    const auto triangle_count = geometry ? geometry->triangles.size() : vertices.size() / 3;
    constexpr auto max_tuple_count =
        static_cast<std::size_t>(std::numeric_limits<vtkIdType>::max() / 3);
    auto data = vtkSmartPointer<vtkPolyData>::New();
    if (triangle_count > max_tuple_count || vertices.size() > max_tuple_count) {
        return data;
    }
    const auto corner_count = static_cast<vtkIdType>(triangle_count) * 3;
    if (geometry == nullptr) {
        vertices = vertices.first(static_cast<std::size_t>(corner_count));
    }
    const auto point_count = static_cast<vtkIdType>(vertices.size());

    vtkNew<vtkCellArray> cells;
    const bool valid =
        std::max(point_count, corner_count) <= std::numeric_limits<vtkTypeInt32>::max()
            ? set_triangle_connectivity<vtkCellArray::AOSArray32>(*cells, geometry, corner_count)
            : set_triangle_connectivity<vtkCellArray::AOSArray64>(*cells, geometry, corner_count);
    if (!valid) {
        return data;
    }

    vtkNew<vtkDoubleArray> coordinates;
    coordinates->SetNumberOfComponents(3);
    coordinates->SetNumberOfTuples(point_count);
    auto* coordinate = point_count == 0 ? nullptr : coordinates->GetPointer(0);
    vtkNew<vtkFloatArray> normals;
    normals->SetNumberOfComponents(3);
    normals->SetNumberOfTuples(geometry ? static_cast<vtkIdType>(triangle_count) : point_count);
    auto* normal = triangle_count == 0 ? nullptr : normals->GetPointer(0);
    if (geometry != nullptr) {
        for (const auto& point : vertices) {
            coordinate = std::ranges::copy(point, coordinate).out;
        }
        // 每面保留由绕序决定的法线，共享点无需为平面着色拆分。
        for (const auto& [a, b, c] : geometry->triangles) {
            normal = std::ranges::copy(triangle_normal(vertices, {a, b, c}), normal).out;
        }
        data->GetCellData()->SetNormals(normals);
    } else {
        const bool has_corner_normals = mesh.corner_normals.size() == vertices.size();
        for (std::size_t corner = 0; corner < vertices.size(); corner += 3) {
            std::array<float, 3> fallback{};
            bool has_fallback = false;
            if (!has_corner_normals) {
                fallback = triangle_normal(vertices, {corner, corner + 1, corner + 2});
                has_fallback = true;
            }
            for (std::size_t offset = 0; offset < 3; ++offset) {
                coordinate = std::ranges::copy(vertices[corner + offset], coordinate).out;
                std::array<float, 3> value{};
                if (has_corner_normals) {
                    value = mesh.corner_normals[corner + offset];
                    if (value == std::array<float, 3>{}) {
                        if (!has_fallback) {
                            fallback = triangle_normal(vertices, {corner, corner + 1, corner + 2});
                            has_fallback = true;
                        }
                        value = fallback;
                    }
                } else {
                    value = fallback;
                }
                normal = std::ranges::copy(value, normal).out;
            }
        }
        data->GetPointData()->SetNormals(normals);
    }
    vtkNew<vtkPoints> points;
    points->SetData(coordinates);
    data->SetPoints(points);
    data->SetPolys(cells);
    update_surface_scalars(*data, mesh);
    return data;
}

} // namespace panta::visualization
