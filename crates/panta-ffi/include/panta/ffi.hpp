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
    virtual GeometryImportData decode_step(rust::Slice<const std::uint8_t> bytes) const = 0;
    virtual GeometryImportData decode_iges(rust::Slice<const std::uint8_t> bytes) const = 0;
    virtual GridImportData decode_vtu(rust::Slice<const std::uint8_t> bytes) const = 0;
    virtual GridImportData decode_vtp(rust::Slice<const std::uint8_t> bytes) const = 0;
    virtual std::unique_ptr<std::string>
    encode_step(rust::Slice<const std::uint8_t> brep) const = 0;
    virtual std::unique_ptr<std::string> encode_fill_vtu(rust::Slice<const std::uint8_t> bytes,
                                                         double time,
                                                         std::uint64_t revision) const = 0;
};

} // namespace panta::ffi
