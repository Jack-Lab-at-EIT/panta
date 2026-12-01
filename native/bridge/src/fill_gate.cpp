/// 浇口草稿、候选分析与后台提交的 Qt 投影。
#include "fill_controller.hpp"
#include "panta_ffi.h"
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

QVariantMap gate_marker(const ffi::FillGatePoint& point, bool selected) {
    return {{QStringLiteral("x"), point.x},
            {QStringLiteral("y"), point.y},
            {QStringLiteral("z"), point.z},
            {QStringLiteral("selected"), selected}};
}

} // namespace

bool FillController::canEditGate() const {
    return !m_context.isEmpty() && m_meshType == QStringLiteral("solid-3d") &&
           (m_sequence == QStringLiteral("fill") ||
            m_sequence == QStringLiteral("gate-location")) &&
           !m_run && !m_gateWork.valid() && !m_meshGenerationBusy && !m_planRead.valid();
}

bool FillController::gateSaving() const {
    return m_gateWork.valid() && m_gateOperation == GateOperation::Save &&
           m_gateContext == m_context;
}

const FillController::Run* FillController::latestGateCandidateRun() const {
    if (!hasVolumeMesh()) {
        return nullptr;
    }
    const auto run = std::find_if(m_history.crbegin(), m_history.crend(), [this](const Run& entry) {
        return entry.context == m_context && entry.gateAsset == m_plan.asset &&
               !entry.candidates.isEmpty();
    });
    return run == m_history.crend() ? nullptr : &*run;
}

int FillController::gateCandidateCount() const {
    if (choosingGateCandidate()) {
        return static_cast<int>(m_candidates.size());
    }
    const auto* run = latestGateCandidateRun();
    return run ? static_cast<int>(run->candidates.size()) : 0;
}

int FillController::selectedGateCandidate() const {
    if (m_gateEditing) {
        return m_selectedCandidate;
    }
    const auto* run = latestGateCandidateRun();
    if (!run || !m_plan.gateReady || !m_plan.gate.generated) {
        return -1;
    }
    const auto selected =
        std::ranges::find_if(run->candidates, [this](const ffi::FillGatePoint& point) {
            // 磁盘回读坐标可能有浮点舍入，以毫米为单位比较同一个候选位置。
            return std::hypot(point.x - m_plan.gate.x, point.y - m_plan.gate.y,
                              point.z - m_plan.gate.z) <= 1e-9;
        });
    return selected == run->candidates.end() ? -1
                                             : static_cast<int>(selected - run->candidates.begin());
}

bool FillController::gateHasPoint() const {
    return m_gateDraft.has_value() && std::isfinite(m_gateDiameter) && m_gateDiameter > 0;
}

double FillController::gateArea() const {
    if (m_gateDraft && m_gateDraft->diameter == m_gateDiameter) {
        return m_gateDraft->area;
    }
    return 0;
}

QVariantList FillController::gateMarkers() const {
    QVariantList markers;
    if (m_gateEditing) {
        if (!m_candidates.isEmpty()) {
            for (qsizetype index = 0; index < m_candidates.size(); ++index) {
                markers.push_back(gate_marker(m_candidates[index], index == m_selectedCandidate));
            }
        } else if (m_gateDraft) {
            markers.push_back(gate_marker(*m_gateDraft, true));
        }
    } else if (m_plan.hasGate && !showingResult()) {
        markers.push_back(gate_marker(m_plan.gate, true));
    }
    return markers;
}

void FillController::resetGateDraft() {
    m_gateDraft.reset();
    m_candidates.clear();
    m_selectedCandidate = -1;
    m_gateError.clear();
    m_gateEditing = false;
}

void FillController::openManualGate() {
    if (m_gateEditing || !canEditGate()) {
        return;
    }
    resetResult();
    resetGateDraft();
    m_gateEditing = true;
    if (m_plan.hasGate && !m_plan.gate.generated) {
        m_gateDraft = m_plan.gate;
    }
    emit changed();
}

