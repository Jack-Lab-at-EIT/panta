#include "mesh_commands.hpp"

#include "panta_platform_ffi.h"
#include "panta_step_mesh_ffi.h"
#include <QString>
#include <QtCore/qcontainerfwd.h>
#include <cstdio>
#include <exception>
#include <panta/qt_adapter/user_settings_store.hpp>
#include <stdexcept>
#include <string>

namespace panta {
namespace {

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

qt_adapter::UserSettingsRecord read_preferences() {
    qt_adapter::UserSettingsRecord record;
    bool found = false;
    QString error;
    if (!qt_adapter::UserSettingsStore{}.load(&record, &found, &error) || !found) {
        return {};
    }
    const auto settings = ffi::settings_service_new();
    return record.schemaVersion == ffi::settings_service_current(*settings).schema_version
               ? record
               : qt_adapter::UserSettingsRecord{};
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
            const auto preferences = read_preferences();
            const auto id = ffi::step_mesh_generate(
                *service, arguments[4].toStdString(), arguments[5].toStdString(),
                preferences.meshThreads.value_or(0), preferences.meshVolumeThreads.value_or(0));
            std::printf("mesh_asset=%s\n", std::string(id).c_str());
        } else if (action == QStringLiteral("list")) {
            std::puts(std::string(ffi::step_mesh_list(*service)).c_str());
        } else if (action == QStringLiteral("quality")) {
            const auto preferences = read_preferences();
            const auto quality = ffi::step_mesh_quality(*service, arguments[4].toStdString(),
                                                        preferences.tetQualityThreads.value_or(0));
            std::puts(std::string(quality).c_str());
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
