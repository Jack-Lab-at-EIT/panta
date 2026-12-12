/// VTP 读取的三角拓扑、字段对应和输入诊断。
#include <array>
#include <cmath>
#include <cstdint>
#include <fstream>
#include <gtest/gtest.h>
#include <ios>
#include <iterator>
#include <panta/vtk_io/xml_grid_import.hpp>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

namespace {

constexpr std::uint64_t max_bytes = 1024ULL * 1024;

std::string fixture_xml() {
#define PANTA_VTP_STRINGIFY_IMPL(path) #path
#define PANTA_VTP_STRINGIFY(path) PANTA_VTP_STRINGIFY_IMPL(path)
    std::ifstream file(PANTA_VTP_STRINGIFY(PANTA_VTK_IO_FIXTURES) "/indexed_surface.vtp",
                       std::ios::binary);
#undef PANTA_VTP_STRINGIFY
#undef PANTA_VTP_STRINGIFY_IMPL
    return {std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()};
}

TEST(VtpImport, PreservesOriginalPointAndCellIdentities) {
    const auto xml = fixture_xml();
    ASSERT_FALSE(xml.empty());
    const auto grid = panta::vtk_io::read_vtp(xml, max_bytes);
    ASSERT_EQ(grid.points.size(), 6U);
    EXPECT_EQ(grid.points[0], grid.points[4]);
    ASSERT_EQ(grid.cells.size(), 3U);
    EXPECT_EQ(grid.cells[0].nodes, (std::array<std::uint32_t, 4>{0, 1, 2, 0}));
    EXPECT_EQ(grid.cells[1].nodes, (std::array<std::uint32_t, 4>{1, 3, 2, 0}));
    EXPECT_EQ(grid.cells[2].nodes, (std::array<std::uint32_t, 4>{4, 5, 3, 0}));
    EXPECT_FALSE(grid.cells[0].tetrahedron);
    EXPECT_FALSE(grid.millimetres_per_unit.has_value());
    EXPECT_EQ(grid.time, 1.25);
    ASSERT_EQ(grid.fields.size(), 3U);
    const auto& temperature = grid.fields[0];
    EXPECT_TRUE(temperature.point_data);
    EXPECT_EQ(temperature.units, "K");
    ASSERT_EQ(temperature.values.size(), 6U);
    EXPECT_TRUE(std::isnan(temperature.values[0]));
    EXPECT_EQ(temperature.values[4], 330);
    EXPECT_EQ(grid.fields[1].name, "source_face_id");
    EXPECT_EQ(grid.fields[1].values, (std::vector<double>{7, 9, 11}));
    EXPECT_FALSE(grid.fields[2].point_data);
    EXPECT_EQ(grid.fields[2].units, "Pa");
    EXPECT_EQ(grid.fields[2].values, (std::vector<double>{101, 202, 303}));
}

TEST(VtpImport, ChecksTheRequiredOutputLowerBoundBeforeArrayUpdate) {
    const auto xml = fixture_xml();
    ASSERT_FALSE(xml.empty());
    const panta::vtk_io::GridPayloadBudget too_small{
        .available_bytes = 347, .point_bytes = 24, .cell_bytes = 20, .scalar_bytes = 16};
    EXPECT_THROW(static_cast<void>(panta::vtk_io::read_vtp_bounded(xml, max_bytes, too_small)),
                 std::runtime_error);

    const panta::vtk_io::GridPayloadBudget sufficient{
        .available_bytes = 348, .point_bytes = 24, .cell_bytes = 20, .scalar_bytes = 16};
    const auto grid = panta::vtk_io::read_vtp_bounded(xml, max_bytes, sufficient);
    EXPECT_EQ(grid.points.size(), 6U);
    EXPECT_EQ(grid.cells.size(), 3U);
}

TEST(VtpImport, ReadsDeclaredCoordinateScale) {
    auto xml = fixture_xml();
    const auto position = xml.find("</FieldData>");
    ASSERT_NE(position, std::string::npos);
    xml.insert(
        position,
        R"(<DataArray type="Float64" Name="panta_mm_per_unit" NumberOfTuples="1" format="ascii">10</DataArray>)");
    EXPECT_EQ(panta::vtk_io::read_vtp(xml, max_bytes).millimetres_per_unit, 10.0);
}

TEST(VtpImport, RejectsNonTriangleCellsAndMismatchedFields) {
    struct Mutation {
        std::string_view original;
        std::string_view replacement;
        std::string_view diagnostic;
    };
    constexpr Mutation mutations[] = {
        {"3 6 9", "4 6 9", "cell connectivity length"},
        {"NumberOfLines=\"0\"", "NumberOfLines=\"1\"", "triangle polygons"},
        {"4 5 3</DataArray>", "4 6 3</DataArray>", "outside the point array"},
        {"101 202 303", "101 202", "tuple count for Pressure"},
        {"</PolyData>", "<Piece NumberOfPoints=\"0\" NumberOfPolys=\"0\"/></PolyData>",
         "one PolyData piece"},
    };
    for (const auto& mutation : mutations) {
        SCOPED_TRACE(mutation.original);
        auto xml = fixture_xml();
        const auto position = xml.find(mutation.original);
        ASSERT_NE(position, std::string::npos);
        xml.replace(position, mutation.original.size(), mutation.replacement);
        try {
            static_cast<void>(panta::vtk_io::read_vtp(xml, max_bytes));
            ADD_FAILURE() << "VTP import accepted the invalid source";
        } catch (const std::runtime_error& error) {
            EXPECT_NE(std::string_view(error.what()).find(mutation.diagnostic),
                      std::string_view::npos)
                << error.what();
        }
    }
}

} // namespace
