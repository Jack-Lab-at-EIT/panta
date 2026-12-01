#include <QFile>
#include <QIODevice>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_surface.hpp>
#include <stdexcept>
#include <string>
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

std::shared_ptr<const SurfaceMeshSnapshot> read_result_surface(const QString& path,
                                                               const char* field, double scale,
                                                               double offset, bool is_fraction) {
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
    auto* scalars = surface->GetCellData()->GetArray(field);
    if (cells->GetNumberOfCells() == 0 ||
        cells->GetNumberOfCells() != surface->GetNumberOfCells() || scalars == nullptr ||
        scalars->GetNumberOfComponents() != 1 ||
        scalars->GetNumberOfTuples() != cells->GetNumberOfCells()) {
        throw std::runtime_error("The selected result field is unavailable.");
    }
    auto mesh = std::make_shared<SurfaceMeshSnapshot>();
    vtkIdType number = 0;
    const vtkIdType* nodes = nullptr;
    auto cell = vtkIdType{0};
    for (cells->InitTraversal(); cells->GetNextCell(number, nodes); ++cell) {
        const double value = scalars->GetComponent(cell, 0) * scale + offset;
        if (number != 3 || !std::isfinite(value)) {
            throw std::runtime_error("The result frame contains invalid surface data.");
        }
        mesh->cell_scalars.push_back(value);
        for (vtkIdType corner = 0; corner < number; ++corner) {
            std::array<double, 3> point{};
            surface->GetPoint(nodes[corner], point.data());
            for (auto& coordinate : point) {
                coordinate *= 1000.0;
                if (!std::isfinite(coordinate)) {
                    throw std::runtime_error("The result frame contains invalid coordinates.");
                }
            }
            mesh->vertices.push_back(point);
        }
    }
    const auto range = std::ranges::minmax(mesh->cell_scalars);
    mesh->scalar_range = is_fraction ? std::array{0.0, 100.0} : std::array{range.min, range.max};
    return mesh;
}

} // namespace panta::visualization
