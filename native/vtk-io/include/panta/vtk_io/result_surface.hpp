#pragma once

#include <array>
#include <cstdint>
#include <filesystem>
#include <stdexcept>
#include <vector>

namespace panta::vtk_io {

enum class FillField : std::uint8_t { Fraction, Pressure, Temperature };

/// 帧的填充率可显示，但所选的压力或温度场不可显示。
class FillFieldError final : public std::runtime_error {
  public:
    using std::runtime_error::runtime_error;
};

/// 从 Fill 求解结果 VTU 帧提取的外表面几何与点标量（毫米坐标与工程单位）。
struct FillResultSurface {
    /// 同一帧不同场共享相同拓扑 ID，供视口 O(1) 判定是否可复用表面几何。
    std::uint64_t geometry_id = 0;
    std::vector<std::array<double, 3>> points;
    std::vector<std::array<std::uint32_t, 3>> triangles;
    std::vector<double> point_scalars;
    std::array<double, 2> scalar_range{};
};

/// 检查体网格帧能否显示填充率。读取失败或网格、填充率无效时抛出异常。
/// 只在后台调用，读取前检查调用方给出的来源字节上限；校验后释放 VTK 数据。
void validate_result_surface(const std::filesystem::path& path, std::uint64_t max_source_bytes);

/// 从体网格帧读取不可变的外表面快照，将有熔体的单元值平均到共享表面节点。
/// 干面节点的值为 NaN，流动前沿为同一位置的干湿两侧分别保留索引。
/// 坐标从米转换为毫米，场量单位为 %、MPa 或 °C。填充率色标固定为 0–100；
/// 压力、温度取有熔体的表面单元范围，全空时取所有表面单元的范围。
/// 所选字段失败时复核同一帧的填充率；仅所选字段不可显示时抛出 FillFieldError。
/// 同一帧切场时复用已提取的外表面拓扑与 geometry_id，避免重复读盘和表面提取。
[[nodiscard]] FillResultSurface read_result_surface(const std::filesystem::path& path,
                                                    FillField field,
                                                    std::uint64_t max_source_bytes);

} // namespace panta::vtk_io
