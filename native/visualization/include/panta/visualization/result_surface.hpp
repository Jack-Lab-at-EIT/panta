#pragma once

#include <cstdint>
#include <memory>

class QString;

namespace panta::visualization {

struct SurfaceMeshSnapshot;
enum class FillField : std::uint8_t { Fraction, Pressure, Temperature };

/// 从体网格帧读取不可变的外表面快照，将有熔体的单元值平均到共享表面节点。
/// 坐标从米转换为毫米，场量单位为 %、MPa 或 °C。填充率色标固定为 0–100；
/// 压力、温度取有熔体的表面单元范围，全空时取所有表面单元的范围。
/// 读取或字段校验失败时抛出异常。桌面在后台线程调用。
[[nodiscard]] std::shared_ptr<const SurfaceMeshSnapshot> read_result_surface(const QString& path,
                                                                             FillField field);

} // namespace panta::visualization
