/// VTK XML 解码后的自有数据。单元索引和字段顺序沿用来源；领域校验由 Rust 执行。
#pragma once

#include <array>
#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace panta::vtk_io {

struct GridCell {
    std::array<std::uint32_t, 4> nodes{};
    bool tetrahedron = false;
};

struct GridScalar {
    std::string name;
    std::string units;
    std::vector<double> values;
    bool point_data = false;
};

struct SkippedGridArray {
    std::string name;
    bool point_data;
    bool integer_precision;
};

struct GridImportData {
    std::vector<std::array<double, 3>> points;
    std::vector<GridCell> cells;
    std::vector<GridScalar> fields;
    std::vector<SkippedGridArray> skipped_arrays;
    std::string point_id_array;
    std::string cell_id_array;
    std::optional<double> millimetres_per_unit;
    std::optional<double> time;
};

/// 解码来源快照。调用方选择允许读取的最大字节数，适配器另检查 VTK 接口范围。
GridImportData read_vtu(std::string_view bytes, std::uint64_t max_source_bytes);

/// 解码一个 PolyData Piece 的三角表面，保留源拓扑和字段顺序。
GridImportData read_vtp(std::string_view bytes, std::uint64_t max_source_bytes);

struct FillVtuMetadata {
    double time_s = 0;
    std::uint64_t revision = 0;
};

/// 封装 Fill 归档的原始拓扑和数据数组，补充其工程修订、米制坐标和帧时间。
std::string write_fill_vtu(std::string_view bytes, FillVtuMetadata frame,
                           std::uint64_t max_source_bytes);

} // namespace panta::vtk_io
