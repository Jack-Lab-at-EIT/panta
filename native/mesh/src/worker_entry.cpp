// 在独立进程内使用同一套 OCCT 和 Gmsh 处理冻结 CAD 或闭合离散面。
#include "gmsh_shape_access.hpp"
#include "panta_ffi.h"
#include "shape_repository_internal.hpp"
#include <TopoDS_Shape.hxx>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <filesystem>
#include <fstream>
#include <gmsh.h>
#include <iostream>
#include <numbers>
#include <panta/geometry/geometry_import.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <unordered_set>
#include <vector>

namespace {

constexpr int kTriangle3 = 2;
constexpr int kTetrahedron4 = 4;
constexpr int kLine2 = 1;
constexpr std::array kThreadOptions{"General.NumThreads", "Mesh.MaxNumThreads1D",
                                    "Mesh.MaxNumThreads2D", "Mesh.MaxNumThreads3D"};

struct GmshSession {
    GmshSession() {
        gmsh::initialize(0, nullptr, false, false);
        gmsh::option::setNumber("General.Terminal", 0);
        gmsh::option::setNumber("General.AbortOnError", 2);
    }
    ~GmshSession() { gmsh::finalize(); }
};

std::string as_string(rust::Str value) { return {value.data(), value.size()}; }

using ThreadLimits = std::array<std::uint32_t, kThreadOptions.size()>;

ThreadLimits thread_limits(const panta::ffi::MeshWorkerInputHandle& input) {
    const auto threads = panta::ffi::mesh_worker_threads(input);
    const auto threads_3d = panta::ffi::mesh_worker_threads_3d(input);
    // 1D/2D 的显式上限优先于全局值。传统 Delaunay 的部分后处理使用全局值，见任务 221。
    return {threads_3d, threads, threads, threads_3d};
}

void set_thread_limits(const ThreadLimits& limits) {
    if (*std::max_element(limits.begin(), limits.end()) > 1) {
        std::string build_options;
        gmsh::option::getString("General.BuildOptions", build_options);
        std::istringstream options(build_options);
        std::string option;
        while (options >> option) {
            if (option == "OpenMP" || option.starts_with("OpenMP["))
                break;
        }
        if (!options)
            throw std::runtime_error(
                "Gmsh SDK lacks OpenMP. Use one thread for both boundary and volume meshing.");
    }
    for (std::size_t index = 0; index < kThreadOptions.size(); ++index)
        gmsh::option::setNumber(kThreadOptions[index], limits[index]);
}

void verify_thread_limits(const ThreadLimits& limits) {
    for (std::size_t index = 0; index < kThreadOptions.size(); ++index) {
        const auto* option = kThreadOptions[index];
        double configured = 0.0;
        gmsh::option::getNumber(option, configured);
        if (configured != limits[index])
            throw std::runtime_error(std::string("Gmsh did not apply ") + option);
    }
}

void apply_size(double size_mm) {
    if (!(size_mm > 0.0) || !std::isfinite(size_mm))
        throw std::runtime_error("invalid maximum mesh size");
    gmsh::option::setNumber("Mesh.ElementOrder", 1);
    gmsh::option::setNumber("Mesh.MeshSizeFromCurvature", 0);
    gmsh::option::setNumber("Mesh.MeshSizeExtendFromBoundary", 1);
    gmsh::option::setNumber("Mesh.MeshSizeMax", size_mm);
    gmsh::option::setNumber("Mesh.Optimize", 1);
}

void extract_mesh(const std::vector<int>& face_tags, int volume_tag,
                  const panta::ffi::MeshWorkerInputHandle& input, std::string_view gmsh_version,
                  panta::ffi::MeshWorkerSurface surface) {
    std::vector<std::size_t> node_tags;
    std::vector<double> points;
    std::vector<double> parametric;
    gmsh::model::mesh::getNodes(node_tags, points, parametric, -1, -1, false, false);

    std::vector<std::size_t> element_tags;
    std::vector<std::size_t> tet_nodes;
    gmsh::model::mesh::getElementsByType(kTetrahedron4, element_tags, tet_nodes, volume_tag);
    if (tet_nodes.size() != element_tags.size() * 4)
        throw std::runtime_error("Gmsh returned malformed Tet4 connectivity");

    std::vector<std::size_t> tri_nodes;
    std::vector<std::size_t> face_nodes;
    std::vector<std::size_t> boundary_ends;
    boundary_ends.reserve(face_tags.size());
    for (const int face_tag : face_tags) {
        element_tags.clear();
        face_nodes.clear();
        gmsh::model::mesh::getElementsByType(kTriangle3, element_tags, face_nodes, face_tag);
        if (face_nodes.size() != element_tags.size() * 3)
            throw std::runtime_error("Gmsh returned malformed Triangle3 connectivity");
        tri_nodes.insert(tri_nodes.end(), face_nodes.begin(), face_nodes.end());
        boundary_ends.push_back(tri_nodes.size() / 3);
    }
    if (node_tags.empty() || points.size() != node_tags.size() * 3 || tet_nodes.empty())
        throw std::runtime_error("Gmsh produced an empty or malformed volume mesh");

    verify_thread_limits(thread_limits(input));
    double algorithm_3d = 0.0;
    gmsh::option::getNumber("Mesh.Algorithm3D", algorithm_3d);
    const panta::ffi::MeshWorkerAppliedSettings applied{
        rust::String(gmsh_version.data(), gmsh_version.size()), algorithm_3d, surface,
        panta::ffi::mesh_worker_threads(input), panta::ffi::mesh_worker_threads_3d(input)};
    panta::ffi::mesh_worker_write_mesh(
        input, applied, rust::Slice<const std::size_t>(node_tags.data(), node_tags.size()),
        rust::Slice<const double>(points.data(), points.size()),
        rust::Slice<const std::size_t>(tet_nodes.data(), tet_nodes.size()),
        rust::Slice<const std::size_t>(tri_nodes.data(), tri_nodes.size()),
        rust::Slice<const std::size_t>(boundary_ends.data(), boundary_ends.size()));
}

bool is_discrete_disk(int face_tag) {
    gmsh::vectorpair curves;
    gmsh::model::getBoundary({{2, face_tag}}, curves, false, false, false);
    if (curves.empty())
        return false;

    std::vector<std::size_t> element_tags;
    std::vector<std::size_t> nodes;
    std::size_t boundary_segments = 0;
    for (const auto& curve : curves) {
        gmsh::model::mesh::getElementsByType(kLine2, element_tags, nodes, curve.second);
        boundary_segments += element_tags.size();
    }
    gmsh::model::mesh::getElementsByType(kTriangle3, element_tags, nodes, face_tag);
    const std::unordered_set<std::size_t> vertices(nodes.begin(), nodes.end());
    // 分类后的连通定向面片满足 2E = 3F + B，B 为边界线段数。圆盘的 V + F = E + 1。
    const auto twice_edges = nodes.size() + boundary_segments;
    return boundary_segments > 0 && twice_edges % 2 == 0 &&
           vertices.size() + element_tags.size() == twice_edges / 2 + 1;
}

void add_discrete_surface(panta::ffi::MeshWorkerInputHandle& input) {
    const auto points_in = panta::ffi::mesh_worker_take_surface_points(input);
    const auto triangles_in = panta::ffi::mesh_worker_take_surface_triangles(input);
    if (points_in.empty() || points_in.size() % 3 != 0 || triangles_in.empty() ||
        triangles_in.size() % 3 != 0)
        throw std::runtime_error("invalid discrete surface input");
    const std::size_t point_count = points_in.size() / 3;
    std::vector<std::size_t> entity_nodes;
    entity_nodes.reserve(triangles_in.size());
    for (const auto index : triangles_in) {
        if (index >= point_count)
            throw std::runtime_error("discrete surface index is out of range");
        entity_nodes.push_back(static_cast<std::size_t>(index) + 1);
    }
    const int input_surface_tag = gmsh::model::addDiscreteEntity(2);
    std::vector<std::size_t> node_tags(point_count);
    for (std::size_t index = 0; index < point_count; ++index)
        node_tags[index] = index + 1;
    gmsh::model::mesh::addNodes(2, input_surface_tag, node_tags,
                                std::vector<double>(points_in.begin(), points_in.end()));
    gmsh::model::mesh::addElementsByType(input_surface_tag, kTriangle3, {}, entity_nodes);
}

void mesh_surface(panta::ffi::MeshWorkerInputHandle& input, double size_mm,
                  std::string_view gmsh_version) {
    gmsh::model::add("panta-discrete-surface");
    add_discrete_surface(input);
    gmsh::model::mesh::reclassifyNodes();
    gmsh::model::mesh::classifySurfaces(40.0 * std::numbers::pi / 180.0, true, false);
    gmsh::vectorpair classified_entities;
    gmsh::model::getEntities(classified_entities, 2);
    std::vector<int> face_tags;
    face_tags.reserve(classified_entities.size());
    for (const auto& entity : classified_entities)
        face_tags.push_back(entity.second);
    std::sort(face_tags.begin(), face_tags.end());
    if (face_tags.empty())
        throw std::runtime_error("Gmsh classified no discrete surface patches");
    const bool remesh_surface = std::all_of(face_tags.begin(), face_tags.end(), is_discrete_disk);
    // 周期面重新划分可能停在二维阶段，保留输入三角形可直接填充体网格。
    gmsh::option::setNumber("Mesh.MeshOnlyEmpty", remesh_surface ? 0 : 1);
    if (remesh_surface)
        gmsh::model::mesh::createGeometry();
    const int shell_tag = gmsh::model::geo::addSurfaceLoop(face_tags);
    const int volume_tag = gmsh::model::geo::addVolume({shell_tag});
    gmsh::model::geo::synchronize();
    apply_size(size_mm);
    gmsh::model::mesh::generate(3);
    extract_mesh(face_tags, volume_tag, input, gmsh_version,
                 remesh_surface ? panta::ffi::MeshWorkerSurface::Remeshed
                                : panta::ffi::MeshWorkerSurface::Preserved);
}

void mesh_exact_cad(const panta::ffi::MeshWorkerInputHandle& input, double size_mm,
                    std::string_view gmsh_version) {
    const std::filesystem::path path(as_string(panta::ffi::mesh_worker_cad_path(input)));
    std::ifstream source(path, std::ios::binary);
    if (!source)
        throw std::runtime_error("cannot open frozen CAD source");
    const auto imported = panta::ffi::mesh_worker_cad_is_step(input)
                              ? panta::geometry::import_step_solid(source)
                              : panta::geometry::restore_brep(source);
    if (imported.status != panta::geometry::GeometryImportStatus::kNone)
        throw std::runtime_error("CAD restore failed: " + imported.detail);
    struct ReleaseShape {
        panta::geometry::ShapeRef ref;
        ~ReleaseShape() { panta::geometry::release_shape(ref); }
    } release{imported.shape};
    if (imported.summary.solids != 1)
        throw std::runtime_error("exact CAD meshing requires exactly one solid");

    gmsh::model::add("panta-exact-cad");
    std::vector<int> face_tags;
    int volume_tag = -1;
    std::string detail;
    const auto status = panta::geometry::detail::with_gmsh_shape(
        imported.shape,
        [&](const TopoDS_Shape& shape, const panta::geometry::detail::ShapeFaceMap& faces) {
            gmsh::vectorpair volumes;
            gmsh::model::occ::importShapesNativePointer(&shape, volumes, true);
            if (volumes.size() != 1 || volumes.front().first != 3)
                throw std::runtime_error("Gmsh did not import exactly one volume");
            volume_tag = volumes.front().second;
            face_tags.reserve(static_cast<std::size_t>(faces.Extent()));
            gmsh::vectorpair imported_faces;
            // 再导入同一原生子形状可取得已绑定的 Gmsh 标签，保持来源面顺序。
            for (int index = 1; index <= faces.Extent(); ++index) {
                gmsh::model::occ::importShapesNativePointer(&faces(index), imported_faces, true);
                if (imported_faces.size() != 1 || imported_faces.front().first != 2)
                    throw std::runtime_error("Gmsh did not bind one CAD face");
                face_tags.push_back(imported_faces.front().second);
            }
            gmsh::model::occ::synchronize();
            auto unique_tags = face_tags;
            std::sort(unique_tags.begin(), unique_tags.end());
            if (std::adjacent_find(unique_tags.begin(), unique_tags.end()) != unique_tags.end())
                throw std::runtime_error("Gmsh face binding is not unique");
            gmsh::vectorpair boundary;
            gmsh::model::getBoundary({{3, volume_tag}}, boundary, false, false, false);
            std::vector<int> boundary_face_tags;
            for (const auto& entity : boundary) {
                if (entity.first == 2)
                    boundary_face_tags.push_back(std::abs(entity.second));
            }
            std::sort(boundary_face_tags.begin(), boundary_face_tags.end());
            boundary_face_tags.erase(
                std::unique(boundary_face_tags.begin(), boundary_face_tags.end()),
                boundary_face_tags.end());
            if (boundary_face_tags != unique_tags)
                throw std::runtime_error(
                    "Gmsh volume boundary does not match the ordered CAD faces");
        },
        detail);
    if (status != panta::geometry::ShapeRepositoryStatus::kNone)
        throw std::runtime_error("CAD/Gmsh bridge: " + detail);
    apply_size(size_mm);
    gmsh::model::mesh::generate(3);
    extract_mesh(face_tags, volume_tag, input, gmsh_version, panta::ffi::MeshWorkerSurface::Cad);
}

} // namespace

