/// STEPControl 的读取与写出适配，工程资产构建由共用几何模块负责。
#include "occt_import.hpp"
#include <BinTools.hxx>
#include <DESTEP_Parameters.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <NCollection_Sequence.hxx>
#include <STEPControl_Reader.hxx>
#include <STEPControl_StepModelType.hxx>
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <TCollection_AsciiString.hxx>
#include <TopoDS_Shape.hxx>
#include <cstdint>
#include <filesystem>
#include <istream>
#include <mutex>
#include <panta/geometry/geometry_import.hpp>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>

namespace panta::geometry {
namespace {

/// FileUnits 输出的 STEP 长度单位名（小写 ISO 拼写，实测见任务 009）。
LengthUnit length_unit_from_name(std::string_view name) {
    if (name == "millimetre")
        return LengthUnit::kMillimetre;
    if (name == "centimetre")
        return LengthUnit::kCentimetre;
    if (name == "metre")
        return LengthUnit::kMetre;
    if (name == "kilometre")
        return LengthUnit::kKilometre;
    if (name == "micron")
        return LengthUnit::kMicron;
    if (name == "inch")
        return LengthUnit::kInch;
    if (name == "foot")
        return LengthUnit::kFoot;
    if (name == "mile")
        return LengthUnit::kMile;
    if (name == "mil")
        return LengthUnit::kMil;
    if (name == "microinch")
        return LengthUnit::kMicroinch;
    return LengthUnit::kUnknown;
}

/// 从 FileUnits 的长度单位名序列取源单位：全部条目一致且可识别才返回该
/// 单位；序列为空、名称未识别或混合单位均按 kUnknown 处理。
LengthUnit source_length_unit(const NCollection_Sequence<TCollection_AsciiString>& names) {
    if (names.IsEmpty())
        return LengthUnit::kUnknown;
    LengthUnit unit = length_unit_from_name(names.First().ToCString());
    if (unit == LengthUnit::kUnknown)
        return LengthUnit::kUnknown;
    for (const auto& name : names) {
        if (length_unit_from_name(name.ToCString()) != unit)
            return LengthUnit::kUnknown;
    }
    return unit;
}

detail::DecodedShape read_step(auto read, bool capture_layers = false) {
    detail::DecodedShape result;
    // 读取器逐次新建：失败路径不残留会话状态，重复导入互不影响。
    STEPControl_Reader reader;
    switch (read(reader)) {
    case IFSelect_RetDone:
        break;
    case IFSelect_RetVoid:
        result.status = GeometryImportStatus::kEmptyModel;
        result.detail = "STEP reading completed without producing a model";
        return result;
    case IFSelect_RetError:
        result.status = GeometryImportStatus::kFileUnreadable;
        result.detail = "STEP reader rejected the input";
        return result;
    case IFSelect_RetFail:
        result.status = GeometryImportStatus::kParseFailed;
        result.detail = "STEP reader failed to parse the input";
        return result;
    case IFSelect_RetStop:
        result.status = GeometryImportStatus::kParseFailed;
        result.detail = "STEP reader stopped before producing a complete model";
        return result;
    }

    // 源单位来自文件内的长度单位名；FileUnits 只在读取成功的模型上
    // 安全（损坏文件上实测会段错误），因此置于 RetDone 分支之后。
    NCollection_Sequence<TCollection_AsciiString> length_names;
    NCollection_Sequence<TCollection_AsciiString> angle_names;
    NCollection_Sequence<TCollection_AsciiString> solid_angle_names;
    reader.FileUnits(length_names, angle_names, solid_angle_names);
    result.summary.source_unit = source_length_unit(length_names);
    result.summary.source_unit_to_mm = detail::unit_to_mm(result.summary.source_unit);

    result.summary.roots_total = static_cast<std::uint32_t>(reader.NbRootsForTransfer());
    result.summary.roots_transferred = static_cast<std::uint32_t>(reader.TransferRoots());
    if (result.summary.roots_total == 0 || result.summary.roots_transferred == 0) {
        result.status = GeometryImportStatus::kEmptyModel;
        result.detail = "no transferable root produced a shape";
        return result;
    }
    if (result.summary.roots_transferred < result.summary.roots_total) {
        result.status = GeometryImportStatus::kTransferIncomplete;
        result.detail = "some transferable roots failed to convert";
    }

    const TopoDS_Shape shape = reader.OneShape();
    if (shape.IsNull()) {
        result.status = GeometryImportStatus::kEmptyResult;
        result.detail = "transferred shapes collapsed to a null shape";
        return result;
    }
    result.shape = shape;
    if (capture_layers)
        result.layers = detail::step_layers(reader, shape);
    return result;
}

} // namespace

GeometryImportResult import_step(const std::filesystem::path& file) {
    return detail::run_import<GeometryImportResult>("unknown exception while importing STEP", [&] {
        return detail::register_shape(read_step([&](STEPControl_Reader& reader) {
                                          return reader.ReadFile(file.string().c_str());
                                      }),
                                      false);
    });
}

GeometryImportResult import_step_solid(std::istream& source) {
    return detail::run_import<GeometryImportResult>("unknown exception while importing STEP", [&] {
        return detail::register_shape(read_step([&](STEPControl_Reader& reader) {
                                          return reader.ReadStream("source.step", source);
                                      }),
                                      true);
    });
}

GeometryProjectAsset prepare_step_asset(std::istream& source) {
    return detail::run_import<GeometryProjectAsset>("unknown exception while preparing STEP", [&] {
        return detail::build_geometry_asset(read_step(
                                                [&](STEPControl_Reader& reader) {
                                                    const DESTEP_Parameters parameters;
                                                    return reader.ReadStream("source.step",
                                                                             parameters, source);
                                                },
                                                true),
                                            "STEP");
    });
}

std::string write_step_from_brep(std::string_view brep) {
    const std::lock_guard<std::mutex> lock(detail::occt_mutex());
    try {
        std::istringstream source{std::string(brep)};
        TopoDS_Shape shape;
        BinTools::Read(shape, source);
        if (shape.IsNull() || !source)
            throw std::runtime_error("Invalid stored B-rep geometry");
        STEPControl_Writer writer;
        const DESTEP_Parameters parameters;
        if (writer.Transfer(shape, STEPControl_AsIs, parameters) != IFSelect_RetDone)
            throw std::runtime_error("OCCT could not translate the B-rep to STEP");
        std::ostringstream output;
        if (writer.WriteStream(output) != IFSelect_RetDone || !output)
            throw std::runtime_error("OCCT could not write the STEP model");
        return std::move(output).str();
    } catch (const Standard_Failure& error) {
        throw std::runtime_error(error.what());
    }
}

} // namespace panta::geometry
