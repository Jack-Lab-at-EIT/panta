/// 原生几何修复的拓扑分类、封闭条件与精确三角面载荷测试。
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <BinTools.hxx>
#include <BinTools_FormatVersion.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <array>
#include <filesystem>
#include <fstream>
#include <gp_Pnt.hxx>
#include <gtest/gtest.h>
#include <ios>
#include <panta/geometry/geometry_import.hpp>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

namespace {

using panta::geometry::GeometryRepairKind;
using panta::geometry::GeometryRepairReport;
using panta::geometry::SurfaceTriangle;

#ifndef PANTA_STRINGIFY
#define PANTA_STRINGIFY_(value) (#value)
#define PANTA_STRINGIFY(value) (PANTA_STRINGIFY_(value))
#endif

const std::filesystem::path& fixture_dir() {
    static const std::filesystem::path dir = PANTA_STRINGIFY(PANTA_GEOMETRY_FIXTURE_DIR);
    return dir;
}

std::vector<SurfaceTriangle> cube_triangles() {
    const std::array<std::array<double, 3>, 8> p{{
        {{0, 0, 0}},
        {{1, 0, 0}},
        {{1, 1, 0}},
        {{0, 1, 0}},
        {{0, 0, 1}},
        {{1, 0, 1}},
        {{1, 1, 1}},
        {{0, 1, 1}},
    }};
    return {
        SurfaceTriangle{{p[0], p[2], p[1]}}, SurfaceTriangle{{p[0], p[3], p[2]}},
        SurfaceTriangle{{p[4], p[5], p[6]}}, SurfaceTriangle{{p[4], p[6], p[7]}},
        SurfaceTriangle{{p[0], p[1], p[5]}}, SurfaceTriangle{{p[0], p[5], p[4]}},
        SurfaceTriangle{{p[1], p[2], p[6]}}, SurfaceTriangle{{p[1], p[6], p[5]}},
        SurfaceTriangle{{p[2], p[3], p[7]}}, SurfaceTriangle{{p[2], p[7], p[6]}},
        SurfaceTriangle{{p[3], p[0], p[4]}}, SurfaceTriangle{{p[3], p[4], p[7]}},
    };
}

std::vector<SurfaceTriangle> crossing_prism_triangles() {
    const std::array<std::array<double, 3>, 8> p{{
        {{0, 0, 0}},
        {{3, 3, 0}},
        {{0, 3, 0}},
        {{2, 0, 0}},
        {{0, 0, 1}},
        {{3, 3, 1}},
        {{0, 3, 1}},
        {{2, 0, 1}},
    }};
    return {
        SurfaceTriangle{{p[0], p[1], p[5]}}, SurfaceTriangle{{p[0], p[5], p[4]}},
        SurfaceTriangle{{p[1], p[2], p[6]}}, SurfaceTriangle{{p[1], p[6], p[5]}},
        SurfaceTriangle{{p[2], p[3], p[7]}}, SurfaceTriangle{{p[2], p[7], p[6]}},
        SurfaceTriangle{{p[3], p[0], p[4]}}, SurfaceTriangle{{p[3], p[4], p[7]}},
        SurfaceTriangle{{p[0], p[2], p[1]}}, SurfaceTriangle{{p[0], p[3], p[2]}},
        SurfaceTriangle{{p[4], p[5], p[6]}}, SurfaceTriangle{{p[4], p[6], p[7]}},
    };
}

TopoDS_Compound disconnected_cube_shape(double top_shift = 0.0) {
    std::array<std::array<gp_Pnt, 4>, 6> faces{{
        {{{0, 0, 0}, {0, 1, 0}, {1, 1, 0}, {1, 0, 0}}},
        {{{0, 0, 1}, {1, 0, 1}, {1, 1, 1}, {0, 1, 1}}},
        {{{0, 0, 0}, {1, 0, 0}, {1, 0, 1}, {0, 0, 1}}},
        {{{1, 0, 0}, {1, 1, 0}, {1, 1, 1}, {1, 0, 1}}},
        {{{1, 1, 0}, {0, 1, 0}, {0, 1, 1}, {1, 1, 1}}},
        {{{0, 1, 0}, {0, 0, 0}, {0, 0, 1}, {0, 1, 1}}},
    }};
    for (auto& point : faces[1])
        point.SetZ(point.Z() + top_shift);
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    for (const auto& face_points : faces) {
        BRepBuilderAPI_MakePolygon polygon;
        for (const auto& point : face_points)
            polygon.Add(point);
        polygon.Close();
        const BRepBuilderAPI_MakeFace face(polygon.Wire());
        builder.Add(compound, face.Face());
    }
    return compound;
}

TopoDS_Shell disconnected_cube_shell(double top_shift = 0.0) {
    const auto compound = disconnected_cube_shape(top_shift);
    BRep_Builder builder;
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    for (TopoDS_Iterator child(compound); child.More(); child.Next())
        builder.Add(shell, child.Value());
    return shell;
}

TopoDS_Shell closed_box_shell() {
    const TopoDS_Solid solid = BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Solid();
    TopExp_Explorer shell(solid, TopAbs_SHELL);
    return TopoDS::Shell(shell.Current());
}

std::string encode_brep(const TopoDS_Shape& shape) {
    std::ostringstream output(std::ios::binary);
    BinTools::Write(shape, output, true, false, BinTools_FormatVersion_VERSION_4);
    return std::move(output).str();
}

TEST(GeometryRepair, ClosedFacetedCubeBecomesOneSolidAndKeepsInputTriangles) {
    const auto triangles = cube_triangles();
    const auto candidate = panta::geometry::build_faceted_solid(triangles);
    ASSERT_EQ(candidate.after.kind, GeometryRepairKind::kReady) << candidate.after.detail;
    EXPECT_EQ(candidate.before.kind, GeometryRepairKind::kUnsupported);
    EXPECT_TRUE(candidate.asset.can_mesh_solid);
    EXPECT_FALSE(candidate.asset.brep.empty());
    EXPECT_EQ(candidate.asset.triangles, triangles);
    EXPECT_EQ(candidate.asset.embedded_triangle_count, triangles.size());
    EXPECT_EQ(candidate.asset.summary.solids, 1u);
    EXPECT_NEAR(candidate.asset.summary.bbox_max[0], 1.0, 1e-6);
}

TEST(GeometryRepair, FacetedRepairRejectsTriangleCountAboveCap) {
    auto triangles = cube_triangles();
    const auto triangle = triangles.front();
    triangles.resize(panta::geometry::kMaxFacetedRepairTriangles + 1, triangle);
    const auto candidate = panta::geometry::build_faceted_solid(triangles);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_EQ(candidate.after.detail,
              "faceted repair is limited to " +
                  std::to_string(panta::geometry::kMaxFacetedRepairTriangles) + " triangles");
    EXPECT_FALSE(candidate.asset.can_mesh_solid);
    EXPECT_TRUE(candidate.asset.brep.empty());
}

TEST(GeometryRepair, OpenFacetedSurfaceIsRejectedWithoutFillingHole) {
    auto triangles = cube_triangles();
    triangles.pop_back();
    const auto candidate = panta::geometry::build_faceted_solid(triangles);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_EQ(candidate.after.detail, "triangle soup is open");
    EXPECT_FALSE(candidate.asset.can_mesh_solid);
}

TEST(GeometryRepair, InconsistentTriangleWindingIsRejected) {
    auto triangles = cube_triangles();
    std::swap(triangles.front()[1], triangles.front()[2]);
    const auto candidate = panta::geometry::build_faceted_solid(triangles);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_EQ(candidate.after.detail, "triangle winding is inconsistent across a shared edge");
}

TEST(GeometryRepair, SelfIntersectingFacetedShellIsRejected) {
    const auto candidate = panta::geometry::build_faceted_solid(crossing_prism_triangles());
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_NE(candidate.after.detail.find("self-intersecting"), std::string::npos)
        << candidate.after.detail;
}

TEST(GeometryRepair, ValidFacetedSolidCanBeInspectedFromBinaryBrep) {
    const auto candidate = panta::geometry::build_faceted_solid(cube_triangles());
    ASSERT_EQ(candidate.after.kind, GeometryRepairKind::kReady) << candidate.after.detail;
    const auto report = panta::geometry::inspect_brep(candidate.asset.brep);
    EXPECT_EQ(report.kind, GeometryRepairKind::kReady) << report.detail;
    EXPECT_EQ(report.free_edges, 0u);
    EXPECT_EQ(report.multiple_edges, 0u);
}

TEST(GeometryRepair, CollapsedPoleEdgesDoNotMakeASphereOpen) {
    const auto report =
        panta::geometry::inspect_brep(encode_brep(BRepPrimAPI_MakeSphere(2.0).Shape()));
    EXPECT_EQ(report.kind, GeometryRepairKind::kReady) << report.detail;
    EXPECT_EQ(report.free_edges, 0u);
}

TEST(GeometryRepair, SewJoinsSixDisconnectedButTouchingExactFaces) {
    const auto source = encode_brep(disconnected_cube_shell());
    const auto before = panta::geometry::inspect_brep(source);
    ASSERT_EQ(before.kind, GeometryRepairKind::kOpenShell) << before.detail;
    EXPECT_EQ(before.free_edges, 24u);
    const auto candidate = panta::geometry::sew_brep(source, 0.01);
    ASSERT_EQ(candidate.after.kind, GeometryRepairKind::kReady) << candidate.after.detail;
    EXPECT_EQ(candidate.before.free_edges, 24u);
    EXPECT_EQ(candidate.asset.summary.solids, 1u);
    EXPECT_TRUE(candidate.asset.can_mesh_solid);
}

TEST(GeometryRepair, SewAcceptsSmallGapWithinSelectedTolerance) {
    const auto candidate =
        panta::geometry::sew_brep(encode_brep(disconnected_cube_shell(0.005)), 0.01);
    ASSERT_EQ(candidate.after.kind, GeometryRepairKind::kReady) << candidate.after.detail;
    EXPECT_EQ(candidate.asset.summary.solids, 1u);
}

TEST(GeometryRepair, ClosedShellIsReportedAndPromotedWithoutChangingItsBounds) {
    const std::string source = encode_brep(closed_box_shell());
    const auto before = panta::geometry::inspect_brep(source);
    ASSERT_EQ(before.kind, GeometryRepairKind::kClosedShell) << before.detail;
    const auto candidate = panta::geometry::sew_brep(source, 0.01);
    ASSERT_EQ(candidate.after.kind, GeometryRepairKind::kReady) << candidate.after.detail;
    EXPECT_EQ(candidate.before.kind, GeometryRepairKind::kClosedShell);
    EXPECT_TRUE(candidate.asset.can_mesh_solid);
}

TEST(GeometryRepair, SewRejectsBoundaryGapWiderThanSelectedTolerance) {
    const auto candidate =
        panta::geometry::sew_brep(encode_brep(disconnected_cube_shell(0.05)), 0.01);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_FALSE(candidate.after.detail.empty());
}

TEST(GeometryRepair, SewRejectsSourceVerticesWithExcessiveTolerance) {
    auto shape = disconnected_cube_shell();
    BRep_Builder builder;
    for (TopExp_Explorer explorer(shape, TopAbs_VERTEX); explorer.More(); explorer.Next())
        builder.UpdateVertex(TopoDS::Vertex(explorer.Current()), 0.2);
    const auto candidate = panta::geometry::sew_brep(encode_brep(shape), 0.01);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_NE(candidate.after.detail.find("cannot be proven"), std::string::npos);
}

TEST(GeometryRepair, SewRejectsFacesWithExcessiveTolerance) {
    auto shape = disconnected_cube_shell();
    BRep_Builder builder;
    TopExp_Explorer face(shape, TopAbs_FACE);
    ASSERT_TRUE(face.More());
    builder.UpdateFace(TopoDS::Face(face.Current()), 0.2);
    const auto candidate = panta::geometry::sew_brep(encode_brep(shape), 0.01);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_NE(candidate.after.detail.find("cannot be proven"), std::string::npos);
}

TEST(GeometryRepair, SewRejectsNestedPartGrouping) {
    BRep_Builder builder;
    TopoDS_Compound nested;
    builder.MakeCompound(nested);
    builder.Add(nested, disconnected_cube_shape());
    const auto candidate = panta::geometry::sew_brep(encode_brep(nested), 0.01);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_NE(candidate.after.detail.find("ambiguous part provenance"), std::string::npos);
}

TEST(GeometryRepair, SewRejectsMultipleExplicitShells) {
    const TopoDS_Solid first = BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Solid();
    const TopoDS_Solid second = BRepPrimAPI_MakeBox(gp_Pnt(2.0, 0.0, 0.0), 1.0, 1.0, 1.0).Solid();
    TopExp_Explorer first_shell(first, TopAbs_SHELL);
    TopExp_Explorer second_shell(second, TopAbs_SHELL);
    ASSERT_TRUE(first_shell.More());
    ASSERT_TRUE(second_shell.More());
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    builder.Add(compound, first_shell.Current());
    builder.Add(compound, second_shell.Current());
    const auto candidate = panta::geometry::sew_brep(encode_brep(compound), 0.01);
    EXPECT_EQ(candidate.after.kind, GeometryRepairKind::kFailed);
    EXPECT_FALSE(candidate.after.detail.empty());
}

TEST(GeometryRepair, ClosedShellStepFixtureImportsAndRepairs) {
    std::ifstream source(fixture_dir() / "sewable_cube_mm.step", std::ios::binary);
    const auto imported = panta::geometry::prepare_step_asset(source);
    ASSERT_EQ(imported.status, panta::geometry::GeometryImportStatus::kNone) << imported.detail;
    EXPECT_EQ(imported.summary.source_unit, panta::geometry::LengthUnit::kMillimetre);
    const auto repaired = panta::geometry::sew_brep(imported.brep, 0.01);
    ASSERT_EQ(repaired.after.kind, GeometryRepairKind::kReady) << repaired.after.detail;
    EXPECT_EQ(repaired.asset.summary.solids, 1u);
}

TEST(GeometryRepair, InvalidAndOutOfRangeSewingTolerancesReturnExplicitFailure) {
    const auto candidate = panta::geometry::build_faceted_solid(cube_triangles());
    ASSERT_EQ(candidate.after.kind, GeometryRepairKind::kReady) << candidate.after.detail;
    EXPECT_EQ(panta::geometry::sew_brep(candidate.asset.brep, 0.0).after.kind,
              GeometryRepairKind::kFailed);
    EXPECT_EQ(panta::geometry::sew_brep(candidate.asset.brep, 0.101).after.kind,
              GeometryRepairKind::kFailed);
}

TEST(GeometryRepair, InvalidBinaryPayloadIsReported) {
    const auto report = panta::geometry::inspect_brep("not a binary B-rep");
    EXPECT_EQ(report.kind, GeometryRepairKind::kFailed);
    EXPECT_FALSE(report.detail.empty());
}

} // namespace
