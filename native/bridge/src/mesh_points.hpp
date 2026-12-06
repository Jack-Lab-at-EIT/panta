#pragma once

#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>
#include <vector>

namespace panta::bridge {

/// 将 Rust 保证按三元组排列的数据复制为 native 场景或网格输入。
template <typename T> std::vector<std::array<T, 3>> mesh_triples(rust::Slice<const T> coordinates) {
    std::vector<std::array<T, 3>> points;
    points.reserve(coordinates.size() / 3);
    for (std::size_t index = 0; index < coordinates.size(); index += 3) {
        points.push_back({coordinates[index], coordinates[index + 1], coordinates[index + 2]});
    }
    return points;
}

inline std::vector<std::array<double, 3>> mesh_points(rust::Slice<const double> coordinates) {
    return mesh_triples(coordinates);
}

inline std::vector<std::array<double, 3>> mesh_points(const rust::Vec<double>& coordinates) {
    return mesh_points(rust::Slice<const double>(coordinates.data(), coordinates.size()));
}

inline std::shared_ptr<const visualization::SurfaceMeshGeometry>
indexed_mesh_geometry(rust::Slice<const double> points,
                      rust::Slice<const std::uint32_t> triangles) {
    static std::atomic<std::uint64_t> next_id{1ULL << 62};
    auto geometry = std::make_shared<visualization::SurfaceMeshGeometry>();
    geometry->geometry_id = next_id.fetch_add(1, std::memory_order_relaxed);
    geometry->points = mesh_triples(points);
    geometry->triangles = mesh_triples(triangles);
    return geometry;
}

} // namespace panta::bridge
