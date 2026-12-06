// Qt 将浇口位置和候选选择交给后台保存，保留 Rust 已确认的入口状态。
#include "fill_controller.hpp"
#include "fill_controller_state.hpp"
#include "panta_fill_ffi.h"
#include <QCoreApplication>
#include <QString>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <chrono>
#include <cmath>
#include <exception>
#include <future>
#include <utility>

namespace panta::bridge {
namespace {

QString gate_text(const char* message) {
    return QCoreApplication::translate("FillWorkflow", message);
}

QVariantMap gate_marker(const ffi::FillGatePoint& point, bool selected, bool selectable) {
    return {{QStringLiteral("x"), point.x},
            {QStringLiteral("y"), point.y},
            {QStringLiteral("z"), point.z},
            {QStringLiteral("selected"), selected},
            {QStringLiteral("selectable"), selectable}};
}

} // namespace

bool FillController::canEditGate() const {
    return !m_context.isEmpty() && m_meshType == QStringLiteral("solid-3d") &&
           (m_sequence == QStringLiteral("fill") ||
            m_sequence == QStringLiteral("gate-location")) &&
           !m_ffi->run && !m_ffi->gateWork.valid() && !m_meshGenerationBusy &&
           !m_ffi->planRead.valid();
}

bool FillController::gateSaving() const {
    return m_ffi->gateWork.valid() && m_gateOperation == GateOperation::Save &&
           m_gateContext == m_context;
}

const FillController::Run* FillController::latestGateCandidateRun() const {
    if (!hasVolumeMesh()) {
        return nullptr;
    }
    const auto run =
        std::find_if(m_ffi->history.crbegin(), m_ffi->history.crend(), [this](const Run& entry) {
            return entry.context == m_context && entry.gateAsset == m_ffi->plan.asset &&
                   !entry.candidates.isEmpty();
        });
    return run == m_ffi->history.crend() ? nullptr : &*run;
}

int FillController::gateCandidateCount() const {
    if (!m_ffi->candidates.isEmpty()) {
        return static_cast<int>(m_ffi->candidates.size());
    }
    const auto* run = latestGateCandidateRun();
    return run ? static_cast<int>(run->candidates.size()) : 0;
}

int FillController::selectedGateCandidate() const {
    if (!m_ffi->plan.gateReady || !m_ffi->plan.gate.generated) {
        return -1;
    }
    const auto* run = latestGateCandidateRun();
    const auto* candidates =
        !m_ffi->candidates.isEmpty() ? &m_ffi->candidates : (run ? &run->candidates : nullptr);
    if (!candidates) {
        return -1;
    }
    const auto selected =
        std::ranges::find_if(*candidates, [this](const ffi::FillGatePoint& point) {
            // 磁盘回读坐标可能有浮点舍入，以毫米为单位比较同一个候选位置。
            return std::hypot(point.x - m_ffi->plan.gate.x, point.y - m_ffi->plan.gate.y,
                              point.z - m_ffi->plan.gate.z) <= 1e-9;
        });
    return selected == candidates->end() ? -1 : static_cast<int>(selected - candidates->begin());
}

QVariantList FillController::gateMarkers() const {
    QVariantList markers;
    if (showingResult()) {
        return markers;
    }
    const int selected = selectedGateCandidate();
    for (qsizetype index = 0; index < m_ffi->candidates.size(); ++index) {
        markers.push_back(gate_marker(m_ffi->candidates[index], index == selected, true));
    }
    if (m_ffi->plan.hasGate && (m_ffi->candidates.isEmpty() || selected < 0)) {
        markers.push_back(gate_marker(m_ffi->plan.gate, true, false));
    }
    return markers;
}

void FillController::resetGateSelection() {
    m_ffi->candidates.clear();
    m_gateError.clear();
    m_gateEditing = false;
}

void FillController::openManualGate() {
    if (!canEditGate()) {
        return;
    }
    if (m_gateEditing) {
        cancelGate();
        return;
    }
    resetResult();
    resetGateSelection();
    m_gateEditing = true;
    emit changed();
}

void FillController::placeGate(double x, double y, double z) {
    if (m_gateEditing && canEditGate() && std::isfinite(x) && std::isfinite(y) &&
        std::isfinite(z)) {
        submitGate(ffi::FillGatePoint{x, y, z, 0, 0, 0, 0, 0, false});
    }
}

void FillController::chooseGateCandidate(int index) {
    if (canEditGate() && !m_gateEditing && index >= 0 && index < m_ffi->candidates.size()) {
        resetResult();
        submitGate(m_ffi->candidates[index]);
    }
}

void FillController::selectCachedGateCandidate(int index) {
    if (m_gateEditing || !canEditGate()) {
        return;
    }
    if (m_ffi->candidates.isEmpty()) {
        const auto* run = latestGateCandidateRun();
        if (!run || index < 0 || index >= run->candidates.size()) {
            return;
        }
        openCandidates(*run);
    }
    chooseGateCandidate(index);
}

void FillController::cancelGate() {
    if (m_gateEditing && !gateSaving()) {
        resetGateSelection();
        emit changed();
    }
}

void FillController::submitGate(ffi::FillGatePoint point) {
    m_gateContext = m_context;
    m_gateOperation = GateOperation::Save;
    m_gateError.clear();
    try {
        m_ffi->gateWork = startBackgroundTask(
            [project = m_project, part = m_part, asset = m_ffi->plan.asset, point] {
                try {
                    ffi::fill_confirm_gate(project.toStdString(), part.toStdString(),
                                           asset.toStdString(), point);
                    return FfiState::GateResult{};
                } catch (const std::exception& error) {
                    return FfiState::GateResult{QString::fromUtf8(error.what()), {}};
                }
            });
        m_poll.start();
    } catch (const std::exception& error) {
        m_gateError = QString::fromUtf8(error.what());
    }
    emit changed();
}

bool FillController::generateGates() {
    if (!canAnalyze()) {
        return false;
    }
    resetResult();
    m_gateContext = m_context;
    m_gateOperation = GateOperation::Generate;
    Run entry;
    entry.context = m_context;
    entry.status = gate_text("Finding gate candidates");
    entry.gateAsset = m_ffi->plan.asset;
    auto& run = appendRun(std::move(entry));
    m_analysisRun = &run;
    try {
        m_ffi->gateWork =
            startBackgroundTask([project = m_project, part = m_part, asset = m_ffi->plan.asset] {
                try {
                    const auto points = ffi::fill_generate_gate_candidates(
                        project.toStdString(), part.toStdString(), asset.toStdString());
                    return FfiState::GateResult{{}, {points.begin(), points.end()}};
                } catch (const std::exception& error) {
                    return FfiState::GateResult{QString::fromUtf8(error.what()), {}};
                }
            });
    } catch (const std::exception& error) {
        run.status = gate_text("Failed");
        run.log = QString::fromUtf8(error.what());
        m_analysisRun = nullptr;
        finishRun(run);
        emit changed();
        return true;
    }
    m_poll.start();
    emit changed();
    return true;
}

void FillController::openCandidates(const Run& run) {
    if (!canEditGate() || !hasVolumeMesh() || run.gateAsset != m_ffi->plan.asset ||
        run.candidates.isEmpty()) {
        return;
    }
    resetResult();
    resetGateSelection();
    m_ffi->candidates = run.candidates;
    emit changed();
}

void FillController::pollGateWork() {
    if (!m_ffi->gateWork.valid() ||
        m_ffi->gateWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto outcome = m_ffi->gateWork.get();
    if (m_gateOperation == GateOperation::Generate) {
        auto& run = *m_analysisRun;
        m_analysisRun = nullptr;
        run.status = gate_text(outcome.error.isEmpty() ? "Completed" : "Failed");
        run.log = outcome.error.isEmpty()
                      ? gate_text("%1 gate candidates ranked by flow path length.")
                            .arg(outcome.candidates.size())
                      : outcome.error;
        run.candidates = std::move(outcome.candidates);
        finishRun(run);
        if (run.context == m_context) {
            if (outcome.error.isEmpty()) {
                openCandidates(run);
            } else {
                requestMeshPlan();
            }
        }
    } else if (m_gateContext == m_context) {
        if (outcome.error.isEmpty()) {
            m_gateEditing = false;
            requestMeshPlan();
        } else {
            m_gateError = std::move(outcome.error);
        }
    }
    emit changed();
}

} // namespace panta::bridge
