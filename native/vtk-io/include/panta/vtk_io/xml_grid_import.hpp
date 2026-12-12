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

/// Rust 最终载荷中点、单元、标量槽位的大小及剩余额度。只约束逻辑输出载荷，不代表暂存或进程峰值。
struct GridPayloadBudget {
    std::uint64_t available_bytes;
    std::uint64_t point_bytes;
    std::uint64_t cell_bytes;
    std::uint64_t scalar_bytes;
};

/// 解码来源快照。调用方选择允许读取的最大字节数，适配器另检查 VTK 接口范围。
GridImportData read_vtu(std::string_view bytes, std::uint64_t max_source_bytes);

/// 解码一个 PolyData Piece 的三角表面，保留源拓扑和字段顺序。
GridImportData read_vtp(std::string_view bytes, std::uint64_t max_source_bytes);

/// 在同一 reader 的元数据读取与数组解码之间检查必需输出下界；超限时不解码数组。
/// 输入仅在调用期间借用，reader 和结果缓冲均由本次调用独占；不据此承诺 VTK 可并发调用。
GridImportData read_vtu_bounded(std::string_view bytes, std::uint64_t max_source_bytes,
                                GridPayloadBudget budget);

/// 同 `read_vtu_bounded`，用于 VTP 三角面分块。
GridImportData read_vtp_bounded(std::string_view bytes, std::uint64_t max_source_bytes,
                                GridPayloadBudget budget);

struct FillVtuMetadata {
    double time_s = 0;
    std::uint64_t revision = 0;
};

/// 封装 Fill 归档的原始拓扑和数据数组，补充其工程修订、米制坐标和帧时间。
std::string write_fill_vtu(std::string_view bytes, FillVtuMetadata frame,
                           std::uint64_t max_source_bytes);

} // namespace panta::vtk_io
