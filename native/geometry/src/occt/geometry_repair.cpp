/// B-rep 检查、有限公差缝合与封闭三角面的实体化。
#include "occt_import.hpp"
#include "shape_repository_internal.hpp"
#include <BRepAlgoAPI_Check.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <BinTools_FormatVersion.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Line.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Handle.hxx>
#include <Standard_Type.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <gp_Pnt.hxx>
#include <ios>
#include <map>
#include <mutex>
#include <panta/geometry/geometry_import.hpp>
#include <set>
#include <span>
#include <sstream>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace panta::geometry {
namespace {

using ShapeMap = detail::ShapeFaceMap;
using EdgeFaceMap = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>,
                                               TopTools_ShapeMapHasher>;

struct TopologyCounts {
    std::uint32_t solids = 0;
    std::uint32_t shells = 0;
    std::uint32_t faces = 0;
    std::uint32_t free_edges = 0;
    std::uint32_t multiple_edges = 0;
};

TopologyCounts topology_counts(const TopoDS_Shape& shape) {
    TopologyCounts counts;
    ShapeMap solids;
    ShapeMap shells;
    ShapeMap faces;
    EdgeFaceMap edge_faces;
    TopExp::MapShapes(shape, TopAbs_SOLID, solids);
    TopExp::MapShapes(shape, TopAbs_SHELL, shells);
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
    counts.solids = static_cast<std::uint32_t>(solids.Extent());
    counts.shells = static_cast<std::uint32_t>(shells.Extent());
    counts.faces = static_cast<std::uint32_t>(faces.Extent());
    for (int index = 1; index <= edge_faces.Extent(); ++index) {
        if (BRep_Tool::Degenerated(TopoDS::Edge(edge_faces.FindKey(index))))
            continue;
        const int uses = edge_faces.FindFromIndex(index).Extent();
        if (uses == 1)
            ++counts.free_edges;
        else if (uses > 2)
            ++counts.multiple_edges;
    }
    return counts;
}

GeometryRepairReport report_shape(const TopoDS_Shape& shape, bool check_self_interference = false) {
    GeometryRepairReport report;
    if (shape.IsNull()) {
        report.kind = GeometryRepairKind::kFailed;
        report.detail = "B-rep payload decoded to a null shape";
        return report;
    }
    const auto counts = topology_counts(shape);
    report.free_edges = counts.free_edges;
    report.multiple_edges = counts.multiple_edges;
    if (counts.solids > 1 || (counts.solids == 0 && counts.shells > 1)) {
        report.kind = GeometryRepairKind::kMultipleBodies;
        report.detail = "shape contains multiple solids or shells; assemblies are not combined";
        return report;
    }
    if (counts.multiple_edges != 0) {
        report.kind = GeometryRepairKind::kInvalidSolid;
        report.detail = "an edge is shared by more than two faces";
        return report;
    }
    if (counts.free_edges != 0) {
        report.kind = GeometryRepairKind::kOpenShell;
        report.detail = "shape contains free boundary edges";
        return report;
    }
    if (counts.solids == 0 && counts.shells == 1) {
        ShapeMap shells;
        TopExp::MapShapes(shape, TopAbs_SHELL, shells);
        if (shells.Extent() == 1 && BRep_Tool::IsClosed(TopoDS::Shell(shells(1)))) {
            report.kind = GeometryRepairKind::kClosedShell;
            report.detail = "one closed shell without a solid";
        } else {
            report.kind = GeometryRepairKind::kOpenShell;
            report.detail = "shell is not topologically closed";
        }
        return report;
    }
    if (counts.solids != 1 || !detail::can_mesh_solid(shape)) {
        report.kind = GeometryRepairKind::kInvalidSolid;
        report.detail = "shape is not one valid closed solid";
        return report;
    }
    GProp_GProps properties;
    BRepGProp::VolumeProperties(shape, properties);
    if (!(properties.Mass() > 0.0) || !std::isfinite(properties.Mass())) {
        report.kind = GeometryRepairKind::kInvalidSolid;
        report.detail = "solid has non-positive or non-finite volume";
        return report;
    }
    if (check_self_interference) {
        BRepAlgoAPI_Check self_intersection_check(shape, false, true);
        if (!self_intersection_check.IsValid()) {
            report.kind = GeometryRepairKind::kInvalidSolid;
            report.detail = "solid has self-intersecting boundaries";
            return report;
        }
    }
    report.kind = GeometryRepairKind::kReady;
    report.detail = "one valid closed solid";
    return report;
}

bool read_brep(std::string_view bytes, TopoDS_Shape& shape, std::string& detail_text) {
    try {
        std::istringstream input(std::string(bytes), std::ios::binary);
        BinTools::Read(shape, input);
        if (shape.IsNull() || !input) {
            detail_text = "invalid binary B-rep v4 payload";
            return false;
        }
        return true;
    } catch (const Standard_Failure& error) {
        detail_text = error.what();
        if (detail_text.empty())
            detail_text = "OCCT rejected the binary B-rep payload";
    } catch (const std::exception& error) {
        detail_text = error.what();
    } catch (...) {
        detail_text = "unknown error decoding binary B-rep payload";
    }
    return false;
}

GeometryRepairCandidate failed_candidate(GeometryRepairReport before, std::string message) {
    GeometryRepairCandidate candidate;
    candidate.before = std::move(before);
    candidate.after.kind = GeometryRepairKind::kFailed;
    candidate.after.detail = std::move(message);
    candidate.asset.status = GeometryImportStatus::kInvalidSolid;
    candidate.asset.detail = candidate.after.detail;
    return candidate;
}

template <typename Operation>
GeometryRepairCandidate run_repair(const char* unknown_error, Operation operation) {
    const std::lock_guard lock(detail::occt_mutex());
    try {
        return operation();
    } catch (const Standard_Failure& error) {
        return failed_candidate({}, error.what());
    } catch (const std::exception& error) {
        return failed_candidate({}, error.what());
    } catch (...) {
        return failed_candidate({}, unknown_error);
    }
}

GeometryProjectAsset asset_from_shape(const TopoDS_Shape& shape) {
    detail::DecodedShape decoded;
    decoded.shape = shape;
    return detail::build_geometry_asset(std::move(decoded), "repaired",
                                        detail::PreviewNormals::kFaceted);
}

GeometryProjectAsset asset_from_faceted_shape(const TopoDS_Shape& shape,
                                              std::span<const SurfaceTriangle> triangles) {
    GeometryProjectAsset asset;
    ShapeMap faces;
    detail::summarize_geometry(shape, asset.summary, faces);
    std::ostringstream archive(std::ios::binary);
    BinTools::Write(shape, archive, true, false, BinTools_FormatVersion_VERSION_4);
    if (!archive) {
        asset.status = GeometryImportStatus::kInternalFailure;
        asset.detail = "could not serialize the faceted solid";
        return asset;
    }
    asset.brep = std::move(archive).str();
    // 调用方在进入此序列化路径前已完成实体与自相交检查。
    asset.can_mesh_solid = true;
    asset.triangles.assign(triangles.begin(), triangles.end());
    asset.embedded_triangle_count = asset.triangles.size();
    return asset;
}

using Point = std::array<double, 3>;
using Edge = std::pair<std::size_t, std::size_t>;

struct TriangleEdgeUse {
    std::size_t triangle = 0;
    std::size_t from = 0;
    std::size_t to = 0;
};

bool supported_face_collection(const TopoDS_Shape& shape, std::string& reason) {
    const auto counts = topology_counts(shape);
    if (counts.solids != 0) {
        reason = "source solids are not repair inputs; solids cannot be grouped or combined";
        return false;
    }
    if (shape.ShapeType() == TopAbs_SHELL && counts.shells == 1)
        return true;
    if (counts.shells > 1) {
        reason = "multiple source shells cannot be sewn implicitly";
        return false;
    }
    if (shape.ShapeType() == TopAbs_COMPOUND && counts.shells == 1) {
        TopoDS_Iterator child(shape);
        if (child.More() && child.Value().ShapeType() == TopAbs_SHELL) {
            child.Next();
            if (!child.More())
                return true;
        }
    }
    reason = "repair requires one explicit shell; loose face groups have ambiguous part provenance";
    return false;
}

TopoDS_Shell single_source_shell(const TopoDS_Shape& shape) {
    if (shape.ShapeType() == TopAbs_SHELL)
        return TopoDS::Shell(shape);
    if (shape.ShapeType() == TopAbs_COMPOUND) {
        TopoDS_Iterator child(shape);
        if (child.More() && child.Value().ShapeType() == TopAbs_SHELL)
            return TopoDS::Shell(child.Value());
    }
    return {};
}

bool finite_point(const gp_Pnt& point) {
    return std::isfinite(point.X()) && std::isfinite(point.Y()) && std::isfinite(point.Z());
}

bool curve_change_within_tolerance(const TopoDS_Edge& source, const TopoDS_Edge& result,
                                   double tolerance_mm) {
    const double source_tolerance = BRep_Tool::Tolerance(source);
    const double result_tolerance = BRep_Tool::Tolerance(result);
    if (!std::isfinite(source_tolerance) || !std::isfinite(result_tolerance) ||
        source_tolerance < 0.0 || result_tolerance < 0.0 || source_tolerance > tolerance_mm ||
        result_tolerance > tolerance_mm)
        return false;
    TopLoc_Location source_location;
    TopLoc_Location result_location;
    double source_first = 0.0;
    double source_last = 0.0;
    double result_first = 0.0;
    double result_last = 0.0;
    const Handle(Geom_Curve) source_curve =
        BRep_Tool::Curve(source, source_location, source_first, source_last);
    const Handle(Geom_Curve) result_curve =
        BRep_Tool::Curve(result, result_location, result_first, result_last);
    if (source_curve.IsNull() || result_curve.IsNull() || !std::isfinite(source_first) ||
        !std::isfinite(source_last) || !std::isfinite(result_first) ||
        !std::isfinite(result_last) || source_last < source_first || result_last < result_first)
        return false;
    if (source_curve == result_curve && source_location.IsEqual(result_location) &&
        source_first == result_first && source_last == result_last)
        return true;
    if (!source_curve->IsKind(STANDARD_TYPE(Geom_Line)) ||
        !result_curve->IsKind(STANDARD_TYPE(Geom_Line)))
        return false;
    gp_Pnt source_start = source_curve->Value(source_first);
    gp_Pnt source_end = source_curve->Value(source_last);
    gp_Pnt result_start = result_curve->Value(result_first);
    gp_Pnt result_end = result_curve->Value(result_last);
    source_start.Transform(source_location.Transformation());
    source_end.Transform(source_location.Transformation());
    result_start.Transform(result_location.Transformation());
    result_end.Transform(result_location.Transformation());
    if (!finite_point(source_start) || !finite_point(source_end) || !finite_point(result_start) ||
        !finite_point(result_end))
        return false;
    const double same_order =
        std::max(source_start.Distance(result_start), source_end.Distance(result_end));
    const double reverse_order =
        std::max(source_start.Distance(result_end), source_end.Distance(result_start));
    return std::min(same_order, reverse_order) <= tolerance_mm;
}

bool face_geometry_change_within_tolerance(const TopoDS_Face& source, const TopoDS_Face& result,
                                           const BRepBuilderAPI_Sewing& sewing, double tolerance_mm,
                                           double& max_vertex_tolerance) {
    const double source_tolerance = BRep_Tool::Tolerance(source);
    const double result_tolerance = BRep_Tool::Tolerance(result);
    if (!std::isfinite(source_tolerance) || !std::isfinite(result_tolerance) ||
        source_tolerance < 0.0 || result_tolerance < 0.0 || source_tolerance > tolerance_mm ||
        result_tolerance > tolerance_mm)
        return false;
    TopLoc_Location source_location;
    TopLoc_Location result_location;
    const Handle(Geom_Surface) source_surface = BRep_Tool::Surface(source, source_location);
    const Handle(Geom_Surface) result_surface = BRep_Tool::Surface(result, result_location);
    if (source_surface.IsNull() || result_surface.IsNull() || source_surface != result_surface ||
        !source_location.IsEqual(result_location))
        return false;
    double source_first_u = 0.0;
    double source_last_u = 0.0;
    double source_first_v = 0.0;
    double source_last_v = 0.0;
    double result_first_u = 0.0;
    double result_last_u = 0.0;
    double result_first_v = 0.0;
    double result_last_v = 0.0;
    BRepTools::UVBounds(source, source_first_u, source_last_u, source_first_v, source_last_v);
    BRepTools::UVBounds(result, result_first_u, result_last_u, result_first_v, result_last_v);
    if (std::array{source_first_u, source_last_u, source_first_v, source_last_v} !=
        std::array{result_first_u, result_last_u, result_first_v, result_last_v})
        return false;

    ShapeMap source_vertices;
    ShapeMap result_vertices;
    TopExp::MapShapes(source, TopAbs_VERTEX, source_vertices);
    TopExp::MapShapes(result, TopAbs_VERTEX, result_vertices);
    if (source_vertices.Extent() == 0 || result_vertices.Extent() == 0)
        return false;
    std::set<int> matched_vertices;
    for (int index = 1; index <= source_vertices.Extent(); ++index) {
        const TopoDS_Shape& source_vertex = source_vertices(index);
        const TopoDS_Shape mapped = sewing.ModifiedSubShape(source_vertex);
        const TopoDS_Shape result_vertex = mapped.IsNull() ? source_vertex : mapped;
        const int result_index = result_vertices.FindIndex(result_vertex);
        if (result_index == 0 || !matched_vertices.insert(result_index).second)
            return false;
        const auto original_point = BRep_Tool::Pnt(TopoDS::Vertex(source_vertex));
        const auto repaired_point = BRep_Tool::Pnt(TopoDS::Vertex(result_vertex));
        const double original_tolerance = BRep_Tool::Tolerance(TopoDS::Vertex(source_vertex));
        const double repaired_tolerance = BRep_Tool::Tolerance(TopoDS::Vertex(result_vertex));
        if (!finite_point(original_point) || !finite_point(repaired_point) ||
            !std::isfinite(original_tolerance) || !std::isfinite(repaired_tolerance) ||
            original_tolerance < 0.0 || repaired_tolerance < 0.0 ||
            original_tolerance > tolerance_mm || repaired_tolerance > tolerance_mm ||
            original_point.Distance(repaired_point) > tolerance_mm)
            return false;
        max_vertex_tolerance = std::max(max_vertex_tolerance, repaired_tolerance);
    }
    if (matched_vertices.size() != static_cast<std::size_t>(result_vertices.Extent()))
        return false;

    ShapeMap source_edges;
    ShapeMap result_edges;
    TopExp::MapShapes(source, TopAbs_EDGE, source_edges);
    TopExp::MapShapes(result, TopAbs_EDGE, result_edges);
    if (source_edges.Extent() == 0 || result_edges.Extent() == 0)
        return false;
    std::set<int> matched_edges;
    for (int index = 1; index <= source_edges.Extent(); ++index) {
        const TopoDS_Shape& source_edge = source_edges(index);
        const TopoDS_Shape mapped = sewing.ModifiedSubShape(source_edge);
        const TopoDS_Shape result_edge = mapped.IsNull() ? source_edge : mapped;
        const int result_index = result_edges.FindIndex(result_edge);
        if (result_index == 0 || !matched_edges.insert(result_index).second ||
            !curve_change_within_tolerance(TopoDS::Edge(source_edge), TopoDS::Edge(result_edge),
                                           tolerance_mm))
            return false;
    }
    return matched_edges.size() == static_cast<std::size_t>(result_edges.Extent());
}

bool bounds_change_within_tolerance(const TopoDS_Shape& source, const TopoDS_Shape& result,
                                    double tolerance_mm) {
    Bnd_Box source_bounds;
    Bnd_Box result_bounds;
    BRepBndLib::AddOptimal(source, source_bounds, false, false);
    BRepBndLib::AddOptimal(result, result_bounds, false, false);
    if (source_bounds.IsVoid() || result_bounds.IsVoid())
        return false;
    std::array<double, 6> source_values{};
    std::array<double, 6> result_values{};
    source_bounds.Get(source_values[0], source_values[1], source_values[2], source_values[3],
                      source_values[4], source_values[5]);
    result_bounds.Get(result_values[0], result_values[1], result_values[2], result_values[3],
                      result_values[4], result_values[5]);
    for (std::size_t index = 0; index < source_values.size(); ++index)
        if (!std::isfinite(source_values[index]) || !std::isfinite(result_values[index]) ||
            std::abs(source_values[index] - result_values[index]) > tolerance_mm)
            return false;
    return true;
}

bool finite_triangle(const SurfaceTriangle& triangle) {
    for (const auto& point : triangle)
        for (const double coordinate : point)
            if (!std::isfinite(coordinate))
                return false;
    const auto& a = triangle[0];
    const auto& b = triangle[1];
    const auto& c = triangle[2];
    const std::array<double, 3> u{b[0] - a[0], b[1] - a[1], b[2] - a[2]};
    const std::array<double, 3> v{c[0] - a[0], c[1] - a[1], c[2] - a[2]};
    const std::array<double, 3> normal{u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2],
                                       u[0] * v[1] - u[1] * v[0]};
    return std::hypot(normal[0], normal[1], normal[2]) > 0.0 && triangle[0] != triangle[1] &&
           triangle[1] != triangle[2] && triangle[2] != triangle[0];
}

