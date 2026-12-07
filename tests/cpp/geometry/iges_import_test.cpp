/// OCCT IGES 毫米与英寸来源、精确几何和预览离散化回归。
#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <gtest/gtest.h>
#include <panta/geometry/geometry_import.hpp>
#include <sstream>
#include <string>

namespace {
namespace geometry = panta::geometry;

#define PANTA_IGES_STRINGIFY_IMPL(path) #path
#define PANTA_IGES_STRINGIFY(path) PANTA_IGES_STRINGIFY_IMPL(path)
std::string fixture_path(const char* name) {
    const std::filesystem::path root(PANTA_IGES_STRINGIFY(PANTA_GEOMETRY_FIXTURE_DIR));
    return (root / name).string();
}
#undef PANTA_IGES_STRINGIFY
#undef PANTA_IGES_STRINGIFY_IMPL

struct ExpectedGeometry {
    const char* file;
    geometry::LengthUnit source_unit;
    double unit_to_mm;
    std::array<double, 3> dimensions;
    std::uint32_t solids;
    std::uint32_t faces;
};

TEST(IgesImport, ConvertsLengthUnitsAndRetainsExactGeometry) {
    using enum geometry::LengthUnit;
    const ExpectedGeometry sample[] = {
        {"box_mm.igs", kMillimetre, 1., {10., 20., 30.}, 1, 6},
        {"box_in.iges", kInch, 25.4, {25.4, 50.8, 76.2}, 1, 6},
        {"cylinder_surface_mm.igs", kMillimetre, 1., {10., 10., 20.}, 0, 1},
        {"cylinder_surface_in.iges", kInch, 25.4, {10., 10., 20.}, 0, 1},
    };
    for (const auto& expected : sample) {
        SCOPED_TRACE(expected.file);
        const auto imported = geometry::prepare_iges_asset(fixture_path(expected.file));
        ASSERT_EQ(imported.status, geometry::GeometryImportStatus::kNone) << imported.detail;
        const auto& summary = imported.summary;
        EXPECT_EQ(summary.source_unit, expected.source_unit);
        EXPECT_DOUBLE_EQ(summary.source_unit_to_mm, expected.unit_to_mm);
        EXPECT_EQ(summary.roots_total, 1U);
        EXPECT_EQ(summary.roots_transferred, 1U);
        EXPECT_EQ(summary.solids, expected.solids);
        EXPECT_EQ(summary.faces, expected.faces);
        EXPECT_EQ(imported.can_mesh_solid, expected.solids == 1);
        EXPECT_EQ(imported.embedded_triangle_count, 0U);
        EXPECT_FALSE(imported.triangles.empty());
        ASSERT_FALSE(imported.brep.empty());
        for (std::size_t axis = 0; axis < expected.dimensions.size(); ++axis) {
            EXPECT_NEAR(summary.bbox_max[axis] - summary.bbox_min[axis], expected.dimensions[axis],
                        1e-5);
        }

        std::istringstream brep(imported.brep);
        const auto restored = geometry::restore_brep(brep);
        ASSERT_EQ(restored.status, geometry::GeometryImportStatus::kNone) << restored.detail;
        EXPECT_EQ(restored.summary.solids, expected.solids);
        EXPECT_EQ(restored.summary.faces, expected.faces);
        EXPECT_EQ(geometry::release_shape(restored.shape), geometry::ShapeRepositoryStatus::kNone);
    }
}

TEST(IgesImport, FailedRootReportsTheOriginalDirectoryEntry) {
    const auto imported = geometry::prepare_iges_asset(fixture_path("box_missing_shell.igs"));
    EXPECT_EQ(imported.status, geometry::GeometryImportStatus::kTransferIncomplete);
    EXPECT_NE(imported.detail.find("directory entry D1"), std::string::npos);
    EXPECT_EQ(imported.summary.roots_transferred, 0U);
    EXPECT_TRUE(imported.brep.empty());
    EXPECT_TRUE(imported.triangles.empty());
}

TEST(IgesImport, SolidWithDetachedFaceCannotGenerateVolumeMesh) {
    const auto imported = geometry::prepare_iges_asset(fixture_path("box_with_detached_face.igs"));
    ASSERT_EQ(imported.status, geometry::GeometryImportStatus::kNone) << imported.detail;
    EXPECT_EQ(imported.summary.roots_transferred, 2U);
    EXPECT_EQ(imported.summary.solids, 1U);
    EXPECT_EQ(imported.summary.faces, 7U);
    EXPECT_FALSE(imported.can_mesh_solid);
    EXPECT_FALSE(imported.brep.empty());
    EXPECT_EQ(imported.triangles.size(), 14U);
}

TEST(IgesImport, MalformedInputReturnsDiagnosticAndDoesNotPoisonTheNextRead) {
    const auto malformed = geometry::prepare_iges_asset(fixture_path("invalid_text.step"));
    EXPECT_NE(malformed.status, geometry::GeometryImportStatus::kNone);
    EXPECT_NE(malformed.detail.find("IGES"), std::string::npos);
    EXPECT_TRUE(malformed.brep.empty());
    EXPECT_TRUE(malformed.triangles.empty());

    const auto recovered = geometry::prepare_iges_asset(fixture_path("box_in.iges"));
    EXPECT_EQ(recovered.status, geometry::GeometryImportStatus::kNone) << recovered.detail;
}

} // namespace
