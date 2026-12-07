/// 共用 B-rep 载荷和显示网格派生，保持显示离散化与保存的形状独立。
#include "occt_import.hpp"
#include "shape_repository_internal.hpp"
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <BinTools_FormatVersion.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <ios>
#include <panta/geometry/geometry_import.hpp>
#include <sstream>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace panta::geometry::detail {

/// 各长度单位到毫米的换算系数；kUnknown 记 0 表示无法给出换算元数据
/// （坐标仍由读取器转换为毫米，只是来源单位未知）。
double unit_to_mm(LengthUnit unit) {
    switch (unit) {
    case LengthUnit::kMillimetre:
        return 1.0;
    case LengthUnit::kCentimetre:
        return 10.0;
    case LengthUnit::kMetre:
        return 1000.0;
    case LengthUnit::kKilometre:
        return 1'000'000.0;
    case LengthUnit::kMicron:
        return 0.001;
    case LengthUnit::kInch:
        return 25.4;
    case LengthUnit::kFoot:
        return 304.8;
    case LengthUnit::kMile:
        return 1609344.0;
    case LengthUnit::kMil:
        return 0.0254;
    case LengthUnit::kMicroinch:
        return 0.0000254;
    case LengthUnit::kUnknown:
        return 0.0;
    }
    return 0.0;
}

/// 汇总去重拓扑计数与毫米包围盒；shape 为空时仅记录 has_geometry=false。
void summarize_geometry(const TopoDS_Shape& shape, GeometrySummary& summary,
                        detail::ShapeFaceMap& faces) {
    if (shape.IsNull())
        return;
    summary.has_geometry = true;

    detail::ShapeFaceMap solids;
    detail::ShapeFaceMap edges;
    TopExp::MapShapes(shape, TopAbs_SOLID, solids);
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    TopExp::MapShapes(shape, TopAbs_EDGE, edges);
    summary.solids = static_cast<std::uint32_t>(solids.Extent());
    summary.faces = static_cast<std::uint32_t>(faces.Extent());
    summary.edges = static_cast<std::uint32_t>(edges.Extent());
    Bnd_Box box;
    BRepBndLib::Add(shape, box);
    if (!box.IsVoid()) {
        box.Get(summary.bbox_min[0], summary.bbox_min[1], summary.bbox_min[2], summary.bbox_max[0],
                summary.bbox_max[1], summary.bbox_max[2]);
    }
}

bool can_mesh_solid(const TopoDS_Shape& shape) {
    if (shape.IsNull())
        return false;

    // Importers can wrap a single solid in an assembly. A sibling shape changes the mesh domain.
    TopoDS_Shape solid = shape;
    while (solid.ShapeType() == TopAbs_COMPOUND || solid.ShapeType() == TopAbs_COMPSOLID) {
        if (solid.NbChildren() != 1)
            return false;
        const TopoDS_Iterator child(solid);
        solid = child.Value();
    }
    return solid.ShapeType() == TopAbs_SOLID && BRepCheck_Analyzer(solid).IsValid();
}

