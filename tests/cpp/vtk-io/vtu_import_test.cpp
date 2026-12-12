// 无头 VTK XML 读写单元测试：验证 read_vtu 与 write_fill_vtu 往返、单位标注和非法输入拒绝。

#include <cstdint>
#include <gtest/gtest.h>
#include <limits>
#include <panta/vtk_io/xml_grid_import.hpp>
#include <stdexcept>
#include <string>
#include <string_view>

namespace {

constexpr std::uint64_t kMaxBytes = 1024ULL * 1024ULL;

constexpr std::string_view kTetVtu = R"(<?xml version="1.0"?>
<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">
  <UnstructuredGrid>
    <Piece NumberOfPoints="4" NumberOfCells="1">
      <PointData>
        <DataArray type="Float64" Name="temperature_K" format="ascii">
          500.0 505.0 510.0 515.0
        </DataArray>
      </PointData>
      <CellData>
        <DataArray type="Float64" Name="fill_fraction" format="ascii">
          0.75
        </DataArray>
        <DataArray type="Float64" Name="pressure_gauge_Pa" format="ascii">
          120000.0
        </DataArray>
      </CellData>
      <Points>
        <DataArray type="Float64" NumberOfComponents="3" format="ascii">
          0 0 0  0.01 0 0  0 0.01 0  0 0 0.01
        </DataArray>
      </Points>
      <Cells>
        <DataArray type="Int32" Name="connectivity" format="ascii">
          0 1 2 3
        </DataArray>
        <DataArray type="Int32" Name="offsets" format="ascii">
          4
        </DataArray>
        <DataArray type="UInt8" Name="types" format="ascii">
          10
        </DataArray>
      </Cells>
    </Piece>
  </UnstructuredGrid>
</VTKFile>)";

TEST(VtuImportTest, ReadVtuDecodesTetrahedronAndScalarFields) {
    const auto data = panta::vtk_io::read_vtu(kTetVtu, kMaxBytes);
    ASSERT_EQ(data.points.size(), 4U);
    ASSERT_EQ(data.cells.size(), 1U);
    EXPECT_TRUE(data.cells[0].tetrahedron);
    EXPECT_EQ(data.fields.size(), 3U);
    EXPECT_FALSE(data.millimetres_per_unit.has_value());
    EXPECT_FALSE(data.time.has_value());
}

TEST(VtuImportTest, ChecksRequiredOutputLowerBoundBeforeArrayUpdate) {
    const panta::vtk_io::GridPayloadBudget too_small{
        .available_bytes = 211, .point_bytes = 24, .cell_bytes = 20, .scalar_bytes = 16};
    EXPECT_THROW(static_cast<void>(panta::vtk_io::read_vtu_bounded(kTetVtu, kMaxBytes, too_small)),
                 std::runtime_error);

    const panta::vtk_io::GridPayloadBudget sufficient{
        .available_bytes = 212, .point_bytes = 24, .cell_bytes = 20, .scalar_bytes = 16};
    const auto data = panta::vtk_io::read_vtu_bounded(kTetVtu, kMaxBytes, sufficient);
    EXPECT_EQ(data.points.size(), 4U);
    EXPECT_EQ(data.cells.size(), 1U);
    EXPECT_EQ(data.fields.size(), 3U);
}

TEST(VtuImportTest, DoesNotCountDuplicateNamedArraysAsRequiredOutput) {
    std::string duplicate{kTetVtu};
    const auto end = duplicate.find("</PointData>");
    ASSERT_NE(end, std::string::npos);
    duplicate.insert(end, R"(<DataArray type="Float64" Name="temperature_K" format="ascii">
          500.0 505.0 510.0 515.0
        </DataArray>)");
    const panta::vtk_io::GridPayloadBudget budget{
        .available_bytes = 212, .point_bytes = 24, .cell_bytes = 20, .scalar_bytes = 16};
    EXPECT_NO_THROW(
        static_cast<void>(panta::vtk_io::read_vtu_bounded(duplicate, kMaxBytes, budget)));
}

TEST(VtuImportTest, WriteFillVtuEmbedsMetadataAndUnitsAndRoundTrips) {
    const std::string encoded =
        panta::vtk_io::write_fill_vtu(kTetVtu, {.time_s = 1.25, .revision = 7U}, kMaxBytes);
    ASSERT_FALSE(encoded.empty());

    const auto decoded = panta::vtk_io::read_vtu(encoded, kMaxBytes);
    ASSERT_EQ(decoded.points.size(), 4U);
    ASSERT_EQ(decoded.cells.size(), 1U);
    EXPECT_TRUE(decoded.cells[0].tetrahedron);
    ASSERT_TRUE(decoded.millimetres_per_unit.has_value());
    EXPECT_DOUBLE_EQ(decoded.millimetres_per_unit.value_or(0.0), 1000.0);
    ASSERT_TRUE(decoded.time.has_value());
    EXPECT_DOUBLE_EQ(decoded.time.value_or(0.0), 1.25);

    ASSERT_EQ(decoded.fields.size(), 3U);
    EXPECT_EQ(decoded.fields[0].name, "temperature_K");
    EXPECT_EQ(decoded.fields[0].units, "K");
    EXPECT_EQ(decoded.fields[1].name, "fill_fraction");
    EXPECT_EQ(decoded.fields[1].units, "1");
    EXPECT_EQ(decoded.fields[2].name, "pressure_gauge_Pa");
    EXPECT_EQ(decoded.fields[2].units, "Pa");
}

TEST(VtuImportTest, RejectsEmptyOrOversizedOrNonFiniteTime) {
    EXPECT_THROW(static_cast<void>(panta::vtk_io::read_vtu("", kMaxBytes)), std::runtime_error);
    EXPECT_THROW(static_cast<void>(panta::vtk_io::read_vtu(kTetVtu, 8U)), std::runtime_error);
    EXPECT_THROW(static_cast<void>(panta::vtk_io::write_fill_vtu(
                     kTetVtu, {.time_s = std::numeric_limits<double>::quiet_NaN(), .revision = 1U},
                     kMaxBytes)),
                 std::runtime_error);
}

} // namespace