bool validate_triangle_shell(std::span<const SurfaceTriangle> triangles, std::string& message) {
    if (triangles.size() < 4) {
        message = "at least four triangles are required for a closed shell";
        return false;
    }
    std::map<Point, std::size_t> vertex_ids;
    std::map<Edge, std::vector<TriangleEdgeUse>> edges;
    for (std::size_t triangle_index = 0; triangle_index < triangles.size(); ++triangle_index) {
        const auto& triangle = triangles[triangle_index];
        if (!finite_triangle(triangle)) {
            message = "triangle soup contains non-finite or degenerate coordinates";
            return false;
        }
        std::array<std::size_t, 3> vertices{};
        for (std::size_t corner = 0; corner < 3; ++corner) {
            const auto [it, inserted] = vertex_ids.emplace(triangle[corner], vertex_ids.size());
            static_cast<void>(inserted);
            vertices[corner] = it->second;
        }
        for (std::size_t corner = 0; corner < 3; ++corner) {
            const std::size_t from = vertices[corner];
            const std::size_t to = vertices[(corner + 1) % 3];
            edges[{std::min(from, to), std::max(from, to)}].push_back({triangle_index, from, to});
        }
    }
    std::vector<std::vector<std::size_t>> adjacent(triangles.size());
    for (const auto& [edge, uses] : edges) {
        static_cast<void>(edge);
        if (uses.size() != 2) {
            message = uses.size() == 1 ? "triangle soup is open" : "triangle soup is non-manifold";
            return false;
        }
        if (uses[0].from != uses[1].to || uses[0].to != uses[1].from) {
            message = "triangle winding is inconsistent across a shared edge";
            return false;
        }
        adjacent[uses[0].triangle].push_back(uses[1].triangle);
        adjacent[uses[1].triangle].push_back(uses[0].triangle);
    }
    std::vector<bool> seen(triangles.size(), false);
    std::vector<std::size_t> pending{0};
    seen[0] = true;
    while (!pending.empty()) {
        const auto current = pending.back();
        pending.pop_back();
        for (const auto next : adjacent[current])
            if (!seen[next]) {
                seen[next] = true;
                pending.push_back(next);
            }
    }
    if (std::ranges::any_of(seen, [](bool value) { return !value; })) {
        message = "triangle soup contains disconnected components";
        return false;
    }
    return true;
}

} // namespace

