/// 任务 009 的有效/无效 STEP 样例导入冒烟。夹具来源、单位与预期记录在
/// tests/fixtures/geometry/README.md；断言值与该文件保持同步。
#include "occt_import.hpp"
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BinTools.hxx>
#include <BinTools_FormatVersion.hxx>
#include <Geom_Plane.hxx>
#include <OSD_Parallel.hxx>
#include <OSD_ThreadPool.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <Standard_Handle.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <future>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gtest/gtest.h>
#include <ios>
#include <iterator>
#include <mutex>
#include <numbers>
#include <panta/geometry/geometry_import.hpp>
#include <sstream>
#include <string>
#include <utility>

namespace {

namespace fs = std::filesystem;

#ifndef PANTA_STRINGIFY
#define PANTA_STRINGIFY_(value) (#value)
#define PANTA_STRINGIFY(value) (PANTA_STRINGIFY_(value))
#endif

using panta::geometry::GeometryImportStatus;
using panta::geometry::import_step;
using panta::geometry::LengthUnit;
using panta::geometry::query_shape_faces;
using panta::geometry::query_shape_summary;
using panta::geometry::release_shape;
using panta::geometry::ShapeRef;
using panta::geometry::ShapeRepositoryStatus;

const fs::path& fixture_dir() {
    // 夹具根经编译定义注入裸路径，这里统一字符串化并缓存。
    static const fs::path dir = PANTA_STRINGIFY(PANTA_GEOMETRY_FIXTURE_DIR);
    return dir;
}

struct ShapeGuard {
    ShapeRef shape;

