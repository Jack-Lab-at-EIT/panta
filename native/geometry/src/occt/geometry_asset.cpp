/// 共用 B-rep 载荷和显示网格派生，保持显示离散化与保存的形状独立。
#include "occt_import.hpp"
#include "shape_repository_internal.hpp"
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <BinTools_FormatVersion.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IMeshData_Status.hxx>
#include <IMeshTools_Parameters.hxx>
#include <OSD_Parallel.hxx>
#include <OSD_ThreadPool.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Handle.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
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

namespace {

double triangle_area_twice(const SurfaceTriangle& triangle) {
    const auto& [a, b, c] = triangle;
    const gp_Vec ab(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    const gp_Vec ac(c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    const auto cross = ab.Crossed(ac);
    return std::hypot(cross.X(), cross.Y(), cross.Z());
}

std::vector<SurfaceNormal> sample_face_normals(const TopoDS_Face& face,
                                               const Poly_Triangulation& mesh) {
    if (!mesh.HasUVNodes() || BRep_Tool::Surface(face).IsNull())
        return {};
    try {
        // 适配器包含面的位置变换。逐面采样保留同一顶点在锐边两侧的不同法线。
        const BRepAdaptor_Surface surface(face, false);
        if (surface.GetType() == GeomAbs_Plane)
            return {};
        BRepLProp_SLProps properties(surface, 1, Precision::Confusion());
        std::vector<SurfaceNormal> normals(static_cast<std::size_t>(mesh.NbNodes()));
        const float direction = face.Orientation() == TopAbs_REVERSED ? -1.0F : 1.0F;
        for (int index = 1; index <= mesh.NbNodes(); ++index) {
            const auto uv = mesh.UVNode(index);
            if (!std::isfinite(uv.X()) || !std::isfinite(uv.Y()))
                continue;
            try {
                properties.SetParameters(uv.X(), uv.Y());
                if (properties.IsNormalDefined()) {
                    const auto& normal = properties.Normal();
                    if (std::isfinite(normal.X()) && std::isfinite(normal.Y()) &&
                        std::isfinite(normal.Z())) {
                        normals[static_cast<std::size_t>(index - 1)] = {
                            direction * static_cast<float>(normal.X()),
                            direction * static_cast<float>(normal.Y()),
                            direction * static_cast<float>(normal.Z())};
                    }
                }
            } catch (const Standard_Failure&) {
                // 单个奇点可用面片法线。法线采样不影响已校验的显示几何。
                continue;
            }
        }
        return normals;
    } catch (const Standard_Failure&) {
        return {};
    }
}

bool append_face_triangles(const TopoDS_Face& face, GeometryProjectAsset& output, bool embedded,
                           PreviewNormals preview_normals) {
    TopLoc_Location location;
    const auto& mesh = BRep_Tool::Triangulation(face, location);
    if (mesh.IsNull())
        return true;
    Bnd_Box exact_bounds;
    if (embedded && !BRep_Tool::Surface(face).IsNull()) {
        BRepBndLib::AddOptimal(face, exact_bounds, false, true);
        if (std::isfinite(mesh->Deflection()) && mesh->Deflection() > 0.0)
            exact_bounds.Enlarge(mesh->Deflection());
    }
    const auto normals = preview_normals == PreviewNormals::kCadSurface
                             ? sample_face_normals(face, *mesh)
                             : std::vector<SurfaceNormal>{};
    const bool keep_normals = !normals.empty() || !output.corner_normals.empty();
    if (keep_normals)
        output.corner_normals.resize(output.triangles.size());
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
        if (!usable || (embedded && (triangle[0] == triangle[1] || triangle[1] == triangle[2] ||
                                     triangle[0] == triangle[2]))) {
            valid = false;
            continue;
        }
        if (!embedded) {
            const auto area = triangle_area_twice(triangle);
            if (!std::isfinite(area)) {
                valid = false;
                continue;
            }
            // OCCT 可在球极等退化边产生零面积面片。丢弃这类面片不减少表面覆盖。
            if (area == 0.0)
                continue;
        }
        output.triangles.push_back(triangle);
        if (keep_normals) {
            SurfaceTriangleNormals corners{};
            if (!normals.empty()) {
                for (std::size_t vertex = 0; vertex < nodes.size(); ++vertex)
                    corners[vertex] = normals[static_cast<std::size_t>(nodes[vertex] - 1)];
            }
            output.corner_normals.push_back(corners);
        }
    }
    return valid;
}

std::string tessellate_preview(const TopoDS_Shape& source, const ShapeFaceMap& faces,
                               const std::vector<int>& missing_faces, double span,
                               PreviewNormals normals, std::uint32_t preview_threads,
                               GeometryProjectAsset& output,
                               std::vector<SurfaceTriangleRange>& face_ranges) {
    // 边的角挠度限制小圆角的转折。面内采用较疏的目标，避免大件的宽曲面被过度细分。
    const double edge_target = std::max(span * 0.0001, 1e-5);
    const double interior_target = std::max(span * 0.001, edge_target);
    constexpr std::array scales{1.0, 0.5, 0.25};
    const auto embedded_count = output.triangles.size();
    const auto embedded_normal_count = output.corner_normals.size();
    // 小批次沿用串行。调用线程计入池容量，已初始化的较大池会超过本次额度。
    constexpr std::size_t parallel_face_threshold = 16;
    const bool use_parallel =
        preview_threads == 2 && missing_faces.size() >= parallel_face_threshold &&
        OSD_Parallel::ToUseOcctThreads() && OSD_ThreadPool::DefaultPool(2)->NbThreads() == 2;
    std::string error;
    for (const auto scale : scales) {
        // 同一尝试内共同三角化共享边。重新复制以清除上一次尝试的边多边形和面片。
        int index = 0;
        try {
            BRepBuilderAPI_Copy copy(source, true, false);
            IMeshTools_Parameters parameters;
            parameters.Deflection = edge_target * scale;
            parameters.DeflectionInterior = interior_target * scale;
            parameters.Angle = 0.15;
            parameters.AngleInterior = 1.0;
            parameters.AdjustMinSize = true;
            parameters.InParallel = use_parallel;
            // 逐面读取模型状态会在 OCCT 8.0.2 SDK 的 Standard_Handle.hxx 中触发
            // UBSan alignment。混合输入只网格化待生成的精确面，使聚合状态对应本次
            // 预览；完整精确形状继续共用一次离散化以保留共享边拓扑。
            std::vector<TopoDS_Shape> mapped_faces;
            mapped_faces.reserve(missing_faces.size());
            for (const auto face_index : missing_faces) {
                index = face_index;
                const auto& source_face = faces(index);
                mapped_faces.push_back(
                    copy.ModifiedShape(source_face).Oriented(source_face.Orientation()));
            }
            TopoDS_Shape mesh_shape = copy.Shape();
            if (missing_faces.size() != static_cast<std::size_t>(faces.Extent())) {
                BRep_Builder builder;
                TopoDS_Compound missing_shape;
                builder.MakeCompound(missing_shape);
                for (const auto& mapped : mapped_faces)
                    if (!mapped.IsNull())
                        builder.Add(missing_shape, mapped);
                mesh_shape = missing_shape;
            }
            BRepMesh_IncrementalMesh mesher(mesh_shape, parameters);
            constexpr int mesh_errors = IMeshData_OpenWire | IMeshData_SelfIntersectingWire |
                                        IMeshData_Failure | IMeshData_UnorientedWire |
                                        IMeshData_TooFewPoints | IMeshData_UserBreak;

            error.clear();
            int first_failed = 0;
            std::size_t failed_count = 0;
            for (std::size_t missing_index = 0; missing_index < missing_faces.size();
                 ++missing_index) {
                const auto face_index = missing_faces[missing_index];
                index = face_index;
                const auto before = output.triangles.size();
                const auto normals_before = output.corner_normals.size();
                const auto& mapped = mapped_faces[missing_index];
                if (mapped.IsNull() ||
                    !append_face_triangles(TopoDS::Face(mapped), output, false, normals) ||
                    output.triangles.size() == before) {
                    if (failed_count++ == 0)
                        first_failed = index;
                }
                if (failed_count != 0) {
                    output.triangles.resize(before);
                    output.corner_normals.resize(normals_before);
                } else if (!face_ranges.empty()) {
                    face_ranges[static_cast<std::size_t>(index - 1)] = {before,
                                                                        output.triangles.size()};
                }
            }
            const int status = mesher.GetStatusFlags();
            if (failed_count != 0) {
                error = "CAD face " + std::to_string(first_failed - 1) +
                        " has no complete usable triangulation (" + std::to_string(failed_count) +
                        " failed faces, OCCT status " + std::to_string(status) + ")";
            } else if (!mesher.IsDone() || (status & mesh_errors) != 0) {
                error =
                    "OCCT reported a triangulation failure (status " + std::to_string(status) + ")";
            } else {
                return {};
            }
        } catch (const Standard_Failure& failure) {
            error =
                index == 0 ? "OCCT triangulation failed" : "CAD face " + std::to_string(index - 1);
            error += ": ";
            error += failure.what();
        }
        output.triangles.resize(embedded_count);
        output.corner_normals.resize(embedded_normal_count);
    }
    return "after " + std::to_string(scales.size()) + " attempts: " + error;
}

std::vector<GeometryLayer> build_layers(const std::vector<DecodedLayer>& source,
                                        const ShapeFaceMap& faces,
                                        const std::vector<SurfaceTriangleRange>& face_ranges) {
    std::vector<GeometryLayer> layers;
    for (const auto& layer : source) {
        std::vector<SurfaceTriangleRange> ranges;
        ranges.reserve(static_cast<std::size_t>(layer.faces.Extent()));
        for (const auto& face : layer.faces) {
            const int index = faces.FindIndex(face);
            if (index == 0)
                continue;
            const auto range = face_ranges[static_cast<std::size_t>(index - 1)];
            if (range.begin != range.end)
                ranges.push_back(range);
        }
        std::ranges::sort(ranges, {}, &SurfaceTriangleRange::begin);
        GeometryLayer preview{layer.name, {}};
        for (const auto range : ranges) {
            if (!preview.ranges.empty() && preview.ranges.back().end == range.begin)
                preview.ranges.back().end = range.end;
            else
                preview.ranges.push_back(range);
        }
        if (!preview.ranges.empty())
            layers.push_back(std::move(preview));
    }
    return layers;
}

} // namespace

GeometryProjectAsset build_geometry_asset(DecodedShape decoded, std::string_view source_format,
                                          PreviewNormals normals, std::uint32_t preview_threads) {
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
    std::vector<int> missing_preview;
    std::vector<SurfaceTriangleRange> face_ranges;
    if (!decoded.layers.empty())
        face_ranges.resize(static_cast<std::size_t>(faces.Extent()));
    for (int index = 1; index <= faces.Extent(); ++index) {
        const TopoDS_Face& face = TopoDS::Face(faces(index));
        const auto before = result.triangles.size();
        if (!append_face_triangles(face, result, true, normals)) {
            result.status = GeometryImportStatus::kParseFailed;
            result.detail = "invalid triangle in the embedded " + format + " surface mesh";
            return result;
        }
        if (!BRep_Tool::Surface(face).IsNull()) {
            exact = true;
            if (result.triangles.size() == before)
                missing_preview.push_back(index);
        } else if (result.triangles.size() == before) {
            result.status = GeometryImportStatus::kEmptyResult;
            result.detail = "a discrete " + format + " face has no usable triangles";
            return result;
        }
        if (!face_ranges.empty())
            face_ranges[static_cast<std::size_t>(index - 1)] = {before, result.triangles.size()};
    }
    result.embedded_triangle_count = result.triangles.size();
    if (!missing_preview.empty()) {
        const auto& min = result.summary.bbox_min;
        const auto& max = result.summary.bbox_max;
        const double span = std::hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]);
        const auto error = tessellate_preview(decoded.shape, faces, missing_preview, span, normals,
                                              preview_threads, result, face_ranges);
        if (!error.empty()) {
            result.status = GeometryImportStatus::kPreviewFailed;
            result.detail = "could not build the " + format + " display preview " + error;
            result.triangles.clear();
            result.corner_normals.clear();
            result.embedded_triangle_count = 0;
            return result;
        }
    }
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
    if (result.triangles.empty()) {
        result.status = GeometryImportStatus::kEmptyResult;
        result.detail = format + " contains no displayable faces";
    }
    result.layers = build_layers(decoded.layers, faces, face_ranges);
    return result;
}

} // namespace panta::geometry::detail
