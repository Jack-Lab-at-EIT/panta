#include "fill_log_formatter.hpp"

#include "ffi_string_convert.hpp"
#include "panta_fill_ffi.h"
#include <QCoreApplication>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <algorithm>
#include <utility>

namespace panta::bridge {

QString fill_workflow_text(const char* source) {
    return QCoreApplication::translate("FillWorkflow", source);
}

QString format_fill_log(const ffi::FillPoll& update) {
    QStringList sections;
    const auto detail = from_rust(update.detail);
    if (!detail.isEmpty()) {
        sections.push_back(fill_workflow_text(detail.toUtf8().constData()));
    }
    QStringList parameters;
    if (update.melt_temperature_k > 0.0) {
        parameters.push_back(fill_workflow_text("Melt %1 °C")
                                 .arg(QString::number(update.melt_temperature_k - 273.15, 'g', 6)));
    }
    if (update.mold_temperature_k > 0.0) {
        parameters.push_back(fill_workflow_text("Mold %1 °C")
                                 .arg(QString::number(update.mold_temperature_k - 273.15, 'g', 6)));
    }
    if (update.flow_m3_s > 0.0) {
        parameters.push_back(fill_workflow_text("Flow %1 cm³/s")
                                 .arg(QString::number(update.flow_m3_s * 1e6, 'g', 6)));
    } else if (update.nominal_fill_time_s > 0.0) {
        parameters.push_back(fill_workflow_text("Nominal fill time %1 s")
                                 .arg(QString::number(update.nominal_fill_time_s, 'g', 7)));
    }
    if (update.target_fill > 0.0) {
        parameters.push_back(fill_workflow_text("Fill target %1%")
                                 .arg(QString::number(update.target_fill * 100.0, 'g', 6)));
    }
    if (update.injection_limit_pa > 0.0) {
        parameters.push_back(fill_workflow_text("Injection pressure limit %1 MPa")
                                 .arg(QString::number(update.injection_limit_pa / 1e6, 'g', 6)));
    }
    if (update.wall_heat_transfer_w_m2k > 0.0) {
        parameters.push_back(fill_workflow_text("Wall heat transfer %1 W/(m²·K)")
                                 .arg(QString::number(update.wall_heat_transfer_w_m2k, 'g', 6)));
    }
    if (!parameters.isEmpty()) {
        sections.push_back(fill_workflow_text("Run parameters") + '\n' +
                           parameters.join(QStringLiteral(" · ")));
    }
    const auto progress = from_rust(update.progress_text);
    if (!progress.isEmpty()) {
        QString current = fill_workflow_text("Simulation time and fill · %1").arg(progress);
        if (update.target_fill > 0.0) {
            const double reached = std::clamp(update.fill_fraction / update.target_fill, 0.0, 1.0);
            current += '\n' + fill_workflow_text("Fill progress · %1% of the %2% target")
                                  .arg(QString::number(reached * 100.0, 'f', 1),
                                       QString::number(update.target_fill * 100.0, 'g', 6));
        }
        sections.push_back(std::move(current));
    }
    if (update.stage == ffi::FillStage::CompletedWithWarnings) {
        sections.push_back(
            fill_workflow_text("Some accepted steps reached the solver iteration limit."));
    }
    auto recent = from_rust(update.recent_progress).split('\n', Qt::SkipEmptyParts);
    if (!recent.isEmpty() && recent.back() == progress) {
        recent.removeLast();
    }
    if (!recent.isEmpty()) {
        sections.push_back(fill_workflow_text("Recent accepted steps") + '\n' + recent.join('\n'));
    }
    const auto diagnostics = from_rust(update.diagnostics).trimmed();
    if (!diagnostics.isEmpty()) {
        sections.push_back(fill_workflow_text("Solver diagnostics") + '\n' + diagnostics);
    }
    return sections.join(QStringLiteral("\n\n"));
}

QString format_fill_status(ffi::FillStage stage) {
    switch (stage) {
    case ffi::FillStage::Preparing:
        return fill_workflow_text("Preparing");
    case ffi::FillStage::Checking:
        return fill_workflow_text("Checking input");
    case ffi::FillStage::Running:
        return fill_workflow_text("Running");
    case ffi::FillStage::Validating:
        return fill_workflow_text("Validating results");
    case ffi::FillStage::Finalizing:
        return fill_workflow_text("Saving run status");
    case ffi::FillStage::Stopping:
        return fill_workflow_text("Stopping");
    case ffi::FillStage::Cancelled:
        return fill_workflow_text("Stopped");
    case ffi::FillStage::Completed:
        return fill_workflow_text("Completed");
    case ffi::FillStage::CompletedWithWarnings:
        return fill_workflow_text("Completed with warnings");
    case ffi::FillStage::Incomplete:
        return fill_workflow_text("Incomplete");
    case ffi::FillStage::Failed:
        return fill_workflow_text("Failed");
    }
    return {};
}

} // namespace panta::bridge
