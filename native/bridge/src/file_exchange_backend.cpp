#include "file_exchange_backend.hpp"

#include "panta_export_ffi.h"
#include "panta_ffi.h"
#include <QByteArray>
#include <QDir>
#include <QString>
#include <QTemporaryFile>
#include <cstdint>
#include <memory>
#include <panta/geometry/geometry_import.hpp>
#include <panta/vtk_io/xml_grid_import.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

namespace panta::bridge {
namespace {

const char* unit_symbol(geometry::LengthUnit unit) {
    using enum geometry::LengthUnit;
    switch (unit) {
    case kMillimetre:
        return "mm";
    case kCentimetre:
        return "cm";
    case kMetre:
        return "m";
    case kKilometre:
        return "km";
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

ffi::GeometryImportData geometry_import_data(const geometry::GeometryProjectAsset& asset) {
    if (asset.status == geometry::GeometryImportStatus::kPreviewFailed) {
        ffi::GeometryImportData input;
        input.preview_error = asset.detail;
        return input;
    }
    if (asset.status != geometry::GeometryImportStatus::kNone)
        throw std::runtime_error(asset.detail);

    ffi::GeometryImportData input;
    input.coordinates.reserve(asset.triangles.size() * 9);
    input.corner_normals.reserve(asset.corner_normals.size() * 9);
    for (const auto& triangle : asset.triangles) {
        for (const auto& point : triangle) {
            for (const double coordinate : point)
                input.coordinates.push_back(coordinate);
        }
    }
    for (const auto& triangle : asset.corner_normals)
        for (const auto& normal : triangle)
            for (const float component : normal)
                input.corner_normals.push_back(component);
    input.layers.reserve(asset.layers.size());
    for (const auto& layer : asset.layers) {
        ffi::GeometryLayer converted;
        converted.name =
            QString::fromUtf8(layer.name.data(), static_cast<qsizetype>(layer.name.size()))
                .toStdString();
        converted.ranges.reserve(layer.ranges.size());
        for (const auto range : layer.ranges)
            converted.ranges.push_back({range.begin, range.end});
        input.layers.push_back(std::move(converted));
    }
    input.brep.reserve(asset.brep.size());
    for (const auto byte : asset.brep)
        input.brep.push_back(static_cast<std::uint8_t>(byte));
    input.embedded_triangle_count = asset.embedded_triangle_count;
    input.can_mesh_solid = asset.can_mesh_solid;
    input.source_units = unit_symbol(asset.summary.source_unit);
    return input;
}

ffi::GridImportData grid_import_data(const vtk_io::GridImportData& asset) {
    ffi::GridImportData input;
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
        ffi::GridInputScalar data;
        data.name = field.name;
        data.units = field.units;
        data.point_data = field.point_data;
        data.values.reserve(field.values.size());
        for (const auto value : field.values)
            data.values.push_back(value);
        input.fields.push_back(std::move(data));
    }
    for (const auto& field : asset.skipped_arrays)
        input.skipped_arrays.push_back({field.name, field.point_data, field.integer_precision});
    input.point_id_array = asset.point_id_array;
    input.cell_id_array = asset.cell_id_array;
    input.has_coordinate_scale = asset.millimetres_per_unit.has_value();
    input.coordinate_scale_mm = asset.millimetres_per_unit.value_or(0.0);
    input.has_time = asset.time.has_value();
    input.time = asset.time.value_or(0.0);
    return input;
}

} // namespace

ffi::GeometryImportData
NativeFileExchangeBackend::decode_step(rust::Slice<const std::uint8_t> bytes,
                                       std::uint32_t threads) const {
    std::istringstream snapshot(
        std::string(reinterpret_cast<const char*>(bytes.data()), bytes.size()));
    return geometry_import_data(geometry::prepare_step_asset(snapshot, threads));
}

ffi::GeometryImportData
NativeFileExchangeBackend::decode_iges(rust::Slice<const std::uint8_t> bytes,
                                       std::uint32_t threads) const {
    // OCCT 8.0.1 的 IGES reader 需要路径。临时文件只包含 Rust 已读取的来源快照。
    QTemporaryFile snapshot(QDir::temp().filePath(QStringLiteral("panta-iges-XXXXXX.igs")));
    if (!snapshot.open())
        throw std::runtime_error("Could not create IGES snapshot: " +
                                 snapshot.errorString().toStdString());
    const auto size = static_cast<qint64>(bytes.size());
    if (snapshot.write(reinterpret_cast<const char*>(bytes.data()), size) != size ||
        !snapshot.flush())
        throw std::runtime_error("Could not write IGES snapshot: " +
                                 snapshot.errorString().toStdString());
    const auto path = snapshot.fileName().toUtf8();
    snapshot.close();
    return geometry_import_data(geometry::prepare_iges_asset(path.toStdString(), threads));
}

ffi::GridImportData
NativeFileExchangeBackend::decode_vtu(rust::Slice<const std::uint8_t> bytes) const {
    return grid_import_data(vtk_io::read_vtu(
        {reinterpret_cast<const char*>(bytes.data()), bytes.size()}, ffi::vtu_source_byte_limit()));
}

ffi::GridImportData
NativeFileExchangeBackend::decode_vtp(rust::Slice<const std::uint8_t> bytes) const {
    return grid_import_data(vtk_io::read_vtp(
        {reinterpret_cast<const char*>(bytes.data()), bytes.size()}, ffi::vtu_source_byte_limit()));
}

ffi::GridImportData NativeFileExchangeBackend::decode_vtu_bounded(
    rust::Slice<const std::uint8_t> bytes, std::uint64_t available_bytes, std::uint64_t point_bytes,
    std::uint64_t cell_bytes, std::uint64_t scalar_bytes) const {
    return grid_import_data(vtk_io::read_vtu_bounded(
        {reinterpret_cast<const char*>(bytes.data()), bytes.size()}, ffi::vtu_source_byte_limit(),
        {available_bytes, point_bytes, cell_bytes, scalar_bytes}));
}

ffi::GridImportData NativeFileExchangeBackend::decode_vtp_bounded(
    rust::Slice<const std::uint8_t> bytes, std::uint64_t available_bytes, std::uint64_t point_bytes,
    std::uint64_t cell_bytes, std::uint64_t scalar_bytes) const {
    return grid_import_data(vtk_io::read_vtp_bounded(
        {reinterpret_cast<const char*>(bytes.data()), bytes.size()}, ffi::vtu_source_byte_limit(),
        {available_bytes, point_bytes, cell_bytes, scalar_bytes}));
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
