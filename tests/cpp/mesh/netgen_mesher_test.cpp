/// 验证 Netgen 闭合实体与三角表面划分、自有 IR 转换和失败边界。
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <filesystem>
#include <gtest/gtest.h>
#include <panta/geometry/geometry_import.hpp>
#include <panta/mesh/mesh_ir.hpp>
#include <panta/mesh/netgen_mesher.hpp>
#include <span>
#include <string>
#include <vector>

#ifndef PANTA_STRINGIFY
#define PANTA_STRINGIFY_(value) (#value)
#define PANTA_STRINGIFY(value) (PANTA_STRINGIFY_(value))
#endif

namespace {

namespace fs = std::filesystem;

using panta::geometry::GeometryImportStatus;
using panta::geometry::import_step;
using panta::geometry::release_shape;
using panta::geometry::ShapeRef;
using panta::geometry::ShapeRepositoryStatus;
using panta::mesh::generate_tet_mesh;
using panta::mesh::TetMeshGenerationParameters;
using panta::mesh::TetMeshGenerationStatus;
using panta::mesh::validate_native_mesh_with_rust;

const fs::path& fixture_dir() {
    // 裸路径经字符串化后可供构建和静态分析使用，无需转义宏定义中的引号。
    static const fs::path dir = PANTA_STRINGIFY(PANTA_MESH_FIXTURE_DIR);
    return dir;
}

struct ShapeGuard {
    ShapeRef shape;

