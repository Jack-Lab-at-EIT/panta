#pragma once

#include <cstdint>
#include <memory>
#include <span>
#include <stdexcept>

class QString;

namespace panta::visualization {

struct SurfaceMeshSnapshot;
enum class FillField : std::uint8_t { Fraction, Pressure, Temperature };

/// 返回从低到高等距排列的 0xRRGGBB 样点；借用静态色表，未知 ID 返回空范围。
[[nodiscard]] std::span<const std::uint32_t> result_colormap(const QString& id);

/// 帧的填充率可显示，但所选的压力或温度场不可显示。
class FillFieldError final : public std::runtime_error {
  public:
    using std::runtime_error::runtime_error;
};

/// 检查体网格帧能否显示填充率。读取失败或网格、填充率无效时抛出异常。
/// 只在后台调用，读取前检查调用方给出的来源字节上限；校验后释放 VTK 数据。
void validate_result_surface(const QString& path, std::uint64_t max_source_bytes);

/// 从体网格帧读取不可变的外表面快照，将有熔体的单元值平均到共享表面节点。
/// 干面节点的值为 NaN，流动前沿为同一位置的干湿两侧分别保留索引。
/// 坐标从米转换为毫米，场量单位为 %、MPa 或 °C。填充率色标固定为 0–100；
/// 压力、温度取有熔体的表面单元范围，全空时取所有表面单元的范围。
/// 所选字段失败时复核同一帧的填充率；仅所选字段不可显示时抛出 FillFieldError。
/// 桌面在后台线程调用，读取前检查来源字节上限。返回的快照拥有显示缓冲。
[[nodiscard]] std::shared_ptr<const SurfaceMeshSnapshot>
read_result_surface(const QString& path, FillField field, std::uint64_t max_source_bytes);

} // namespace panta::visualization
