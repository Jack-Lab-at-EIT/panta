/// 浇口草稿、候选分析与后台提交的 Qt 投影。
#include "fill_controller.hpp"
#include "panta_ffi.h"
#include <QCoreApplication>
#include <QString>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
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
    if (!canEditGate()) {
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
    m_gateWork = std::async(std::launch::async, [project = m_project, part = m_part,
                                                 asset = m_plan.asset, diameter = m_gateDiameter] {
        try {
            const auto points = ffi::fill_generate_gate_candidates(
                project.toStdString(), part.toStdString(), asset.toStdString(), diameter);
            return GateResult{{}, {points.begin(), points.end()}};
        } catch (const std::exception& error) {
            return GateResult{QString::fromUtf8(error.what()), {}};
        }
    });
    Run run;
    run.id = QString::number(m_history.size() + 1);
    run.context = m_context;
    run.status = gate_text("Finding gate candidates");
    run.gateAsset = m_plan.asset;
    m_history.push_back(std::move(run));
    m_poll.start();
    emit changed();
    return true;
}

void FillController::openCandidates(const Run& run) {
    if (!canEditGate() || !hasVolumeMesh() || run.candidates.isEmpty() ||
        run.gateAsset != m_plan.asset) {
        return;
    }
    resetResult();
    resetGateDraft();
    m_candidates = run.candidates;
    m_gateDiameter = m_candidates.front().diameter;
    m_gateEditing = true;
    chooseGateCandidate(0);
}

void FillController::pollGateWork() {
    if (!m_gateWork.valid() ||
        m_gateWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto outcome = m_gateWork.get();
    if (m_gateOperation == GateOperation::Generate) {
        auto& run = m_history.back();
        run.status = gate_text(outcome.error.isEmpty() ? "Completed" : "Failed");
        run.log = outcome.error.isEmpty()
                      ? gate_text("%1 gate candidates ranked by flow path length.")
                            .arg(outcome.candidates.size())
                      : outcome.error;
        run.candidates = std::move(outcome.candidates);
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
            m_gateError = std::move(outcome.error);
        }
    }
    emit changed();
}

} // namespace panta::bridge