    ~ShapeGuard() {
        if (shape.id != 0)
            release_shape(shape);
    }
};

using StlVertex = std::array<double, 3>;

std::array<StlVertex, 36> box_stl_vertices() {
    const std::array<StlVertex, 8> corners = {{{0.0, 0.0, 0.0},
                                               {10.0, 0.0, 0.0},
                                               {10.0, 20.0, 0.0},
                                               {0.0, 20.0, 0.0},
                                               {0.0, 0.0, 30.0},
                                               {10.0, 0.0, 30.0},
                                               {10.0, 20.0, 30.0},
                                               {0.0, 20.0, 30.0}}};
    const std::array<std::size_t, 36> triangles = {0, 3, 2, 0, 2, 1, 4, 5, 6, 4, 6, 7,
                                                   0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5,
                                                   2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7};
    std::array<StlVertex, triangles.size()> vertices{};
    for (std::size_t index = 0; index < vertices.size(); ++index) {
        vertices[index] = corners[triangles[index]];
    }
    return vertices;
}

TEST(NetgenMesher, BoxYieldsValidTetMeshWithExpectedVolumeAndGroups) {
    TetMeshGenerationParameters parameters;
    parameters.max_length_mm = 5.0;
    const auto imported = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{imported.shape};
    ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
    const auto result = generate_tet_mesh(imported.shape, parameters);
    ASSERT_EQ(result.status, TetMeshGenerationStatus::kNone) << result.detail;

    EXPECT_FALSE(result.mesh.nodes.empty());
    EXPECT_FALSE(result.mesh.tets.empty());
    EXPECT_FALSE(result.mesh.boundary.empty());
    // 单一实体 → 单一区域；长方体 6 个面 → 6 个边界分组，且无丢失。
    EXPECT_EQ(result.mesh.region_count, 1u);
    EXPECT_EQ(result.mesh.boundary_group_count, 6u);
    ASSERT_EQ(result.mesh.boundary_group_face_ids.size(), 6u);
    auto face_ids = result.mesh.boundary_group_face_ids;
    std::sort(face_ids.begin(), face_ids.end());
    EXPECT_EQ(face_ids, (std::vector<panta::geometry::FaceId>{0, 1, 2, 3, 4, 5}));
    const auto source_faces = panta::geometry::query_shape_faces(imported.shape);
    ASSERT_EQ(source_faces.status, ShapeRepositoryStatus::kNone) << source_faces.detail;
    ASSERT_EQ(source_faces.face_summaries.size(), 6u);
    constexpr double mapping_tolerance = 1e-5;
    for (std::size_t group = 0; group < result.mesh.boundary_group_face_ids.size(); ++group) {
        const auto face =
            std::find_if(source_faces.face_summaries.begin(), source_faces.face_summaries.end(),
                         [face_id = result.mesh.boundary_group_face_ids[group]](
                             const auto& summary) { return summary.id == face_id; });
        ASSERT_NE(face, source_faces.face_summaries.end());
        ASSERT_TRUE(face->has_bounds);

        int planar_axis = -1;
        for (int axis = 0; axis < 3; ++axis) {
            if (face->bbox_max[axis] - face->bbox_min[axis] <= mapping_tolerance) {
                planar_axis = axis;
                break;
            }
        }
        ASSERT_GE(planar_axis, 0) << "box face should have one planar axis";

        std::size_t triangles_in_group = 0;
        for (const auto& triangle : result.mesh.boundary) {
            if (triangle.group != group)
                continue;
            ++triangles_in_group;
            for (const auto node : triangle.nodes) {
                const auto& point = result.mesh.nodes[node];
                for (int axis = 0; axis < 3; ++axis) {
                    EXPECT_GE(point[axis], face->bbox_min[axis] - mapping_tolerance);
                    EXPECT_LE(point[axis], face->bbox_max[axis] + mapping_tolerance);
                }
                EXPECT_NEAR(point[planar_axis], face->bbox_min[planar_axis], mapping_tolerance);
            }
        }
        EXPECT_GT(triangles_in_group, 0u);
    }
    for (const auto& triangle : result.mesh.boundary)
        EXPECT_LT(triangle.group, result.mesh.boundary_group_face_ids.size());
    EXPECT_EQ(validate_native_mesh_with_rust(result.mesh).ok, true);

    // 名义体积 10×20×30 = 6000 mm³；面网格贴合平面，断言容差 1%。
    EXPECT_NEAR(result.volume_mm3, 6000.0, 60.0);
}

TEST(NetgenMesher, MaxLengthControlsElementCount) {
    TetMeshGenerationParameters coarse;
    coarse.max_length_mm = 10.0;
    TetMeshGenerationParameters fine;
    fine.max_length_mm = 3.0;
    const auto imported = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{imported.shape};
    ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
    const auto coarse_mesh = generate_tet_mesh(imported.shape, coarse);
    ASSERT_EQ(coarse_mesh.status, TetMeshGenerationStatus::kNone) << coarse_mesh.detail;
    const auto fine_mesh = generate_tet_mesh(imported.shape, fine);
    ASSERT_EQ(fine_mesh.status, TetMeshGenerationStatus::kNone) << fine_mesh.detail;
    EXPECT_LT(coarse_mesh.mesh.tets.size(), fine_mesh.mesh.tets.size());
    EXPECT_EQ(coarse_mesh.mesh.boundary_group_face_ids, fine_mesh.mesh.boundary_group_face_ids);
}

TEST(NetgenMesher, NarrowAnnularSectorPreservesEveryCadFace) {
    constexpr double inner_radius = 20.0;
    constexpr double outer_radius = 20.5;
    constexpr double angle = 1.4;
    constexpr double height = 8.0;
    constexpr double tolerance = 1e-5;
    const auto imported = import_step(fixture_dir() / "narrow_annular_sector_mm.step");
    const ShapeGuard guard{imported.shape};
    ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
    ASSERT_EQ(imported.summary.solids, 1u);
    ASSERT_EQ(imported.summary.faces, 6u);
    // 划分可更新面的三角化缓存，先取得用于识别精确面的包围盒。
    const auto source = panta::geometry::query_shape_faces(imported.shape);
    ASSERT_EQ(source.status, ShapeRepositoryStatus::kNone) << source.detail;
    ASSERT_EQ(source.face_summaries.size(), 6u);

    const auto result = generate_tet_mesh(imported.shape, TetMeshGenerationParameters{2.0});
    ASSERT_EQ(result.status, TetMeshGenerationStatus::kNone) << result.detail;
    EXPECT_FALSE(result.mesh.tets.empty());
    EXPECT_EQ(result.mesh.region_count, 1u);
    ASSERT_EQ(result.mesh.boundary_group_count, 6u);
    auto face_ids = result.mesh.boundary_group_face_ids;
    std::sort(face_ids.begin(), face_ids.end());
    ASSERT_EQ(face_ids, (std::vector<panta::geometry::FaceId>{0, 1, 2, 3, 4, 5}));

    std::array<std::size_t, 6> surface_triangles{};
    const double end_plane_sine = std::sin(angle);
    const double end_plane_cosine = std::cos(angle);
    for (const auto& triangle : result.mesh.boundary) {
        ASSERT_LT(triangle.group, surface_triangles.size());
        const auto face_id = result.mesh.boundary_group_face_ids[triangle.group];
        const auto& face = source.face_summaries[face_id];
        ASSERT_EQ(face.id, face_id);
        ASSERT_TRUE(face.has_bounds);
        for (const auto node : triangle.nodes) {
            const auto& point = result.mesh.nodes[node];
            if (face.bbox_max[2] - face.bbox_min[2] <= tolerance) {
                ASSERT_NEAR(point[2], face.bbox_min[2], tolerance);
            } else if (face.bbox_max[1] <= tolerance) {
                ASSERT_NEAR(point[1], 0.0, tolerance);
            } else if (face.bbox_max[0] - face.bbox_min[0] < (outer_radius - inner_radius)) {
                ASSERT_NEAR(point[1] * end_plane_cosine - point[0] * end_plane_sine, 0.0,
                            tolerance);
            } else {
                // 保守包围盒只区分内外圆柱，顶点到轴线的距离以解析半径校验。
                constexpr double radius_midpoint = (inner_radius + outer_radius) / 2.0;
                const double face_radius =
                    face.bbox_max[0] < radius_midpoint ? inner_radius : outer_radius;
                ASSERT_NEAR(std::hypot(point[0], point[1]), face_radius, tolerance);
            }
        }
        ++surface_triangles[triangle.group];
    }
    EXPECT_TRUE(
        std::ranges::all_of(surface_triangles, [](std::size_t count) { return count > 0; }));

    // 扇形体积为扫角乘以半径平方差和高度的一半，曲面分片允许 1% 体积误差。
    constexpr double volume_mm3 =
        angle * (outer_radius * outer_radius - inner_radius * inner_radius) * height / 2.0;
    EXPECT_NEAR(result.volume_mm3, volume_mm3, 0.01 * volume_mm3);
}

TEST(NetgenMesher, UnknownShapeIsRejectedWithoutOutput) {
    const auto result = generate_tet_mesh(ShapeRef{}, {});
    EXPECT_EQ(result.status, TetMeshGenerationStatus::kShapeNotFound);
    EXPECT_TRUE(result.mesh.tets.empty());
    EXPECT_NEAR(result.volume_mm3, 0.0, 1e-12);
}

TEST(NetgenMesher, StaleRevisionIsRejectedWithoutOutput) {
    const auto imported = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{imported.shape};
    ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
    ShapeRef stale = imported.shape;
    ++stale.revision;
    const auto result = generate_tet_mesh(stale, {});
    EXPECT_EQ(result.status, TetMeshGenerationStatus::kShapeRevisionMismatch);
    EXPECT_TRUE(result.mesh.tets.empty());
}

TEST(NetgenMesher, FailureDoesNotCorruptSubsequentGeneration) {
    const auto failed = generate_tet_mesh(ShapeRef{}, {});
    ASSERT_EQ(failed.status, TetMeshGenerationStatus::kShapeNotFound);

    const auto imported = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{imported.shape};
    ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
    TetMeshGenerationParameters parameters;
    parameters.max_length_mm = 5.0;
    const auto recovered = generate_tet_mesh(imported.shape, parameters);
    ASSERT_EQ(recovered.status, TetMeshGenerationStatus::kNone) << recovered.detail;
    EXPECT_EQ(recovered.mesh.boundary_group_count, 6u);
    EXPECT_NEAR(recovered.volume_mm3, 6000.0, 60.0);
}

TEST(NetgenMesher, RepeatedGenerationsReleaseNativeMeshes) {
    const auto imported = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{imported.shape};
    ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
    TetMeshGenerationParameters parameters;
    parameters.max_length_mm = 5.0;

    for (int generation = 0; generation < 3; ++generation) {
        const auto result = generate_tet_mesh(imported.shape, parameters);
        ASSERT_EQ(result.status, TetMeshGenerationStatus::kNone) << result.detail;
        EXPECT_FALSE(result.mesh.tets.empty());
    }
}

TEST(NetgenMesher, StlBoxGeneratesVolumeAndGeometricBoundaryGroups) {
    const auto vertices = box_stl_vertices();
    const auto coarse = generate_tet_mesh(vertices, TetMeshGenerationParameters{9.0});
    ASSERT_EQ(coarse.status, TetMeshGenerationStatus::kNone) << coarse.detail;
    const auto fine = generate_tet_mesh(vertices, TetMeshGenerationParameters{3.0});
    ASSERT_EQ(fine.status, TetMeshGenerationStatus::kNone) << fine.detail;
    EXPECT_LT(coarse.mesh.tets.size(), fine.mesh.tets.size());
    EXPECT_EQ(fine.mesh.region_count, 1u);
    ASSERT_EQ(fine.mesh.boundary_group_count, 6u);
    EXPECT_TRUE(fine.mesh.boundary_group_face_ids.empty());
    EXPECT_NEAR(coarse.volume_mm3, 6000.0, 60.0);
    EXPECT_NEAR(fine.volume_mm3, 6000.0, 60.0);
    ASSERT_TRUE(validate_native_mesh_with_rust(fine.mesh).ok);

    constexpr std::array upper = {10.0, 20.0, 30.0};
    constexpr double tolerance = 1e-5;
    std::array<std::size_t, 6> group_by_plane{};
    group_by_plane.fill(fine.mesh.boundary_group_count);
    for (const auto& triangle : fine.mesh.boundary) {
        std::size_t plane = 0;
        for (; plane < group_by_plane.size(); ++plane) {
            const auto axis = plane / 2;
            const double level = (plane % 2 == 0) ? 0.0 : upper[axis];
            if (std::all_of(triangle.nodes.begin(), triangle.nodes.end(), [&](auto node) {
                    return std::abs(fine.mesh.nodes[node][axis] - level) <= tolerance;
                })) {
                break;
            }
        }
        ASSERT_LT(plane, group_by_plane.size());
        if (group_by_plane[plane] == fine.mesh.boundary_group_count) {
            group_by_plane[plane] = triangle.group;
        } else {
            EXPECT_EQ(group_by_plane[plane], triangle.group);
        }
    }
    std::sort(group_by_plane.begin(), group_by_plane.end());
    EXPECT_EQ(group_by_plane, (std::array<std::size_t, 6>{0, 1, 2, 3, 4, 5}));
}

TEST(NetgenMesher, StlOpenShellIsRejectedAndDoesNotPoisonNextMesh) {
    const auto vertices = box_stl_vertices();
    const auto broken = generate_tet_mesh(std::span{vertices}.first(vertices.size() - 3),
                                          TetMeshGenerationParameters{5.0});
    EXPECT_EQ(broken.status, TetMeshGenerationStatus::kMeshingFailed);
    EXPECT_NE(broken.detail.find("closed"), std::string::npos) << broken.detail;
    EXPECT_TRUE(broken.mesh.tets.empty());

    const auto recovered = generate_tet_mesh(vertices, TetMeshGenerationParameters{5.0});
    ASSERT_EQ(recovered.status, TetMeshGenerationStatus::kNone) << recovered.detail;
    EXPECT_NEAR(recovered.volume_mm3, 6000.0, 60.0);
}

} // namespace
