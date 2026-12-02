/// Native Mesh IR 到 Rust 领域校验的批量转换。
#include "panta_ffi.h"
#include <panta/mesh/mesh_ir.hpp>
#include <rust/cxx.h>
#include <string>
#include <vector>

namespace panta::mesh {

panta::ffi::TetMeshData to_rust_tet_mesh_data(const NativeTetMeshDto& mesh) {
    // 定长缓冲在 Rust 一次分配，避免每个标量 push_back 往返 CXX（任务 156）。
    auto data = panta::ffi::mesh_allocate_tet_data(mesh.nodes.size(), mesh.tets.size(),
                                                   mesh.boundary.size());
    auto* coordinates = data.nodes.data();
    for (const auto& node : mesh.nodes) {
        for (const double coordinate : node) {
            *coordinates++ = coordinate;
        }
    }
    auto* tet_nodes = data.tets.data();
    auto* regions = data.tet_regions.data();
    for (const NativeTetrahedronDto& tet : mesh.tets) {
        for (const MeshIndex node : tet.nodes) {
            *tet_nodes++ = node;
        }
        *regions++ = tet.region;
    }
    auto* boundary_nodes = data.boundary.data();
    auto* groups = data.boundary_groups.data();
    for (const NativeSurfaceTriangleDto& face : mesh.boundary) {
        for (const MeshIndex node : face.nodes) {
            *boundary_nodes++ = node;
        }
        *groups++ = face.group;
    }
    data.region_count = mesh.region_count;
    data.boundary_group_count = mesh.boundary_group_count;
    return data;
}

RustMeshValidationResult validate_native_mesh_with_rust(const NativeTetMeshDto& mesh) {
    const panta::ffi::TetMeshValidation native_report =
        panta::ffi::mesh_validate_tet(to_rust_tet_mesh_data(mesh));
    RustMeshValidationResult report;
    report.issues.reserve(native_report.issues.size());
    for (const auto& issue : native_report.issues) {
        report.issues.emplace_back(std::string(issue));
    }
    report.ok = report.issues.empty();
    report.volume_mm3 = native_report.volume_mm3;
    return report;
}

} // namespace panta::mesh
