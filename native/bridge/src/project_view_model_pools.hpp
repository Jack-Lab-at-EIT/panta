/// ProjectViewModel 各领域实现单元共享的后台线程池与轻量目录转换。
#pragma once

#include "background_worker_pool.hpp"
#include "panta_ffi.h"
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <rust/cxx.h>

namespace panta::bridge::detail {

inline BackgroundWorkerPool& native_preview_pool() {
    // 排队中的预检只保留路径与取消令牌，限制重型读取占用。
    static BackgroundWorkerPool pool(1);
    return pool;
}

inline BackgroundWorkerPool& project_worker_pool() {
    // 较慢的体网格任务占用一个线程时，工程命令仍可接收 Rust 的终态。
    static BackgroundWorkerPool pool(2);
    return pool;
}

inline BackgroundWorkerPool& geometry_repair_worker_pool() {
    static BackgroundWorkerPool pool(1);
    return pool;
}

// 目录扫描与完整能力读取使用独立单线程池，避免任一类文件查询阻塞另一类。
inline BackgroundWorkerPool& volume_mesh_catalog_worker_pool() {
    static BackgroundWorkerPool pool(1);
    return pool;
}

inline BackgroundWorkerPool& asset_capabilities_worker_pool() {
    static BackgroundWorkerPool pool(1);
    return pool;
}

inline QVariantList vtu_field_catalog(const rust::Vec<ffi::VtuFieldItem>& fields) {
    QVariantList rows;
    rows.reserve(static_cast<qsizetype>(fields.size()));
    for (const auto& field : fields) {
        rows.append(QVariantMap{{QStringLiteral("name"), QString::fromUtf8(field.name)},
                                {QStringLiteral("units"), QString::fromUtf8(field.units)},
                                {QStringLiteral("pointData"), field.point_data}});
    }
    return rows;
}

} // namespace panta::bridge::detail