void FillController::placeGate(double x, double y, double z) {
    if (m_gateEditing && !choosingGateCandidate() && !gateSaving() && std::isfinite(x) &&
        std::isfinite(y) && std::isfinite(z)) {
        m_gateDraft = ffi::FillGatePoint{x, y, z, 0, 0, 0, m_gateDiameter, 0, false};
        m_gateError.clear();
        emit changed();
    }
}

void FillController::chooseGateCandidate(int index) {
    if (m_gateEditing && !gateSaving() && index >= 0 && index < m_candidates.size()) {
        m_gateDraft = m_candidates[index];
        m_selectedCandidate = index;
        m_gateError.clear();
        emit changed();
    }
}

void FillController::selectCachedGateCandidate(int index) {
    if (m_gateEditing) {
        chooseGateCandidate(index);
    } else if (const auto* run = latestGateCandidateRun()) {
        openCandidates(*run, index);
    }
}

void FillController::setGateDiameter(double diameter) {
    if (m_gateEditing && !gateSaving() && m_gateDiameter != diameter) {
        m_gateDiameter = diameter;
        m_gateError.clear();
        emit changed();
    }
}

void FillController::cancelGate() {
    if (m_gateEditing && !gateSaving()) {
        m_gateDiameter = m_plan.hasGate ? m_plan.gate.diameter : 4.0;
        resetGateDraft();
        emit changed();
    }
}

void FillController::confirmGate() {
    if (!m_gateEditing || m_gateWork.valid() || !m_gateDraft || !gateHasPoint()) {
        return;
    }
    auto point = *m_gateDraft;
    point.diameter = m_gateDiameter;
    m_gateContext = m_context;
    m_gateOperation = GateOperation::Save;
    m_gateError.clear();
    m_gateWork = std::async(
        std::launch::async, [project = m_project, part = m_part, asset = m_plan.asset, point] {
            try {
                ffi::fill_confirm_gate(project.toStdString(), part.toStdString(),
                                       asset.toStdString(), point);
                return GateResult{};
            } catch (const std::exception& error) {
                return GateResult{QString::fromUtf8(error.what()), {}};
            }
        });
    m_poll.start();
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
    entry.gateAsset = m_plan.asset;
    m_analysisRunIndex = m_history.size();
    auto& run = appendRun(std::move(entry));
    try {
        m_gateWork =
            std::async(std::launch::async, [project = m_project, part = m_part,
                                            asset = m_plan.asset, diameter = m_gateDiameter] {
                try {
                    const auto points = ffi::fill_generate_gate_candidates(
                        project.toStdString(), part.toStdString(), asset.toStdString(), diameter);
                    return GateResult{{}, {points.begin(), points.end()}};
                } catch (const std::exception& error) {
                    return GateResult{QString::fromUtf8(error.what()), {}};
                }
            });
    } catch (const std::exception& error) {
        run.status = gate_text("Failed");
        run.log = QString::fromUtf8(error.what());
        finishRun(run);
        emit changed();
        return true;
    }
    m_poll.start();
    emit changed();
    return true;
}

void FillController::openCandidates(const Run& run, int index) {
    if (!canEditGate() || !hasVolumeMesh() || run.gateAsset != m_plan.asset || index < 0 ||
        index >= run.candidates.size()) {
        return;
    }
    resetResult();
    resetGateDraft();
    m_candidates = run.candidates;
    m_gateDiameter = m_candidates.front().diameter;
    m_gateEditing = true;
    chooseGateCandidate(index);
}

void FillController::pollGateWork() {
    if (!m_gateWork.valid() ||
        m_gateWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto outcome = m_gateWork.get();
    if (m_gateOperation == GateOperation::Generate) {
        auto& run = m_history[m_analysisRunIndex];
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
            resetGateDraft();
            requestMeshPlan();
        } else {
            m_gateError =
                outcome.error == QStringLiteral("The mesh is too coarse to resolve this gate.")
                    ? gate_text("The mesh is too coarse for this gate. Set a smaller global edge "
                                "length in Mesh and regenerate the volume mesh, or use a larger "
                                "gate if the design allows.")
                    : std::move(outcome.error);
        }
    }
    emit changed();
}

} // namespace panta::bridge
