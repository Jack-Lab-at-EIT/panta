#pragma once

#include "rust/cxx.h"
#include <cstdint>
#include <memory>
#include <string>

namespace panta::ffi {

rust::String cpp_prefix();

struct GeometryImportData;
struct GridImportData;

/// 宿主提供的同步交换后端。调用发生在工作线程，输入仅在本次调用中借用。
/// 导入时由 C++ 独占移交给读取线程，解码完成后释放。实现不得持有 Qt 对象或线程绑定状态，
/// 也不得访问其他线程正在使用的对象。同步导出在调用期间借用后端。
class FileExchangeBackend {
  public:
    virtual ~FileExchangeBackend() = default;
    /// bytes 在调用期间可借用；threads 由 Rust 预留并包含调用线程。
    /// STEP 和 IGES 解码完成后返回可转交的显示与精确载荷。
    virtual GeometryImportData decode_step(rust::Slice<const std::uint8_t> bytes,
                                           std::uint32_t threads) const = 0;
    virtual GeometryImportData decode_iges(rust::Slice<const std::uint8_t> bytes,
                                           std::uint32_t threads) const = 0;
    virtual GridImportData decode_vtu(rust::Slice<const std::uint8_t> bytes) const = 0;
    virtual GridImportData decode_vtp(rust::Slice<const std::uint8_t> bytes) const = 0;
    /// 预算按 Rust 最终输出的点、单元和标量槽位宽度计算；输入仅在调用期间借用，本次调用独占
    /// reader。该串行 PVTU/PVTP 入口不承诺 VTK reader 可并发调用。
    virtual GridImportData decode_vtu_bounded(rust::Slice<const std::uint8_t> bytes,
                                              std::uint64_t available_bytes,
                                              std::uint64_t point_bytes, std::uint64_t cell_bytes,
                                              std::uint64_t scalar_bytes) const = 0;
    virtual GridImportData decode_vtp_bounded(rust::Slice<const std::uint8_t> bytes,
                                              std::uint64_t available_bytes,
                                              std::uint64_t point_bytes, std::uint64_t cell_bytes,
                                              std::uint64_t scalar_bytes) const = 0;
    virtual std::unique_ptr<std::string>
    encode_step(rust::Slice<const std::uint8_t> brep) const = 0;
    virtual std::unique_ptr<std::string> encode_fill_vtu(rust::Slice<const std::uint8_t> bytes,
                                                         double time,
                                                         std::uint64_t revision) const = 0;
};

} // namespace panta::ffi
