#include "file_export_commands.hpp"

#include "file_export_controller.hpp"
#include "panta_export_ffi.h"
#include <QString>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <limits>
#include <optional>
#include <rust/cxx.h>
#include <string>

namespace panta {
namespace {

const char* export_name(ffi::ExportKind kind) {
    switch (kind) {
    case ffi::ExportKind::Geometry:
        return "step";
    case ffi::ExportKind::Surface:
        return "stl";
    case ffi::ExportKind::Volume:
        return "mesh";
    case ffi::ExportKind::Grid:
        return "grid";
    case ffi::ExportKind::ImportedResult:
        return "result";
    case ffi::ExportKind::FillFrame:
        return "fill";
    }
    return "";
}

std::optional<ffi::ExportKind> export_kind(const QString& action) {
    for (const auto kind :
         {ffi::ExportKind::Geometry, ffi::ExportKind::Surface, ffi::ExportKind::Volume,
          ffi::ExportKind::Grid, ffi::ExportKind::ImportedResult, ffi::ExportKind::FillFrame}) {
        if (action == QString::fromLatin1(export_name(kind)))
            return kind;
    }
    return std::nullopt;
}

int export_usage() {
    std::fputs(
        "Usage: panta export list <project.panta> [--results]\n"
        "       panta export <step|stl|grid> <project.panta> <part-id> <output> "
        "[--overwrite]\n"
        "       panta export result <project.panta> <part-id> [<frame-number>]"
        " <output.vtu|output.vtk> [--overwrite]\n"
        "       panta export mesh <project.panta> <mesh-id> <output.vtu|output.vtk> [--overwrite]\n"
        "       panta export fill <project.panta> <part-id> <run-id> <frame-number>"
        " <output.vtu> [--overwrite]\n"
        "       panta export fill-series <project.panta> <part-id> <run-id>"
        " <output.pvd> [--overwrite]\n",
        stderr);
    return 64;
}

} // namespace

int run_export_commands(const QStringList& arguments) {
    const auto action = arguments.value(2);
    try {
        if (action == QStringLiteral("list")) {
            const bool results = arguments.value(4) == QStringLiteral("--results");
            if (arguments.size() != (results ? 5 : 4))
                return export_usage();
            for (const auto& row : ffi::export_catalog(arguments[3].toStdString(), results)) {
                std::printf("%s part=%s asset=%s revision=%llu frames=%zu\n",
                            export_name(row.selection.kind),
                            std::string(row.selection.part).c_str(),
                            std::string(row.selection.key).c_str(),
                            static_cast<unsigned long long>(row.revision), row.times.size());
            }
            return 0;
        }
        const bool series = action == QStringLiteral("fill-series");
        const auto kind = export_kind(series ? QStringLiteral("fill") : action);
        if (!kind)
            return export_usage();
        const bool fill = *kind == ffi::ExportKind::FillFrame;
        const bool overwrite = arguments.last() == QStringLiteral("--overwrite");
        const auto count = arguments.size() - (overwrite ? 1 : 0);
        const bool resultFrame = *kind == ffi::ExportKind::ImportedResult && count == 7;
        const bool fillFrame = fill && !series;
        const auto countWithoutFrame = fill ? 7 : 6;
        if (count != countWithoutFrame + (fillFrame || resultFrame ? 1 : 0))
            return export_usage();
        const auto& output = arguments[count - 1];
        if (fill && output.endsWith(QStringLiteral(".pvd"), Qt::CaseInsensitive) != series)
            return export_usage();
        ffi::ExportSelection selection{*kind, {}, {}, 0};
        if (*kind == ffi::ExportKind::Volume)
            selection.key = arguments[4].toStdString();
        else
            selection.part = arguments[4].toStdString();
        if (fill)
            selection.key = arguments[5].toStdString();
        if (fillFrame || resultFrame) {
            bool numeric = false;
            const auto frame = arguments[count - 2].toULongLong(&numeric);
            if (!numeric || frame == 0 || frame > std::numeric_limits<std::size_t>::max())
                return export_usage();
            selection.frame = static_cast<std::size_t>(frame - 1);
        }
        const auto cancel = ffi::export_cancellation_new();
        bridge::run_file_export(arguments[3], selection, output, overwrite, *cancel);
        std::puts("File exported");
        return 0;
    } catch (const std::exception& error) {
        std::fprintf(stderr, "panta export: %s\n", error.what());
        return 2;
    }
}

} // namespace panta
