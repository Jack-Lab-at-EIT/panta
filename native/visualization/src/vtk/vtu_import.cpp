#include <cctype>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <optional>
#include <panta/visualization/vtu_import.hpp>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vtkAbstractArray.h>
#include <vtkCallbackCommand.h>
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
#include <vtkSmartPointer.h>
#include <vtkType.h>
#include <vtkUnsignedLongLongArray.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLDataElement.h>
#include <vtkXMLDataParser.h>
#include <vtkXMLUnstructuredGridReader.h>
#include <vtkXMLUnstructuredGridWriter.h>

namespace panta::visualization {
namespace {

constexpr vtkIdType max_entities = 10'000'000;
constexpr std::size_t max_scalar_values = 32'000'000;

std::optional<double> metadata_scalar(vtkFieldData& fields, const char* name) {
    auto* array = fields.GetAbstractArray(name);
    if (!array)
        return std::nullopt;
    auto* data = vtkDataArray::SafeDownCast(array);
    if (!data || data->GetNumberOfComponents() != 1 || data->GetNumberOfTuples() != 1)
        throw std::runtime_error(std::string("Invalid VTU field metadata: ") + name);
    return data->GetTuple1(0);
}

void validate_array_lengths(std::string_view bytes, vtkXMLDataElement* group, vtkIdType tuples,
                            std::size_t& remaining) {
    if (!group)
        return;
    for (int index = 0; index < group->GetNumberOfNestedElements(); ++index) {
        auto* array = group->GetNestedElement(index);
        if (std::string_view(array->GetName()) != "DataArray")
            continue;
        const char* name = array->GetAttribute("Name");
        const std::string message =
            std::string("VTU has the wrong tuple count for ") + (name ? name : "an unnamed field");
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
            throw std::runtime_error("VTU field arrays exceed the import limit");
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

void read_fields(vtkFieldData& arrays, vtkIdType size, bool point_data, std::size_t& remaining,
                 VtuImportData& result) {
    for (int index = 0; index < arrays.GetNumberOfArrays(); ++index) {
        auto* array = arrays.GetAbstractArray(index);
        const char* name = array->GetName();
        auto* data = vtkDataArray::SafeDownCast(array);
        if (data && data->GetNumberOfTuples() != size)
            throw std::runtime_error(std::string("VTU has the wrong tuple count for ") +
                                     (name ? name : "an unnamed field"));
        if (!data || !name || !*name || data->GetNumberOfComponents() != 1) {
            result.skipped_arrays.emplace_back(name && *name ? name : "Unnamed array");
            continue;
        }
        const auto count = static_cast<std::size_t>(size);
        if (count > remaining)
            throw std::runtime_error("VTU scalar arrays exceed the import limit");
        remaining -= count;
        VtuScalar field;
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
            result.skipped_arrays.emplace_back(std::string(name) + " (integer precision)");
            continue;
        }
        result.fields.push_back(std::move(field));
    }
}

vtkSmartPointer<vtkUnstructuredGrid> read_grid(std::string_view bytes,
                                               std::uint64_t max_source_bytes) {
    if (bytes.empty() || bytes.size() > max_source_bytes ||
        bytes.size() > std::numeric_limits<int>::max())
        throw std::runtime_error("VTU size is outside the import limit");

    bool failed = false;
    vtkNew<vtkCallbackCommand> errors;
    errors->SetClientData(&failed);
    errors->SetCallback(
        [](vtkObject*, unsigned long, void* client, void*) { *static_cast<bool*>(client) = true; });
    vtkNew<vtkXMLUnstructuredGridReader> reader;
    reader->AddObserver(vtkCommand::ErrorEvent, errors);
    reader->ReadFromInputStringOn();
    reader->SetBinaryInputString(bytes.data(), static_cast<int>(bytes.size()));
    reader->UpdateInformation();
    if (failed || reader->GetNumberOfPieces() != 1)
        throw std::runtime_error("VTU must contain one unstructured-grid piece");
    reader->SetupUpdateExtent(0, 1, 0);
    const auto point_count = reader->GetNumberOfPoints();
    const auto cell_count = reader->GetNumberOfCells();
    if (failed || point_count <= 0 || cell_count <= 0 || point_count > max_entities ||
        cell_count > max_entities) {
        throw std::runtime_error(
            "VTU must contain one nonempty unstructured grid within the import limits");
    }
    auto* document = reader->GetXMLParser()->GetRootElement();
    auto* dataset = document ? document->FindNestedElementWithName("UnstructuredGrid") : nullptr;
    auto* piece = dataset ? dataset->FindNestedElementWithName("Piece") : nullptr;
    if (!piece)
        throw std::runtime_error("VTU has no unstructured grid piece");
    std::size_t declared_values = max_scalar_values;
    validate_array_lengths(bytes, piece->FindNestedElementWithName("PointData"), point_count,
                           declared_values);
    validate_array_lengths(bytes, piece->FindNestedElementWithName("CellData"), cell_count,
                           declared_values);
    reader->Update();
    auto* grid = reader->GetOutput();
    if (failed || grid->GetNumberOfPoints() != point_count ||
        grid->GetNumberOfCells() != cell_count)
        throw std::runtime_error("VTU could not be decoded completely");

    return grid;
}

VtuCell read_cell(vtkUnstructuredGrid& grid, vtkIdType index) {
    const int type = grid.GetCellType(index);
    if (type != VTK_TRIANGLE && type != VTK_TETRA)
        throw std::runtime_error("Unsupported VTU cell type " + std::to_string(type));
    VtuCell cell;
    cell.tetrahedron = type == VTK_TETRA;
    vtkIdType size = 0;
    const vtkIdType* nodes = nullptr;
    grid.GetCellPoints(index, size, nodes);
    if (size != (cell.tetrahedron ? 4 : 3))
        throw std::runtime_error("VTU cell connectivity length does not match its type");
    for (vtkIdType node = 0; node < size; ++node) {
        if (nodes[node] < 0 || nodes[node] >= grid.GetNumberOfPoints())
            throw std::runtime_error("VTU cell node lies outside the point array");
        cell.nodes[static_cast<std::size_t>(node)] = static_cast<std::uint32_t>(nodes[node]);
    }
    return cell;
}

} // namespace

VtuImportData read_vtu(std::string_view bytes, std::uint64_t max_source_bytes) {
    const auto grid = read_grid(bytes, max_source_bytes);
    const auto point_count = grid->GetNumberOfPoints();
    const auto cell_count = grid->GetNumberOfCells();
    VtuImportData result;
    result.points.resize(static_cast<std::size_t>(point_count));
    for (vtkIdType index = 0; index < point_count; ++index)
        grid->GetPoint(index, result.points[static_cast<std::size_t>(index)].data());
    result.cells.reserve(static_cast<std::size_t>(cell_count));
    for (vtkIdType index = 0; index < cell_count; ++index)
        result.cells.push_back(read_cell(*grid, index));
    std::size_t remaining = max_scalar_values;
    vtkPointData& point_data = *grid->GetPointData();
    vtkCellData& cell_data = *grid->GetCellData();
    read_fields(point_data, point_count, true, remaining, result);
    read_fields(cell_data, cell_count, false, remaining, result);
    result.millimetres_per_unit = metadata_scalar(*grid->GetFieldData(), "panta_mm_per_unit");
    result.time = metadata_scalar(*grid->GetFieldData(), "TimeValue");
    return result;
}

std::string write_fill_vtu(std::string_view bytes, FillVtuMetadata frame,
                           std::uint64_t max_source_bytes) {
    const auto grid = read_grid(bytes, max_source_bytes);
    bool has_volume = false;
    for (vtkIdType index = 0; index < grid->GetNumberOfCells(); ++index)
        has_volume |= read_cell(*grid, index).tetrahedron;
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

} // namespace panta::visualization
