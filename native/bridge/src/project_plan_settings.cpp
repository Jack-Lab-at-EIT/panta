#include "panta_ffi.h"
#include "project_view_model.hpp"
#include <QMetaType>
#include <QString>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <cmath>
#include <cstdint>
#include <limits>
#include <rust/cxx.h>
#include <string>
#include <utility>

namespace panta::bridge {
namespace {

QVariantMap numeric_constraint_map(const panta::ffi::NumericConstraint& constraint) {
    return {{QStringLiteral("minimum"), constraint.minimum},
            {QStringLiteral("maximum"), constraint.maximum},
            {QStringLiteral("hasMinimum"), constraint.has_minimum},
            {QStringLiteral("hasMaximum"), constraint.has_maximum},
            {QStringLiteral("minimumInclusive"), constraint.minimum_inclusive},
            {QStringLiteral("maximumInclusive"), constraint.maximum_inclusive},
            {QStringLiteral("integer"), constraint.integer},
            {QStringLiteral("unit"), QString::fromUtf8(constraint.unit)}};
}

QVariantMap draft_validation_map(const panta::ffi::ProcessDraftValidation& result) {
    QStringList errors;
    errors.reserve(static_cast<qsizetype>(result.errors.size()));
    for (const auto& error : result.errors) {
        errors.push_back(QString::fromUtf8(error));
    }
    return {{QStringLiteral("valid"), result.valid}, {QStringLiteral("errors"), errors}};
}

double draft_number(const QVariantMap& values, const QString& key) {
    bool ok = false;
    const double value = values.value(key).toDouble(&ok);
    return ok ? value : std::numeric_limits<double>::quiet_NaN();
}

} // namespace

void ProjectViewModel::refreshPlanSettings() {
    const auto settings =
        panta::ffi::project_service_plan_settings(*m_service, m_activeDocumentId.toStdString());
    QVariantList profile;
    for (const auto& point : settings.fill_settings.holding_profile) {
        profile.append(QVariantMap{{QStringLiteral("duration"), point.duration_seconds},
                                   {QStringLiteral("pressure"), point.pressure_percent}});
    }
    const auto& fill = settings.fill_settings;
    const QVariantMap fillSettings{
        {QStringLiteral("moldTemperature"), fill.mold_temperature_celsius},
        {QStringLiteral("meltTemperature"), fill.melt_temperature_celsius},
        {QStringLiteral("flowRate"), fill.flow_rate_cm3_per_second},
        {QStringLiteral("switchVolume"), fill.switch_over_volume_percent},
        {QStringLiteral("fiberOrientation"), fill.fiber_orientation},
        {QStringLiteral("crystallization"), fill.crystallization},
        {QStringLiteral("holdingProfile"), profile}};
    const auto& gate = settings.gate_location_settings;
    const QVariantMap gateSettings{
        {QStringLiteral("machineId"), QString::fromUtf8(gate.machine_id)},
        {QStringLiteral("machineSourceText"), QString::fromUtf8(gate.machine_source_text)},
        {QStringLiteral("algorithmId"), QString::fromUtf8(gate.algorithm_id)},
        {QStringLiteral("algorithmSourceText"), QString::fromUtf8(gate.algorithm_source_text)},
        {QStringLiteral("moldTemperature"), gate.mold_temperature_celsius},
        {QStringLiteral("meltTemperature"), gate.melt_temperature_celsius},
        {QStringLiteral("numberOfGates"), gate.number_of_gates}};
    const auto& constraints = settings.process_constraints;
    const QVariantMap processConstraints{
        {QStringLiteral("temperature"), numeric_constraint_map(constraints.temperature)},
        {QStringLiteral("flowRate"), numeric_constraint_map(constraints.flow_rate)},
        {QStringLiteral("switchOverVolume"),
         numeric_constraint_map(constraints.switch_over_volume)},
        {QStringLiteral("holdingDuration"), numeric_constraint_map(constraints.holding_duration)},
        {QStringLiteral("holdingPressure"), numeric_constraint_map(constraints.holding_pressure)},
        {QStringLiteral("numberOfGates"), numeric_constraint_map(constraints.number_of_gates)},
        {QStringLiteral("holdingProfileMaxPoints"),
         QVariant::fromValue(constraints.holding_profile_max_points)}};
    const QVariantMap next{
        {QStringLiteral("projectPath"), QString::fromUtf8(settings.project_path)},
        {QStringLiteral("revision"), QVariant::fromValue(settings.revision)},
        {QStringLiteral("importId"), QString::fromUtf8(settings.import_id)},
        {QStringLiteral("meshType"), QString::fromUtf8(settings.mesh_type)},
        {QStringLiteral("canSelectSolid3d"), settings.can_select_solid_3d},
        {QStringLiteral("canGenerateVolumeMesh"), settings.can_generate_volume_mesh},
        {QStringLiteral("volumeMeshBlockedReason"),
         QString::fromUtf8(settings.volume_mesh_blocked_reason)},
        {QStringLiteral("sequenceId"), QString::fromUtf8(settings.sequence_id)},
        {QStringLiteral("sequenceSourceText"), QString::fromUtf8(settings.sequence_source_text)},
        {QStringLiteral("fillSettings"), fillSettings},
        {QStringLiteral("fillSettingsConfirmed"), settings.fill_settings_confirmed},
        {QStringLiteral("gateLocationSettings"), gateSettings},
        {QStringLiteral("gateLocationSettingsConfirmed"),
         settings.gate_location_settings_confirmed},
        {QStringLiteral("processConstraints"), processConstraints},
        {QStringLiteral("materialId"), QString::fromUtf8(settings.material_id)},
        {QStringLiteral("materialSourceText"), QString::fromUtf8(settings.material_source_text)}};
    if (next != m_planSettings) {
        m_planSettings = next;
        emit planSettingsChanged();
    }
}

bool ProjectViewModel::setAnalysisMeshType(const QString& projectPath, quint64 revision,
                                           const QString& importId, const QString& meshType) {
    std::string path;
    std::string id;
    std::string choice;
    QString conversionError;
    if (!toBoundaryText(projectPath, &path, &conversionError) ||
        !toBoundaryText(importId, &id, &conversionError) ||
        !toBoundaryText(meshType, &choice, &conversionError)) {
        return fail(conversionError);
    }
    return beginProjectOperation({panta::ffi::ProjectOperationKind::SetAnalysisMeshType,
                                  path,
                                  {},
                                  revision,
                                  id,
                                  {},
                                  choice});
}

bool ProjectViewModel::setAnalysisSequence(const QString& projectPath, quint64 revision,
                                           const QString& importId, const QString& sequenceId) {
    std::string path;
    std::string id;
    std::string sequence;
    QString conversionError;
    if (!toBoundaryText(projectPath, &path, &conversionError) ||
        !toBoundaryText(importId, &id, &conversionError) ||
        !toBoundaryText(sequenceId, &sequence, &conversionError)) {
        return fail(conversionError);
    }
    return beginProjectOperation(
        {panta::ffi::ProjectOperationKind::AnalysisSequence, path, {}, revision, id, sequence, {}});
}

bool ProjectViewModel::setMaterial(const QString& projectPath, quint64 revision,
                                   const QString& importId, const QString& materialId) {
    // 发布完成快照会同步发出 Qt 通知；此时也不能重入启动下一次确认。
    if (m_pendingConfirmation != ConfirmationKind::None) {
        return false;
    }
    std::string path;
    std::string id;
    std::string material;
    QString conversionError;
    if (!toBoundaryText(projectPath, &path, &conversionError) ||
        !toBoundaryText(importId, &id, &conversionError) ||
        !toBoundaryText(materialId, &material, &conversionError)) {
        return fail(conversionError);
    }
    const auto result = panta::ffi::project_service_begin_material_confirmation(
        *m_service, path, revision, id, material);
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    const bool pending = result.value;
    clearError();
    if (pending) {
        set_pending_confirmation(ConfirmationKind::Material);
    } else {
        // 相同材料无需写盘，仍按完成事件结束弹窗。
        refreshPlanSettings();
        emit materialConfirmationFinished(true);
    }
    return true;
}

bool ProjectViewModel::setFillSettings(const QString& projectPath, quint64 revision,
                                       const QString& importId, const QVariantMap& settings) {
    if (m_pendingConfirmation != ConfirmationKind::None) {
        return false;
    }
    std::string path;
    std::string id;
    QString conversionError;
    if (!toBoundaryText(projectPath, &path, &conversionError) ||
        !toBoundaryText(importId, &id, &conversionError)) {
        return fail(conversionError);
    }
    // 只适配 Qt 值类型；范围与工程有效性由 Rust 校验。
    bool converted =
        settings.value(QStringLiteral("fiberOrientation")).metaType().id() == QMetaType::Bool &&
        settings.value(QStringLiteral("crystallization")).metaType().id() == QMetaType::Bool;
    const auto number = [&](const QString& key) {
        bool ok = false;
        const double value = settings.value(key).toDouble(&ok);
        converted = converted && ok;
        return value;
    };
    panta::ffi::FillSettings candidate;
    candidate.mold_temperature_celsius = number(QStringLiteral("moldTemperature"));
    candidate.melt_temperature_celsius = number(QStringLiteral("meltTemperature"));
    candidate.flow_rate_cm3_per_second = number(QStringLiteral("flowRate"));
    candidate.switch_over_volume_percent = number(QStringLiteral("switchVolume"));
    candidate.fiber_orientation = settings.value(QStringLiteral("fiberOrientation")).toBool();
    candidate.crystallization = settings.value(QStringLiteral("crystallization")).toBool();
    for (const auto& value : settings.value(QStringLiteral("holdingProfile")).toList()) {
        const auto point = value.toMap();
        bool durationOk = false;
        bool pressureOk = false;
        const double duration = point.value(QStringLiteral("duration")).toDouble(&durationOk);
        const double pressure = point.value(QStringLiteral("pressure")).toDouble(&pressureOk);
        converted = converted && durationOk && pressureOk;
        candidate.holding_profile.push_back({duration, pressure});
    }
    if (!converted) {
        return fail(QStringLiteral("project.command_invalid"), QStringLiteral("validation"),
                    QStringLiteral("invalid process settings value"));
    }
    const auto result = panta::ffi::project_service_begin_fill_settings_confirmation(
        *m_service, path, revision, id, std::move(candidate));
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    const bool pending = result.value;
    clearError();
    if (pending) {
        set_pending_confirmation(ConfirmationKind::FillSettings);
    } else {
        refreshPlanSettings();
        emit fillSettingsConfirmationFinished(true);
    }
    return true;
}

QVariantMap ProjectViewModel::validateFillSettingsDraft(const QVariantMap& settings) const {
    panta::ffi::FillSettings candidate;
    candidate.mold_temperature_celsius = draft_number(settings, QStringLiteral("moldTemperature"));
    candidate.melt_temperature_celsius = draft_number(settings, QStringLiteral("meltTemperature"));
    candidate.flow_rate_cm3_per_second = draft_number(settings, QStringLiteral("flowRate"));
    candidate.switch_over_volume_percent = draft_number(settings, QStringLiteral("switchVolume"));
    candidate.fiber_orientation = settings.value(QStringLiteral("fiberOrientation")).toBool();
    candidate.crystallization = settings.value(QStringLiteral("crystallization")).toBool();
    for (const auto& value : settings.value(QStringLiteral("holdingProfile")).toList()) {
        const auto point = value.toMap();
        candidate.holding_profile.push_back({draft_number(point, QStringLiteral("duration")),
                                             draft_number(point, QStringLiteral("pressure"))});
    }
    return draft_validation_map(panta::ffi::validate_fill_settings_draft(std::move(candidate)));
}

QVariantMap ProjectViewModel::validateHoldingProfileDraft(const QVariantList& points) const {
    rust::Vec<panta::ffi::HoldingProfilePoint> profile;
    for (const auto& value : points) {
        const auto point = value.toMap();
        profile.push_back({draft_number(point, QStringLiteral("duration")),
                           draft_number(point, QStringLiteral("pressure"))});
    }
    return draft_validation_map(panta::ffi::validate_holding_profile_draft(std::move(profile)));
}

bool ProjectViewModel::setGateLocationSettings(const QString& projectPath, quint64 revision,
                                               const QString& importId,
                                               const QVariantMap& settings) {
    if (m_pendingConfirmation != ConfirmationKind::None)
        return false;
    std::string path;
    std::string id;
    std::string machine;
    std::string algorithm;
    QString conversionError;
    if (!toBoundaryText(projectPath, &path, &conversionError) ||
        !toBoundaryText(importId, &id, &conversionError) ||
        !toBoundaryText(settings.value(QStringLiteral("machineId")).toString(), &machine,
                        &conversionError) ||
        !toBoundaryText(settings.value(QStringLiteral("algorithmId")).toString(), &algorithm,
                        &conversionError))
        return fail(conversionError);
    bool moldOk = false;
    bool meltOk = false;
    bool gatesOk = false;
    const double mold = settings.value(QStringLiteral("moldTemperature")).toDouble(&moldOk);
    const double melt = settings.value(QStringLiteral("meltTemperature")).toDouble(&meltOk);
    const double gates = settings.value(QStringLiteral("numberOfGates")).toDouble(&gatesOk);
    // 拒绝 DTO 整数转换中的截断；业务范围由 Rust 校验。
    if (!moldOk || !meltOk || !gatesOk || !std::isfinite(gates) || gates < 0 ||
        gates > std::numeric_limits<std::uint32_t>::max() || std::floor(gates) != gates)
        return fail(QStringLiteral("project.command_invalid"), QStringLiteral("validation"),
                    QStringLiteral("invalid gate location settings value"));
    panta::ffi::GateLocationSettings candidate;
    candidate.machine_id = machine;
    candidate.algorithm_id = algorithm;
    candidate.mold_temperature_celsius = mold;
    candidate.melt_temperature_celsius = melt;
    candidate.number_of_gates = static_cast<std::uint32_t>(gates);
    const auto result = panta::ffi::project_service_begin_gate_location_settings_confirmation(
        *m_service, path, revision, id, std::move(candidate));
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    const bool pending = result.value;
    clearError();
    if (pending)
        set_pending_confirmation(ConfirmationKind::GateLocationSettings);
    else {
        refreshPlanSettings();
        emit gateLocationSettingsConfirmationFinished(true);
    }
    return true;
}

QVariantMap ProjectViewModel::validateGateLocationSettingsDraft(const QVariantMap& settings) const {
    return draft_validation_map(panta::ffi::validate_gate_location_settings_draft(
        draft_number(settings, QStringLiteral("moldTemperature")),
        draft_number(settings, QStringLiteral("meltTemperature")),
        draft_number(settings, QStringLiteral("numberOfGates")),
        settings.value(QStringLiteral("machineId")).toString().toStdString()));
}

void ProjectViewModel::set_pending_confirmation(ConfirmationKind kind) {
    const auto previous = m_pendingConfirmation;
    if (previous == kind) {
        return;
    }
    m_pendingConfirmation = kind;
    if (kind == ConfirmationKind::None) {
        m_metadataConfirmationPoll.stop();
    } else {
        m_metadataConfirmationPoll.start();
    }
    if (previous == ConfirmationKind::Material || kind == ConfirmationKind::Material) {
        emit materialConfirmationPendingChanged();
    }
    if (previous == ConfirmationKind::GateLocationSettings ||
        kind == ConfirmationKind::GateLocationSettings) {
        emit gateLocationSettingsConfirmationPendingChanged();
    }
    if (previous == ConfirmationKind::FillSettings || kind == ConfirmationKind::FillSettings) {
        emit fillSettingsConfirmationPendingChanged();
    }
}

void ProjectViewModel::finish_metadata_confirmation() {
    const auto kind = m_pendingConfirmation;
    if (kind == ConfirmationKind::None) {
        return;
    }
    panta::ffi::ProjectConfirmationResult result;
    switch (kind) {
    case ConfirmationKind::Material:
        result = panta::ffi::project_service_finish_material_confirmation(*m_service);
        break;
    case ConfirmationKind::FillSettings:
        result = panta::ffi::project_service_finish_fill_settings_confirmation(*m_service);
        break;
    case ConfirmationKind::GateLocationSettings:
        result = panta::ffi::project_service_finish_gate_location_settings_confirmation(*m_service);
        break;
    case ConfirmationKind::None:
        return;
    }
    if (result.error.code.empty() && !result.value) {
        return;
    }
    bool succeeded = false;
    if (!result.error.code.empty()) {
        fail(result.error);
    } else if (applySnapshot(panta::ffi::project_service_current(*m_service))) {
        // 当前待完成类型保持到快照通知结束，防止同步回调重入下一次写入。
        refreshPlanSettings();
        clearError();
        succeeded = true;
    }
    set_pending_confirmation(ConfirmationKind::None);
    if (kind == ConfirmationKind::Material) {
        emit materialConfirmationFinished(succeeded);
    } else if (kind == ConfirmationKind::FillSettings) {
        emit fillSettingsConfirmationFinished(succeeded);
    } else {
        emit gateLocationSettingsConfirmationFinished(succeeded);
    }
}

} // namespace panta::bridge
