#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <ios>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <panta/vtk_io/result_surface.hpp>
#include <stdexcept>
#include <string>
#include <system_error>
#include <vector>
#include <vtkCallbackCommand.h>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkCommand.h>
#include <vtkDataArray.h>
#include <vtkDataSetSurfaceFilter.h>
#include <vtkNew.h>
#include <vtkObject.h>
#include <vtkPolyData.h>
#include <vtkType.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLUnstructuredGridReader.h>

namespace panta::vtk_io {
namespace {

struct FieldDisplay {
    double scale;
    double offset;
};

FieldDisplay field_display(FillField field) {
    switch (field) {
    case FillField::Pressure:
        return {1e-6, 0.0};
    case FillField::Temperature:
        return {1.0, -273.15};
    case FillField::Fraction:
        return {100.0, 0.0};
    }
    throw std::invalid_argument("Unknown Fill field.");
}

bool scalar_array(vtkDataArray* data, vtkIdType size) {
    return data != nullptr && data->GetNumberOfComponents() == 1 &&
           data->GetNumberOfTuples() == size;
}

std::optional<std::vector<double>> copy_optional_cell_array(vtkPolyData& surface, const char* name,
                                                            vtkIdType cell_count) {
    auto* data = surface.GetCellData()->GetArray(name);
    if (!scalar_array(data, cell_count)) {
        return std::nullopt;
    }
    std::vector<double> values;
    values.reserve(static_cast<std::size_t>(cell_count));
    for (vtkIdType cell = 0; cell < cell_count; ++cell) {
        values.push_back(data->GetComponent(cell, 0));
    }
    return values;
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

std::uint64_t next_geometry_id() noexcept {
    static std::atomic<std::uint64_t> counter{1};
    return counter.fetch_add(1, std::memory_order_relaxed);
}

struct FrameSignature {
    std::filesystem::path path;
    std::uint64_t file_size = 0;
    std::filesystem::file_time_type modified{};

    bool operator==(const FrameSignature&) const = default;
};

/// 脱离 VTK 对象生命周期的不可变表面提取缓存；多线程只读安全且无 VTK 静态析构顺序风险。
struct ExtractedFrameSurface {
    std::uint64_t geometry_id = 0;
    std::vector<std::array<double, 3>> points;
    std::vector<std::array<std::uint32_t, 3>> triangles;
    std::optional<std::vector<double>> fill_fraction;
    std::optional<std::vector<double>> pressure_pa;
    std::optional<std::vector<double>> temperature_k;
    bool has_non_triangle_cell = false;
};

FrameSignature inspect_frame_file(const std::filesystem::path& path,
                                  std::uint64_t max_source_bytes) {
    std::error_code ec;
    if (!std::filesystem::is_regular_file(path, ec) || ec) {
        throw std::runtime_error("The result frame cannot be opened.");
    }
    const auto size = std::filesystem::file_size(path, ec);
    if (ec || size == 0 || size > static_cast<std::uint64_t>(std::numeric_limits<int>::max()) ||
        size > max_source_bytes) {
        throw std::runtime_error("The result frame cannot be opened.");
    }
    const auto modified = std::filesystem::last_write_time(path, ec);
    if (ec) {
        throw std::runtime_error("The result frame cannot be opened.");
    }
    std::ifstream probe(path, std::ios::binary);
    if (!probe.is_open()) {
        throw std::runtime_error("The result frame cannot be opened.");
    }
    return {path, size, modified};
}

std::string utf8_path_string(const std::filesystem::path& path) {
    const auto u8 = path.u8string();
    return {reinterpret_cast<const char*>(u8.data()), u8.size()};
}

std::shared_ptr<const ExtractedFrameSurface>
extract_frame_surface(const std::filesystem::path& path, std::uint64_t geometry_id) {
    bool failed = false;
    vtkNew<vtkCallbackCommand> errors;
    errors->SetClientData(&failed);
    errors->SetCallback(
        [](vtkObject*, unsigned long, void* client, void*) { *static_cast<bool*>(client) = true; });

    // 直接通过文件路径流式解析 VTU，避免整文件读入内存后再经 SetBinaryInputString 二次拷贝。
    vtkNew<vtkXMLUnstructuredGridReader> reader;
    reader->AddObserver(vtkCommand::ErrorEvent, errors);
    const auto filename = utf8_path_string(path);
    reader->SetFileName(filename.c_str());
    reader->Update();
    if (failed || reader->GetOutput() == nullptr || reader->GetOutput()->GetNumberOfCells() == 0) {
        throw std::runtime_error("The result frame contains no volume cells.");
    }
    vtkNew<vtkDataSetSurfaceFilter> filter;
    filter->SetInputConnection(reader->GetOutputPort());
    filter->Update();
    auto* surface = filter->GetOutput();
    if (surface == nullptr) {
        throw std::runtime_error("The result frame contains no volume cells.");
    }

    auto extracted = std::make_shared<ExtractedFrameSurface>();
    extracted->geometry_id = geometry_id;
    auto* cells = surface->GetPolys();
    const auto cell_count = cells != nullptr ? cells->GetNumberOfCells() : vtkIdType{0};
    if (cell_count == 0 || cell_count != surface->GetNumberOfCells()) {
        return extracted;
    }

    const auto point_count = static_cast<std::size_t>(surface->GetNumberOfPoints());
    extracted->points.resize(point_count);
    for (std::size_t index = 0; index < point_count; ++index) {
        surface->GetPoint(static_cast<vtkIdType>(index), extracted->points[index].data());
    }

    extracted->triangles.reserve(static_cast<std::size_t>(cell_count));
    vtkIdType number = 0;
    const vtkIdType* nodes = nullptr;
    for (cells->InitTraversal(); cells->GetNextCell(number, nodes);) {
        if (number != 3) {
            extracted->has_non_triangle_cell = true;
            extracted->triangles.push_back({0, 0, 0});
            continue;
        }
        extracted->triangles.push_back({static_cast<std::uint32_t>(nodes[0]),
                                        static_cast<std::uint32_t>(nodes[1]),
                                        static_cast<std::uint32_t>(nodes[2])});
    }
    extracted->fill_fraction = copy_optional_cell_array(*surface, "fill_fraction", cell_count);
    extracted->pressure_pa = copy_optional_cell_array(*surface, "pressure_gauge_Pa", cell_count);
    extracted->temperature_k = copy_optional_cell_array(*surface, "temperature_K", cell_count);
    return extracted;
}

struct CachedFrameSurface {
    FrameSignature signature;
    std::shared_ptr<const ExtractedFrameSurface> surface;
};

std::shared_ptr<const ExtractedFrameSurface>
load_cached_frame_surface(const std::filesystem::path& path, std::uint64_t max_source_bytes) {
    const auto signature = inspect_frame_file(path, max_source_bytes);
    static std::mutex cache_mutex;
    static CachedFrameSurface cache;
    {
        const std::scoped_lock lock(cache_mutex);
        if (cache.surface != nullptr && cache.signature == signature) {
            return cache.surface;
        }
    }
    // 磁盘解析与表面提取在锁外完成，避免阻塞其他后台读取。
    auto extracted = extract_frame_surface(path, next_geometry_id());
    {
        const std::scoped_lock lock(cache_mutex);
        cache = {signature, extracted};
    }
    return extracted;
}

const std::optional<std::vector<double>>& field_values(const ExtractedFrameSurface& surface,
                                                       FillField field) {
    switch (field) {
    case FillField::Pressure:
        return surface.pressure_pa;
    case FillField::Temperature:
        return surface.temperature_k;
    case FillField::Fraction:
        return surface.fill_fraction;
    }
    throw std::invalid_argument("Unknown Fill field.");
}

const char* prepare_result_surface(const ExtractedFrameSurface& surface, FillField field,
                                   const FieldDisplay& display, FillResultSurface* mesh) {
    const auto& scalars = field_values(surface, field);
    const auto& fraction = surface.fill_fraction;
    const auto cell_count = surface.triangles.size();
    if (cell_count == 0 || !scalars || !fraction || scalars->size() != cell_count ||
        fraction->size() != cell_count) {
        return "The selected result field is unavailable.";
    }
    if (surface.has_non_triangle_cell) {
        return "The result frame contains invalid surface data.";
    }

    constexpr auto infinity = std::numeric_limits<double>::infinity();
    std::array wet_range{infinity, -infinity};
    std::array full_range{infinity, -infinity};
    const bool collect_range = mesh != nullptr && field != FillField::Fraction;
    std::vector<ResultNode> result_nodes(surface.points.size());
    for (std::size_t cell = 0; cell < cell_count; ++cell) {
        const double value = (*scalars)[cell] * display.scale + display.offset;
        const double fill = (*fraction)[cell];
        if (!std::isfinite(value) || !std::isfinite(fill)) {
            return "The result frame contains invalid surface data.";
        }
        if (collect_range)
            extend_range(full_range, value);
        if (fill <= 0.0) {
            continue;
        }
        // 空单元不参与共享节点的显示值，避免流动前沿受到空气数值的影响。
        if (collect_range)
            extend_range(wet_range, value);
        for (const auto corner : surface.triangles[cell]) {
            auto& node = result_nodes.at(corner);
            node.sum += value;
            ++node.count;
        }
    }

    if (mesh != nullptr) {
        mesh->triangles.reserve(cell_count);
        mesh->points.reserve(result_nodes.size());
        mesh->point_scalars.reserve(result_nodes.size());
    }
    std::uint32_t next_index = 0;
    for (std::size_t cell = 0; cell < cell_count; ++cell) {
        const bool has_melt = (*fraction)[cell] > 0.0;
        std::array<std::uint32_t, 3> triangle{};
        for (std::size_t corner = 0; corner < triangle.size(); ++corner) {
            const auto source = surface.triangles[cell][corner];
            auto& node = result_nodes.at(source);
            // 流动前沿的干湿两侧各用一个显示节点，空面的三个值始终保持 NaN。
            auto& index = node.display_indices[has_melt ? 1 : 0];
            if (index != no_display_point) {
                triangle[corner] = index;
                continue;
            }
            if (next_index == no_display_point) {
                return "The result frame contains too many display points.";
            }
            auto point = surface.points[source];
            for (auto& coordinate : point) {
                coordinate *= 1000.0;
                if (!std::isfinite(coordinate)) {
                    return "The result frame contains invalid coordinates.";
                }
            }
            const double value = has_melt ? node.sum / static_cast<double>(node.count)
                                          : std::numeric_limits<double>::quiet_NaN();
            if (has_melt && !std::isfinite(value)) {
                return "The result frame contains invalid surface data.";
            }
            index = next_index++;
            triangle[corner] = index;
            if (mesh != nullptr) {
                mesh->point_scalars.push_back(value);
                mesh->points.push_back(point);
            }
        }
        if (mesh != nullptr) {
            mesh->triangles.push_back(triangle);
        }
    }
    if (mesh != nullptr) {
        mesh->scalar_range = field == FillField::Fraction
                                 ? std::array{0.0, 100.0}
                                 : (wet_range[0] <= wet_range[1] ? wet_range : full_range);
    }
    return nullptr;
}

void validate_fraction(const ExtractedFrameSurface& surface) {
    constexpr auto fraction = FillField::Fraction;
    if (const auto* error =
            prepare_result_surface(surface, fraction, field_display(fraction), nullptr)) {
        throw std::runtime_error(error);
    }
}

} // namespace

void validate_result_surface(const std::filesystem::path& path, std::uint64_t max_source_bytes) {
    inspect_frame_file(path, max_source_bytes);
    validate_fraction(*extract_frame_surface(path, 0));
}

FillResultSurface read_result_surface(const std::filesystem::path& path, FillField field,
                                      std::uint64_t max_source_bytes) {
    const auto surface = load_cached_frame_surface(path, max_source_bytes);
    const auto display = field_display(field);
    FillResultSurface mesh;
    mesh.geometry_id = surface->geometry_id;
    if (const auto* error = prepare_result_surface(*surface, field, display, &mesh)) {
        if (field == FillField::Fraction)
            throw std::runtime_error(error);
        // 在同一份提取数据里复核填充率，以区分坏帧和不可显示的可选字段。
        validate_fraction(*surface);
        throw FillFieldError(error);
    }
    return mesh;
}

} // namespace panta::vtk_io
