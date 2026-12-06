#include <QByteArray>
#include <QFile>
#include <QIODevice>
#include <QtCore/qnamespace.h>
#include <QtCore/qtypes.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <limits>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_surface.hpp>
#include <stdexcept>
#include <utility>
#include <vector>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkDataArray.h>
#include <vtkDataSetSurfaceFilter.h>
#include <vtkNew.h>
#include <vtkPolyData.h>
#include <vtkSmartPointer.h>
#include <vtkType.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLUnstructuredGridReader.h>

namespace panta::visualization {
namespace {

struct FieldDisplay {
    const char* name;
    double scale;
    double offset;
};

FieldDisplay field_display(FillField field) {
    switch (field) {
    case FillField::Pressure:
        return {"pressure_gauge_Pa", 1e-6, 0.0};
    case FillField::Temperature:
        return {"temperature_K", 1.0, -273.15};
    case FillField::Fraction:
        return {"fill_fraction", 100.0, 0.0};
    }
    throw std::invalid_argument("Unknown Fill field.");
}

bool scalar_array(vtkDataArray* data, vtkIdType size) {
    return data != nullptr && data->GetNumberOfComponents() == 1 &&
           data->GetNumberOfTuples() == size;
}

constexpr auto no_display_point = std::numeric_limits<std::uint32_t>::max();

struct ResultNode {
    double sum = 0.0;
    std::size_t count = 0;
    std::array<std::uint32_t, 2> display_indices{no_display_point, no_display_point};
};

void extend_range(std::array<double, 2>& range, double value) {
    range[0] = std::min(range[0], value);
    range[1] = std::max(range[1], value);
}

vtkSmartPointer<vtkPolyData> read_frame_surface(const QString& path,
                                                std::uint64_t max_source_bytes) {
    vtkNew<vtkXMLUnstructuredGridReader> reader;
    reader->SetReadFromInputString(true);
    {
        QFile file(path);
        const auto size = file.open(QIODevice::ReadOnly) ? file.size() : 0;
        if (size <= 0 || size > std::numeric_limits<int>::max() ||
            static_cast<std::uint64_t>(size) > max_source_bytes) {
            throw std::runtime_error("The result frame cannot be opened.");
        }
        QByteArray bytes(static_cast<qsizetype>(size), Qt::Uninitialized);
        if (file.read(bytes.data(), size) != size || !file.atEnd()) {
            throw std::runtime_error("The result frame cannot be opened.");
        }
        // VTK 复制有长度的二进制输入，解码前释放 QFile 的缓冲。
        reader->SetBinaryInputString(bytes.constData(), static_cast<int>(size));
    }
    reader->Update();
    if (reader->GetOutput()->GetNumberOfCells() == 0) {
        throw std::runtime_error("The result frame contains no volume cells.");
    }
    vtkNew<vtkDataSetSurfaceFilter> filter;
    filter->SetInputConnection(reader->GetOutputPort());
    filter->Update();
    return filter->GetOutput();
}

void prepare_result_surface(vtkPolyData& surface, FillField field, const FieldDisplay& display,
                            SurfaceMeshSnapshot* mesh) {
    auto* cells = surface.GetPolys();
    auto* scalars = surface.GetCellData()->GetArray(display.name);
    auto* fraction = surface.GetCellData()->GetArray("fill_fraction");
    const auto cell_count = cells->GetNumberOfCells();
    if (cell_count == 0 || cell_count != surface.GetNumberOfCells() ||
        !scalar_array(scalars, cell_count) || !scalar_array(fraction, cell_count)) {
        throw std::runtime_error("The selected result field is unavailable.");
    }

    constexpr auto infinity = std::numeric_limits<double>::infinity();
    std::array wet_range{infinity, -infinity};
    std::array full_range{infinity, -infinity};
    const bool collect_range = mesh != nullptr && field != FillField::Fraction;
    std::vector<ResultNode> result_nodes(static_cast<std::size_t>(surface.GetNumberOfPoints()));
    vtkIdType number = 0;
    const vtkIdType* nodes = nullptr;
    auto cell = vtkIdType{0};
    for (cells->InitTraversal(); cells->GetNextCell(number, nodes); ++cell) {
        const double value = scalars->GetComponent(cell, 0) * display.scale + display.offset;
        const double fill = fraction->GetComponent(cell, 0);
        if (number != 3 || !std::isfinite(value) || !std::isfinite(fill)) {
            throw std::runtime_error("The result frame contains invalid surface data.");
        }
        if (collect_range)
            extend_range(full_range, value);
        if (fill <= 0.0) {
            continue;
        }
        // 空单元不参与共享节点的显示值，避免流动前沿受到空气数值的影响。
        if (collect_range)
            extend_range(wet_range, value);
        for (vtkIdType corner = 0; corner < number; ++corner) {
            auto& node = result_nodes.at(static_cast<std::size_t>(nodes[corner]));
            node.sum += value;
            ++node.count;
        }
    }

    std::shared_ptr<SurfaceMeshGeometry> geometry;
    if (mesh != nullptr) {
        geometry = std::make_shared<SurfaceMeshGeometry>();
        geometry->triangles.reserve(static_cast<std::size_t>(cell_count));
        geometry->points.reserve(result_nodes.size());
        mesh->point_scalars.reserve(result_nodes.size());
    }
    std::uint32_t next_index = 0;
    cell = 0;
    for (cells->InitTraversal(); cells->GetNextCell(number, nodes); ++cell) {
        const bool has_melt = fraction->GetComponent(cell, 0) > 0.0;
        std::array<std::uint32_t, 3> triangle{};
        for (std::size_t corner = 0; corner < triangle.size(); ++corner) {
            const auto source = nodes[corner];
            auto& node = result_nodes.at(static_cast<std::size_t>(source));
            // 流动前沿的干湿两侧各用一个显示节点，空面的三个值始终保持 NaN。
            auto& index = node.display_indices[has_melt ? 1 : 0];
            if (index != no_display_point) {
                triangle[corner] = index;
                continue;
            }
            if (next_index == no_display_point) {
                throw std::runtime_error("The result frame contains too many display points.");
            }
            std::array<double, 3> point{};
            surface.GetPoint(source, point.data());
            for (auto& coordinate : point) {
                coordinate *= 1000.0;
                if (!std::isfinite(coordinate)) {
                    throw std::runtime_error("The result frame contains invalid coordinates.");
                }
            }
            const double value = has_melt ? node.sum / static_cast<double>(node.count)
                                          : std::numeric_limits<double>::quiet_NaN();
            if (has_melt && !std::isfinite(value)) {
                throw std::runtime_error("The result frame contains invalid surface data.");
            }
            index = next_index++;
            triangle[corner] = index;
            if (mesh != nullptr) {
                mesh->point_scalars.push_back(value);
                geometry->points.push_back(point);
            }
        }
        if (geometry) {
            geometry->triangles.push_back(triangle);
        }
    }
    if (mesh != nullptr) {
        mesh->geometry = std::move(geometry);
        mesh->scalar_range = field == FillField::Fraction
                                 ? std::array{0.0, 100.0}
                                 : (wet_range[0] <= wet_range[1] ? wet_range : full_range);
    }
}

void validate_fraction(vtkPolyData& surface) {
    constexpr auto fraction = FillField::Fraction;
    prepare_result_surface(surface, fraction, field_display(fraction), nullptr);
}

} // namespace

void validate_result_surface(const QString& path, std::uint64_t max_source_bytes) {
    validate_fraction(*read_frame_surface(path, max_source_bytes));
}

std::shared_ptr<const SurfaceMeshSnapshot> read_result_surface(const QString& path, FillField field,
                                                               std::uint64_t max_source_bytes) {
    auto surface = read_frame_surface(path, max_source_bytes);
    const auto display = field_display(field);
    try {
        auto mesh = std::make_shared<SurfaceMeshSnapshot>();
        prepare_result_surface(*surface, field, display, mesh.get());
        return mesh;
    } catch (const std::exception& error) {
        if (field == FillField::Fraction)
            throw;
        // 在同一份 VTK 数据里复核填充率，以区分坏帧和不可显示的可选字段。
        validate_fraction(*surface);
        throw FillFieldError(error.what());
    }
}

} // namespace panta::visualization
