/// 私有网格 worker 入口：从 Rust 协议读取输入，在隔离进程中调用 Netgen。
#include "panta_ffi.h"
#include <array>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <ios>
#include <optional>
#include <panta/geometry/geometry_import.hpp>
#include <panta/mesh/mesh_ir.hpp>
#include <panta/mesh/netgen_mesher.hpp>
#include <panta/mesh/worker_entry.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace panta::mesh {
namespace {

struct ScopedShape {
    const geometry::ShapeRef shape;
    ~ScopedShape() { geometry::release_shape(shape); }
};

void calculate_and_reply(const ffi::MeshWorkerInputHandle& input) {
    ffi::TetMeshData data{};
    TetMeshGenerationResult built;
    try {
        const auto brep = ffi::mesh_worker_brep(input);
        const TetMeshGenerationParameters parameters{ffi::mesh_worker_max_size_mm(input)};
        if (!brep.empty()) {
            std::istringstream source(
                std::string(reinterpret_cast<const char*>(brep.data()), brep.size()),
                std::ios::binary);
            const auto restored = geometry::restore_brep(source);
            if (restored.status != geometry::GeometryImportStatus::kNone) {
                throw std::runtime_error("BREP restore: " + restored.detail);
            }
            const ScopedShape shape{restored.shape};
            built = generate_tet_mesh(shape.shape, parameters);
        } else {
            const auto coordinates = ffi::mesh_worker_surface(input);
            std::vector<std::array<double, 3>> points;
            points.reserve(coordinates.size() / 3);
            for (std::size_t index = 0; index < coordinates.size(); index += 3) {
                points.push_back(
                    {coordinates[index], coordinates[index + 1], coordinates[index + 2]});
            }
            built = generate_tet_mesh(points, parameters);
        }
        if (built.status == TetMeshGenerationStatus::kNone) {
            data = to_rust_tet_mesh_data(built.mesh);
        }
    } catch (const std::exception& error) {
        ffi::mesh_worker_write_failure(input, false, rust::Str(error.what()));
        return;
    }
    if (built.status == TetMeshGenerationStatus::kNone) {
        ffi::mesh_worker_write_mesh(input, std::move(data));
    } else {
        ffi::mesh_worker_write_failure(
            input, built.status == TetMeshGenerationStatus::kSurfaceMeshingFailed, built.detail);
    }
}

} // namespace

std::optional<int> run_worker_if_requested(int argc, char* argv[]) {
    if (argc < 2 || std::string_view(argv[1]) != "--mesh-worker") {
        return std::nullopt;
    }
    if (argc != 2) {
        std::fputs("Usage: panta --mesh-worker\n", stderr);
        return 64;
    }
    try {
        const auto input = ffi::mesh_worker_open();
        calculate_and_reply(*input);
        return 0;
    } catch (const std::exception& error) {
        std::fprintf(stderr, "panta mesh worker: %s\n", error.what());
        return 2;
    }
}

} // namespace panta::mesh
