#include "fill_controller.hpp"

#include "panta_ffi.h"
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <QtEnvironmentVariables>
#include <algorithm>
#include <chrono>
#include <exception>
#include <functional>
#include <future>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_surface.hpp>
#include <rust/cxx.h>
#include <thread>
#include <utility>

namespace panta::bridge {
namespace {

QString from_rust(const rust::String& value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

QString fill_text(const char* source) {
    return QCoreApplication::translate("FillWorkflow", source);
}

QString fill_log(const ffi::FillPoll& update) {
    QStringList sections;
    const auto detail = from_rust(update.detail);
    if (!detail.isEmpty()) {
        sections.push_back(detail);
    }
    const auto progress = from_rust(update.progress_text);
    if (!progress.isEmpty()) {
        QString current = fill_text("Simulation time and fill · %1").arg(progress);
        if (update.target_fill > 0.0) {
            const double reached = std::clamp(update.fill_fraction / update.target_fill, 0.0, 1.0);
            current += '\n' + fill_text("Fill progress · %1% of the %2% target")
                                  .arg(QString::number(reached * 100.0, 'f', 1),
                                       QString::number(update.target_fill * 100.0, 'g', 6));
        }
        sections.push_back(std::move(current));
    } else if (update.target_fill > 0.0) {
        sections.push_back(fill_text("Fill target · %1%")
                               .arg(QString::number(update.target_fill * 100.0, 'g', 6)));
    }
    if (update.stage == ffi::FillStage::CompletedWithWarnings) {
        sections.push_back(fill_text("Some accepted steps reached the solver iteration limit."));
    }
    auto recent = from_rust(update.recent_progress).split('\n', Qt::SkipEmptyParts);
    if (!recent.isEmpty() && recent.back() == progress) {
        recent.removeLast();
    }
    if (!recent.isEmpty()) {
        sections.push_back(fill_text("Recent accepted steps") + '\n' + recent.join('\n'));
    }
    const auto diagnostics = from_rust(update.diagnostics).trimmed();
    if (!diagnostics.isEmpty()) {
        sections.push_back(fill_text("Solver diagnostics") + '\n' + diagnostics);
    }
    return sections.join(QStringLiteral("\n\n"));
}

struct ResultField {
    const char* array;
    double scale;
    double offset;
    const char* unit;
};

ResultField result_field(const QString& id) {
    if (id == QStringLiteral("pressure")) {
        return {"pressure_gauge_Pa", 1e-6, 0.0, "MPa"};
    }
    if (id == QStringLiteral("temperature")) {
        return {"temperature_K", 1.0, -273.15, "°C"};
    }
    return {"fill_fraction", 100.0, 0.0, "%"};
}

} // namespace

FillController::FillController(QObject* parent) : MeshSource(parent) {
    m_poll.setInterval(120);
    m_playback.setInterval(140);
    m_logClock.setInterval(1000);
    connect(this, &FillController::changed, this, &FillController::logsChanged);
    connect(&m_logClock, &QTimer::timeout, this, &FillController::logsChanged);
    connect(&m_poll, &QTimer::timeout, this, &FillController::poll);
    connect(&m_playback, &QTimer::timeout, this, [this] {
        if (!resultReady() || m_frame + 1 >= frameCount()) {
            pause();
        } else if (!m_frameRead.valid()) {
            seek(m_frame + 1);
        }
    });
}

FillController::~FillController() { m_run.reset(); }

QString FillController::profilePath() {
    const QString configured = qEnvironmentVariable("PANTA_SOLID_3D_SOLVER_PROFILE");
    if (!configured.isEmpty()) {
        return QFileInfo(configured).absoluteFilePath();
    }
    const QDir app(QCoreApplication::applicationDirPath());
#ifdef Q_OS_MACOS
    return app.absoluteFilePath(QStringLiteral("../Resources/solver/solid-3d/solver.json"));
#else
    return app.absoluteFilePath(QStringLiteral("solver/solid-3d/solver.json"));
#endif
}

void FillController::bindPlan(const QString& project, const QVariantMap& plan,
                              const QString& activeDocument) {
    const QString part = plan.value(QStringLiteral("importId")).toString();
    const bool valid = !part.isEmpty() && part == activeDocument;
    const QString context = project.isEmpty() || !valid ? QString{} : project + ':' + part;
    if (m_context != context) {
        m_context = context;
        m_project = context.isEmpty() ? QString{} : project;
        m_part = context.isEmpty() ? QString{} : part;
        resetResult();
        resetGateDraft();
        requestMeshPlan();
    }
    m_meshType = plan.value(QStringLiteral("meshType")).toString();
    m_sequence = plan.value(QStringLiteral("sequenceId")).toString();
    m_gateCount = plan.value(QStringLiteral("gateLocationSettings"))
                      .toMap()
                      .value(QStringLiteral("numberOfGates"), 1)
                      .toInt();
    const auto process = plan.value(QStringLiteral("fillSettingsConfirmed")).toBool()
                             ? plan.value(QStringLiteral("fillSettings")).toMap()
                             : QVariantMap{};
    m_process = {!process.isEmpty(), process.value(QStringLiteral("moldTemperature")).toDouble(),
                 process.value(QStringLiteral("meltTemperature")).toDouble(),
                 process.value(QStringLiteral("flowRate")).toDouble(),
                 process.value(QStringLiteral("switchVolume")).toDouble()};
    emit changed();
}

void FillController::requestMeshPlan() {
    ++m_planRequest;
    m_plan = {};
    m_meshError.clear();
    m_gateDiameter = 4.0;
    if (!m_context.isEmpty() && !m_planRead.valid()) {
        startMeshPlanRead();
    }
}

void FillController::startMeshPlanWaiter(std::function<void()> work) {
    std::thread(std::move(work)).detach();
}

void FillController::startMeshPlanRead() {
    auto result = std::make_shared<std::promise<MeshPlanRead>>();
    m_startedPlanRequest = m_planRequest;
    try {
        startMeshPlanWaiter([project = m_project, part = m_part, profile = profilePath(), result] {
            MeshPlanRead output;
            try {
                const auto plan = ffi::fill_load_mesh_plan(
                    project.toStdString(), part.toStdString(), profile.toStdString());
                output.plan = {from_rust(plan.asset), plan.mesh_available,    plan.has_gate,
                               plan.gate_ready,       plan.runtime_available, plan.gate};
            } catch (const std::exception& error) {
                output.error = QString::fromUtf8(error.what());
            }
            result->set_value(std::move(output));
        });
        m_planRead = result->get_future();
        m_poll.start();
    } catch (const std::exception& error) {
        m_meshError = QString::fromUtf8(error.what());
    }
}

void FillController::pollMeshPlan() {
    if (!m_planRead.valid() ||
        m_planRead.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto result = m_planRead.get();
    if (m_startedPlanRequest == m_planRequest) {
        m_plan = std::move(result.plan);
        m_meshError = std::move(result.error);
        m_gateDiameter = m_plan.hasGate ? m_plan.gate.diameter : 4.0;
    } else if (!m_context.isEmpty()) {
        startMeshPlanRead();
    }
    emit changed();
}

void FillController::refreshMeshBinding() {
    resetGateDraft();
    requestMeshPlan();
    emit changed();
}

void FillController::showGeometry() {
    resetResult();
    emit changed();
}

void FillController::setMeshGenerationBusy(bool busy) {
    if (m_meshGenerationBusy != busy) {
        m_meshGenerationBusy = busy;
        emit changed();
    }
}

bool FillController::busy() const {
    return m_run && m_history[m_analysisRunIndex].context == m_context;
}

bool FillController::canAnalyze() const { return busy() || reason().isEmpty(); }

QString FillController::reason() const {
    if (m_context.isEmpty()) {
        return fill_text("Open a part to start an analysis.");
    }
    if (m_meshType != QStringLiteral("solid-3d")) {
        return fill_text("This mesh type is not supported for Fill. Select Solid 3D.");
    }
    const bool gateLocation = m_sequence == QStringLiteral("gate-location");
    if (m_sequence != QStringLiteral("fill") && !gateLocation) {
        return fill_text("This analysis sequence is not supported.");
    }
    if ((m_run && !busy()) || m_gateWork.valid() || m_meshGenerationBusy || m_planRead.valid()) {
        return fill_text("Wait for the active operation to finish.");
    }
    if (m_gateEditing) {
        return fill_text("Finish editing the gate before analysis.");
    }
    if (!m_meshError.isEmpty()) {
        return m_meshError;
    }
    if (!hasVolumeMesh()) {
        return fill_text("A Solid 3D volume mesh must be assigned to this part.");
    }
    if (gateLocation) {
        return m_gateCount == 1 ? QString{}
                                : fill_text("Gate Location currently supports one gate.");
    }
    if (!m_plan.gateReady) {
        return fill_text("A gate must be confirmed for the current mesh before analysis.");
    }
    if (!m_plan.runtimeAvailable) {
        return fill_text("The local Fill runtime is not configured.");
    }
    return {};
}

bool FillController::analyze() {
    if (m_run && busy()) {
        if (m_resultValidation.valid()) {
            m_cancelValidation = true;
            m_history[m_analysisRunIndex].status = statusText(ffi::FillStage::Stopping);
            emit changed();
        } else {
            ffi::fill_cancel(**m_run);
        }
        return true;
    }
    if (!canAnalyze()) {
        return false;
    }
    if (m_sequence == QStringLiteral("gate-location")) {
        return generateGates();
    }
    resetResult();
    m_analysisRunIndex = m_history.size();
    Run entry;
    entry.context = m_context;
    entry.status = fill_text("Preparing");
    auto& run = appendRun(std::move(entry));
    try {
        m_run.emplace(ffi::fill_start(profilePath().toStdString(), m_project.toStdString(),
                                      m_part.toStdString(), m_plan.asset.toStdString(), m_process));
    } catch (const std::exception& error) {
        run.status = fill_text("Failed");
        run.log = QString::fromUtf8(error.what());
        finishRun(run);
        emit changed();
        return true;
    }
    m_poll.start();
    emit changed();
    return true;
}

QString FillController::statusText(ffi::FillStage stage) {
    switch (stage) {
    case ffi::FillStage::Preparing:
        return fill_text("Preparing");
    case ffi::FillStage::Checking:
        return fill_text("Checking input");
    case ffi::FillStage::Running:
        return fill_text("Running");
    case ffi::FillStage::Stopping:
        return fill_text("Stopping");
    case ffi::FillStage::Cancelled:
        return fill_text("Stopped");
    case ffi::FillStage::Completed:
        return fill_text("Completed");
    case ffi::FillStage::CompletedWithWarnings:
        return fill_text("Completed with warnings");
    case ffi::FillStage::Incomplete:
        return fill_text("Incomplete");
    case ffi::FillStage::Failed:
        return fill_text("Failed");
    }
    return {};
}

void FillController::pollRun() {
    if (!m_run) {
        return;
    }
    auto& run = m_history[m_analysisRunIndex];
    if (m_resultValidation.valid()) {
        if (m_resultValidation.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
            return;
        }
        auto validated = m_resultValidation.get();
        if (std::exchange(m_cancelValidation, false)) {
            run.status = statusText(ffi::FillStage::Cancelled);
        } else if (validated.error.isEmpty()) {
            run.status = std::move(validated.status);
            run.frames = std::move(validated.frames);
        } else {
            run.status = statusText(ffi::FillStage::Failed);
            run.log += QStringLiteral("\n") + validated.error;
        }
        m_run.reset();
        finishRun(run);
        emit changed();
        return;
    }
    const auto update = ffi::fill_poll(**m_run);
    run.status = statusText(update.stage);
    run.log = fill_log(update);
    run.directory = from_rust(update.directory);
    if (!update.frames.empty()) {
        QList<Frame> frames;
        for (const auto& frame : update.frames) {
            frames.push_back({from_rust(frame.path), frame.time_s});
        }
        auto validate = [status = run.status, frames = std::move(frames)]() mutable {
            try {
                const auto field = result_field(QStringLiteral("fill"));
                static_cast<void>(visualization::read_result_surface(
                    frames.back().path, field.array, field.scale, field.offset, true));
                return ResultValidation{std::move(status), {}, std::move(frames)};
            } catch (const std::exception& error) {
                return ResultValidation{{}, QString::fromUtf8(error.what()), {}};
            }
        };
        try {
            m_resultValidation = std::async(std::launch::async, std::move(validate));
            run.status = fill_text("Validating results");
        } catch (const std::exception& error) {
            run.status = statusText(ffi::FillStage::Failed);
            run.log += QStringLiteral("\n") + QString::fromUtf8(error.what());
            m_run.reset();
            finishRun(run);
        }
    } else if (update.terminal) {
        m_run.reset();
        finishRun(run);
        if (update.stage == ffi::FillStage::Failed && run.context == m_context) {
            requestMeshPlan();
        }
    }
    emit changed();
}

void FillController::poll() {
    pollMeshPlan();
    pollGateWork();
    pollRun();
    if (m_frameRead.valid() &&
        m_frameRead.wait_for(std::chrono::seconds(0)) == std::future_status::ready) {
        const auto loaded = m_frameRead.get();
        if (m_startedFrameRequest == m_frameRequest) {
            m_resultError = loaded.error;
            m_resultMesh = loaded.mesh;
            emit meshChanged();
            emit changed();
        } else {
            startFrameRead();
        }
    }
    if (!m_run && !m_frameRead.valid() && !m_gateWork.valid() && !m_planRead.valid()) {
        m_poll.stop();
    }
}

FillController::Run& FillController::appendRun(Run run) {
    run.id = QString::number(m_history.size() + 1);
    run.startedAt = QDateTime::currentDateTime();
    run.clock.start();
    if (!m_logClock.isActive()) {
        m_logClock.start();
    }
    return m_history.emplaceBack(std::move(run));
}

void FillController::finishRun(Run& run) {
    run.durationMs = run.clock.elapsed();
    run.finishedAt = QDateTime::currentDateTime();
    if (std::ranges::all_of(m_history,
                            [](const Run& entry) { return entry.finishedAt.isValid(); })) {
        m_logClock.stop();
    }
}

void FillController::recordVolumeMeshStart(const QString& project, const QString& part,
                                           double sizeMm) {
    Run run;
    run.context = project + ':' + part;
    run.status = QCoreApplication::translate("MeshTool", "Generating volume mesh…");
    run.log = QCoreApplication::translate("MeshTool", "Global edge length: %1 mm").arg(sizeMm);
    run.volumeMesh = true;
    m_volumeMeshRunIndex = m_history.size();
    appendRun(std::move(run));
    emit changed();
}

void FillController::recordVolumeMeshCancelling() {
    if (m_volumeMeshRunIndex >= 0) {
        m_history[m_volumeMeshRunIndex].status =
            QCoreApplication::translate("MeshTool", "Cancelling mesh generation…");
        emit logsChanged();
    }
}

void FillController::recordVolumeMeshFinish(const QString& message) {
    if (m_volumeMeshRunIndex < 0) {
        return;
    }
    auto& run = m_history[m_volumeMeshRunIndex];
    run.status = message;
    finishRun(run);
    m_volumeMeshRunIndex = -1;
    emit changed();
}

QVariantList FillController::logRuns() const {
    QVariantList runs;
    for (const auto& run : m_history) {
        QVariantList results;
        if (!run.frames.isEmpty()) {
            results.push_back(
                QVariantMap{{QStringLiteral("id"), QStringLiteral("fill")},
                            {QStringLiteral("sourceText"), QStringLiteral("Fill fraction")}});
            results.push_back(
                QVariantMap{{QStringLiteral("id"), QStringLiteral("pressure")},
                            {QStringLiteral("sourceText"), QStringLiteral("Pressure")}});
            results.push_back(
                QVariantMap{{QStringLiteral("id"), QStringLiteral("temperature")},
                            {QStringLiteral("sourceText"), QStringLiteral("Temperature")}});
        }
        if (!run.candidates.isEmpty()) {
            results.push_back(
                QVariantMap{{QStringLiteral("id"), QStringLiteral("gate-candidates")},
                            {QStringLiteral("sourceText"), QStringLiteral("Gate candidates")}});
        }
        const bool finished = run.finishedAt.isValid();
        const auto elapsed = finished ? run.durationMs : run.clock.elapsed();
        const QString dateTimeFormat = QStringLiteral("yyyy-MM-dd HH:mm:ss");
        QString text = run.status + '\n' +
                       fill_text("Started %1 · Elapsed %2 s")
                           .arg(run.startedAt.toString(dateTimeFormat),
                                QString::number(static_cast<double>(elapsed) / 1000.0, 'f', 1));
        if (finished) {
            text += '\n' + fill_text("Finished %1").arg(run.finishedAt.toString(dateTimeFormat));
        }
        if (!run.log.isEmpty()) {
            text += QStringLiteral("\n\n") + run.log;
        }
        QVariantList categories{QVariantMap{
            {QStringLiteral("id"),
             run.volumeMesh ? QStringLiteral("mesh") : QStringLiteral("analysis")},
            {QStringLiteral("sourceText"),
             run.volumeMesh ? QStringLiteral("Mesh Log") : QStringLiteral("Analysis Log")},
            {QStringLiteral("text"), text}}};
        if (!run.volumeMesh) {
            categories.push_back(
                QVariantMap{{QStringLiteral("id"), QStringLiteral("files")},
                            {QStringLiteral("sourceText"), QStringLiteral("Files")},
                            {QStringLiteral("text"), run.directory}});
        }
        const QVariantList groups =
            results.isEmpty() ? QVariantList{}
                              : QVariantList{QVariantMap{{QStringLiteral("sourceText"),
                                                          run.candidates.isEmpty()
                                                              ? QStringLiteral("Flow")
                                                              : QStringLiteral("Gate Location")},
                                                         {QStringLiteral("results"), results}}};
        runs.push_back(QVariantMap{{QStringLiteral("id"), run.id},
                                   {QStringLiteral("contextId"), run.context},
                                   {QStringLiteral("categories"), categories},
                                   {QStringLiteral("resultGroups"), groups}});
    }
    return runs;
}

const FillController::Run* FillController::findRun(const QString& id) const {
    const auto run = std::ranges::find_if(m_history, [this, &id](const Run& item) {
        return item.id == id && item.context == m_context;
    });
    return run == m_history.end() ? nullptr : &*run;
}

bool FillController::selectResult(const QString& run, const QString& field) {
    if (m_gateEditing || gateSaving()) {
        return false;
    }
    const auto* selected = findRun(run);
    if (selected == nullptr) {
        return false;
    }
    if (field == QStringLiteral("gate-candidates")) {
        openCandidates(*selected);
        return m_gateEditing;
    }
    if (selected->frames.isEmpty()) {
        return false;
    }
    pause();
    m_resultId = run;
    m_field = field;
    seek(frameCount() - 1);
    return true;
}

void FillController::resetResult() {
    pause();
    ++m_frameRequest;
    m_resultId.clear();
    m_resultMesh.reset();
    m_resultError.clear();
    emit meshChanged();
}

void FillController::seek(int frame) {
    if (!resultReady()) {
        return;
    }
    m_frame = std::clamp(frame, 0, frameCount() - 1);
    ++m_frameRequest;
    startFrameRead();
    emit changed();
}

void FillController::startFrameRead() {
    const auto* run = findRun(m_resultId);
    if (m_frameRead.valid() || run == nullptr || m_frame >= run->frames.size()) {
        return;
    }
    const auto path = run->frames[m_frame].path;
    const auto field = result_field(m_field);
    m_startedFrameRequest = m_frameRequest;
    m_frameRead = std::async(std::launch::async, [path, field] {
        try {
            auto mesh = visualization::read_result_surface(path, field.array, field.scale,
                                                           field.offset, field.scale == 100.0);
            return FrameRead{std::move(mesh), QString{}};
        } catch (const std::exception& error) {
            return FrameRead{nullptr, QString::fromUtf8(error.what())};
        }
    });
    m_poll.start();
}

void FillController::play() {
    if (resultReady()) {
        if (m_frame == frameCount() - 1) {
            seek(0);
        }
        m_playback.start();
    }
}

void FillController::pause() { m_playback.stop(); }

bool FillController::resultReady() const { return frameCount() > 0; }

int FillController::frameCount() const {
    const auto* run = findRun(m_resultId);
    return run == nullptr ? 0 : static_cast<int>(run->frames.size());
}

int FillController::frame() const { return m_frame; }

QString FillController::frameTime() const {
    const auto* run = findRun(m_resultId);
    return run == nullptr || m_frame >= run->frames.size()
               ? QString{}
               : fill_text("%1 s").arg(run->frames[m_frame].time, 0, 'f', 3);
}

QString FillController::resultLegend() const {
    if (!m_resultError.isEmpty()) {
        return m_resultError;
    }
    if (!m_resultMesh) {
        return {};
    }
    const auto field = result_field(m_field);
    return fill_text("%1 – %2 %3")
        .arg(m_resultMesh->scalar_range[0], 0, 'g', 4)
        .arg(m_resultMesh->scalar_range[1], 0, 'g', 4)
        .arg(QString::fromUtf8(field.unit));
}

std::shared_ptr<const visualization::SurfaceMeshSnapshot> FillController::mesh_snapshot() const {
    return m_resultMesh;
}

} // namespace panta::bridge
