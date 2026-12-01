#include "surface_mesh.hpp"

#include "mesh_source.hpp"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <numeric>
#include <vtkCellArray.h>
#include <vtkCellData.h>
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
void set_triangle_connectivity(vtkCellArray& cells, vtkIdType point_count) {
    vtkNew<Array> connectivity;
    connectivity->SetNumberOfValues(point_count);
    if (point_count != 0) {
        auto* ids = connectivity->GetPointer(0);
        std::iota(ids, ids + point_count, typename Array::ValueType{0});
    }
    // 固定三个点的单元可用仿射偏移，VTK 无需为每个三角面分配偏移项。
    cells.SetData(3, connectivity);
}

} // namespace

vtkSmartPointer<vtkPolyData> make_surface_poly_data(const SurfaceMeshSnapshot& mesh) {
    const auto triangle_count = static_cast<vtkIdType>(mesh.vertices.size() / 3);
    const auto point_count = triangle_count * 3;
    auto points = vtkSmartPointer<vtkPoints>::New();
    vtkNew<vtkDoubleArray> coordinates;
    coordinates->SetNumberOfComponents(3);
    coordinates->SetNumberOfTuples(point_count);
    points->SetData(coordinates);
    auto cells = vtkSmartPointer<vtkCellArray>::New();
    if (point_count <= std::numeric_limits<vtkTypeInt32>::max()) {
        set_triangle_connectivity<vtkCellArray::AOSArray32>(*cells, point_count);
    } else {
        set_triangle_connectivity<vtkCellArray::AOSArray64>(*cells, point_count);
    }
    auto normals = vtkSmartPointer<vtkFloatArray>::New();
    normals->SetNumberOfComponents(3);
    normals->SetNumberOfTuples(point_count);
    // 数组尚未发布给 VTK pipeline，可直接顺序填充每个点和法线。
    auto* coordinate = point_count == 0 ? nullptr : coordinates->GetPointer(0);
    auto* point_normal = point_count == 0 ? nullptr : normals->GetPointer(0);
    for (vtkIdType triangle = 0; triangle < triangle_count; ++triangle) {
        const auto vertex = static_cast<std::size_t>(triangle) * 3;
        const auto& a = mesh.vertices[vertex];
        const auto& b = mesh.vertices[vertex + 1];
        const auto& c = mesh.vertices[vertex + 2];
        double ab[3]{b[0] - a[0], b[1] - a[1], b[2] - a[2]};
        double ac[3]{c[0] - a[0], c[1] - a[1], c[2] - a[2]};
        double normal[3]{};
        vtkMath::Cross(ab, ac, normal);
        const double length = std::hypot(normal[0], normal[1], normal[2]);
        if (length > 0.0 && std::isfinite(length)) {
            for (double& component : normal) {
                component /= length;
            }
        } else {
            for (double& component : normal) {
                component = 0.0;
            }
        }
        const std::array normal_values{static_cast<float>(normal[0]), static_cast<float>(normal[1]),
                                       static_cast<float>(normal[2])};
        for (std::size_t corner = 0; corner < 3; ++corner) {
            coordinate = std::ranges::copy(mesh.vertices[vertex + corner], coordinate).out;
            point_normal = std::ranges::copy(normal_values, point_normal).out;
        }
    }
    auto data = vtkSmartPointer<vtkPolyData>::New();
    data->SetPoints(points);
    data->SetPolys(cells);
    // 当前三角面快照每面独占三个顶点，直接写面法线以避免重复三角化和拆点。
    data->GetPointData()->SetNormals(normals);
    if (!mesh.cell_scalars.empty() && mesh.cell_scalars.size() == mesh.vertices.size() / 3) {
        vtkNew<vtkDoubleArray> scalars;
        scalars->SetNumberOfValues(triangle_count);
        std::ranges::copy(mesh.cell_scalars, scalars->GetPointer(0));
        data->GetCellData()->SetScalars(scalars);
    }
    return data;
}

} // namespace panta::visualization