GeometryRepairReport inspect_brep(std::string_view brep) {
    const std::lock_guard lock(detail::occt_mutex());
    try {
        TopoDS_Shape shape;
        std::string failure;
        if (!read_brep(brep, shape, failure))
            return GeometryRepairReport{GeometryRepairKind::kFailed, 0, 0, std::move(failure)};
        auto report = report_shape(shape);
        if ((report.kind == GeometryRepairKind::kOpenShell ||
             report.kind == GeometryRepairKind::kClosedShell) &&
            !supported_face_collection(shape, failure)) {
            report.kind = GeometryRepairKind::kUnsupported;
            report.detail = std::move(failure);
        }
        return report;
    } catch (const Standard_Failure& error) {
        const std::string message = error.what();
        return {GeometryRepairKind::kFailed, 0, 0,
                message.empty() ? "OCCT failed while inspecting the B-rep payload" : message};
    } catch (const std::exception& error) {
        return {GeometryRepairKind::kFailed, 0, 0, error.what()};
    } catch (...) {
        return {GeometryRepairKind::kFailed, 0, 0, "unknown exception while inspecting B-rep"};
    }
}

GeometryRepairCandidate sew_brep(std::string_view brep, double tolerance_mm) {
    return run_repair("unknown exception while sewing B-rep", [&] {
        TopoDS_Shape source;
        std::string failure;
        if (!read_brep(brep, source, failure))
            return failed_candidate({GeometryRepairKind::kFailed, 0, 0, failure}, failure);
        const auto before = report_shape(source);
        if (!std::isfinite(tolerance_mm) || tolerance_mm < 0.001 || tolerance_mm > 0.10)
            return failed_candidate(before,
                                    "sewing tolerance must be finite and in [0.001, 0.10] mm");
        if (before.kind == GeometryRepairKind::kReady)
            return failed_candidate(before, "input is already a valid solid; no repair was needed");
        if (before.kind == GeometryRepairKind::kMultipleBodies)
            return failed_candidate(before, "multiple bodies cannot be combined by sewing");
        if (before.multiple_edges != 0)
            return failed_candidate(before, "non-manifold source edges are not repairable");
        std::string unsupported_reason;
        if (!supported_face_collection(source, unsupported_reason))
            return failed_candidate(before, std::move(unsupported_reason));
        const bool already_closed = before.kind == GeometryRepairKind::kClosedShell;
        const TopoDS_Shell source_shell = single_source_shell(source);
        if (source_shell.IsNull())
            return failed_candidate(before, "repair input does not contain one explicit shell");
        ShapeMap source_faces;
        TopExp::MapShapes(source, TopAbs_FACE, source_faces);
        if (source_faces.Extent() == 0)
            return failed_candidate(before, "input contains no faces to sew");
        for (int index = 1; index <= source_faces.Extent(); ++index)
            if (BRep_Tool::Surface(TopoDS::Face(source_faces(index))).IsNull())
                return failed_candidate(before, "discrete faces cannot be sewn as exact geometry");

        BRepBuilderAPI_Sewing sewing(tolerance_mm, true, true, true, false);
        TopoDS_Shape sewn;
        if (already_closed) {
            // 闭合壳沿用原边，保留网格划分所用的裁剪曲线。
            sewn = source_shell;
        } else {
            sewing.Add(source_shell);
            sewing.Perform();
            sewn = sewing.SewedShape();
        }
        if (sewn.IsNull())
            return failed_candidate(before, "sewing produced no shape");
        ShapeMap sewn_faces;
        TopExp::MapShapes(sewn, TopAbs_FACE, sewn_faces);
        if (sewn_faces.Extent() != source_faces.Extent())
            return failed_candidate(before, "sewing changed the source face count");
        std::set<int> retained_face_indices;
        double max_vertex_tolerance = 0.0;
        for (int index = 1; index <= source_faces.Extent(); ++index) {
            const TopoDS_Shape mapped = sewing.ModifiedSubShape(source_faces(index));
            const TopoDS_Shape retained = mapped.IsNull() ? source_faces(index) : mapped;
            const int sewn_index = sewn_faces.FindIndex(retained);
            if (sewn_index == 0 || !retained_face_indices.insert(sewn_index).second)
                return failed_candidate(before,
                                        "sewing did not preserve every source face exactly once");
            if (!face_geometry_change_within_tolerance(TopoDS::Face(source_faces(index)),
                                                       TopoDS::Face(retained), sewing, tolerance_mm,
                                                       max_vertex_tolerance))
                return failed_candidate(before, "source geometry change exceeds tolerance or "
                                                "cannot be proven within tolerance");
        }
        const auto counts = topology_counts(sewn);
        if (counts.shells != 1 || counts.solids != 0)
            return failed_candidate(before,
                                    "sewing must produce exactly one shell without nested bodies");
        BRepBuilderAPI_MakeSolid make_solid(TopoDS::Shell(sewn));
        if (!make_solid.IsDone())
            return failed_candidate(before, "could not make a solid from the sewn shell");
        TopoDS_Solid solid = make_solid.Solid();
        if (!BRepLib::OrientClosedSolid(solid))
            return failed_candidate(before, "could not orient the repaired solid outward");
        if (max_vertex_tolerance > tolerance_mm)
            return failed_candidate(before,
                                    "finalized vertex tolerance exceeds the selected tolerance");
        if (!bounds_change_within_tolerance(source, solid, tolerance_mm))
            return failed_candidate(before,
                                    "repaired solid bounds changed beyond the selected tolerance");
        auto after = report_shape(solid, true);
        if (after.kind != GeometryRepairKind::kReady)
            return failed_candidate(before, after.detail);
        auto asset = asset_from_shape(solid);
        if (asset.status == GeometryImportStatus::kPreviewFailed)
            return GeometryRepairCandidate{std::move(asset), before, std::move(after)};
        if (asset.status != GeometryImportStatus::kNone || !asset.can_mesh_solid)
            return failed_candidate(
                before, asset.detail.empty() ? "could not serialize repaired solid" : asset.detail);
        return GeometryRepairCandidate{std::move(asset), before, std::move(after)};
    });
}

