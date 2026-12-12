#pragma once

#include <cstdint>
#include <memory>
#include <panta/ffi.hpp>
#include <rust/cxx.h>
#include <string>

namespace panta::bridge {

/// GUI 与无窗口入口共用的 OCCT / VTK 后端，每次操作持有自己的实例。
class NativeFileExchangeBackend final : public ffi::FileExchangeBackend {
  public:
    ffi::GeometryImportData decode_step(rust::Slice<const std::uint8_t> bytes,
                                        std::uint32_t threads) const override;
    ffi::GeometryImportData decode_iges(rust::Slice<const std::uint8_t> bytes,
                                        std::uint32_t threads) const override;
    ffi::GridImportData decode_vtu(rust::Slice<const std::uint8_t> bytes) const override;
    ffi::GridImportData decode_vtp(rust::Slice<const std::uint8_t> bytes) const override;
    ffi::GridImportData decode_vtu_bounded(rust::Slice<const std::uint8_t> bytes,
                                           std::uint64_t available_bytes, std::uint64_t point_bytes,
                                           std::uint64_t cell_bytes,
                                           std::uint64_t scalar_bytes) const override;
    ffi::GridImportData decode_vtp_bounded(rust::Slice<const std::uint8_t> bytes,
                                           std::uint64_t available_bytes, std::uint64_t point_bytes,
                                           std::uint64_t cell_bytes,
                                           std::uint64_t scalar_bytes) const override;
    std::unique_ptr<std::string> encode_step(rust::Slice<const std::uint8_t> brep) const override;
    std::unique_ptr<std::string> encode_fill_vtu(rust::Slice<const std::uint8_t> bytes, double time,
                                                 std::uint64_t revision) const override;
};

} // namespace panta::bridge
