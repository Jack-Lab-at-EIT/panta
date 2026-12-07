#include "mesh_commands.hpp"

#include "panta_step_mesh_ffi.h"
#include <QString>
#include <QtCore/qcontainerfwd.h>
#include <cstdint>
#include <cstdio>
#include <exception>
#include <panta/geometry/geometry_import.hpp>
#include <panta/mesh/mesh_ir.hpp>
#include <panta/mesh/netgen_mesher.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>

namespace panta {
namespace {

struct ScopedShape {
    const geometry::ShapeRef shape;
    ~ScopedShape() { geometry::release_shape(shape); }
};

rust::String generate(ffi::StepMeshProject& service, const QString& filename, const QString& size) {
    auto request = ffi::step_mesh_prepare(service, filename.toStdString(), size.toStdString());
    const auto source = ffi::prepared_step_mesh_source(*request);
    std::istringstream snapshot(
        std::string(reinterpret_cast<const char*>(source.data()), source.size()));
    const auto imported = geometry::import_step_solid(snapshot);
    if (imported.status != geometry::GeometryImportStatus::kNone) {
        throw std::runtime_error("STEP import: " + imported.detail);
    }
    const ScopedShape shape{imported.shape};
    const mesh::TetMeshGenerationParameters parameters{ffi::prepared_step_mesh_size(*request)};
    const auto result = mesh::generate_tet_mesh(shape.shape, parameters);
    if (result.status != mesh::TetMeshGenerationStatus::kNone) {
        throw std::runtime_error("Netgen: " + result.detail);
    }
    rust::Vec<std::uint32_t> face_ids;
    face_ids.reserve(result.mesh.boundary_group_face_ids.size());
    for (const auto face : result.mesh.boundary_group_face_ids) {
        face_ids.push_back(face);
    }
    return ffi::step_mesh_commit(service, std::move(request),
                                 mesh::to_rust_tet_mesh_data(result.mesh), imported.summary.faces,
                                 std::move(face_ids));
}

int usage() {
    std::fputs("Usage: panta mesh generate <project.panta> <source.step> <max-size-mm>\n"
               "       panta mesh list <project.panta>\n"
               "       panta mesh quality <project.panta> <asset-id>\n"
               "       panta mesh export-vtu <project.panta> <asset-id> <output.vtu>\n"
               "       panta mesh section-vtu <project.panta> <asset-id> <nx> <ny> <nz>"
               " <fraction> <output.vtu>\n",
               stderr);
    return 64;
}

double read_plane_value(const QString& text) {
    bool numeric = false;
    const double value = text.toDouble(&numeric);
    if (!numeric) {
        throw std::invalid_argument("section normal and fraction must be numbers");
    }
    return value;
}

} // namespace

int run_mesh_commands(const QStringList& arguments) {
    const auto action = arguments.value(2);
    const auto count = arguments.size();
    if (!((action == QStringLiteral("generate") && count == 6) ||
          (action == QStringLiteral("list") && count == 4) ||
          (action == QStringLiteral("quality") && count == 5) ||
          (action == QStringLiteral("export-vtu") && count == 6) ||
          (action == QStringLiteral("section-vtu") && count == 10))) {
        return usage();
    }
    try {
        auto service = ffi::mesh_cli_open_project(arguments[3].toStdString());
        if (action == QStringLiteral("generate")) {
            const auto id = generate(*service, arguments[4], arguments[5]);
            std::printf("mesh_asset=%s\n", std::string(id).c_str());
        } else if (action == QStringLiteral("list")) {
            std::puts(std::string(ffi::step_mesh_list(*service)).c_str());
        } else if (action == QStringLiteral("quality")) {
            std::puts(
                std::string(ffi::step_mesh_quality(*service, arguments[4].toStdString())).c_str());
        } else if (action == QStringLiteral("export-vtu")) {
            ffi::step_mesh_export_vtu(*service, arguments[4].toStdString(),
                                      arguments[5].toStdString());
            std::puts("VTU exported");
        } else {
            const ffi::MeshSectionPlane plane{
                read_plane_value(arguments[5]), read_plane_value(arguments[6]),
                read_plane_value(arguments[7]), read_plane_value(arguments[8])};
            ffi::step_mesh_section_vtu(*service, arguments[4].toStdString(), plane,
                                       arguments[9].toStdString());
            std::puts("Section VTU exported");
        }
        return 0;
    } catch (const std::exception& error) {
        std::fprintf(stderr, "panta mesh: %s\n", error.what());
        return 2;
    }
}

} // namespace panta
