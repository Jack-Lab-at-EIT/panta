#pragma once

#include <cstdint>
#include <span>

class QString;

namespace panta::visualization {

/// 返回从低到高等距排列的 0xRRGGBB 样点；借用静态色表，未知 ID 返回空范围。
[[nodiscard]] std::span<const std::uint32_t> result_colormap(const QString& id);

} // namespace panta::visualization