GeometryRepairCandidate build_faceted_solid(std::span<const SurfaceTriangle> triangles) {
    if (triangles.size() > kMaxFacetedRepairTriangles) {
        GeometryRepairReport before;
        before.kind = GeometryRepairKind::kUnsupported;
        before.detail = "triangle soup is not yet a solid";
        return failed_candidate(before, "faceted repair is limited to " +
                                            std::to_string(kMaxFacetedRepairTriangles) +
                                            " triangles");
    }
    return run_repair("unknown exception while building faceted solid", [&] {
        GeometryRepairReport before;
        before.kind = GeometryRepairKind::kUnsupported;
        before.detail = "triangle soup is not yet a solid";
        std::string failure;
        if (!validate_triangle_shell(triangles, failure))
            return failed_candidate(before, std::move(failure));
        BRepBuilderAPI_Sewing sewing(0.0, true, true, true, false);
        for (const auto& triangle : triangles) {
            BRepBuilderAPI_MakePolygon polygon;
            for (const auto& point : triangle)
                polygon.Add(gp_Pnt(point[0], point[1], point[2]));
            polygon.Close();
            if (!polygon.IsDone())
                return failed_candidate(before, "could not create a triangle wire");
            BRepBuilderAPI_MakeFace face(polygon.Wire());
            if (!face.IsDone())
                return failed_candidate(before, "could not create a planar triangle face");
            sewing.Add(face.Face());
        }
        sewing.Perform();
        const TopoDS_Shape shell_shape = sewing.SewedShape();
        ShapeMap shells;
        ShapeMap faces;
        TopExp::MapShapes(shell_shape, TopAbs_SHELL, shells);
        TopExp::MapShapes(shell_shape, TopAbs_FACE, faces);
        if (shells.Extent() != 1 || faces.Extent() != static_cast<int>(triangles.size()))
            return failed_candidate(
                before, "triangle sewing changed the face set or produced multiple shells");
        TopoDS_Shell shell = TopoDS::Shell(shells(1));
        if (!BRep_Tool::IsClosed(shell))
            return failed_candidate(before, "triangle sewing left an open shell");
        BRepBuilderAPI_MakeSolid make_solid(shell);
        if (!make_solid.IsDone())
            return failed_candidate(before, "could not make a solid from the triangle shell");
        TopoDS_Solid solid = make_solid.Solid();
        if (!BRepLib::OrientClosedSolid(solid))
            return failed_candidate(before, "could not orient the faceted solid outward");
        const auto after = report_shape(solid, true);
        if (after.kind != GeometryRepairKind::kReady)
            return failed_candidate(before, after.detail);
        auto asset = asset_from_faceted_shape(solid, triangles);
        if (asset.status != GeometryImportStatus::kNone || !asset.can_mesh_solid)
            return failed_candidate(
                before, asset.detail.empty() ? "could not serialize faceted solid" : asset.detail);
        return GeometryRepairCandidate{std::move(asset), before, after};
    });
}

} // namespace panta::geometry
