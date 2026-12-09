/// OCCT 形状的进程内所有权、恢复和显式释放。
#include "gmsh_shape_access.hpp"
#include "occt_import.hpp"
#include "shape_repository_internal.hpp"
#include <BRepBndLib.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <cstddef>
#include <exception>
#include <istream>
#include <mutex>
#include <panta/geometry/geometry_import.hpp>
#include <string>
#include <unordered_map>
#include <utility>

namespace panta::geometry {
namespace {

struct ShapeEntry {
    TopoDS_Shape shape;
    detail::ShapeFaceMap faces;
    GeometrySummary summary;
    ShapeRevision revision = 1;
};

std::unordered_map<ShapeId, ShapeEntry>& shape_repository() {
    static std::unordered_map<ShapeId, ShapeEntry> entries;
    return entries;
}

ShapeId& next_shape_id() {
    static ShapeId id = 1;
    return id;
}

ShapeRef store_shape(const TopoDS_Shape& shape, const detail::ShapeFaceMap& faces,
                     const GeometrySummary& summary) {
    ShapeId& next_id = next_shape_id();
    if (next_id == 0)
        return {};

    ShapeEntry entry;
    entry.shape = shape;
    entry.faces = faces;
    entry.summary = summary;
    const ShapeRef ref{next_id, entry.revision};
    shape_repository().emplace(next_id, std::move(entry));
    ++next_id;
    return ref;
}

const ShapeEntry* find_shape(ShapeRef shape, ShapeRepositoryStatus& status) {
    const auto found = shape_repository().find(shape.id);
    if (found == shape_repository().end()) {
        status = ShapeRepositoryStatus::kNotFound;
        return {};
    }
    if (found->second.revision != shape.revision) {
        status = ShapeRepositoryStatus::kRevisionMismatch;
        return {};
    }
    status = ShapeRepositoryStatus::kNone;
    return &found->second;
}

} // namespace

GeometryImportResult restore_brep(std::istream& source) {
    GeometryImportResult result;
    const std::lock_guard<std::mutex> lock(detail::occt_mutex());
    try {
        TopoDS_Shape shape;
        BinTools::Read(shape, source);
        if (shape.IsNull() || !source) {
            result.status = GeometryImportStatus::kParseFailed;
            result.detail = "invalid binary B-rep payload";
            return result;
        }
        detail::ShapeFaceMap faces;
        detail::summarize_geometry(shape, result.summary, faces);
        result.shape = store_shape(shape, faces, result.summary);
        if (result.shape.id == 0) {
            result.status = GeometryImportStatus::kInternalFailure;
            result.detail = "shape repository exhausted its identifier space";
        }
    } catch (const std::exception& error) {
        result.status = GeometryImportStatus::kParseFailed;
        result.detail = error.what();
    } catch (...) {
        result.status = GeometryImportStatus::kInternalFailure;
        result.detail = "unknown exception while restoring a B-rep asset";
    }
    return result;
}

ShapeSummaryResult query_shape_summary(ShapeRef shape) {
    ShapeSummaryResult result;
    const std::lock_guard<std::mutex> lock(detail::occt_mutex());
    const ShapeEntry* entry = find_shape(shape, result.status);
    if (!entry) {
        result.detail = result.status == ShapeRepositoryStatus::kRevisionMismatch
                            ? "shape revision does not match"
                            : "shape handle was not found";
        return result;
    }
    result.summary = entry->summary;
    return result;
}

ShapeFacesResult query_shape_faces(ShapeRef shape) {
    ShapeFacesResult result;
    const std::lock_guard<std::mutex> lock(detail::occt_mutex());
    const ShapeEntry* entry = find_shape(shape, result.status);
    if (!entry) {
        result.detail = result.status == ShapeRepositoryStatus::kRevisionMismatch
                            ? "shape revision does not match"
                            : "shape handle was not found";
        return result;
    }
    try {
        result.face_summaries.reserve(static_cast<std::size_t>(entry->faces.Extent()));
        for (int face_index = 1; face_index <= entry->faces.Extent(); ++face_index) {
            Bnd_Box face_box;
            BRepBndLib::Add(entry->faces(face_index), face_box);
            ShapeFaceSummary face_summary;
            face_summary.id = static_cast<FaceId>(face_index - 1);
            if (!face_box.IsVoid()) {
                face_box.Get(face_summary.bbox_min[0], face_summary.bbox_min[1],
                             face_summary.bbox_min[2], face_summary.bbox_max[0],
                             face_summary.bbox_max[1], face_summary.bbox_max[2]);
                face_summary.has_bounds = true;
            }
            result.face_summaries.push_back(face_summary);
        }
    } catch (const std::exception& error) {
        result.status = ShapeRepositoryStatus::kInternalFailure;
        result.detail = error.what();
        result.face_summaries.clear();
    } catch (...) {
        result.status = ShapeRepositoryStatus::kInternalFailure;
        result.detail = "unknown exception while querying shape faces";
        result.face_summaries.clear();
    }
    return result;
}

ShapeRepositoryStatus detail::with_gmsh_shape(ShapeRef shape, const ShapeCallback& callback,
                                              std::string& error_detail) {
    const std::lock_guard<std::mutex> lock(detail::occt_mutex());
    ShapeRepositoryStatus status = ShapeRepositoryStatus::kNone;
    const ShapeEntry* entry = find_shape(shape, status);
    if (!entry) {
        error_detail = status == ShapeRepositoryStatus::kRevisionMismatch
                           ? "shape revision does not match"
                           : "shape handle was not found";
        return status;
    }
    try {
        callback(entry->shape, entry->faces);
        return ShapeRepositoryStatus::kNone;
    } catch (const std::exception& error) {
        error_detail = error.what();
        return ShapeRepositoryStatus::kInternalFailure;
    } catch (...) {
        error_detail = "unknown exception while importing the shape into Gmsh";
        return ShapeRepositoryStatus::kInternalFailure;
    }
}

ShapeRepositoryStatus release_shape(ShapeRef shape) {
    const std::lock_guard<std::mutex> lock(detail::occt_mutex());
    ShapeRepositoryStatus status = ShapeRepositoryStatus::kNone;
    if (!find_shape(shape, status))
        return status;
    shape_repository().erase(shape.id);
    return ShapeRepositoryStatus::kNone;
}

namespace detail {

std::mutex& occt_mutex() {
    static std::mutex mutex;
    return mutex;
}

GeometryImportResult register_shape(DecodedShape decoded, bool require_solid) {
    GeometryImportResult result;
    result.status = decoded.status;
    result.detail = std::move(decoded.detail);
    result.summary = decoded.summary;
    ShapeFaceMap faces;
    summarize_geometry(decoded.shape, result.summary, faces);
    if (result.status != GeometryImportStatus::kNone)
        return result;
    if (require_solid && !can_mesh_solid(decoded.shape)) {
        result.status = GeometryImportStatus::kInvalidSolid;
        result.detail = "STEP volume meshing requires one valid closed solid";
        return result;
    }
    result.shape = store_shape(decoded.shape, faces, result.summary);
    if (result.shape.id == 0) {
        result.status = GeometryImportStatus::kInternalFailure;
        result.detail = "shape repository exhausted its identifier space";
        result.summary = {};
    }
    return result;
}

} // namespace detail

} // namespace panta::geometry