    ~ShapeGuard() {
        if (shape.id != 0)
            release_shape(shape);
    }
};

/// 名义包围盒预期（毫米）；摘要包络含形状公差，断言容差见 expect_summary。
struct BoxExpectation {
    double min[3];
    double max[3];
};

/// 通用断言：单位、系数、包围盒角点与拓扑计数逐一核对（毫米坐标）。
/// 包围盒是含形状公差（≈1e-7 mm，见公共头契约）的保守包络，断言容差取
/// 1e-6 mm；名义值与容差策略记录在 tests/fixtures/geometry/README.md。
void expect_summary(const panta::geometry::GeometrySummary& summary, LengthUnit unit,
                    double unit_to_mm, const BoxExpectation& expected) {
    EXPECT_EQ(summary.source_unit, unit);
    EXPECT_DOUBLE_EQ(summary.source_unit_to_mm, unit_to_mm);
    EXPECT_TRUE(summary.has_geometry);
    constexpr double bbox_tolerance = 1e-6;
    for (int axis = 0; axis < 3; ++axis) {
        EXPECT_NEAR(summary.bbox_min[axis], expected.min[axis], bbox_tolerance) << "axis " << axis;
        EXPECT_NEAR(summary.bbox_max[axis], expected.max[axis], bbox_tolerance) << "axis " << axis;
    }
    EXPECT_EQ(summary.solids, 1u);
    EXPECT_EQ(summary.faces, 6u);
    EXPECT_EQ(summary.edges, 12u);
    EXPECT_GE(summary.roots_total, 1u);
    EXPECT_EQ(summary.roots_transferred, summary.roots_total);
}

TEST(StepImport, MillimetreBoxMatchesFixtureExpectations) {
    const auto result = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{result.shape};
    ASSERT_EQ(result.status, GeometryImportStatus::kNone) << result.detail;
    ASSERT_NE(result.shape.id, 0u);
    expect_summary(result.summary, LengthUnit::kMillimetre, 1.0,
                   {{0.0, 0.0, 0.0}, {10.0, 20.0, 30.0}});
    const auto queried = query_shape_summary(result.shape);
    ASSERT_EQ(queried.status, ShapeRepositoryStatus::kNone) << queried.detail;
    EXPECT_EQ(queried.summary.faces, 6u);
    const auto faces = query_shape_faces(result.shape);
    ASSERT_EQ(faces.status, ShapeRepositoryStatus::kNone) << faces.detail;
    ASSERT_EQ(faces.face_summaries.size(), 6u);
}

TEST(StepImport, MetreSourceConvertsToMillimetreCoordinates) {
    const auto result = import_step(fixture_dir() / "box_metre.step");
    ShapeGuard guard{result.shape};
    ASSERT_EQ(result.status, GeometryImportStatus::kNone) << result.detail;
    expect_summary(result.summary, LengthUnit::kMetre, 1000.0,
                   {{0.0, 0.0, 0.0}, {1000.0, 1000.0, 1000.0}});
}

TEST(StepImport, NamedLayersRetainFaceMembershipAndUnassignedGeometry) {
    std::ifstream box(fixture_dir() / "box_mm.step");
    std::string step(std::istreambuf_iterator<char>{box}, {});
    const auto end = step.rfind("ENDSEC;");
    ASSERT_NE(end, std::string::npos);
    step.insert(end, "#9001 = PRESENTATION_LAYER_ASSIGNMENT('Cavity','',(#17,#137));\n"
                     "#9002 = PRESENTATION_LAYER_ASSIGNMENT('Reference','',(#9003));\n"
                     "#9003 = PRESENTATION_REPRESENTATION('',(#17),#345);\n");
    std::istringstream stream(step);
    const auto asset = panta::geometry::prepare_step_asset(stream);
    ASSERT_EQ(asset.status, GeometryImportStatus::kNone) << asset.detail;
    ASSERT_EQ(asset.triangles.size(), 12U);
    ASSERT_EQ(asset.layers.size(), 3U);
    EXPECT_EQ(asset.layers[0].name, "Cavity");
    EXPECT_EQ(asset.layers[1].name, "Reference");
    EXPECT_TRUE(asset.layers[2].name.empty());

    std::array<unsigned, 12> memberships{};
    for (const auto& layer : asset.layers) {
        for (const auto range : layer.ranges) {
            ASSERT_LE(range.end, memberships.size());
            for (auto triangle = range.begin; triangle < range.end; ++triangle)
                ++memberships[triangle];
        }
    }
    EXPECT_EQ(std::ranges::count(memberships, 1U), 10);
    EXPECT_EQ(std::ranges::count(memberships, 2U), 2);
}

TEST(StepImport, UnnamedLayerAssignmentsGetCollisionFreeNamesAndStaySeparate) {
    std::ifstream box(fixture_dir() / "box_mm.step");
    ASSERT_TRUE(box.good());
    std::string step(std::istreambuf_iterator<char>{box}, {});
    const auto end = step.rfind("ENDSEC;");
    ASSERT_NE(end, std::string::npos);
    step.insert(end, "#9001 = PRESENTATION_LAYER_ASSIGNMENT('Layer 1','',(#17));\n"
                     "#9002 = PRESENTATION_LAYER_ASSIGNMENT('Layer 1','',(#137));\n"
                     "#9003 = PRESENTATION_LAYER_ASSIGNMENT('','',(#237));\n"
                     "#9004 = PRESENTATION_LAYER_ASSIGNMENT('','',(#284));\n");
    std::istringstream stream(step);
    const auto asset = panta::geometry::prepare_step_asset(stream);
    ASSERT_EQ(asset.status, GeometryImportStatus::kNone) << asset.detail;
    ASSERT_EQ(asset.triangles.size(), 12U);
    ASSERT_EQ(asset.layers.size(), 4U);
    EXPECT_EQ(asset.layers[0].name, "Layer 1");
    EXPECT_EQ(asset.layers[1].name, "Layer 2");
    EXPECT_EQ(asset.layers[2].name, "Layer 3");
    EXPECT_TRUE(asset.layers[3].name.empty());

    std::array<unsigned, 12> memberships{};
    std::array<std::size_t, 4> layer_triangle_counts{};
    for (std::size_t layer_index = 0; layer_index < asset.layers.size(); ++layer_index) {
        for (const auto range : asset.layers[layer_index].ranges) {
            ASSERT_LE(range.end, memberships.size());
            for (auto triangle = range.begin; triangle < range.end; ++triangle) {
                ++memberships[triangle];
                ++layer_triangle_counts[layer_index];
            }
        }
    }
    EXPECT_EQ(layer_triangle_counts, (std::array<std::size_t, 4>{4, 2, 2, 4}));
    EXPECT_EQ(std::ranges::count(memberships, 1U), 12);
    EXPECT_EQ(std::ranges::count(memberships, 0U), 0);
    EXPECT_EQ(std::ranges::count(memberships, 2U), 0);
}

TEST(StepImport, MultipleSolidBodiesWithoutSourceLayersAreIndependentlyAddressable) {
    const auto first = BRepPrimAPI_MakeBox(2, 3, 4).Shape();
    gp_Trsf translation;
    translation.SetTranslation(gp_Vec(10, 0, 0));
    BRep_Builder builder;
    TopoDS_Compound models;
    builder.MakeCompound(models);
    builder.Add(models, first);
    builder.Add(models, first.Moved(TopLoc_Location(translation)));

    std::ostringstream brep;
    BinTools::Write(models, brep);
    std::istringstream stream(panta::geometry::write_step_from_brep(brep.str()));
    const auto asset = panta::geometry::prepare_step_asset(stream);
    ASSERT_EQ(asset.status, GeometryImportStatus::kNone) << asset.detail;
    ASSERT_EQ(asset.summary.solids, 2U);
    ASSERT_EQ(asset.layers.size(), 2U);
    EXPECT_TRUE(asset.layers[0].name.empty());
    EXPECT_TRUE(asset.layers[1].name.empty());
    std::array<unsigned, 2> triangle_counts{};
    for (std::size_t body = 0; body < asset.layers.size(); ++body) {
        for (const auto range : asset.layers[body].ranges) {
            ASSERT_LE(range.end, asset.triangles.size());
            for (auto triangle = range.begin; triangle < range.end; ++triangle) {
                ++triangle_counts[body];
                for (const auto& point : asset.triangles[triangle])
                    EXPECT_EQ(point[0] > 5, body != 0);
            }
        }
    }
    EXPECT_EQ(triangle_counts, (std::array<unsigned, 2>{12, 12}));
}

TEST(StepImport, MissingFileReturnsStructuredError) {
    const auto result = import_step(fixture_dir() / "does_not_exist.step");
    EXPECT_EQ(result.status, GeometryImportStatus::kFileUnreadable);
    EXPECT_FALSE(result.detail.empty());
    EXPECT_FALSE(result.summary.has_geometry);
}

TEST(StepImport, TextualGarbageDoesNotCrashAndIsRejected) {
    // 实测 OCCT 对可读但非法的输入返回 RetFail（解析运行后失败），
    // 同时向 stderr 输出 StepFile 解析错误（已知行为，任务 009 记录）。
    const auto result = import_step(fixture_dir() / "invalid_text.step");
    EXPECT_EQ(result.status, GeometryImportStatus::kParseFailed);
    EXPECT_FALSE(result.summary.has_geometry);
}

TEST(StepImport, EmptyFileIsRejected) {
    const auto result = import_step(fixture_dir() / "empty.step");
    EXPECT_EQ(result.status, GeometryImportStatus::kParseFailed);
    EXPECT_FALSE(result.summary.has_geometry);
}

TEST(StepImport, FailedImportThenValidImportIsUncorrupted) {
    const auto failed = import_step(fixture_dir() / "invalid_text.step");
    ASSERT_NE(failed.status, GeometryImportStatus::kNone);
    const auto recovered = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard guard{recovered.shape};
    ASSERT_EQ(recovered.status, GeometryImportStatus::kNone) << recovered.detail;
    expect_summary(recovered.summary, LengthUnit::kMillimetre, 1.0,
                   {{0.0, 0.0, 0.0}, {10.0, 20.0, 30.0}});
}

TEST(StepImport, RepeatedValidImportsAreStable) {
    for (int round = 0; round < 2; ++round) {
        const auto result = import_step(fixture_dir() / "box_mm.step");
        ShapeGuard guard{result.shape};
        ASSERT_EQ(result.status, GeometryImportStatus::kNone) << "round " << round;
        EXPECT_EQ(result.summary.faces, 6u);
    }
}

TEST(StepImport, ShapeIdsAreUniqueAndStaleRevisionsAreRejected) {
    const auto first = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard first_guard{first.shape};
    const auto second = import_step(fixture_dir() / "box_mm.step");
    ShapeGuard second_guard{second.shape};
    ASSERT_EQ(first.status, GeometryImportStatus::kNone) << first.detail;
    ASSERT_EQ(second.status, GeometryImportStatus::kNone) << second.detail;
    EXPECT_NE(first.shape.id, second.shape.id);

    ShapeRef stale = first.shape;
    ++stale.revision;
    EXPECT_EQ(query_shape_summary(stale).status, ShapeRepositoryStatus::kRevisionMismatch);
    EXPECT_EQ(query_shape_faces(stale).status, ShapeRepositoryStatus::kRevisionMismatch);
    EXPECT_EQ(release_shape(stale), ShapeRepositoryStatus::kRevisionMismatch);
}

TEST(StepImport, ReleasedShapeCannotBeQueriedOrReleasedAgain) {
    const auto result = import_step(fixture_dir() / "box_mm.step");
    ASSERT_EQ(result.status, GeometryImportStatus::kNone) << result.detail;
    ASSERT_EQ(release_shape(result.shape), ShapeRepositoryStatus::kNone);
    EXPECT_EQ(query_shape_summary(result.shape).status, ShapeRepositoryStatus::kNotFound);
    EXPECT_EQ(query_shape_faces(result.shape).status, ShapeRepositoryStatus::kNotFound);
    EXPECT_EQ(release_shape(result.shape), ShapeRepositoryStatus::kNotFound);
}

TEST(StepImport, ProjectAssetsUseMillimetrePreviewAndRestoreExactTopology) {
    for (const auto& fixture : {"box_mm.step", "box_metre.step"}) {
        SCOPED_TRACE(fixture);
        std::ifstream source(fixture_dir() / fixture, std::ios::binary);
        const auto imported = panta::geometry::prepare_step_asset(source);
        ASSERT_EQ(imported.status, GeometryImportStatus::kNone) << imported.detail;
        EXPECT_EQ(imported.embedded_triangle_count, 0u);
        EXPECT_EQ(imported.triangles.size(), 12u);
        EXPECT_TRUE(imported.can_mesh_solid);
        std::istringstream archive(imported.brep, std::ios::binary);
        const auto restored = panta::geometry::restore_brep(archive);
        const ShapeGuard guard{restored.shape};
        ASSERT_EQ(restored.status, GeometryImportStatus::kNone) << restored.detail;
        EXPECT_EQ(restored.summary.solids, 1u);
        EXPECT_EQ(restored.summary.faces, 6u);
        EXPECT_NEAR(restored.summary.bbox_max[0], imported.summary.bbox_max[0], 1e-6);
        EXPECT_NEAR(restored.summary.bbox_max[0],
                    imported.summary.source_unit_to_mm == 1.0 ? 10.0 : 1000.0, 1e-6);
    }
}

TEST(StepImport, PreviewBoundsSmallRoundWithoutTessellatingTheStoredBRep) {
    constexpr double radius = 0.25;
    const TopoDS_Shape source =
        BRepPrimAPI_MakeCylinder(radius, 2.0, std::numbers::pi / 2.0).Shape();
    std::ostringstream bin(std::ios::binary);
    BinTools::Write(source, bin, true, false, BinTools_FormatVersion_VERSION_4);
    std::istringstream step(panta::geometry::write_step_from_brep(bin.str()));
    const auto preview = panta::geometry::prepare_step_asset(step);
    ASSERT_EQ(preview.status, GeometryImportStatus::kNone) << preview.detail;
    ASSERT_EQ(preview.summary.faces, 5U);
    EXPECT_TRUE(preview.can_mesh_solid);
    EXPECT_EQ(preview.embedded_triangle_count, 0U);
    ASSERT_EQ(preview.corner_normals.size(), preview.triangles.size());

    std::size_t curved_triangles = 0;
    double worst_sagitta = 0.0;
    for (std::size_t index = 0; index < preview.triangles.size(); ++index) {
        const auto& triangle = preview.triangles[index];
        const auto [bottom, top] =
            std::ranges::minmax_element(triangle, {}, [](const auto& p) { return p[2]; });
        if ((*top)[2] - (*bottom)[2] > 1e-8 && std::ranges::all_of(triangle, [](const auto& p) {
                return std::abs(std::hypot(p[0], p[1]) - radius) < 1e-8;
            })) {
            ++curved_triangles;
            for (std::size_t i = 0; i < triangle.size(); ++i) {
                const auto& a = triangle[i];
                const auto& b = triangle[(i + 1) % triangle.size()];
                const auto& normal = preview.corner_normals[index][i];
                EXPECT_NEAR(normal[0], a[0] / radius, 1e-6);
                EXPECT_NEAR(normal[1], a[1] / radius, 1e-6);
                EXPECT_NEAR(normal[2], 0.0, 1e-6);
                worst_sagitta = std::max(
                    worst_sagitta, radius - std::hypot((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0));
            }
        }
    }
    ASSERT_GT(curved_triangles, 2U);
    // 名义圆柱弦高，容许 OCCT 交换往返的 1e-8 mm 坐标舍入。
    EXPECT_GT(worst_sagitta, 0.0);
    EXPECT_LE(worst_sagitta, std::hypot(0.25, 0.25, 2.0) * 0.0001 + 1e-8);

    const std::lock_guard lock(panta::geometry::detail::occt_mutex());
    std::istringstream saved(preview.brep, std::ios::binary);
    TopoDS_Shape saved_shape;
    BinTools::Read(saved_shape, saved);
    ASSERT_FALSE(saved_shape.IsNull());
    panta::geometry::detail::DecodedShape decoded;
    decoded.shape = saved_shape;
    const auto regenerated =
        panta::geometry::detail::build_geometry_asset(std::move(decoded), "B-rep");
    ASSERT_EQ(regenerated.status, GeometryImportStatus::kNone) << regenerated.detail;
    EXPECT_EQ(regenerated.embedded_triangle_count, 0U);
    EXPECT_EQ(regenerated.triangles, preview.triangles);
    EXPECT_EQ(regenerated.corner_normals, preview.corner_normals);
}

TEST(StepImport, LargePartKeepsSmallRoundOutlineAndReversedNormals) {
    const std::lock_guard lock(panta::geometry::detail::occt_mutex());
    constexpr double radius = 3.0;
    gp_Trsf placement;
    placement.SetRotation(gp_Ax1(gp_Pnt(), gp_Dir(0, 1, 0)), std::numbers::pi / 2.0);
    placement.SetTranslationPart(gp_Vec(7, 8, 9));
    const auto inverse = placement.Inverted();
    panta::geometry::detail::DecodedShape decoded;
    decoded.shape = BRepPrimAPI_MakeCylinder(radius, 240.0, std::numbers::pi / 2.0)
                        .Shape()
                        .Reversed()
                        .Moved(TopLoc_Location(placement));
    const auto preview = panta::geometry::detail::build_geometry_asset(std::move(decoded), "STEP");
    ASSERT_EQ(preview.status, GeometryImportStatus::kNone) << preview.detail;
    ASSERT_EQ(preview.corner_normals.size(), preview.triangles.size());
    std::size_t curved_triangles = 0;
    std::size_t flat_caps = 0;
    double worst_sagitta = 0.0;
    for (std::size_t index = 0; index < preview.triangles.size(); ++index) {
        const auto& triangle = preview.triangles[index];
        const auto& normals = preview.corner_normals[index];
        std::array<gp_Pnt, 3> local;
        std::ranges::transform(triangle, local.begin(), [&inverse](const auto& p) {
            return gp_Pnt(p[0], p[1], p[2]).Transformed(inverse);
        });
        if (std::abs(local[0].Z() - local[1].Z()) < 1e-6 &&
            std::abs(local[0].Z() - local[2].Z()) < 1e-6) {
            EXPECT_EQ(normals, panta::geometry::SurfaceTriangleNormals{});
            ++flat_caps;
        } else if (std::ranges::all_of(local, [](const auto& p) {
                       return std::abs(std::hypot(p.X(), p.Y()) - radius) < 1e-6;
                   })) {
            ++curved_triangles;
            for (std::size_t corner = 0; corner < triangle.size(); ++corner) {
                const auto& point = local[corner];
                const auto& normal = normals[corner];
                const auto expected = gp_Dir(-point.X(), -point.Y(), 0).Transformed(placement);
                EXPECT_NEAR(normal[0], expected.X(), 1e-6);
                EXPECT_NEAR(normal[1], expected.Y(), 1e-6);
                EXPECT_NEAR(normal[2], expected.Z(), 1e-6);
                const auto& next = local[(corner + 1) % local.size()];
                worst_sagitta =
                    std::max(worst_sagitta, radius - std::hypot((point.X() + next.X()) / 2.0,
                                                                (point.Y() + next.Y()) / 2.0));
            }
        }
    }
    EXPECT_GT(curved_triangles, 0U);
    EXPECT_GT(flat_caps, 0U);
    // 半径 3 mm 时，0.15 rad 圆心角对应约 8.4 μm 弦高。
    EXPECT_GT(worst_sagitta, 0.0);
    EXPECT_LE(worst_sagitta, radius * (1.0 - std::cos(0.15 / 2.0)) + 1e-6);
}

TEST(StepImport, BadPreciseFaceReportsExhaustedPreviewWithoutPublishingPartialTriangles) {
    const std::lock_guard lock(panta::geometry::detail::occt_mutex());
    BRep_Builder builder;
    TopoDS_Compound source;
    builder.MakeCompound(source);
    builder.Add(source, BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape());
    // 保留精确支撑平面，但没有可供三角化的裁剪线框。
    for (int i = 0; i < 2; ++i) {
        TopoDS_Face broken;
        builder.MakeFace(broken, new Geom_Plane(gp_Pln()), 1e-7);
        builder.Add(source, broken);
    }
    panta::geometry::detail::DecodedShape decoded;
    decoded.shape = source;
    const auto failed = panta::geometry::detail::build_geometry_asset(std::move(decoded), "STEP");
    ASSERT_EQ(failed.status, GeometryImportStatus::kPreviewFailed) << failed.detail;
    EXPECT_NE(failed.detail.find("after 3 attempts: CAD face 6"), std::string::npos)
        << failed.detail;
    EXPECT_NE(failed.detail.find("2 failed faces"), std::string::npos) << failed.detail;
    EXPECT_EQ(failed.summary.faces, 8U);
    EXPECT_TRUE(failed.triangles.empty());
    EXPECT_TRUE(failed.brep.empty());
}

TEST(StepImport, PreviewKeepsDiscreteFaceAlongsideGeneratedExactFaces) {
    const std::lock_guard lock(panta::geometry::detail::occt_mutex());
    BRep_Builder builder;
    TopoDS_Compound source;
    builder.MakeCompound(source);
    builder.Add(source, BRepPrimAPI_MakeCylinder(1.0, 1.0).Shape());
    const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(3, 1, false);
    mesh->SetNode(1, gp_Pnt(2, 0, 0));
    mesh->SetNode(2, gp_Pnt(3, 0, 0));
    mesh->SetNode(3, gp_Pnt(2, 1, 0));
    mesh->SetTriangle(1, Poly_Triangle(1, 2, 3));
    TopoDS_Face discrete;
    builder.MakeFace(discrete, mesh);
    builder.Add(source, discrete);

    panta::geometry::detail::DecodedShape decoded;
    decoded.shape = source;
    const auto preview = panta::geometry::detail::build_geometry_asset(std::move(decoded), "STEP");
    ASSERT_EQ(preview.status, GeometryImportStatus::kNone) << preview.detail;
    ASSERT_GT(preview.triangles.size(), 13U);
    ASSERT_EQ(preview.corner_normals.size(), preview.triangles.size());
    EXPECT_EQ(preview.embedded_triangle_count, 1U);
    EXPECT_EQ(preview.triangles.front(),
              (panta::geometry::SurfaceTriangle{{{2, 0, 0}, {3, 0, 0}, {2, 1, 0}}}));
    EXPECT_EQ(preview.corner_normals.front(), panta::geometry::SurfaceTriangleNormals{});
    EXPECT_TRUE(std::ranges::any_of(preview.corner_normals, [](const auto& normals) {
        return normals != panta::geometry::SurfaceTriangleNormals{};
    }));
    EXPECT_FALSE(preview.can_mesh_solid);
}

TEST(StepImport, ParallelMixedPreviewPreservesOrderedTrianglesAndNormals) {
    using namespace panta::geometry;
    {
        const std::lock_guard lock(detail::occt_mutex());
        ASSERT_TRUE(OSD_Parallel::ToUseOcctThreads());
        ASSERT_EQ(OSD_ThreadPool::DefaultPool(2)->NbThreads(), 2);
    }
    const auto source = [] {
        const std::lock_guard lock(detail::occt_mutex());
        BRep_Builder builder;
        TopoDS_Compound compound;
        builder.MakeCompound(compound);
        for (int box = 0; box < 4; ++box) {
            const auto origin = gp_Pnt(12.0 * box, 0.0, 0.0);
            builder.Add(compound, BRepPrimAPI_MakeBox(origin, 6.0, 5.0, 10.0).Shape());
        }
        builder.Add(compound, BRepPrimAPI_MakeCylinder(1.0, 2.0).Shape());
        const occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(3, 1, false);
        mesh->SetNode(1, gp_Pnt(50.0, 0.0, 0.0));
        mesh->SetNode(2, gp_Pnt(51.0, 0.0, 0.0));
        mesh->SetNode(3, gp_Pnt(51.0, 1.0, 0.0));
        mesh->SetTriangle(1, Poly_Triangle(1, 2, 3));
        TopoDS_Face discrete;
        builder.MakeFace(discrete, mesh);
        builder.Add(compound, discrete);
        return compound;
    }();
    const auto preview = [&](std::uint32_t threads) {
        return detail::run_import<GeometryProjectAsset>("preview test failed", [&] {
            detail::DecodedShape decoded;
            decoded.shape = source;
            detail::DecodedLayer layer;
            layer.name = "Box row";
            detail::summarize_geometry(source, decoded.summary, layer.faces);
            decoded.layers.push_back(std::move(layer));
            return detail::build_geometry_asset(std::move(decoded), "STEP",
                                                detail::PreviewNormals::kCadSurface, threads);
        });
    };
    auto parallel_preview = std::async(std::launch::async, preview, 2);
    const auto serial = preview(1);
    const auto parallel = parallel_preview.get();
    ASSERT_EQ(serial.status, GeometryImportStatus::kNone) << serial.detail;
    ASSERT_EQ(parallel.status, GeometryImportStatus::kNone) << parallel.detail;
    EXPECT_EQ(parallel.embedded_triangle_count, 1U);
    EXPECT_EQ(parallel.triangles, serial.triangles);
    EXPECT_EQ(parallel.corner_normals, serial.corner_normals);
    EXPECT_EQ(parallel.summary.faces, serial.summary.faces);
    EXPECT_EQ(parallel.brep, serial.brep);
    ASSERT_EQ(parallel.layers.size(), 1U);
    ASSERT_EQ(serial.layers.size(), 1U);
    EXPECT_EQ(parallel.layers.front().name, serial.layers.front().name);
    const auto& serial_ranges = serial.layers.front().ranges;
    const auto& parallel_ranges = parallel.layers.front().ranges;
    ASSERT_EQ(serial_ranges.size(), parallel_ranges.size());
    for (std::size_t index = 0; index < serial_ranges.size(); ++index) {
        EXPECT_EQ(parallel_ranges[index].begin, serial_ranges[index].begin);
        EXPECT_EQ(parallel_ranges[index].end, serial_ranges[index].end);
    }
}

TEST(StepImport, LargeCurvedFaceKeepsPreviewTriangleDensityBounded) {
    const std::lock_guard lock(panta::geometry::detail::occt_mutex());
    const auto shape = BRepPrimAPI_MakeSphere(200.0).Shape();
    const auto import = [&](std::uint32_t threads) {
        panta::geometry::detail::DecodedShape decoded;
        decoded.shape = shape;
        return panta::geometry::detail::build_geometry_asset(
            std::move(decoded), "STEP", panta::geometry::detail::PreviewNormals::kCadSurface,
            threads);
    };
    const auto preview = import(1);
    const auto budgeted = import(2);
    ASSERT_EQ(budgeted.status, GeometryImportStatus::kNone) << budgeted.detail;
    EXPECT_EQ(budgeted.triangles, preview.triangles);
    EXPECT_EQ(budgeted.corner_normals, preview.corner_normals);
    ASSERT_EQ(preview.status, GeometryImportStatus::kNone) << preview.detail;
    EXPECT_EQ(preview.summary.faces, 1U);
    EXPECT_TRUE(preview.can_mesh_solid);
    // 激进的面内挠度曾为此球面生成逾 11 万片。留出不同 OCCT 平台离散结果的余量。
    EXPECT_GT(preview.triangles.size(), 128U);
    EXPECT_LT(preview.triangles.size(), 20000U);
    ASSERT_EQ(preview.corner_normals.size(), preview.triangles.size());
    for (const auto& [a, b, c] : preview.triangles) {
        const gp_Vec ab(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
        const gp_Vec ac(c[0] - a[0], c[1] - a[1], c[2] - a[2]);
        EXPECT_GT(ab.Crossed(ac).Magnitude(), 0.0);
    }
}

TEST(StepImport, ProjectAssetsKeepBothAttachedAndDiscreteAp242Triangulations) {
    std::ifstream combined(fixture_dir() / "box_ap242_tessellated.step", std::ios::binary);
    const auto cad = panta::geometry::prepare_step_asset(combined);
    ASSERT_EQ(cad.status, GeometryImportStatus::kNone) << cad.detail;
    EXPECT_TRUE(cad.can_mesh_solid);
    EXPECT_FALSE(cad.brep.empty());
    EXPECT_EQ(cad.triangles.size(), 12u);
    EXPECT_EQ(cad.embedded_triangle_count, cad.triangles.size());
    EXPECT_NEAR(cad.summary.bbox_min[0], 13.0, 1e-6);
    EXPECT_NEAR(cad.summary.bbox_max[2], 73.0, 1e-6);
    for (const auto& triangle : cad.triangles) {
        for (const auto& point : triangle) {
            EXPECT_TRUE(point[0] == 13.0 || point[0] == 23.0);
            EXPECT_TRUE(point[1] == 29.0 || point[1] == 49.0);
            EXPECT_TRUE(point[2] == 43.0 || point[2] == 73.0);
        }
    }

    std::ifstream faceted(fixture_dir() / "triangle_ap242.step", std::ios::binary);
    const auto surface = panta::geometry::prepare_step_asset(faceted);
    ASSERT_EQ(surface.status, GeometryImportStatus::kNone) << surface.detail;
    EXPECT_FALSE(surface.can_mesh_solid);
    EXPECT_TRUE(surface.brep.empty());
    ASSERT_EQ(surface.triangles.size(), 1u);
    EXPECT_EQ(surface.embedded_triangle_count, 1u);
    EXPECT_EQ(surface.triangles.front(),
              (panta::geometry::SurfaceTriangle{{{17, 22, 0}, {18, 24, 0}, {16, 24, 0}}}));
}

TEST(StepImport, InvalidBinaryBRepReturnsStructuredError) {
    std::istringstream invalid("invalid B-rep");
    const auto result = panta::geometry::restore_brep(invalid);
    EXPECT_NE(result.status, GeometryImportStatus::kNone);
    EXPECT_EQ(result.shape.id, 0u);
}

TEST(StepImport, MalformedEmbeddedTriangleRejectsTheWholeSourceSurface) {
    std::ifstream fixture(fixture_dir() / "triangle_ap242.step", std::ios::binary);
    std::ostringstream text;
    text << fixture.rdbuf();
    auto source = std::move(text).str();
    const auto index = source.find("    (1,2,3)));");
    ASSERT_NE(index, std::string::npos);
    source.insert(index, "    (1,1,2),\n");
    std::istringstream invalid(source);
    const auto result = panta::geometry::prepare_step_asset(invalid);
    EXPECT_EQ(result.status, GeometryImportStatus::kParseFailed);
    EXPECT_EQ(result.detail, "invalid triangle in the embedded STEP surface mesh");
}

TEST(StepImport, AttachedMeshOutsideItsExactFaceIsRejected) {
    std::ifstream fixture(fixture_dir() / "box_ap242_tessellated.step", std::ios::binary);
    std::ostringstream text;
    text << fixture.rdbuf();
    auto source = std::move(text).str();
    const std::string vertex = "COORDINATES_LIST('',4,((0.,0.,0.)";
    const auto index = source.find(vertex);
    ASSERT_NE(index, std::string::npos);
    source.replace(index, vertex.size(), "COORDINATES_LIST('',4,((100.,0.,0.)");
    std::istringstream invalid(source);
    const auto result = panta::geometry::prepare_step_asset(invalid);
    EXPECT_EQ(result.status, GeometryImportStatus::kParseFailed);
    EXPECT_EQ(result.detail, "invalid triangle in the embedded STEP surface mesh");
}

} // namespace