static bool append_face_triangles(const TopoDS_Face& face, std::vector<SurfaceTriangle>& output,
                                  bool check_geometry_bounds) {
    TopLoc_Location location;
    const auto& mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull())
        return true;
    Bnd_Box exact_bounds;
    if (check_geometry_bounds && !BRep_Tool::Surface(face).IsNull()) {
        BRepBndLib::AddOptimal(face, exact_bounds, false, true);
        if (std::isfinite(mesh->Deflection()) && mesh->Deflection() > 0.0)
            exact_bounds.Enlarge(mesh->Deflection());
    }
    bool valid = true;
    for (int index = 1; index <= mesh->NbTriangles(); ++index) {
        std::array<int, 3> nodes{};
        mesh->Triangle(index).Get(nodes[0], nodes[1], nodes[2]);
        if (std::ranges::any_of(nodes,
                                [&mesh](int node) { return node < 1 || node > mesh->NbNodes(); })) {
            valid = false;
            continue;
        }
        if (face.Orientation() == TopAbs_REVERSED)
            std::swap(nodes[1], nodes[2]);
        SurfaceTriangle triangle{};
        bool usable = true;
        for (std::size_t vertex = 0; vertex < nodes.size(); ++vertex) {
            const auto point = mesh->Node(nodes[vertex]).Transformed(location.Transformation());
            triangle[vertex] = {point.X(), point.Y(), point.Z()};
            usable = usable && std::isfinite(point.X()) && std::isfinite(point.Y()) &&
                     std::isfinite(point.Z()) &&
                     (exact_bounds.IsVoid() || !exact_bounds.IsOut(point));
        }
        if (usable && triangle[0] != triangle[1] && triangle[1] != triangle[2] &&
            triangle[0] != triangle[2]) {
            output.push_back(triangle);
        } else {
            valid = false;
        }
    }
    return valid;
}

GeometryProjectAsset build_geometry_asset(DecodedShape decoded, std::string_view source_format) {
    GeometryProjectAsset result;
    result.status = decoded.status;
    result.detail = std::move(decoded.detail);
    result.summary = decoded.summary;
    if (result.status != GeometryImportStatus::kNone)
        return result;

    const std::string format(source_format);
    ShapeFaceMap faces;
    summarize_geometry(decoded.shape, result.summary, faces);
    bool exact = false;
    std::vector<TopoDS_Face> missing_preview;
    for (int index = 1; index <= faces.Extent(); ++index) {
        const TopoDS_Face& face = TopoDS::Face(faces(index));
        const auto before = result.triangles.size();
        if (!append_face_triangles(face, result.triangles, true)) {
            result.status = GeometryImportStatus::kParseFailed;
            result.detail = "invalid triangle in the embedded " + format + " surface mesh";
            return result;
        }
        if (!BRep_Tool::Surface(face).IsNull()) {
            exact = true;
            if (result.triangles.size() == before)
                missing_preview.push_back(face);
        } else if (result.triangles.size() == before) {
            result.status = GeometryImportStatus::kEmptyResult;
            result.detail = "a discrete " + format + " face has no usable triangles";
            return result;
        }
    }
    result.embedded_triangle_count = result.triangles.size();
    if (exact) {
        std::ostringstream archive(std::ios::binary);
        BinTools::Write(decoded.shape, archive, true, false, BinTools_FormatVersion_VERSION_4);
        if (!archive) {
            result.status = GeometryImportStatus::kInternalFailure;
            result.detail = "could not serialize the " + format + " geometry";
            return result;
        }
        result.brep = std::move(archive).str();
        result.can_mesh_solid = can_mesh_solid(decoded.shape);
    }
    if (!missing_preview.empty()) {
        // Tessellate a separate shape so display precision cannot change the saved model.
        BRepBuilderAPI_Copy copy(decoded.shape, true, false);
        const auto& min = result.summary.bbox_min;
        const auto& max = result.summary.bbox_max;
        const double span = std::hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]);
        const BRepMesh_IncrementalMesh mesher(copy.Shape(), std::max(span * 0.001, 1e-6));
        for (const auto& face : missing_preview) {
            const auto before = result.triangles.size();
            const auto mapped = copy.ModifiedShape(face);
            if (!mapped.IsNull())
                append_face_triangles(TopoDS::Face(mapped), result.triangles, false);
            if (result.triangles.size() == before) {
                result.status = GeometryImportStatus::kEmptyResult;
                result.detail = "could not tessellate a " + format + " geometry face";
                return result;
            }
        }
    }
    if (result.triangles.empty()) {
        result.status = GeometryImportStatus::kEmptyResult;
        result.detail = format + " contains no displayable faces";
    }
    return result;
}

} // namespace panta::geometry::detail
