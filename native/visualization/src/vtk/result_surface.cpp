#include <QFile>
#include <QIODevice>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_surface.hpp>
#include <stdexcept>
#include <string>
#include <vector>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkDataArray.h>
#include <vtkDataSetSurfaceFilter.h>
#include <vtkNew.h>
#include <vtkPolyData.h>
#include <vtkType.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLUnstructuredGridReader.h>

namespace panta::visualization {
namespace {

struct FieldDisplay {
    const char* name;
    double scale;
    double offset;
    std::array<std::uint32_t, 3> colors;
};

FieldDisplay field_display(FillField field) {
    switch (field) {
    case FillField::Pressure:
        return {"pressure_gauge_Pa", 1e-6, 0.0, {0x263a74, 0x3d89c2, 0xffe267}};
    case FillField::Temperature:
        return {"temperature_K", 1.0, -273.15, {0x2557ab, 0xf5c35a, 0xd94142}};
    case FillField::Fraction:
        return {"fill_fraction", 100.0, 0.0, {0x315da8, 0x20aa9a, 0xeeaa43}};
    }
    throw std::invalid_argument("Unknown Fill field.");
}

bool scalar_array(vtkDataArray* data, vtkIdType size) {
    return data != nullptr && data->GetNumberOfComponents() == 1 &&
           data->GetNumberOfTuples() == size;
}

struct PointAverage {
    double sum = 0.0;
    std::size_t count = 0;
};

void extend_range(std::array<double, 2>& range, double value) {
    range[0] = std::min(range[0], value);
    range[1] = std::max(range[1], value);
}

} // namespace

std::shared_ptr<const SurfaceMeshSnapshot> read_result_surface(const QString& path,
                                                               FillField field) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly) || file.size() <= 0 || file.size() > 256LL * 1024 * 1024) {
        throw std::runtime_error("The result frame cannot be opened.");
    }
    const auto bytes = file.readAll();
    vtkNew<vtkXMLUnstructuredGridReader> reader;
    reader->SetReadFromInputString(true);
    reader->SetInputString(std::string(bytes.constData(), static_cast<std::size_t>(bytes.size())));
    reader->Update();
    if (reader->GetOutput()->GetNumberOfCells() == 0) {
        throw std::runtime_error("The result frame contains no volume cells.");
    }
    vtkNew<vtkDataSetSurfaceFilter> filter;
    filter->SetInputConnection(reader->GetOutputPort());
    filter->Update();
    auto* surface = filter->GetOutput();
    auto* cells = surface->GetPolys();
    const auto display = field_display(field);
    auto* scalars = surface->GetCellData()->GetArray(display.name);
    auto* fraction = surface->GetCellData()->GetArray("fill_fraction");
    const auto cell_count = cells->GetNumberOfCells();
    if (cell_count == 0 || cell_count != surface->GetNumberOfCells() ||
        !scalar_array(scalars, cell_count) || !scalar_array(fraction, cell_count)) {
        throw std::runtime_error("The selected result field is unavailable.");
    }

    constexpr auto infinity = std::numeric_limits<double>::infinity();
    std::array wet_range{infinity, -infinity};
    std::array full_range{infinity, -infinity};
    std::vector<PointAverage> averages(static_cast<std::size_t>(surface->GetNumberOfPoints()));
    vtkIdType number = 0;
    const vtkIdType* nodes = nullptr;
    auto cell = vtkIdType{0};
    for (cells->InitTraversal(); cells->GetNextCell(number, nodes); ++cell) {
        const double value = scalars->GetComponent(cell, 0) * display.scale + display.offset;
        const double fill = fraction->GetComponent(cell, 0);
        if (number != 3 || !std::isfinite(value) || !std::isfinite(fill)) {
            throw std::runtime_error("The result frame contains invalid surface data.");
        }
        extend_range(full_range, value);
        if (fill <= 0.0) {
            continue;
        }
        // 空单元不参与共享节点的显示值，避免流动前沿受到空气数值的影响。
        extend_range(wet_range, value);
        for (vtkIdType corner = 0; corner < number; ++corner) {
            auto& average = averages.at(static_cast<std::size_t>(nodes[corner]));
            average.sum += value;
            ++average.count;
        }
    }

    auto mesh = std::make_shared<SurfaceMeshSnapshot>();
    const auto vertex_count = static_cast<std::size_t>(cell_count) * 3;
    mesh->vertices.reserve(vertex_count);
    mesh->point_scalars.reserve(vertex_count);
    cell = 0;
    for (cells->InitTraversal(); cells->GetNextCell(number, nodes); ++cell) {
        const bool has_melt = fraction->GetComponent(cell, 0) > 0.0;
        for (vtkIdType corner = 0; corner < number; ++corner) {
            const auto node = nodes[corner];
            std::array<double, 3> point{};
            surface->GetPoint(node, point.data());
            for (auto& coordinate : point) {
                coordinate *= 1000.0;
                if (!std::isfinite(coordinate)) {
                    throw std::runtime_error("The result frame contains invalid coordinates.");
                }
            }
            // 一张空三角面的三个值都以 NaN 送入色图，避免灰色插入有值场的渐变。
            const auto& average = averages.at(static_cast<std::size_t>(node));
            const double value = has_melt ? average.sum / static_cast<double>(average.count)
                                          : std::numeric_limits<double>::quiet_NaN();
            if (has_melt && !std::isfinite(value)) {
                throw std::runtime_error("The result frame contains invalid surface data.");
            }
            mesh->point_scalars.push_back(value);
            mesh->vertices.push_back(point);
        }
    }
    mesh->scalar_range = field == FillField::Fraction
                             ? std::array{0.0, 100.0}
                             : (wet_range[0] <= wet_range[1] ? wet_range : full_range);
    mesh->scalar_colors = display.colors;
    return mesh;
}

} // namespace panta::visualization
