/// Fill 求解状态与日志文案的纯值格式化辅助函数。
#pragma once

#include <QString>
#include <cstdint>

namespace panta::ffi {
enum class FillStage : std::uint8_t;
struct FillPoll;
} // namespace panta::ffi

namespace panta::bridge {

[[nodiscard]] QString fill_workflow_text(const char* source);
[[nodiscard]] QString format_fill_log(const ffi::FillPoll& update);
[[nodiscard]] QString format_fill_status(ffi::FillStage stage);

} // namespace panta::bridge
