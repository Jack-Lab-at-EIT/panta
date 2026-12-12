#include <cctype>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <optional>
#include <panta/vtk_io/xml_grid_import.hpp>
#include <stdexcept>
#include <string>
#include <string_view>
#include <type_traits>
#include <unordered_set>
#include <utility>
#include <vtkAbstractArray.h>
#include <vtkCallbackCommand.h>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkCellType.h>
#include <vtkCommand.h>
#include <vtkDataArray.h>
#include <vtkDoubleArray.h>
#include <vtkFieldData.h>
#include <vtkInformation.h>
#include <vtkNew.h>
#include <vtkObject.h>
#include <vtkPointData.h>
#include <vtkPolyData.h>
#include <vtkSmartPointer.h>
#include <vtkType.h>
#include <vtkUnsignedLongLongArray.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLDataElement.h>
#include <vtkXMLDataParser.h>
#include <vtkXMLPolyDataReader.h>
#include <vtkXMLUnstructuredGridReader.h>
#include <vtkXMLUnstructuredGridWriter.h>

namespace panta::vtk_io {
namespace {

constexpr vtkIdType max_entities = 10'000'000;
constexpr std::size_t max_scalar_values = 32'000'000;

std::optional<double> metadata_scalar(vtkFieldData& fields, const char* name, const char* format) {
    auto* array = fields.GetAbstractArray(name);
    if (!array)
        return std::nullopt;
    auto* data = vtkDataArray::SafeDownCast(array);
    if (!data || data->GetNumberOfComponents() != 1 || data->GetNumberOfTuples() != 1)
        throw std::runtime_error(std::string("Invalid ") + format + " field metadata: " + name);
    return data->GetTuple1(0);
}

void validate_array_lengths(std::string_view bytes, vtkXMLDataElement* group, vtkIdType tuples,
                            std::size_t& remaining, const char* kind) {
    if (!group)
        return;
    for (int index = 0; index < group->GetNumberOfNestedElements(); ++index) {
        auto* array = group->GetNestedElement(index);
        if (std::string_view(array->GetName()) != "DataArray")
            continue;
        const char* name = array->GetAttribute("Name");
        const std::string message = std::string(kind) + " has the wrong tuple count for " +
                                    (name ? name : "an unnamed field");
        vtkTypeInt64 declared = 0;
        if (array->GetAttribute("NumberOfTuples") &&
            (!array->GetScalarAttribute("NumberOfTuples", declared) || declared != tuples)) {
            throw std::runtime_error(message);
        }
        int components = 1;
        if (array->GetAttribute("NumberOfComponents") &&
            (!array->GetScalarAttribute("NumberOfComponents", components) || components <= 0)) {
            throw std::runtime_error(message);
        }
        const auto component_count = static_cast<std::size_t>(components);
        const auto tuple_count = static_cast<std::size_t>(tuples);
        if (tuple_count > remaining / component_count)
            throw std::runtime_error(std::string(kind) + " field arrays exceed the import limit");
        const auto expected = tuple_count * component_count;
        remaining -= expected;
        const char* format = array->GetAttribute("format");
        if (!format || std::string_view(format) != "ascii")
            continue;

        // IOXML only requests the expected number of ASCII values. Count the source
        // tokens at the parser's offset to detect surplus values too.
        auto start =
            bytes.find_first_of(">\"'", static_cast<std::size_t>(array->GetXMLByteIndex()));
        while (start != std::string_view::npos && bytes[start] != '>') {
            start = bytes.find(bytes[start], start + 1);
            if (start != std::string_view::npos)
                start = bytes.find_first_of(">\"'", start + 1);
        }
        const auto end = start == std::string_view::npos ? start : bytes.find('<', start + 1);
        if (end == std::string_view::npos)
            throw std::runtime_error(message);
        std::size_t words = 0;
        bool in_word = false;
        for (const auto character : bytes.substr(start + 1, end - start - 1)) {
            const bool space = std::isspace(static_cast<unsigned char>(character)) != 0;
            if (!space && !in_word)
                ++words;
            in_word = !space;
        }
        if (words != expected)
            throw std::runtime_error(message);
    }
}

std::optional<std::size_t> retained_float_scalar_values(vtkXMLDataElement* group,
                                                        vtkIdType tuples) {
    if (!group)
        return std::size_t{0};
    std::size_t values = 0;
    std::unordered_set<std::string_view> names;
    for (int index = 0; index < group->GetNumberOfNestedElements(); ++index) {
        auto* array = group->GetNestedElement(index);
        if (std::string_view(array->GetName()) != "DataArray")
            continue;
        const char* name = array->GetAttribute("Name");
        if (name && *name && !names.emplace(name).second)
            return std::nullopt;
        const char* type = array->GetAttribute("type");
        if (!name || !*name || !type ||
            (std::string_view(type) != "Float32" && std::string_view(type) != "Float64"))
            continue;
        int components = 1;
        if (array->GetAttribute("NumberOfComponents") &&
            (!array->GetScalarAttribute("NumberOfComponents", components) || components <= 0))
            return std::nullopt;
        if (components != 1)
            continue;
        vtkTypeInt64 declared_tuples = 0;
        if (array->GetAttribute("NumberOfTuples") &&
            (!array->GetScalarAttribute("NumberOfTuples", declared_tuples) ||
             declared_tuples != tuples))
            return std::nullopt;
        const auto count = static_cast<std::size_t>(tuples);
        if (count > std::numeric_limits<std::size_t>::max() - values)
            return std::nullopt;
        values += count;
    }
    return values;
}

void read_fields(vtkFieldData& arrays, vtkIdType size, bool point_data, std::size_t& remaining,
                 GridImportData& result, const char* kind) {
    for (int index = 0; index < arrays.GetNumberOfArrays(); ++index) {
        auto* array = arrays.GetAbstractArray(index);
        const char* name = array->GetName();
        auto* data = vtkDataArray::SafeDownCast(array);
        if (data && data->GetNumberOfTuples() != size)
            throw std::runtime_error(std::string(kind) + " has the wrong tuple count for " +
                                     (name ? name : "an unnamed field"));
        if (!data || !name || !*name || data->GetNumberOfComponents() != 1) {
            result.skipped_arrays.push_back({name ? name : "", point_data, false});
            continue;
        }
        const auto count = static_cast<std::size_t>(size);
        if (count > remaining)
            throw std::runtime_error(std::string(kind) + " scalar arrays exceed the import limit");
        remaining -= count;
        GridScalar field;
        field.name = name;
        field.point_data = point_data;
        if (const char* units = data->GetInformation()->Get(vtkDataArray::UNITS_LABEL()))
            field.units = units;
        field.values.reserve(count);
        const bool integer = data->GetDataType() != VTK_FLOAT && data->GetDataType() != VTK_DOUBLE;
        for (vtkIdType tuple = 0; tuple < size; ++tuple) {
            constexpr double exact_integer_limit = 9007199254740992.0;
            const auto value = data->GetTuple1(tuple);
            if (integer && std::abs(value) >= exact_integer_limit)
                break;
            field.values.push_back(value);
        }
        if (field.values.size() != count) {
            result.skipped_arrays.push_back({name, point_data, true});
            continue;
        }
        result.fields.push_back(std::move(field));
    }
}

template <typename Reader>
auto read_grid(std::string_view bytes, std::uint64_t max_source_bytes, const char* kind,
               const char* dataset_name, const GridPayloadBudget* budget = nullptr) {
    if (bytes.empty() || bytes.size() > max_source_bytes ||
        bytes.size() > std::numeric_limits<int>::max())
        throw std::runtime_error(std::string(kind) + " size is outside the import limit");

    bool failed = false;
    vtkNew<vtkCallbackCommand> errors;
    errors->SetClientData(&failed);
    errors->SetCallback(
        [](vtkObject*, unsigned long, void* client, void*) { *static_cast<bool*>(client) = true; });
    vtkNew<Reader> reader;
    reader->AddObserver(vtkCommand::ErrorEvent, errors);
    reader->ReadFromInputStringOn();
    reader->SetBinaryInputString(bytes.data(), static_cast<int>(bytes.size()));
    reader->UpdateInformation();
    if (failed || reader->GetNumberOfPieces() != 1)
        throw std::runtime_error(std::string(kind) + " must contain one " + dataset_name +
                                 " piece");
    vtkXMLDataParser* parser = reader->GetXMLParser();
    auto* document = parser ? parser->GetRootElement() : nullptr;
    auto* dataset = document ? document->FindNestedElementWithName(dataset_name) : nullptr;
    auto* piece = dataset ? dataset->FindNestedElementWithName("Piece") : nullptr;
    if (!piece)
        throw std::runtime_error(std::string(kind) + " has no " + dataset_name + " piece");
    if constexpr (std::is_same_v<Reader, vtkXMLPolyDataReader>) {
        // 先拒绝会改变单元字段索引的拓扑，再让 VTK 计算并分配单元总量。
        for (const auto* name : {"NumberOfVerts", "NumberOfLines", "NumberOfStrips"}) {
            vtkTypeInt64 count = 0;
            if (piece->GetAttribute(name) &&
                (!piece->GetScalarAttribute(name, count) || count != 0))
                throw std::runtime_error(std::string("VTP supports triangle polygons only: ") +
                                         name);
        }
    }
    reader->SetupUpdateExtent(0, 1, 0);
    const auto point_count = reader->GetNumberOfPoints();
    const auto cell_count = reader->GetNumberOfCells();
    if (failed || point_count <= 0 || cell_count <= 0 || point_count > max_entities ||
        cell_count > max_entities) {
        throw std::runtime_error(std::string(kind) + " must contain one nonempty " + dataset_name +
                                 " within the import limits");
    }
    std::size_t declared_values = max_scalar_values;
    validate_array_lengths(bytes, piece->FindNestedElementWithName("PointData"), point_count,
                           declared_values, kind);
    validate_array_lengths(bytes, piece->FindNestedElementWithName("CellData"), cell_count,
                           declared_values, kind);
    if (budget) {
        const auto point_values = retained_float_scalar_values(
            piece->FindNestedElementWithName("PointData"), point_count);
        const auto cell_values =
            retained_float_scalar_values(piece->FindNestedElementWithName("CellData"), cell_count);
        if (point_values && cell_values &&
            *point_values <= std::numeric_limits<std::size_t>::max() - *cell_values) {
            std::uint64_t required = 0;
            const auto add = [&required, budget](std::uint64_t count, std::uint64_t width) {
                if (required > budget->available_bytes ||
                    (width != 0 && count > (budget->available_bytes - required) / width))
                    return false;
                required += count * width;
                return true;
            };
            const bool within_budget =
                add(static_cast<std::uint64_t>(point_count), budget->point_bytes) &&
                add(static_cast<std::uint64_t>(cell_count), budget->cell_bytes) &&
                add(static_cast<std::uint64_t>(*point_values + *cell_values), budget->scalar_bytes);
            if (!within_budget)
                throw std::runtime_error("decoded pieces exceed the parallel VTK memory limit");
        }
    }
    reader->Update();
    auto* grid = reader->GetOutput();
    if (failed || grid->GetNumberOfPoints() != point_count ||
        grid->GetNumberOfCells() != cell_count)
        throw std::runtime_error(std::string(kind) + " could not be decoded completely");

    return vtkSmartPointer{grid};
}

GridCell checked_cell(vtkIdType point_count, const vtkIdType* nodes, vtkIdType size,
                      bool tetrahedron, const char* kind) {
    if (size != (tetrahedron ? 4 : 3))
        throw std::runtime_error(std::string(kind) +
                                 " cell connectivity length does not match its type");
    GridCell cell{.tetrahedron = tetrahedron};
    for (vtkIdType node = 0; node < size; ++node) {
        if (nodes[node] < 0 || nodes[node] >= point_count)
            throw std::runtime_error(std::string(kind) + " cell node lies outside the point array");
        cell.nodes[static_cast<std::size_t>(node)] = static_cast<std::uint32_t>(nodes[node]);
    }
    return cell;
}

GridCell read_vtu_cell(vtkUnstructuredGrid& grid, vtkIdType index) {
    const int type = grid.GetCellType(index);
    if (type != VTK_TRIANGLE && type != VTK_TETRA)
        throw std::runtime_error("Unsupported VTU cell type " + std::to_string(type) + " at cell " +
                                 std::to_string(index));
    vtkIdType size = 0;
    const vtkIdType* nodes = nullptr;
    grid.GetCellPoints(index, size, nodes);
    return checked_cell(grid.GetNumberOfPoints(), nodes, size, type == VTK_TETRA, "VTU");
}

GridImportData collect_grid(auto& grid, const char* kind, auto read_cell) {
    const auto point_count = grid.GetNumberOfPoints();
    const auto cell_count = grid.GetNumberOfCells();
    GridImportData result;
    result.points.resize(static_cast<std::size_t>(point_count));
    for (vtkIdType index = 0; index < point_count; ++index)
        grid.GetPoint(index, result.points[static_cast<std::size_t>(index)].data());
    result.cells.reserve(static_cast<std::size_t>(cell_count));
    for (vtkIdType index = 0; index < cell_count; ++index)
        result.cells.push_back(read_cell(index));
    std::size_t remaining = max_scalar_values;
    vtkPointData& point_data = *grid.GetPointData();
    vtkCellData& cell_data = *grid.GetCellData();
    if (auto* ids = point_data.GetGlobalIds(); ids && ids->GetName())
        result.point_id_array = ids->GetName();
    if (auto* ids = cell_data.GetGlobalIds(); ids && ids->GetName())
        result.cell_id_array = ids->GetName();
    read_fields(point_data, point_count, true, remaining, result, kind);
    read_fields(cell_data, cell_count, false, remaining, result, kind);
    result.millimetres_per_unit = metadata_scalar(*grid.GetFieldData(), "panta_mm_per_unit", kind);
    result.time = metadata_scalar(*grid.GetFieldData(), "TimeValue", kind);
    return result;
}

} // namespace

GridImportData read_vtu(std::string_view bytes, std::uint64_t max_source_bytes) {
    const auto grid =
        read_grid<vtkXMLUnstructuredGridReader>(bytes, max_source_bytes, "VTU", "UnstructuredGrid");
    return collect_grid(*grid, "VTU",
                        [&grid](vtkIdType index) { return read_vtu_cell(*grid, index); });
}

GridImportData read_vtp(std::string_view bytes, std::uint64_t max_source_bytes) {
    const auto grid = read_grid<vtkXMLPolyDataReader>(bytes, max_source_bytes, "VTP", "PolyData");
    if (grid->GetNumberOfCells() != grid->GetNumberOfPolys())
        throw std::runtime_error("VTP supports triangle polygons only");
    // 仅含多边形时，其行号就是源单元号。直接读取可避免 VTK 建立全局单元索引。
    auto& polygons = *grid->GetPolys();
    const auto point_count = grid->GetNumberOfPoints();
    return collect_grid(*grid, "VTP", [&polygons, point_count](vtkIdType index) {
        vtkIdType size = 0;
        const vtkIdType* nodes = nullptr;
        polygons.GetCellAtId(index, size, nodes);
        return checked_cell(point_count, nodes, size, false, "VTP");
    });
}

GridImportData read_vtu_bounded(std::string_view bytes, std::uint64_t max_source_bytes,
                                GridPayloadBudget budget) {
    const auto grid = read_grid<vtkXMLUnstructuredGridReader>(bytes, max_source_bytes, "VTU",
                                                              "UnstructuredGrid", &budget);
    return collect_grid(*grid, "VTU",
                        [&grid](vtkIdType index) { return read_vtu_cell(*grid, index); });
}

GridImportData read_vtp_bounded(std::string_view bytes, std::uint64_t max_source_bytes,
                                GridPayloadBudget budget) {
    const auto grid =
        read_grid<vtkXMLPolyDataReader>(bytes, max_source_bytes, "VTP", "PolyData", &budget);
    if (grid->GetNumberOfCells() != grid->GetNumberOfPolys())
        throw std::runtime_error("VTP supports triangle polygons only");
    auto& polygons = *grid->GetPolys();
    const auto point_count = grid->GetNumberOfPoints();
    return collect_grid(*grid, "VTP", [&polygons, point_count](vtkIdType index) {
        vtkIdType size = 0;
        const vtkIdType* nodes = nullptr;
        polygons.GetCellAtId(index, size, nodes);
        return checked_cell(point_count, nodes, size, false, "VTP");
    });
}

std::string write_fill_vtu(std::string_view bytes, FillVtuMetadata frame,
                           std::uint64_t max_source_bytes) {
    const auto grid =
        read_grid<vtkXMLUnstructuredGridReader>(bytes, max_source_bytes, "VTU", "UnstructuredGrid");
    bool has_volume = false;
    for (vtkIdType index = 0; index < grid->GetNumberOfCells(); ++index)
        has_volume |= read_vtu_cell(*grid, index).tetrahedron;
    if (!has_volume || !std::isfinite(frame.time_s))
        throw std::runtime_error("The Fill frame has no valid volume or time");
    for (vtkIdType index = 0; index < grid->GetNumberOfPoints(); ++index) {
        double point[3];
        grid->GetPoint(index, point);
        for (const double coordinate : point)
            if (!std::isfinite(coordinate * 1000))
                throw std::runtime_error("The Fill frame contains invalid coordinates");
    }
    for (auto* data : {static_cast<vtkFieldData*>(grid->GetPointData()),
                       static_cast<vtkFieldData*>(grid->GetCellData())}) {
        const auto count =
            data == grid->GetPointData() ? grid->GetNumberOfPoints() : grid->GetNumberOfCells();
        for (int index = 0; index < data->GetNumberOfArrays(); ++index) {
            if (data->GetAbstractArray(index)->GetNumberOfTuples() != count)
                throw std::runtime_error("The Fill frame has mismatched field values");
        }
        const auto set_unit = [data](const char* name, const char* unit) {
            if (auto* array = data->GetArray(name);
                array && !array->GetInformation()->Has(vtkDataArray::UNITS_LABEL())) {
                array->GetInformation()->Set(vtkDataArray::UNITS_LABEL(), unit);
            }
        };
        set_unit("fill_fraction", "1");
        set_unit("pressure_gauge_Pa", "Pa");
        set_unit("temperature_K", "K");
    }
    auto& metadata = *grid->GetFieldData();
    vtkNew<vtkDoubleArray> units;
    units->SetName("panta_mm_per_unit");
    units->InsertNextValue(1000);
    metadata.AddArray(units);
    vtkNew<vtkDoubleArray> time;
    time->SetName("TimeValue");
    time->InsertNextValue(frame.time_s);
    metadata.AddArray(time);
    vtkNew<vtkUnsignedLongLongArray> mesh_revision;
    mesh_revision->SetName("panta_mesh_revision");
    mesh_revision->InsertNextValue(frame.revision);
    metadata.AddArray(mesh_revision);
    vtkNew<vtkXMLUnstructuredGridWriter> writer;
    writer->SetInputData(grid);
    writer->SetDataModeToBinary();
    writer->WriteToOutputStringOn();
    if (writer->Write() == 0 || writer->GetOutputString().empty())
        throw std::runtime_error("VTK could not write the Fill frame");
    return writer->GetOutputString();
}

} // namespace panta::vtk_io
