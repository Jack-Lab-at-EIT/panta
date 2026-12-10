#include "fill_controller.hpp"

#include "background_worker_pool.hpp"
#include "ffi_string_convert.hpp"
#include "fill_controller_state.hpp"
#include "fill_log_formatter.hpp"
#include "panta_export_ffi.h"
#include "panta_fill_ffi.h"
#include <QByteArray>
#include <QColor>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QList>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qlogging.h>
#include <QtCore/qtmetamacros.h>
#include <QtEnvironmentVariables>
#include <algorithm>
#include <array>
#include <chrono>
#include <cstddef>
#include <exception>
#include <filesystem>
#include <functional>
#include <future>
#include <memory>
#include <optional>
#include <panta/visualization/mesh_source.hpp>
#include <panta/visualization/result_colormap.hpp>
#include <panta/vtk_io/result_surface.hpp>
#include <rust/cxx.h>
#include <stop_token>
#include <utility>

namespace panta::bridge {
namespace {

BackgroundWorkerPool& fill_worker_pool() {
    // IO 和投影可并行，窗口切换不会为每个任务创建新线程。
    static BackgroundWorkerPool pool(2);
    return pool;
}

QString fill_text(const char* source) { return fill_workflow_text(source); }

QString fill_log(const ffi::FillPoll& update) { return format_fill_log(update); }

struct ResultField {
    const char* id;
    const char* preference;
    const char* title;
    const char* unit;
    vtk_io::FillField field;
};

constexpr std::array kResultFields{
    ResultField{"fill", "fraction", "Fill fraction", "%", vtk_io::FillField::Fraction},
    ResultField{"pressure", "pressure", "Pressure", "MPa", vtk_io::FillField::Pressure},
    ResultField{"temperature", "temperature", "Temperature", "°C", vtk_io::FillField::Temperature},
};

std::filesystem::path to_fs_path(const QString& path) {
    const auto utf8 = path.toUtf8();
    return std::filesystem::path(std::u8string_view(
        reinterpret_cast<const char8_t*>(utf8.constData()), static_cast<std::size_t>(utf8.size())));
}

std::shared_ptr<const visualization::SurfaceMeshSnapshot>
to_mesh_snapshot(vtk_io::FillResultSurface&& surface) {
    auto geometry = std::make_shared<visualization::SurfaceMeshGeometry>();
    geometry->geometry_id = surface.geometry_id;
    geometry->points = std::move(surface.points);
    geometry->triangles = std::move(surface.triangles);
    auto snapshot = std::make_shared<visualization::SurfaceMeshSnapshot>();
    snapshot->geometry = std::move(geometry);
    snapshot->point_scalars = std::move(surface.point_scalars);
    snapshot->scalar_range = surface.scalar_range;
    snapshot->mesh_edges_available = true;
    return snapshot;
}

const ResultField* result_field(const QString& id) {
    const auto entry = std::ranges::find_if(kResultFields, [&id](const ResultField& field) {
        return id == QString::fromLatin1(field.id);
    });
    return entry == kResultFields.end() ? nullptr : &*entry;
}

} // namespace

FillController::FillController(QObject* parent)
    : QObject(parent), m_ffi(std::make_unique<FfiState>()) {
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

FillController::~FillController() {
    m_ffi->historyStop.request_stop();
    retireRun();
}

bool FillController::meshChangeAllowed() const {
    return !m_ffi->run && !m_ffi->gateWork.valid() && !m_gateEditing;
}

bool FillController::hasVolumeMesh() const { return m_ffi->plan.meshAvailable; }

bool FillController::reviewingGateCandidates() const { return !m_ffi->candidates.isEmpty(); }

bool FillController::gateConfirmed() const { return m_ffi->plan.gateReady; }

void FillController::finishBackgroundWork() { fill_worker_pool().waitForDone(); }

void FillController::retireRun() {
    if (!m_ffi->run) {
        return;
    }
    // 立即通知 Rust 停止，等待子进程退出的析构留给后台。
    ffi::fill_cancel(**m_ffi->run);
    auto run = std::exchange(m_ffi->run, std::nullopt);
    try {
        fill_worker_pool().start([run = std::move(run)]() mutable { run.reset(); });
    } catch (const std::exception& error) {
        qWarning("Unable to queue Fill cleanup: %s", error.what());
    }
}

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
    const bool contextChanged = m_context != context;
    if (contextChanged) {
        m_ffi->historyStop.request_stop();
        m_context = context;
        m_project = context.isEmpty() ? QString{} : project;
        m_part = context.isEmpty() ? QString{} : part;
        resetResult();
    }
    const auto meshType = plan.value(QStringLiteral("meshType")).toString();
    const bool meshTypeChanged = m_meshType != meshType;
    const auto sequence = plan.value(QStringLiteral("sequenceId")).toString();
    if (contextChanged || meshTypeChanged || m_sequence != sequence)
        resetGateSelection();
    m_meshType = meshType;
    m_sequence = sequence;
    if (contextChanged || meshTypeChanged)
        requestMeshPlan();
    m_gateCount = plan.value(QStringLiteral("gateLocationSettings"))
                      .toMap()
                      .value(QStringLiteral("numberOfGates"), 1)
                      .toInt();
    const auto process = plan.value(QStringLiteral("fillSettingsConfirmed")).toBool()
                             ? plan.value(QStringLiteral("fillSettings")).toMap()
                             : QVariantMap{};
    m_ffi->process = {!process.isEmpty(),
                      process.value(QStringLiteral("moldTemperature")).toDouble(),
                      process.value(QStringLiteral("meltTemperature")).toDouble(),
                      process.value(QStringLiteral("flowRate")).toDouble(),
                      process.value(QStringLiteral("switchVolume")).toDouble()};
    emit changed();
}

void FillController::requestMeshPlan() {
    ++m_planRequest;
    m_ffi->plan = {};
    m_meshError.clear();
    if (!m_context.isEmpty() && !m_ffi->planRead.valid()) {
        startMeshPlanRead();
    }
}

void FillController::beginProjectSession() {
    m_ffi->historyStop.request_stop();
    m_loadedHistories.clear();
    m_ffi->history.remove_if([](const Run& run) { return run.archived; });
    resetResult();
    resetGateSelection();
    requestMeshPlan();
    emit changed();
}

void FillController::startBackgroundWork(std::function<void()> work) {
    fill_worker_pool().start(std::move(work));
}

void FillController::startMeshPlanRead() {
    m_startedPlanRequest = m_planRequest;
    try {
        m_ffi->planRead = startBackgroundTask([project = m_project, part = m_part,
                                               profile = profilePath()] {
            FfiState::MeshPlanRead output;
            try {
                const auto plan = ffi::fill_load_mesh_plan(
                    project.toStdString(), part.toStdString(), profile.toStdString());
                output.plan = {from_rust(plan.asset),  plan.mesh_revision, plan.mesh_reuses_source,
                               plan.mesh_available,    plan.has_gate,      plan.gate_ready,
                               plan.runtime_available, plan.gate};
            } catch (const std::exception& error) {
                output.error = QString::fromUtf8(error.what());
            }
            return output;
        });
        m_poll.start();
    } catch (const std::exception& error) {
        m_meshError = QString::fromUtf8(error.what());
    }
}

void FillController::pollMeshPlan() {
    if (!m_ffi->planRead.valid() ||
        m_ffi->planRead.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto result = m_ffi->planRead.get();
    if (m_startedPlanRequest == m_planRequest) {
        m_ffi->plan = std::move(result.plan);
        m_meshError = std::move(result.error);
        startHistoryRead();
    } else if (!m_context.isEmpty()) {
        startMeshPlanRead();
    }
    emit changed();
}

void FillController::startHistoryRead() {
    if (m_context.isEmpty() || m_loadedHistories.contains(m_context) ||
        m_ffi->historyRead.valid()) {
        return;
    }
    try {
        m_ffi->historyStop = std::stop_source{};
        m_ffi->historyRead = startBackgroundTask(
            [project = m_project, part = m_part, context = m_context,
             stop = m_ffi->historyStop.get_token()]() -> std::optional<QList<Run>> {
                if (stop.stop_requested()) {
                    return std::nullopt;
                }
                QList<Run> restored;
                try {
                    for (const auto& history :
                         ffi::fill_load_history(project.toStdString(), part.toStdString())) {
                        if (stop.stop_requested()) {
                            return std::nullopt;
                        }
                        Run run;
                        const auto reason = from_rust(history.unavailable_reason);
                        if (!reason.isEmpty()) {
                            run.historyError = QCoreApplication::translate(
                                "FillHistory", reason.toUtf8().constData());
                        }
                        if (!history.update.frames.empty()) {
                            try {
                                vtk_io::validate_result_surface(
                                    to_fs_path(from_rust(history.update.frames.back().path)),
                                    ffi::vtu_source_byte_limit());
                            } catch (const std::exception& error) {
                                run.historyError =
                                    QCoreApplication::translate(
                                        "FillHistory", "The archived final frame is unreadable. %1")
                                        .arg(QString::fromUtf8(error.what()));
                            }
                        }
                        run.archived = true;
                        run.meshAsset = from_rust(history.mesh_asset);
                        run.meshRevision = history.mesh_revision;
                        run.meshReusesSource = history.mesh_reuses_source;
                        run.context = context;
                        run.status = statusText(history.update.stage);
                        run.directory = from_rust(history.update.directory);
                        run.log = fill_log(history.update);
                        run.startedAt = QDateTime::fromMSecsSinceEpoch(history.started_ms);
                        run.finishedAt = QDateTime::fromMSecsSinceEpoch(history.finished_ms);
                        run.durationMs = history.finished_ms - history.started_ms;
                        if (run.historyError.isEmpty()) {
                            for (const auto& frame : history.update.frames) {
                                run.frames.push_back({from_rust(frame.path), frame.time_s});
                            }
                        }
                        restored.push_back(std::move(run));
                    }
                } catch (const std::exception& error) {
                    qWarning("Unable to restore Fill history: %s", error.what());
                    return std::nullopt;
                }
                return restored;
            });
        m_poll.start();
    } catch (const std::exception& error) {
        qWarning("Unable to queue Fill history: %s", error.what());
    }
}

void FillController::pollHistory() {
    // 作业目录先创建再由 Rust 发布。等目录可见后再与本窗口日志合并。
    if (!m_ffi->historyStop.stop_requested() && busy() && m_analysisRun->directory.isEmpty()) {
        return;
    }
    auto restored = m_ffi->historyRead.get();
    if (m_ffi->historyStop.stop_requested()) {
        // 若新计划已经交付，此处接续当前会话的历史读取。
        if (!m_ffi->planRead.valid()) {
            startHistoryRead();
        }
        return;
    }
    if (!restored) {
        return;
    }
    m_loadedHistories.insert(m_context);
    QSet<QString> directories;
    for (const auto& run : m_ffi->history) {
        if (run.context == m_context) {
            directories.insert(run.directory);
        }
    }
    for (auto& run : *restored) {
        if (!directories.contains(run.directory)) {
            directories.insert(run.directory);
            run.id = m_localRunIds.value(run.directory, run.directory);
            m_ffi->history.push_back(std::move(run));
        }
    }
    m_ffi->history.sort(
        [](const Run& left, const Run& right) { return left.startedAt < right.startedAt; });
    emit changed();
}

void FillController::refreshMeshBinding() {
    resetGateSelection();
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

bool FillController::busy() const { return m_ffi->run && m_analysisRun->context == m_context; }

bool FillController::canAnalyze() const { return busy() ? m_canStop : reason().isEmpty(); }

QString FillController::reason() const {
    if (m_context.isEmpty()) {
        return fill_text("Open a part to start an analysis.");
    }
    if (m_meshType.isEmpty()) {
        return fill_text("Choose an analysis mesh type.");
    }
    if (m_meshType != QStringLiteral("solid-3d")) {
        return fill_text("This mesh type is not supported for Fill. Select Solid 3D.");
    }
    const bool gateLocation = m_sequence == QStringLiteral("gate-location");
    if (m_sequence != QStringLiteral("fill") && !gateLocation) {
        return fill_text("This analysis sequence is not supported.");
    }
    if ((m_ffi->run && !busy()) || m_ffi->gateWork.valid() || m_meshGenerationBusy ||
        m_ffi->planRead.valid()) {
        return fill_text("Wait for the active operation to finish.");
    }
    if (m_gateEditing) {
        return fill_text("Set the injection location or exit picking before analysis.");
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
    if (!m_ffi->plan.gateReady) {
        return fill_text("Set an injection location on the current mesh before analysis.");
    }
    if (!m_ffi->plan.runtimeAvailable) {
        return fill_text("The local Fill runtime is not configured.");
    }
    return {};
}

bool FillController::analyze() {
    if (m_ffi->run && busy()) {
        return m_canStop && ffi::fill_cancel(**m_ffi->run);
    }
    if (!canAnalyze()) {
        return false;
    }
    if (m_sequence == QStringLiteral("gate-location")) {
        return generateGates();
    }
    resetResult();
    Run entry;
    entry.context = m_context;
    entry.status = fill_text("Preparing");
    entry.meshAsset = m_ffi->plan.asset;
    entry.meshRevision = m_ffi->plan.meshRevision;
    entry.meshReusesSource = m_ffi->plan.meshReusesSource;
    auto& run = appendRun(std::move(entry));
    m_analysisRun = &run;
    try {
        m_ffi->run.emplace(ffi::fill_start(profilePath().toStdString(), m_project.toStdString(),
                                           m_part.toStdString(), m_ffi->plan.asset.toStdString(),
                                           m_ffi->process));
        m_canStop = true;
    } catch (const std::exception& error) {
        run.status = fill_text("Failed");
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

QString FillController::statusText(ffi::FillStage stage) { return format_fill_status(stage); }

void FillController::pollRun() {
    if (!m_ffi->run) {
        return;
    }
    auto& run = *m_analysisRun;
    const auto update = ffi::fill_poll(**m_ffi->run);
    m_canStop = update.cancellable;
    run.status = statusText(update.stage);
    run.log = fill_log(update);
    run.directory = from_rust(update.directory);
    if (update.stage == ffi::FillStage::Validating && !m_resultValidation) {
        try {
            auto validate = [path = from_rust(update.frames.back().path)] {
                try {
                    vtk_io::validate_result_surface(to_fs_path(path), ffi::vtu_source_byte_limit());
                    return QString{};
                } catch (const std::exception& error) {
                    return QString::fromUtf8(error.what());
                }
            };
            m_resultValidation.emplace(startBackgroundTask(std::move(validate)));
        } catch (const std::exception& error) {
            m_resultValidation.emplace();
            ffi::fill_complete_validation(**m_ffi->run,
                                          QString::fromUtf8(error.what()).toStdString());
        }
    } else if (m_resultValidation && m_resultValidation->valid() &&
               m_resultValidation->wait_for(std::chrono::seconds(0)) == std::future_status::ready) {
        ffi::fill_complete_validation(**m_ffi->run, m_resultValidation->get().toStdString());
    }
    if (update.terminal && !(m_resultValidation && m_resultValidation->valid())) {
        const bool refreshBinding = update.stage == ffi::FillStage::Failed && !m_resultValidation;
        for (const auto& frame : update.frames) {
            run.frames.push_back({from_rust(frame.path), frame.time_s});
        }
        m_resultValidation.reset();
        retireRun();
        m_analysisRun = nullptr;
        run.archived = update.archived;
        if (run.archived) {
            m_localRunIds.insert(run.directory, run.id);
        }
        finishRun(run);
        if (refreshBinding && run.context == m_context) {
            requestMeshPlan();
        }
        if (run.archived && run.context == m_context) {
            emit archiveChanged();
        }
    }
    emit changed();
}

void FillController::poll() {
    // 先确认历史已读完，再获取本窗口的作业目录，以同一目录去重。
    const bool historyReady =
        m_ffi->historyRead.valid() &&
        m_ffi->historyRead.wait_for(std::chrono::seconds(0)) == std::future_status::ready;
    pollRun();
    pollMeshPlan();
    if (historyReady) {
        pollHistory();
    }
    pollGateWork();
    if (m_frameRead.valid() &&
        m_frameRead.wait_for(std::chrono::seconds(0)) == std::future_status::ready) {
        const auto loaded = m_frameRead.get();
        if (m_startedFrameRequest == m_frameRequest) {
            if (loaded.invalidFrame) {
                const auto run = std::ranges::find(m_ffi->history, m_resultId, &Run::id);
                if (run != m_ffi->history.end()) {
                    run->frames.clear();
                    run->historyError = QCoreApplication::translate(
                                            "FillHistory", "An archived frame is unreadable. %1")
                                            .arg(loaded.error);
                }
            }
            m_resultError = loaded.error;
            if (loaded.mesh || loaded.invalidFrame) {
                m_resultMesh = loaded.mesh;
                m_displayedField = loaded.field;
                m_displayedFrame = loaded.mesh ? m_frame : 0;
                const auto* run = findRun(m_resultId);
                m_displayedMeshAsset = loaded.mesh && run ? run->meshAsset : QString{};
                m_displayedMeshRevision = loaded.mesh && run ? run->meshRevision : 0;
                m_displayedMeshReusesSource = loaded.mesh && run && run->meshReusesSource;
                emit meshChanged();
            }
            if (!loaded.mesh)
                pause();
            emit changed();
        } else {
            startFrameRead();
        }
    }
    if (!m_ffi->run && !m_frameRead.valid() && !m_ffi->gateWork.valid() &&
        !m_ffi->planRead.valid() && !m_ffi->historyRead.valid()) {
        m_poll.stop();
    }
}

FillController::Run& FillController::appendRun(Run run) {
    run.id = QString::number(m_nextRunId++);
    run.startedAt = QDateTime::currentDateTime();
    run.clock.start();
    if (!m_logClock.isActive()) {
        m_logClock.start();
    }
    return m_ffi->history.emplace_back(std::move(run));
}

void FillController::finishRun(Run& run) {
    run.durationMs = run.clock.elapsed();
    run.finishedAt = QDateTime::currentDateTime();
    if (std::ranges::all_of(m_ffi->history,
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
    m_volumeMeshRun = &appendRun(std::move(run));
    emit changed();
}

void FillController::recordVolumeMeshCancelling() {
    if (m_volumeMeshRun != nullptr) {
        m_volumeMeshRun->status =
            QCoreApplication::translate("MeshTool", "Cancelling mesh generation…");
        emit logsChanged();
    }
}

void FillController::recordVolumeMeshFinish(const QString& message, const QString& asset,
                                            quint64 revision) {
    if (m_volumeMeshRun == nullptr) {
        return;
    }
    m_volumeMeshRun->status = message;
    m_volumeMeshRun->meshAsset = asset;
    m_volumeMeshRun->meshRevision = revision;
    finishRun(*m_volumeMeshRun);
    m_volumeMeshRun = nullptr;
    emit changed();
}

QVariantMap FillController::log_summary(const Run& run) {
    QVariantList results;
    if (!run.frames.isEmpty()) {
        for (const auto& field : kResultFields) {
            results.push_back(
                QVariantMap{{QStringLiteral("id"), QString::fromLatin1(field.id)},
                            {QStringLiteral("sourceText"), QString::fromLatin1(field.title)}});
        }
    }
    if (!run.candidates.isEmpty()) {
        results.push_back(
            QVariantMap{{QStringLiteral("id"), QStringLiteral("gate-candidates")},
                        {QStringLiteral("sourceText"), QStringLiteral("Gate candidates")}});
    }
    const auto historyError =
        run.archived && run.frames.isEmpty() && run.historyError.isEmpty()
            ? QCoreApplication::translate("FillHistory", "This job has no playable result.")
            : run.historyError;
    const QVariantList groups =
        results.isEmpty()
            ? QVariantList{}
            : QVariantList{QVariantMap{{QStringLiteral("sourceText"),
                                        run.candidates.isEmpty() ? QStringLiteral("Flow")
                                                                 : QStringLiteral("Gate Location")},
                                       {QStringLiteral("results"), results}}};
    return {{QStringLiteral("id"), run.id},
            {QStringLiteral("contextId"), run.context},
            {QStringLiteral("resultGroups"), groups},
            {QStringLiteral("fillHistory"), run.archived || !run.frames.isEmpty()},
            {QStringLiteral("gateHistory"), !run.candidates.isEmpty()},
            {QStringLiteral("startedAt"),
             run.startedAt.toString(QStringLiteral("yyyy-MM-dd HH:mm:ss"))},
            {QStringLiteral("status"), run.status},
            {QStringLiteral("meshRevision"), run.meshRevision},
            {QStringLiteral("meshAsset"), run.meshAsset},
            {QStringLiteral("meshReusesSource"), run.meshReusesSource},
            {QStringLiteral("meshLog"), run.volumeMesh},
            {QStringLiteral("historyError"), historyError}};
}

QVariantList FillController::meshLogRuns() const {
    QVariantList runs;
    for (const auto& run : m_ffi->history) {
        if (run.context == m_context && (run.archived || !run.meshAsset.isEmpty()))
            runs.push_back(log_summary(run));
    }
    return runs;
}

QVariantList FillController::logRuns() const {
    QVariantList runs;
    for (const auto& run : m_ffi->history) {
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
        auto row = log_summary(run);
        row.insert(QStringLiteral("categories"), std::move(categories));
        runs.push_back(std::move(row));
    }
    return runs;
}

const FillController::Run* FillController::findRun(const QString& id) const {
    const auto run = std::ranges::find_if(m_ffi->history, [this, &id](const Run& item) {
        return item.id == id && item.context == m_context;
    });
    return run == m_ffi->history.end() ? nullptr : &*run;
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
        return !m_ffi->candidates.isEmpty();
    }
    if (selected->frames.isEmpty() || result_field(field) == nullptr) {
        return false;
    }
    if (m_resultId != run) {
        resetResult();
    } else {
        pause();
    }
    m_resultId = run;
    m_field = field;
    seek(frameCount() - 1);
    return true;
}

void FillController::resetResult() {
    pause();
    ++m_frameRequest;
    m_resultId.clear();
    m_displayedField.clear();
    m_displayedFrame = 0;
    m_displayedMeshAsset.clear();
    m_displayedMeshRevision = 0;
    m_displayedMeshReusesSource = false;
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
    const auto field = result_field(m_field)->field;
    m_startedFrameRequest = m_frameRequest;
    auto read = [path, field, id = m_field] {
        try {
            auto surface =
                vtk_io::read_result_surface(to_fs_path(path), field, ffi::vtu_source_byte_limit());
            return FrameRead{to_mesh_snapshot(std::move(surface)), id, {}};
        } catch (const vtk_io::FillFieldError& error) {
            return FrameRead{nullptr, {}, QString::fromUtf8(error.what())};
        } catch (const std::exception& error) {
            return FrameRead{nullptr, {}, QString::fromUtf8(error.what()), true};
        }
    };
    try {
        m_frameRead = startBackgroundTask(std::move(read));
        m_poll.start();
    } catch (const std::exception& error) {
        m_resultError = QString::fromUtf8(error.what());
    }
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

bool FillController::hasFillResults() const {
    return std::ranges::any_of(m_ffi->history, [this](const Run& run) {
        return run.context == m_context && !run.frames.isEmpty();
    });
}

int FillController::frameCount() const {
    const auto* run = findRun(m_resultId);
    return run == nullptr ? 0 : static_cast<int>(run->frames.size());
}

int FillController::frame() const { return m_frame; }

QString FillController::displayedFrameTime() const {
    const auto* run = findRun(m_resultId);
    return run == nullptr || m_displayedFrame >= run->frames.size()
               ? QString{}
               : fill_text("%1 s").arg(run->frames[m_displayedFrame].time, 0, 'f', 3);
}

QString FillController::frameTime() const {
    const auto* run = findRun(m_resultId);
    return run == nullptr || m_frame >= run->frames.size()
               ? QString{}
               : fill_text("%1 s").arg(run->frames[m_frame].time, 0, 'f', 3);
}

void FillController::setResultColormaps(const QVariantMap& colors) {
    if (m_resultColormaps == colors ||
        !std::ranges::all_of(kResultFields, [&colors](const ResultField& field) {
            return !visualization::result_colormap(
                        colors.value(QString::fromLatin1(field.preference)).toString())
                        .empty();
        })) {
        return;
    }
    const auto previous = result_colormap_id();
    m_resultColormaps = colors;
    emit resultColormapsChanged();
    if (previous != result_colormap_id()) {
        emit meshChanged();
        emit changed();
    }
}

bool FillController::matchesDocument(const QString& project, const QString& part) const {
    return !m_context.isEmpty() && m_project == project && m_part == part;
}

QString FillController::result_colormap_id() const {
    const auto* field = result_field(m_displayedField);
    return field ? m_resultColormaps.value(QString::fromLatin1(field->preference)).toString()
                 : QString{};
}

QVariantMap FillController::resultScale() const {
    if (!m_resultMesh) {
        return {};
    }
    const auto& field = *result_field(m_displayedField);
    QVariantList colors;
    for (const auto color : visualization::result_colormap(result_colormap_id())) {
        colors.push_back(QColor::fromRgb(color));
    }
    const auto* run = findRun(m_resultId);
    return {{QStringLiteral("sourceText"), QString::fromLatin1(field.title)},
            {QStringLiteral("unit"), QString::fromUtf8(field.unit)},
            {QStringLiteral("meshRevision"), run ? run->meshRevision : 0},
            {QStringLiteral("minimum"), m_resultMesh->scalar_range[0]},
            {QStringLiteral("maximum"), m_resultMesh->scalar_range[1]},
            {QStringLiteral("colors"), colors}};
}

std::shared_ptr<const visualization::SurfaceMeshSnapshot> FillController::mesh_snapshot() const {
    return m_resultMesh;
}

} // namespace panta::bridge