int main() {
    try {
        auto input = panta::ffi::mesh_worker_open();
        try {
            panta::ffi::mesh_worker_prepare_input(*input);
            GmshSession gmsh;
            std::string gmsh_version;
            gmsh::option::getString("General.Version", gmsh_version);
            constexpr std::string_view expected_version = GMSH_API_VERSION;
            if (gmsh_version != expected_version)
                throw std::runtime_error("expected Gmsh " + std::string(expected_version) +
                                         ", got " + gmsh_version);
            const auto limits = thread_limits(*input);
            set_thread_limits(limits);
            verify_thread_limits(limits);
            gmsh::option::setNumber("Mesh.Algorithm3D",
                                    panta::ffi::mesh_worker_algorithm_3d(*input));
            const double size_mm = panta::ffi::mesh_worker_max_size_mm(*input);
            if (panta::ffi::mesh_worker_cad_path(*input).empty())
                mesh_surface(*input, size_mm, gmsh_version);
            else
                mesh_exact_cad(*input, size_mm, gmsh_version);
            return 0;
        } catch (const std::exception& error) {
            panta::ffi::mesh_worker_write_failure(*input, rust::Str(error.what()));
            std::cerr << "panta mesh worker: " << error.what() << '\n';
            return 0;
        }
    } catch (const std::exception& error) {
        std::cerr << "panta mesh worker: " << error.what() << '\n';
        return 1;
    }
}
