/// OCCT IGES 读取、来源单位和目录项诊断。
#include "occt_import.hpp"
#include <IFSelect_ReturnStatus.hxx>
#include <IGESControl_Reader.hxx>
#include <IGESData_GlobalSection.hxx>
#include <IGESData_IGESEntity.hxx>
#include <IGESData_IGESModel.hxx>
#include <Standard_Handle.hxx>
#include <TopoDS_Shape.hxx>
#include <cstdint>
#include <panta/geometry/geometry_import.hpp>
#include <string>
#include <string_view>

namespace panta::geometry {
namespace {

LengthUnit source_unit(int flag) {
    using enum LengthUnit;
    switch (flag) {
    case 1:
        return kInch;
    case 2:
        return kMillimetre;
    case 4:
        return kFoot;
    case 5:
        return kMile;
    case 6:
        return kMetre;
    case 7:
        return kKilometre;
    case 8:
        return kMil;
    case 9:
        return kMicron;
    case 10:
        return kCentimetre;
    case 11:
        return kMicroinch;
    default:
        return kUnknown;
    }
}

detail::DecodedShape read_iges(std::string_view snapshot_path) {
    detail::DecodedShape result;
    IGESControl_Reader reader;
    const auto status = reader.ReadFile(std::string(snapshot_path).c_str());
    if (status != IFSelect_RetDone) {
        result.status = status == IFSelect_RetError ? GeometryImportStatus::kFileUnreadable
                                                    : GeometryImportStatus::kParseFailed;
        result.detail = "IGES reader could not load the source";
        return result;
    }
    const auto model = reader.IGESModel();
    if (model.IsNull() || model->NbEntities() == 0) {
        result.status = GeometryImportStatus::kEmptyModel;
        result.detail = "IGES contains no model entities";
        return result;
    }

    auto& header = model->ChangeGlobalSection();
    result.summary.source_unit = source_unit(header.UnitFlag());
    if (result.summary.source_unit == LengthUnit::kUnknown) {
        result.status = GeometryImportStatus::kParseFailed;
        result.detail =
            "IGES uses an unsupported length unit (flag " + std::to_string(header.UnitFlag()) + ")";
        return result;
    }
    result.summary.source_unit_to_mm = detail::unit_to_mm(result.summary.source_unit);
    header.SetCascadeUnit(1.0);

    const int roots = reader.NbRootsForTransfer();
    if (roots <= 0) {
        result.status = GeometryImportStatus::kEmptyModel;
        result.detail = "IGES contains no transferable roots";
        return result;
    }
    result.summary.roots_total = static_cast<std::uint32_t>(roots);
    for (int root = 1; root <= roots; ++root) {
        if (!reader.TransferOneRoot(root) || reader.Shape(reader.NbShapes()).IsNull()) {
            result.status = GeometryImportStatus::kTransferIncomplete;
            result.detail = "IGES root " + std::to_string(root);
            const auto entity = occ::down_cast<IGESData_IGESEntity>(reader.RootForTransfer(root));
            if (!entity.IsNull())
                result.detail += " (directory entry D" + std::to_string(model->DNum(entity)) + ")";
            result.detail += " did not produce a shape";
            return result;
        }
        ++result.summary.roots_transferred;
    }
    result.shape = reader.OneShape();
    if (result.shape.IsNull()) {
        result.status = GeometryImportStatus::kEmptyResult;
        result.detail = "IGES contains no transferred geometry";
    }
    return result;
}

} // namespace

GeometryProjectAsset prepare_iges_asset(std::string_view snapshot_path,
                                        std::uint32_t preview_threads) {
    return detail::run_import<GeometryProjectAsset>("unknown exception while importing IGES", [&] {
        auto asset = detail::build_geometry_asset(
            read_iges(snapshot_path), "IGES", detail::PreviewNormals::kCadSurface, preview_threads);
        if (asset.status == GeometryImportStatus::kNone && asset.brep.empty()) {
            asset.status = GeometryImportStatus::kEmptyResult;
            asset.detail = "IGES contains no exact B-rep faces";
        }
        return asset;
    });
}

} // namespace panta::geometry
