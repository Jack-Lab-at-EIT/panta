/// 交换读取器与工程几何共用的 OCCT 实现契约。
#pragma once

#include "shape_repository_internal.hpp"
#include <TopoDS_Shape.hxx>
#include <cstdint>
#include <exception>
#include <mutex>
#include <panta/geometry/geometry_import.hpp>
#include <string>
#include <string_view>
#include <vector>

class STEPControl_Reader;

namespace panta::geometry::detail {

struct DecodedLayer {
    std::string name;
    ShapeFaceMap faces;
};

struct DecodedShape {
    GeometryImportStatus status = GeometryImportStatus::kNone;
    std::string detail;
    GeometrySummary summary;
    TopoDS_Shape shape;
    std::vector<DecodedLayer> layers;
};

enum class PreviewNormals : std::uint8_t { kCadSurface, kFaceted };

/// 读取器、几何资产和临时形状仓库共用一把锁。IGES 翻译器使用 OCCT 全局状态。
std::mutex& occt_mutex();

template <typename Result> Result run_import(const char* unknown_error, auto operation) {
    const std::lock_guard lock(occt_mutex());
    try {
        return operation();
    } catch (const std::exception& error) {
        Result result;
        result.status = GeometryImportStatus::kInternalFailure;
        result.detail = error.what();
        return result;
    } catch (...) {
        Result result;
        result.status = GeometryImportStatus::kInternalFailure;
        result.detail = unknown_error;
        return result;
    }
}

/// 下列实现只能在持有 OCCT 锁时调用。
double unit_to_mm(LengthUnit unit);
void summarize_geometry(const TopoDS_Shape& shape, GeometrySummary& summary, ShapeFaceMap& faces);
bool can_mesh_solid(const TopoDS_Shape& shape);
GeometryImportResult register_shape(DecodedShape decoded, bool require_solid);
GeometryProjectAsset build_geometry_asset(DecodedShape decoded, std::string_view source_format,
                                          PreviewNormals normals = PreviewNormals::kCadSurface,
                                          std::uint32_t preview_threads = 1);
std::vector<DecodedLayer> step_layers(const STEPControl_Reader& reader, const TopoDS_Shape& shape);

} // namespace panta::geometry::detail
