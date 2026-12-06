#include "file_exchange_backend.hpp"

#include "panta_export_ffi.h"
#include "panta_ffi.h"
#include <cstdint>
#include <memory>
#include <panta/geometry/step_import.hpp>
#include <panta/vtk_io/vtu_import.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

namespace panta::bridge {
namespace {

const char* step_unit(geometry::LengthUnit unit) {
    using enum geometry::LengthUnit;
    switch (unit) {
    case kMillimetre:
        return "mm";
    case kCentimetre:
        return "cm";
    case kMetre:
        return "m";
    case kMicron:
        return "µm";
    case kInch:
        return "in";
    case kFoot:
        return "ft";
    case kMile:
        return "mi";
    case kMil:
        return "mil";
    case kMicroinch:
        return "µin";
    case kUnknown:
        return "";
    }
    return "";
}

} // namespace

ffi::StepImportData
NativeFileExchangeBackend::decode_step(rust::Slice<const std::uint8_t> bytes) const {
    std::istringstream snapshot(
        std::string(reinterpret_cast<const char*>(bytes.data()), bytes.size()));
    const auto asset = geometry::prepare_step_asset(snapshot);
    if (asset.status != geometry::StepImportStatus::kNone)
        throw std::runtime_error(asset.detail);

    ffi::StepImportData input;
    input.coordinates.reserve(asset.triangles.size() * 9);
    for (const auto& triangle : asset.triangles) {
        for (const auto& point : triangle) {
            for (const double coordinate : point)
                input.coordinates.push_back(coordinate);
        }
    }
    input.brep.reserve(asset.brep.size());
    for (const auto byte : asset.brep)
        input.brep.push_back(static_cast<std::uint8_t>(byte));
    input.embedded_triangle_count = asset.embedded_triangle_count;
    input.can_mesh_solid = asset.can_mesh_solid;
    input.source_units = step_unit(asset.summary.source_unit);
    return input;
}

ffi::VtuImportData
NativeFileExchangeBackend::decode_vtu(rust::Slice<const std::uint8_t> bytes) const {
    const auto asset = vtk_io::read_vtu(
        std::string_view(reinterpret_cast<const char*>(bytes.data()), bytes.size()),
        ffi::vtu_source_byte_limit());

    ffi::VtuImportData input;
    input.coordinates.reserve(asset.points.size() * 3);
    for (const auto& point : asset.points) {
        for (const auto coordinate : point)
            input.coordinates.push_back(coordinate);
    }
    input.cells.reserve(asset.cells.size());
    for (const auto& cell : asset.cells)
        input.cells.push_back({cell.nodes, cell.tetrahedron});
    input.fields.reserve(asset.fields.size());
    for (const auto& field : asset.fields) {
        ffi::VtuInputScalar data;
        data.name = field.name;
        data.units = field.units;
        data.point_data = field.point_data;
        data.values.reserve(field.values.size());
        for (const auto value : field.values)
            data.values.push_back(value);
        input.fields.push_back(std::move(data));
    }
    for (const auto& field : asset.skipped_arrays)
        input.skipped_arrays.push_back(rust::String(field));
    input.has_coordinate_scale = asset.millimetres_per_unit.has_value();
    input.coordinate_scale_mm = asset.millimetres_per_unit.value_or(0.0);
    input.has_time = asset.time.has_value();
    input.time = asset.time.value_or(0.0);
    return input;
}

std::unique_ptr<std::string>
NativeFileExchangeBackend::encode_step(rust::Slice<const std::uint8_t> brep) const {
    return std::make_unique<std::string>(
        geometry::write_step_from_brep({reinterpret_cast<const char*>(brep.data()), brep.size()}));
}

std::unique_ptr<std::string>
NativeFileExchangeBackend::encode_fill_vtu(rust::Slice<const std::uint8_t> bytes, double time,
                                           std::uint64_t revision) const {
    return std::make_unique<std::string>(
        vtk_io::write_fill_vtu({reinterpret_cast<const char*>(bytes.data()), bytes.size()},
                               {time, revision}, ffi::vtu_source_byte_limit()));
}

} // namespace panta::bridge
