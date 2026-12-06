/// Rust FFI 与 Qt 字符串之间的共享 UTF-8 转换辅助，避免各桥接控制器重复定义。
#pragma once

#include <QByteArray>
#include <QString>
#include <QStringList>
#include <cstddef>
#include <rust/cxx.h>

namespace panta::bridge {

[[nodiscard]] inline QString from_rust(const rust::String& value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

[[nodiscard]] inline QString from_rust(rust::Str value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

[[nodiscard]] inline QStringList from_rust_strings(const rust::Vec<rust::String>& values) {
    QStringList result;
    result.reserve(static_cast<qsizetype>(values.size()));
    for (const auto& value : values) {
        result.push_back(from_rust(value));
    }
    return result;
}

[[nodiscard]] inline bool
to_rust_string(const QString& value, rust::String* result, QString* error,
               const QString& invalidCode = QStringLiteral("invalid_utf8")) {
    const QByteArray encoded = value.toUtf8();
    if (QString::fromUtf8(encoded) != value) {
        if (error != nullptr) {
            *error = invalidCode;
        }
        return false;
    }
    *result = rust::String(encoded.constData(), static_cast<std::size_t>(encoded.size()));
    return true;
}

} // namespace panta::bridge
