/// VTK XML 解码后的自有数据。单元索引和字段顺序沿用来源；领域校验由 Rust 执行。
#pragma once

#include <array>
#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace panta::visualization {

struct VtuCell {
    std::array<std::uint32_t, 4> nodes{};
    bool tetrahedron = false;
};

struct VtuScalar {
    std::string name;
    std::string units;
    std::vector<double> values;
    bool point_data = false;
};

struct VtuImportData {
    std::vector<std::array<double, 3>> points;
    std::vector<VtuCell> cells;
    std::vector<VtuScalar> fields;
    std::vector<std::string> skipped_arrays;
    std::optional<double> millimetres_per_unit;
    std::optional<double> time;
};

VtuImportData read_vtu(std::string_view bytes);

} // namespace panta::visualization
