/// FillController 后台计划加载、浇口确认、求解轮询与结果回放测试。

#include "bridge_test_helpers.hpp"
#include "file_export_controller.hpp"
#include "fill_controller.hpp"
#include "import_interaction_controller.hpp"
#include "panta_export_ffi.h"
#include "project_operation_helpers.hpp"
#include "project_view_model.hpp"
#include "vtu_result_controller.hpp"
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QScopeGuard>
#include <QSignalSpy>
#include <QString>
#include <QTemporaryDir>
#include <QTimer>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QXmlStreamReader>
#include <QtCore/qcontainerfwd.h>
#include <QtEnvironmentVariables>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cstddef>
#include <functional>
#include <future>
#include <gtest/gtest.h>
#include <memory>
#include <panta/vtk_io/xml_grid_import.hpp>
#include <qtestsupport_core.h>
#include <thread>
#include <utility>
#include <vector>

using panta::bridge::ProjectViewModel;
using panta::test::finish_project_operation;
using panta::test::import_stl;
using panta::test::wait_for_active_mesh;
using panta::test::bridge::select_solid_mesh;
using panta::test::bridge::write_fixture_file;

namespace {

class BlockedFillController : public panta::bridge::FillController {
  public:
    struct WorkState {
        std::atomic_bool entered = false;
        std::atomic_bool onGuiThread = false;
        std::atomic_bool finished = false;
    };

    struct WorkGate {
        std::promise<void> release;
        std::shared_ptr<WorkState> state = std::make_shared<WorkState>();
    };

    std::vector<std::shared_ptr<WorkGate>> workItems;

  protected:
    void startBackgroundWork(std::function<void()> work) override {
        const auto gate = workItems.emplace_back(std::make_shared<WorkGate>());
        const auto ready = gate->release.get_future().share();
        const auto guiThread = std::this_thread::get_id();
        FillController::startBackgroundWork(
            [state = gate->state, ready, guiThread, work = std::move(work)] {
                const bool sameThread = std::this_thread::get_id() == guiThread;
                state->onGuiThread = sameThread;
                state->entered = true;
                if (!sameThread) {
                    // 测试提前退出时，未释放的 promise 析构也会唤醒等待者。
                    ready.wait();
                }
                work();
                state->finished = true;
            });
    }
};

QVariantMap default_fill_colormaps() {
    return {{QStringLiteral("pressure"), QStringLiteral("coolwarm")},
            {QStringLiteral("temperature"), QStringLiteral("inferno")},
            {QStringLiteral("fraction"), QStringLiteral("Blues")}};
}

QString category_text(const QVariantMap& run, const QString& id) {
    for (const auto& category : run.value(QStringLiteral("categories")).toList()) {
        const auto entry = category.toMap();
        if (entry.value(QStringLiteral("id")).toString() == id) {
            return entry.value(QStringLiteral("text")).toString();
        }
    }
    return QString{};
}

QVariantMap find_logged_run(const panta::bridge::FillController& controller, const QString& path) {
    const auto expected = QDir::fromNativeSeparators(path);
    for (const auto& entry : controller.logRuns()) {
        const auto run = entry.toMap();
        if (QDir::fromNativeSeparators(category_text(run, QStringLiteral("files"))) == expected) {
            return run;
        }
    }
    return QVariantMap{};
}

struct FillSolverEnvGuard {
    QByteArray previous;

    explicit FillSolverEnvGuard(const QString& profile)
        : previous(qgetenv("PANTA_SOLID_3D_SOLVER_PROFILE")) {
        qputenv("PANTA_SOLID_3D_SOLVER_PROFILE", profile.toUtf8());
    }

    ~FillSolverEnvGuard() {
        if (previous.isNull()) {
            qunsetenv("PANTA_SOLID_3D_SOLVER_PROFILE");
        } else {
            qputenv("PANTA_SOLID_3D_SOLVER_PROFILE", previous);
        }
    }

    FillSolverEnvGuard(const FillSolverEnvGuard&) = delete;
    FillSolverEnvGuard& operator=(const FillSolverEnvGuard&) = delete;
};

std::unique_ptr<FillSolverEnvGuard> install_fill_solver(const QTemporaryDir& dir) {
    const auto executable = QFileInfo(QCoreApplication::applicationFilePath()).fileName();
    const auto runtime = dir.filePath(QStringLiteral("solver.json"));
    if (!QFile::copy(QCoreApplication::applicationFilePath(), dir.filePath(executable)) ||
        !write_fixture_file(
            runtime, QStringLiteral(
                         R"({"version":1,"executable":"%1","summary_schema":"example.result.v1"})")
                         .arg(executable)
                         .toUtf8())) {
        return {};
    }
    return std::make_unique<FillSolverEnvGuard>(runtime);
}

void connect_fill_plan(ProjectViewModel& model, panta::bridge::FillController& fill) {
    model.setFillController(&fill);
    fill.setResultColormaps(default_fill_colormaps());
    const auto bind = [&model, &fill] {
        fill.bindPlan(model.currentPath(), model.planSettings(), model.activeDocumentId());
    };
    QObject::connect(&model, &ProjectViewModel::projectOpened, &fill,
                     &panta::bridge::FillController::beginProjectSession);
    QObject::connect(&model, &ProjectViewModel::planSettingsChanged, &fill, bind);
    QObject::connect(&model, &ProjectViewModel::activeDocumentChanged, &fill, bind);
    QObject::connect(&model, &ProjectViewModel::volumeMeshCommitted, &fill,
                     [&model, &fill](const QString& part) {
                         if (part == model.activeDocumentId())
                             fill.refreshMeshBinding();
                     });
}

struct FillWorkspaceFixture {
    QTemporaryDir dir;
    ProjectViewModel model;
    QString part;
    QString input;
    std::unique_ptr<FillSolverEnvGuard> env;

    bool init(const char* initialInputJson =
                  R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{}})") {
        if (!dir.isValid()) {
            return false;
        }
        const auto source = dir.filePath(QStringLiteral("cavity.stl"));
        if (!write_fixture_file(source, "vertex 10 0 0\nvertex 0 10 0\nvertex 0 0 10\n"
                                        "vertex 0 0 0\nvertex 0 0 10\nvertex 0 10 0\n"
                                        "vertex 0 0 0\nvertex 10 0 0\nvertex 0 0 10\n"
                                        "vertex 0 0 0\nvertex 0 10 0\nvertex 10 0 0\n")) {
            return false;
        }
        if (!finish_project_operation(model,
                                      model.createProject(QStringLiteral("Fill"), dir.path()))) {
            return false;
        }
        if (!import_stl(model, source, QStringLiteral("millimeters"), false)) {
            return false;
        }
        part = model.activeDocumentId();
        if (!wait_for_active_mesh(model, part) || !select_solid_mesh(model)) {
            return false;
        }
        model.generateVolumeMesh(0.75);
        if (!QTest::qWaitFor([this] { return !model.volumeMeshBusy(); }, 20000)) {
            return false;
        }
        env = install_fill_solver(dir);
        input = dir.filePath(QStringLiteral("fill-input.json"));
        return env && write_fixture_file(input, initialInputJson);
    }

    bool bindAndPlaceGate(panta::bridge::FillController& fill) {
        fill.setResultColormaps(default_fill_colormaps());
        fill.bindPlan(model.currentPath(), model.planSettings(), part);
        if (!QTest::qWaitFor([&fill] { return fill.hasVolumeMesh(); }, 5000)) {
            return false;
        }
        fill.openManualGate();
        fill.placeGate(0.12, 3.0, 0.0);
        return QTest::qWaitFor([&fill] { return fill.gateConfirmed(); }, 5000);
    }
};

} // namespace

TEST(ProjectViewModelExternalSyncTest, FillPlanReadKeepsGuiResponsiveAndDropsThePreviousPart) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Fill plans"), fixture.path())));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(select_solid_mesh(model));
    const auto firstPart = model.activeDocumentId();
    const auto firstPlan = model.planSettings();
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(select_solid_mesh(model));
    const auto secondPart = model.activeDocumentId();
    ASSERT_NE(firstPart, secondPart);
    const QDir root(QFileInfo(model.currentPath()).absolutePath());
    const auto saved_gate = [&root](const QString& part, double x) {
        const auto directory = QStringLiteral("runs/fill/") + part;
        return root.mkpath(directory) &&
               write_fixture_file(
                   root.filePath(directory + QStringLiteral("/gate.json")),
                   QStringLiteral(
                       R"({"center_mm":[%1,0,0],"normal":[0,0,0],"diameter_mm":4,"area_mm2":0,"generated":false,"source_digest":"synthetic","mapped_asset":null})")
                       .arg(x)
                       .toUtf8());
    };
    ASSERT_TRUE(saved_gate(firstPart, 9.0));
    ASSERT_TRUE(saved_gate(secondPart, 6.0));
    auto controller = std::make_unique<BlockedFillController>();
    auto& fill = *controller;
    fill.bindPlan(model.currentPath(), firstPlan, firstPart);
    ASSERT_EQ(fill.workItems.size(), 1U);
    QTRY_VERIFY(fill.workItems[0]->state->entered.load());
    ASSERT_FALSE(fill.workItems[0]->state->onGuiThread.load());
    EXPECT_FALSE(fill.canAnalyze());
    EXPECT_FALSE(fill.canEditGate());
    EXPECT_TRUE(fill.gateMarkers().isEmpty());

    bool switched = false;
    QTimer::singleShot(0, &fill, [&] {
        fill.bindPlan(model.currentPath(), model.planSettings(), secondPart);
        switched = true;
    });
    QTRY_VERIFY(switched);
    ASSERT_EQ(fill.workItems.size(), 1U);
    fill.workItems[0]->release.set_value();
    QTRY_COMPARE(fill.workItems.size(), 2U);
    QTRY_VERIFY(fill.workItems[1]->state->entered.load());
    EXPECT_FALSE(fill.workItems[1]->state->onGuiThread.load());
    EXPECT_TRUE(fill.gateMarkers().isEmpty());
    EXPECT_FALSE(fill.canEditGate());

    fill.workItems[1]->release.set_value();
    QTRY_VERIFY(fill.canEditGate());
    ASSERT_EQ(fill.workItems.size(), 3U);
    const auto historyRead = fill.workItems[2];
    QTRY_VERIFY(historyRead->state->entered.load());
    ASSERT_FALSE(historyRead->state->onGuiThread.load());
    ASSERT_EQ(fill.gateMarkers().size(), 1);
    EXPECT_DOUBLE_EQ(fill.gateMarkers().front().toMap().value(QStringLiteral("x")).toDouble(), 6.0);

    fill.refreshMeshBinding();
    ASSERT_EQ(fill.workItems.size(), 4U);
    QTRY_VERIFY(fill.workItems[3]->state->entered.load());
    fill.beginProjectSession();
    historyRead->release.set_value();
    fill.workItems[3]->release.set_value();
    QTRY_COMPARE(fill.workItems.size(), 5U);
    EXPECT_TRUE(fill.gateMarkers().isEmpty());
    EXPECT_FALSE(fill.canEditGate());
    const auto closingRead = fill.workItems[4];
    QTRY_VERIFY(closingRead->state->entered.load());
    controller.reset();
    EXPECT_FALSE(closingRead->state->finished.load());
    closingRead->release.set_value();
    QTRY_VERIFY(closingRead->state->finished.load());
}

TEST(ProjectViewModelExternalSyncTest,
     FillValidatesTerminalFrameAndExcludesResultsDuringGateEditing) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init(
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"invalid-frame"}})"));
    auto& model = workspace.model;
    const auto& part = workspace.part;

    panta::bridge::FillController fill;
    fill.setResultColormaps(default_fill_colormaps());
    fill.bindPlan(model.currentPath(), model.planSettings(), part);
    QTRY_VERIFY(fill.hasVolumeMesh());
    fill.openManualGate();
    ASSERT_TRUE(fill.gateEditing());
    fill.placeGate(30.0, 3.0, 0.0);
    QTRY_VERIFY(!fill.gateError().isEmpty());
    EXPECT_TRUE(fill.gateEditing());
    EXPECT_FALSE(fill.gateConfirmed());
    EXPECT_FALSE(fill.canAnalyze());
    fill.placeGate(0.12, 3.0, 0.0);
    QTRY_VERIFY(fill.gateConfirmed());
    EXPECT_FALSE(fill.gateEditing());
    const auto gatePath =
        QDir(QFileInfo(model.currentPath()).absolutePath())
            .filePath(QStringLiteral("runs/fill/") + part + QStringLiteral("/gate.json"));
    QFile savedGate(gatePath);
    ASSERT_TRUE(savedGate.open(QIODevice::ReadOnly));
    EXPECT_FALSE(savedGate.readAll().contains("diameter_mm"));

    ASSERT_TRUE(fill.analyze()) << fill.reason().toStdString();
    ASSERT_TRUE(fill.busy());
    QTRY_VERIFY(!fill.busy());
    const auto log = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("analysis"));
    };
    const auto directory = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("files"));
    };
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed"))) << log().toStdString();
    EXPECT_TRUE(log().contains(QStringLiteral("result frame"))) << log().toStdString();
    EXPECT_FALSE(fill.selectResult(QStringLiteral("1"), QStringLiteral("fill")));

    ASSERT_TRUE(write_fixture_file(
        workspace.input, R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Completed"))) << log().toStdString();
    EXPECT_FALSE(log().contains(QStringLiteral("Fill progress")));
    EXPECT_FALSE(log().contains(QStringLiteral("Run parameters")));
    const auto files = directory();
    EXPECT_FALSE(QDir(files).exists(QStringLiteral("check")));
    const auto fillRoot = QDir(QFileInfo(model.currentPath()).absolutePath())
                              .absoluteFilePath(QStringLiteral("runs/fill/") + part);
    EXPECT_EQ(QDir(files).absolutePath(),
              QDir(fillRoot).absoluteFilePath(QFileInfo(files).fileName()));
    ASSERT_TRUE(fill.selectResult(QStringLiteral("2"), QStringLiteral("fill")));
    QTRY_VERIFY(fill.showingResult());
    fill.showGeometry();
    EXPECT_FALSE(fill.showingResult());
    EXPECT_FALSE(fill.resultReady());

    // 首次读取正在后台执行时进入浇口编辑，迟到的帧也不能覆盖拾取几何。
    ASSERT_TRUE(fill.selectResult(QStringLiteral("2"), QStringLiteral("fill")));
    fill.openManualGate();
    ASSERT_TRUE(fill.gateEditing());
    EXPECT_FALSE(fill.selectResult(QStringLiteral("2"), QStringLiteral("fill")));
    fill.cancelGate();
    ASSERT_TRUE(fill.selectResult(QStringLiteral("2"), QStringLiteral("pressure")));
    QTRY_VERIFY(fill.showingResult());
    EXPECT_EQ(fill.mesh_snapshot()->scalar_range, (std::array<double, 2>{5.0, 5.0}));
}

TEST(ProjectViewModelExternalSyncTest,
     FillGateLocationCandidatesPersistAcrossContextSwitchesAndInvalidateOnRemesh) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init());
    auto& model = workspace.model;
    const auto& part = workspace.part;

    panta::bridge::FillController fill;
    ASSERT_TRUE(workspace.bindAndPlaceGate(fill));
    const auto log = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("analysis"));
    };

    auto gatePlan = model.planSettings();
    gatePlan[QStringLiteral("sequenceId")] = QStringLiteral("gate-location");
    fill.bindPlan(model.currentPath(), gatePlan, part);
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(fill.reviewingGateCandidates());
    EXPECT_TRUE(log().contains(QStringLiteral("candidates ranked by flow path length")));
    EXPECT_TRUE(log().contains(QStringLiteral(" · Elapsed ")));
    EXPECT_TRUE(log().contains(QStringLiteral("Finished ")));
    const int candidateCount = fill.gateCandidateCount();
    ASSERT_GT(candidateCount, 0);
    EXPECT_EQ(fill.selectedGateCandidate(), -1);
    EXPECT_FALSE(fill.gateEditing());
    fill.bindPlan(model.currentPath(), model.planSettings(), part);
    EXPECT_EQ(fill.gateCandidateCount(), candidateCount);
    fill.selectCachedGateCandidate(candidateCount - 1);
    QTRY_COMPARE(fill.selectedGateCandidate(), candidateCount - 1);
    EXPECT_TRUE(fill.gateMarkers().back().toMap().value(QStringLiteral("selected")).toBool());
    EXPECT_TRUE(fill.gateConfirmed());
    fill.openManualGate();
    fill.cancelGate();
    EXPECT_EQ(fill.selectedGateCandidate(), candidateCount - 1);
    fill.bindPlan(model.currentPath(), model.planSettings(), QStringLiteral("welcome"));
    EXPECT_EQ(fill.gateCandidateCount(), 0);
    fill.bindPlan(model.currentPath(), model.planSettings(), part);
    QTRY_COMPARE(fill.gateCandidateCount(), candidateCount);
    QTRY_COMPARE(fill.selectedGateCandidate(), candidateCount - 1);

    ASSERT_TRUE(select_solid_mesh(model));
    model.generateVolumeMesh(1.25);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    fill.refreshMeshBinding();
    QTRY_VERIFY(fill.hasVolumeMesh());
    EXPECT_FALSE(fill.gateConfirmed());
}

namespace {

struct ExpectedFrame {
    double size_m;
    double time_s;
    double pressure_pa;
    double fill = 0.75;
    bool point_field = false;
};

struct ArchivedFillHistory {
    QString invalidFrameRun;
    QString seriesRun;
    QString warningRun;
    QString warningSummary;
    QString invalidInputRun;
    QString stoppedRun;
    QString failedRun;
    QString unresolvedRun;
    quint64 firstRevision = 0;
    quint64 secondRevision = 0;
    QByteArray firstFrameBytes;
    QString volumeMeshAssetId;
};

// 导出和重开各自建一份归档。色图与损坏帧不走这条长夹具。
void prepare_archived_fill_history(FillWorkspaceFixture& workspace,
                                   panta::bridge::FillController& fill,
                                   ArchivedFillHistory* history) {
    auto& model = workspace.model;
    const auto& part = workspace.part;
    const auto log = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("analysis"));
    };
    const auto directory = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("files"));
    };

    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    history->invalidFrameRun = directory();

    ASSERT_TRUE(write_fixture_file(
        workspace.input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"fixed-grid-series"}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    history->seriesRun = directory();
    QFile firstFrame(QDir(history->seriesRun).filePath(QStringLiteral("run/results/final.vtu")));
    ASSERT_TRUE(firstFrame.open(QIODevice::ReadOnly));
    history->firstFrameBytes = firstFrame.readAll();
    firstFrame.close();
    history->firstRevision =
        fill.logRuns().back().toMap().value(QStringLiteral("meshRevision")).toULongLong();
    ASSERT_GT(history->firstRevision, 0U);

    ASSERT_TRUE(select_solid_mesh(model));
    model.generateVolumeMesh(1.25);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    fill.refreshMeshBinding();
    QTRY_VERIFY(fill.hasVolumeMesh());
    fill.openManualGate();
    fill.placeGate(0.12, 3.0, 0.0);
    QTRY_VERIFY(fill.gateConfirmed());

    ASSERT_TRUE(write_fixture_file(
        workspace.input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"iteration-limit","process":{"feed_temperature_K":503.15,"wall_temperature_K":323.15,"volume_flow_rate_m3_s":0.000002,"target_fill":0.75}}})"));
    ASSERT_TRUE(fill.analyze()) << fill.reason().toStdString();
    QTRY_VERIFY(!fill.busy());
    history->warningSummary = log();
    history->warningRun = directory();
    history->secondRevision =
        fill.logRuns().back().toMap().value(QStringLiteral("meshRevision")).toULongLong();

    ASSERT_TRUE(write_fixture_file(
        workspace.input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"invalid-input","process":{"feed_temperature_K":483.15,"target_fill":0.98}}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed")));
    EXPECT_TRUE(log().contains(QStringLiteral("Run parameters\nMelt 210 °C · Fill target 98%")));
    EXPECT_TRUE(log().contains(QStringLiteral("Fixture input diagnostic")));
    history->invalidInputRun = directory();
    QTRY_VERIFY(fill.canAnalyze());

    ASSERT_TRUE(write_fixture_file(
        workspace.input, R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{}})"));
    bool stoppedDuringValidation = false;
    {
        const auto stop =
            QObject::connect(&fill, &panta::bridge::FillController::changed, &fill, [&] {
                if (!stoppedDuringValidation &&
                    log().startsWith(QStringLiteral("Validating results"))) {
                    stoppedDuringValidation = true;
                    EXPECT_TRUE(fill.analyze());
                }
            });
        const auto disconnect = qScopeGuard([stop] { QObject::disconnect(stop); });
        ASSERT_TRUE(fill.analyze());
        QTRY_VERIFY(!fill.busy());
    }
    ASSERT_TRUE(stoppedDuringValidation);
    EXPECT_TRUE(log().startsWith(QStringLiteral("Stopped"))) << log().toStdString();
    history->stoppedRun = directory();
    EXPECT_TRUE(QDir(history->stoppedRun).exists(QStringLiteral("run/results/final.vtu")));

    ASSERT_TRUE(write_fixture_file(
        workspace.input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"failing-after-output"}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed"))) << log().toStdString();
    EXPECT_TRUE(log().contains(QStringLiteral("Fixture failed after writing completed outputs")));
    history->failedRun = directory();
    EXPECT_TRUE(QDir(history->failedRun).exists(QStringLiteral("run/results/final.vtu")));
    QTRY_VERIFY(fill.canAnalyze());

    const QDir legacyRun(history->seriesRun);
    const auto fillRoot = QDir(QFileInfo(model.currentPath()).absolutePath())
                              .absoluteFilePath(QStringLiteral("runs/fill/") + part);
    const QDir unresolvedRun(QDir(fillRoot).filePath(QStringLiteral("run-1-1-0")));
    ASSERT_TRUE(QDir().mkpath(unresolvedRun.filePath(QStringLiteral("run/results"))));
    const auto provenanceName = QStringLiteral("mesh-provenance.json");
    for (const auto& file : {provenanceName, QStringLiteral("run/results/run-summary.json"),
                             QStringLiteral("run/results/final.vtu")}) {
        ASSERT_TRUE(QFile::copy(legacyRun.filePath(file), unresolvedRun.filePath(file)))
            << file.toStdString();
    }
    QFile provenanceFile(legacyRun.filePath(provenanceName));
    ASSERT_TRUE(provenanceFile.open(QIODevice::ReadOnly));
    auto provenance = QJsonDocument::fromJson(provenanceFile.readAll()).object();
    provenanceFile.close();
    ASSERT_TRUE(provenance.take(QStringLiteral("requires_terminal_state")).toBool());
    history->volumeMeshAssetId = provenance.value(QStringLiteral("asset_id")).toString();
    ASSERT_FALSE(history->volumeMeshAssetId.isEmpty());
    ASSERT_TRUE(write_fixture_file(provenanceFile.fileName(), QJsonDocument(provenance).toJson()));
    ASSERT_TRUE(QFile::remove(legacyRun.filePath(QStringLiteral("job-state.json"))));
    history->unresolvedRun = unresolvedRun.path();
}

// QTRY 失败只从辅助函数返回。throw-on-fail 让这次失败以异常离开测试。
void prepare_archived_fill_history_or_abort(FillWorkspaceFixture& workspace,
                                            panta::bridge::FillController& fill,
                                            ArchivedFillHistory* history) {
    const QTest::ThrowOnFailEnabler throwOnQtFailure;
    prepare_archived_fill_history(workspace, fill, history);
}

} // namespace

TEST(ProjectViewModelExternalSyncTest, FillExportsArchivedFramesAcrossMeshRevisions) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init(
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"invalid-frame"}})"));
    auto& model = workspace.model;
    const auto& part = workspace.part;
    panta::bridge::FillController fill;
    ASSERT_TRUE(workspace.bindAndPlaceGate(fill));
    ArchivedFillHistory history;
    prepare_archived_fill_history_or_abort(workspace, fill, &history);
    if (HasFatalFailure()) {
        return;
    }

    const auto& summary = history.warningSummary;
    EXPECT_TRUE(summary.startsWith(QStringLiteral("Completed with warnings")))
        << summary.toStdString();
    EXPECT_TRUE(summary.contains(QStringLiteral("Started ")));
    EXPECT_TRUE(summary.contains(QStringLiteral("Finished ")));
    EXPECT_TRUE(summary.contains(QStringLiteral(
        "Run parameters\nMelt 230 °C · Mold 50 °C · Flow 2 cm³/s · Fill target 75%")));
    EXPECT_TRUE(summary.contains(QStringLiteral("Fill progress · 100.0% of the 75% target")));
    EXPECT_EQ(summary.count(QStringLiteral("1.500 s · 75.0%")), 1);
    EXPECT_FALSE(summary.contains(QStringLiteral("0.100 s")));
    EXPECT_TRUE(summary.contains(QStringLiteral("0.200 s · 75.0%\n0.300 s · 75.0%\n"
                                                "0.400 s · 75.0%\n0.500 s · 75.0%")));
    EXPECT_TRUE(summary.contains(
        QStringLiteral("Some accepted steps reached the solver iteration limit.")));
    EXPECT_TRUE(summary.contains(QStringLiteral("Solver diagnostics\nFixture solver diagnostic")));
    EXPECT_GT(history.secondRevision, history.firstRevision);
    EXPECT_NE(history.warningRun, history.seriesRun);
    QFile firstFrame(QDir(history.seriesRun).filePath(QStringLiteral("run/results/final.vtu")));
    ASSERT_TRUE(firstFrame.open(QIODevice::ReadOnly));
    EXPECT_EQ(firstFrame.readAll(), history.firstFrameBytes);
    firstFrame.close();

    const auto verify_exported_frame = [](const QString& output, ExpectedFrame expected) {
        QFile exportFile(output);
        ASSERT_TRUE(exportFile.open(QIODevice::ReadOnly));
        const auto data = panta::vtk_io::read_vtu(exportFile.readAll().toStdString(),
                                                  panta::ffi::vtu_source_byte_limit());
        ASSERT_EQ(data.points.size(), 4U);
        EXPECT_EQ(data.points[1][0], expected.size_m);
        ASSERT_EQ(data.cells.size(), 1U);
        EXPECT_TRUE(data.cells.front().tetrahedron);
        EXPECT_EQ(data.millimetres_per_unit, 1000.0);
        EXPECT_EQ(data.time, expected.time_s);
        const auto verify_field = [&](const char* name, bool point, const char* unit,
                                      const std::vector<double>& values) {
            const auto field =
                std::ranges::find(data.fields, name, &panta::vtk_io::GridScalar::name);
            ASSERT_NE(field, data.fields.end()) << name;
            EXPECT_EQ(field->units, unit);
            EXPECT_EQ(field->point_data, point);
            EXPECT_EQ(field->values, values);
        };
        EXPECT_EQ(data.fields.size(), expected.point_field ? 4U : 3U);
        verify_field("fill_fraction", false, "1", {expected.fill});
        verify_field("pressure_gauge_Pa", false, "Pa", {expected.pressure_pa});
        verify_field("temperature_K", false, "K", {323.15});
        if (expected.point_field) {
            verify_field("surface_marker", true, "", {1.0, 2.0, 3.0, 4.0});
        }
    };
    const auto export_history = [&](const QString& run, std::size_t index, const QString& output) {
        const auto cancellation = panta::ffi::export_cancellation_new();
        panta::bridge::run_file_export(model.currentPath(),
                                       {panta::ffi::ExportKind::FillFrame, part.toStdString(),
                                        QFileInfo(run).fileName().toStdString(), index},
                                       output, false, *cancellation);
    };
    const auto oldVtu = workspace.dir.filePath(QStringLiteral("old.vtu"));
    export_history(history.seriesRun, 2, oldVtu);
    verify_exported_frame(oldVtu, {0.01, 1.5, 5e6, 0.75, true});
    const auto newVtu = workspace.dir.filePath(QStringLiteral("new.vtu"));
    export_history(history.warningRun, 1, newVtu);
    verify_exported_frame(newVtu, {0.02, 0.75, 2e6});

    QDir exports(workspace.dir.path());
    ASSERT_TRUE(exports.mkdir(QStringLiteral("pvd")));
    export_history(history.seriesRun, 0, exports.filePath(QStringLiteral("pvd/history.pvd")));
    ASSERT_TRUE(exports.rename(QStringLiteral("pvd"), QStringLiteral("moved exports")));
    const QDir moved(exports.filePath(QStringLiteral("moved exports")));
    QFile indexFile(moved.filePath(QStringLiteral("history.pvd")));
    ASSERT_TRUE(indexFile.open(QIODevice::ReadOnly));
    QXmlStreamReader index(&indexFile);
    const std::array expectedFrames{ExpectedFrame{0.01, 0.0, 5e6, 0.0, true},
                                    ExpectedFrame{0.01, 0.75, 2e6, 0.25, true},
                                    ExpectedFrame{0.01, 1.5, 5e6, 0.75, true}};
    std::size_t frame = 0;
    while (!index.atEnd()) {
        index.readNext();
        if (!index.isStartElement() || index.name() != QStringLiteral("DataSet")) {
            continue;
        }
        ASSERT_LT(frame, expectedFrames.size());
        bool validTime = false;
        const double time =
            index.attributes().value(QStringLiteral("timestep")).toDouble(&validTime);
        ASSERT_TRUE(validTime);
        EXPECT_EQ(time, expectedFrames[frame].time_s);
        const auto relative = index.attributes().value(QStringLiteral("file")).toString();
        ASSERT_TRUE(QDir::isRelativePath(relative));
        verify_exported_frame(moved.filePath(relative), expectedFrames[frame++]);
    }
    EXPECT_FALSE(index.hasError()) << index.errorString().toStdString();
    EXPECT_EQ(frame, expectedFrames.size());
}

TEST(ProjectViewModelExternalSyncTest, FillResultColormapFollowsTheSelectedField) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init(
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"iteration-limit","process":{"feed_temperature_K":503.15,"wall_temperature_K":323.15,"volume_flow_rate_m3_s":0.000002,"target_fill":0.75}}})"));
    panta::bridge::FillController fill;
    ASSERT_TRUE(workspace.bindAndPlaceGate(fill));
    ASSERT_TRUE(fill.analyze()) << fill.reason().toStdString();
    QTRY_VERIFY(!fill.busy());
    const auto runId = fill.logRuns().back().toMap().value(QStringLiteral("id")).toString();
    ASSERT_FALSE(runId.isEmpty());
    ASSERT_TRUE(fill.selectResult(runId, QStringLiteral("pressure")));
    QTRY_VERIFY(fill.showingResult());
    fill.seek(0);
    EXPECT_EQ(fill.frameTime(), QStringLiteral("0.000 s"));
    QTRY_COMPARE(fill.mesh_snapshot()->scalar_range[0], 5.0);
    fill.seek(1);
    EXPECT_EQ(fill.frameTime(), QStringLiteral("0.750 s"));
    QTRY_COMPARE(fill.mesh_snapshot()->scalar_range[0], 2.0);
    EXPECT_EQ(fill.resultScale().value(QStringLiteral("unit")).toString(), QStringLiteral("MPa"));

    const auto currentMesh = fill.mesh_snapshot();
    auto selectedColormaps = default_fill_colormaps();
    QSignalSpy meshChanged(&fill, &panta::bridge::FillController::meshChanged);
    fill.setResultColormaps(selectedColormaps);
    selectedColormaps[QStringLiteral("fraction")] = QStringLiteral("cividis");
    fill.setResultColormaps(selectedColormaps);
    EXPECT_EQ(meshChanged.count(), 0);
    selectedColormaps[QStringLiteral("pressure")] = QStringLiteral("viridis");
    fill.setResultColormaps(selectedColormaps);
    EXPECT_EQ(meshChanged.count(), 1);
    const auto firstColor = [&fill] {
        return fill.resultScale()
            .value(QStringLiteral("colors"))
            .toList()
            .value(0)
            .value<QColor>()
            .name();
    };
    EXPECT_EQ(firstColor(), QStringLiteral("#440154"));
    EXPECT_EQ(fill.mesh_snapshot(), currentMesh);
    EXPECT_EQ(fill.frameTime(), QStringLiteral("0.750 s"));
    auto invalidColormaps = selectedColormaps;
    invalidColormaps[QStringLiteral("pressure")] = QStringLiteral("unknown");
    fill.setResultColormaps(invalidColormaps);
    EXPECT_EQ(fill.resultColormaps(), selectedColormaps);
    EXPECT_EQ(firstColor(), QStringLiteral("#440154"));
    ASSERT_TRUE(fill.selectResult(runId, QStringLiteral("temperature")));
    selectedColormaps[QStringLiteral("temperature")] = QStringLiteral("hot");
    fill.setResultColormaps(selectedColormaps);
    EXPECT_EQ(firstColor(), QStringLiteral("#440154"));
    EXPECT_EQ(fill.resultScale().value(QStringLiteral("unit")).toString(), QStringLiteral("MPa"));
    QTRY_COMPARE(fill.mesh_snapshot()->scalar_range[0], 50.0);
    EXPECT_EQ(firstColor(), QStringLiteral("#0a0000"));
    EXPECT_EQ(fill.resultScale().value(QStringLiteral("unit")).toString(), QStringLiteral("°C"));
    fill.showGeometry();
    EXPECT_TRUE(fill.resultScale().isEmpty());
}

TEST(ProjectViewModelExternalSyncTest, FillCorruptMiddleFrameMarksOnlyThatRunUnreadable) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init(
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"fixed-grid-series"}})"));
    panta::bridge::FillController fill;
    ASSERT_TRUE(workspace.bindAndPlaceGate(fill));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    const auto seriesRun = category_text(fill.logRuns().back().toMap(), QStringLiteral("files"));
    const auto seriesId = fill.logRuns().back().toMap().value(QStringLiteral("id")).toString();

    ASSERT_TRUE(write_fixture_file(
        workspace.input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"iteration-limit","process":{"feed_temperature_K":503.15,"wall_temperature_K":323.15,"volume_flow_rate_m3_s":0.000002,"target_fill":0.75}}})"));
    ASSERT_TRUE(fill.analyze()) << fill.reason().toStdString();
    QTRY_VERIFY(!fill.busy());
    const auto warningRun = category_text(fill.logRuns().back().toMap(), QStringLiteral("files"));
    const auto warningId = fill.logRuns().back().toMap().value(QStringLiteral("id")).toString();
    ASSERT_NE(warningRun, seriesRun);

    const auto middlePath = QDir(warningRun).filePath(QStringLiteral("run/results/middle.vtu"));
    ASSERT_TRUE(write_fixture_file(middlePath, "invalid VTU"));
    ASSERT_TRUE(fill.selectResult(warningId, QStringLiteral("fill")));
    QTRY_VERIFY(fill.showingResult());
    fill.seek(1);
    QTRY_VERIFY(!fill.resultReady());
    EXPECT_FALSE(fill.showingResult());
    EXPECT_TRUE(find_logged_run(fill, warningRun)
                    .value(QStringLiteral("historyError"))
                    .toString()
                    .contains(QStringLiteral("frame is unreadable")));
    EXPECT_FALSE(fill.selectResult(warningId, QStringLiteral("fill")));
    ASSERT_TRUE(fill.selectResult(seriesId, QStringLiteral("fill")));
    QTRY_VERIFY(fill.showingResult());
}

TEST(ProjectViewModelExternalSyncTest, FillKeepsImportedAndRemeshedResultsAfterMovingProject) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto env = install_fill_solver(fixture);
    ASSERT_TRUE(env);
    const auto source = fixture.filePath(QStringLiteral("cavity.vtu"));
    ASSERT_TRUE(write_fixture_file(source, R"xml(
<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">
<UnstructuredGrid><Piece NumberOfPoints="4" NumberOfCells="1">
<CellData><DataArray type="Float64" Name="pressure" format="ascii">125
<InformationKey name="UNITS_LABEL" location="vtkDataArray">Pa</InformationKey></DataArray></CellData>
<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">0 0 0 10 0 0 0 10 0 0 0 10</DataArray></Points>
<Cells>
<DataArray type="Int32" Name="connectivity" format="ascii">0 1 2 3</DataArray>
<DataArray type="Int32" Name="offsets" format="ascii">4</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">10</DataArray>
</Cells></Piece></UnstructuredGrid></VTKFile>)xml"));

    const auto part = QStringLiteral("import-1");
    const auto assetKey = QStringLiteral("asset");
    const auto revisionKey = QStringLiteral("revision");
    const auto meshKey = QStringLiteral("meshKey");
    struct FillRevision {
        double pressurePa;
        double time;
        QVariantMap mesh;
        QString archive;
        std::size_t surfaceFaces = 0;
    };
    FillRevision original{3000000.0, 0.5, {}, {}};
    FillRevision remeshed{8000000.0, 1.5, {}, {}};
    const auto configureInput = [&fixture](const FillRevision& revision) {
        const QJsonObject profile{
            {QStringLiteral("version"), 1},
            {QStringLiteral("mesh_schema"), QStringLiteral("example.mesh.v1")},
            {QStringLiteral("case_template"),
             QJsonObject{{QStringLiteral("mode"), QStringLiteral("echo-input-grid")},
                         {QStringLiteral("pressure_pa"), revision.pressurePa},
                         {QStringLiteral("final_time_s"), revision.time}}}};
        return write_fixture_file(fixture.filePath(QStringLiteral("fill-input.json")),
                                  QJsonDocument(profile).toJson());
    };
    ASSERT_TRUE(configureInput(original));
    QString manifestPath;
    {
        ProjectViewModel model;
        panta::bridge::FillController fill;
        connect_fill_plan(model, fill);
        ASSERT_TRUE(finish_project_operation(
            model, model.createProject(QStringLiteral("Imported Tet4 Fill"), fixture.path())));
        auto* interaction = model.importInteraction();
        ASSERT_TRUE(interaction->open());
        QTRY_VERIFY(interaction->canEdit());
        ASSERT_TRUE(interaction->previewFile(source));
        QTRY_VERIFY(model.importPreviewReady());
        interaction->setCoordinateScale(1.0);
        ASSERT_TRUE(interaction->submit());
        ASSERT_TRUE(wait_for_active_mesh(model, part));
        ASSERT_TRUE(select_solid_mesh(model));

        const auto analysisMesh = [&part](const ProjectViewModel& session) {
            for (const auto& row : session.volumeMeshCatalog().value(part).toList()) {
                const auto mesh = row.toMap();
                if (mesh.value(QStringLiteral("analysis")).toBool())
                    return mesh;
            }
            return QVariantMap{};
        };
        QTRY_VERIFY(analysisMesh(model).value(QStringLiteral("reusesSource")).toBool());
        original.mesh = analysisMesh(model);
        const auto originalAsset = original.mesh.value(assetKey).toString();
        model.previewVolumeMesh(part, originalAsset);
        QTRY_COMPARE(model.previewedVolumeMesh(), originalAsset);
        ASSERT_TRUE(model.mesh_snapshot() && model.mesh_snapshot()->geometry);
        original.surfaceFaces = model.mesh_snapshot()->geometry->triangles.size();
        ASSERT_EQ(original.surfaceFaces, 4U);
        const auto prepareGate = [](panta::bridge::FillController& controller) {
            ASSERT_TRUE(QTest::qWaitFor(
                [&] { return controller.hasVolumeMesh() && controller.canEditGate(); }));
            controller.openManualGate();
            controller.placeGate(0.12, 3.0, 0.0);
            ASSERT_TRUE(QTest::qWaitFor([&] { return controller.gateConfirmed(); }))
                << controller.gateError().toStdString();
        };
        const auto run = [&](panta::bridge::FillController& controller, FillRevision& revision) {
            ASSERT_TRUE(controller.analyze()) << controller.reason().toStdString();
            ASSERT_TRUE(QTest::qWaitFor([&] { return !controller.busy(); }));
            ASSERT_FALSE(controller.logRuns().isEmpty());
            const auto log = controller.logRuns().back().toMap();
            const auto outcome = category_text(log, QStringLiteral("analysis"));
            ASSERT_TRUE(outcome.startsWith(QStringLiteral("Completed"))) << outcome.toStdString();
            const QFileInfo files(category_text(log, QStringLiteral("files")));
            revision.archive = files.fileName();
            QFile provenance(
                QDir(files.filePath()).filePath(QStringLiteral("mesh-provenance.json")));
            ASSERT_TRUE(provenance.open(QIODevice::ReadOnly));
            const auto recorded = QJsonDocument::fromJson(provenance.readAll()).object();
            EXPECT_EQ(recorded.value(QStringLiteral("asset_id")).toString(),
                      revision.mesh.value(assetKey).toString());
            EXPECT_EQ(recorded.value(QStringLiteral("mesh_revision")).toInteger(),
                      revision.mesh.value(revisionKey).toLongLong());
        };
        ASSERT_NO_FATAL_FAILURE(prepareGate(fill));

        ProjectViewModel peer;
        panta::bridge::FillController peerFill;
        connect_fill_plan(peer, peerFill);
        ASSERT_TRUE(finish_project_operation(peer, peer.openProject(model.currentPath())));
        peer.openImportRecord(part);
        ASSERT_TRUE(wait_for_active_mesh(peer, part));
        QTRY_VERIFY(peerFill.gateConfirmed());
        QTRY_COMPARE(analysisMesh(peer).value(assetKey).toString(), originalAsset);

        QSignalSpy generated(&model, &ProjectViewModel::volumeMeshGenerationStarted);
        model.generateVolumeMesh(1.5);
        QTRY_COMPARE(generated.count(), 1);
        QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
        const auto asset = model.previewedVolumeMesh();
        ASSERT_FALSE(asset.isEmpty()) << model.volumeMeshStatus().toStdString();
        ASSERT_NE(asset, originalAsset);
        ASSERT_TRUE(model.mesh_snapshot() && model.mesh_snapshot()->geometry);
        remeshed.surfaceFaces = model.mesh_snapshot()->geometry->triangles.size();
        ASSERT_GT(remeshed.surfaceFaces, original.surfaceFaces);

        QSignalSpy peerStarts(&peer, &ProjectViewModel::volumeMeshGenerationStarted);
        peer.generateVolumeMesh(1.5);
        QTRY_VERIFY(
            !peer.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
        peer.showMatchingVolumeMesh();
        QTRY_COMPARE(peer.previewedVolumeMesh(), asset);
        QTRY_COMPARE(peer.volumeMeshCatalog().value(part).toList().size(), 2);
        EXPECT_EQ(analysisMesh(peer).value(assetKey).toString(), originalAsset);
        EXPECT_EQ(peerStarts.count(), 0);
        ASSERT_TRUE(peerFill.gateConfirmed());
        ASSERT_NO_FATAL_FAILURE(run(peerFill, original));

        model.bindPreviewedVolumeMesh();
        QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
        QTRY_COMPARE(analysisMesh(model).value(assetKey).toString(), asset);
        remeshed.mesh = analysisMesh(model);
        EXPECT_GT(remeshed.mesh.value(revisionKey).toULongLong(),
                  original.mesh.value(revisionKey).toULongLong());
        QTRY_VERIFY(!fill.gateConfirmed());
        ASSERT_TRUE(configureInput(remeshed));
        ASSERT_NO_FATAL_FAILURE(prepareGate(fill));
        ASSERT_NO_FATAL_FAILURE(run(fill, remeshed));
        manifestPath = model.currentPath();
    }

    ASSERT_TRUE(QFile::remove(source));
    const QFileInfo oldManifest(manifestPath);
    const QDir moved(fixture.filePath(QStringLiteral("Relocated Fill")));
    ASSERT_TRUE(QDir().rename(oldManifest.absolutePath(), moved.absolutePath()));
    const auto movedManifest = moved.filePath(oldManifest.fileName());
    ASSERT_TRUE(qputenv("PANTA_SOLID_3D_SOLVER_PROFILE",
                        fixture.filePath(QStringLiteral("missing-solver.json")).toUtf8()));
    ProjectViewModel reopened;
    panta::bridge::FillController archived;
    connect_fill_plan(reopened, archived);
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(movedManifest)));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    QTRY_COMPARE(archived.logRuns().size(), 2);
    QTRY_COMPARE(reopened.volumeMeshCatalog().value(part).toList().size(), 2);
    ASSERT_EQ(reopened.meshLogGroups().size(), 2);
    const auto checkResult = [&](const FillRevision& expected, bool imported) {
        const auto key = expected.mesh.value(meshKey).toString();
        const auto groups = reopened.meshLogGroups();
        const auto group = std::ranges::find_if(groups, [&](const auto& entry) {
            return entry.toMap().value(assetKey).toString() == key &&
                   entry.toMap().value(QStringLiteral("imported")).toBool() == imported;
        });
        ASSERT_NE(group, groups.end());
        const auto runs = group->toMap().value(QStringLiteral("runs")).toList();
        ASSERT_EQ(runs.size(), 1);
        const auto run = runs.front().toMap();
        const auto archive =
            QDir(QFileInfo(movedManifest).absolutePath())
                .filePath(QStringLiteral("runs/fill/") + part + u'/' + expected.archive);
        const auto archivedRun = find_logged_run(archived, archive);
        ASSERT_FALSE(archivedRun.isEmpty());
        EXPECT_EQ(run.value(QStringLiteral("id")), archivedRun.value(QStringLiteral("id")));
        EXPECT_EQ(run.value(QStringLiteral("meshAsset")), expected.mesh.value(assetKey));
        const auto revision = expected.mesh.value(revisionKey).toULongLong();
        EXPECT_EQ(run.value(QStringLiteral("meshRevision")).toULongLong(), revision);
        ASSERT_TRUE(reopened.selectFillResult(run.value(QStringLiteral("id")).toString(),
                                              QStringLiteral("pressure")));
        ASSERT_TRUE(QTest::qWaitFor(
            [&] { return archived.showingResult() && reopened.viewportLogMeshKey() == key; }));
        const auto snapshot = reopened.mesh_snapshot();
        ASSERT_TRUE(snapshot && snapshot->geometry);
        EXPECT_EQ(snapshot->geometry->triangles.size(), expected.surfaceFaces);
        const auto pressureMPa = expected.pressurePa / 1000000.0;
        EXPECT_EQ(snapshot->scalar_range, (std::array<double, 2>{pressureMPa, pressureMPa}));
        EXPECT_EQ(reopened.resultFrameCount(), 1);
        EXPECT_EQ(reopened.resultFrame(), 0);
        EXPECT_EQ(reopened.resultFrameTime(), QStringLiteral("%1 s").arg(expected.time, 0, 'f', 3));
        const auto scale = reopened.viewportResultScale();
        EXPECT_EQ(scale.value(QStringLiteral("meshRevision")).toULongLong(), revision);
        EXPECT_EQ(scale.value(QStringLiteral("unit")).toString(), QStringLiteral("MPa"));
        EXPECT_DOUBLE_EQ(scale.value(QStringLiteral("minimum")).toDouble(), pressureMPa);
        EXPECT_DOUBLE_EQ(scale.value(QStringLiteral("maximum")).toDouble(), pressureMPa);
        EXPECT_FALSE(scale.value(QStringLiteral("colors")).toList().isEmpty());
    };
    ASSERT_NO_FATAL_FAILURE(checkResult(original, true));
    ASSERT_NO_FATAL_FAILURE(checkResult(remeshed, false));

    ASSERT_EQ(reopened.vtuResult()->fields().size(), 1);
    reopened.selectImportedResult(0);
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 0);
    EXPECT_EQ(reopened.viewportAssetKey(), QStringLiteral("source-mesh"));
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, std::vector<double>(4, 125.0));

    const auto output = fixture.filePath(QStringLiteral("old-fill.vtu"));
    const auto cancellation = panta::ffi::export_cancellation_new();
    panta::bridge::run_file_export(
        reopened.currentPath(),
        {panta::ffi::ExportKind::FillFrame, part.toStdString(), original.archive.toStdString(), 0},
        output, false, *cancellation);
    QFile exported(output);
    ASSERT_TRUE(exported.open(QIODevice::ReadOnly));
    const auto grid = panta::vtk_io::read_vtu(exported.readAll().toStdString(),
                                              panta::ffi::vtu_source_byte_limit());
    ASSERT_EQ(grid.points.size(), 4U);
    ASSERT_EQ(grid.cells.size(), 1U);
    EXPECT_TRUE(grid.cells.front().tetrahedron);
    EXPECT_DOUBLE_EQ(grid.points[1][0], 0.01);
    EXPECT_EQ(grid.millimetres_per_unit, 1000.0);
    EXPECT_EQ(grid.time, original.time);
    const auto pressure =
        std::ranges::find(grid.fields, "pressure_gauge_Pa", &panta::vtk_io::GridScalar::name);
    ASSERT_NE(pressure, grid.fields.end());
    EXPECT_EQ(pressure->units, "Pa");
    EXPECT_EQ(pressure->values, std::vector<double>{original.pressurePa});
}

TEST(ProjectViewModelExternalSyncTest, FillRestoresArchivedHistoryAfterReopen) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init(
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"invalid-frame"}})"));
    auto& model = workspace.model;
    const auto& part = workspace.part;
    panta::bridge::FillController fill;
    ASSERT_TRUE(workspace.bindAndPlaceGate(fill));
    ArchivedFillHistory history;
    prepare_archived_fill_history_or_abort(workspace, fill, &history);
    if (HasFatalFailure()) {
        return;
    }

    ASSERT_TRUE(qputenv("PANTA_SOLID_3D_SOLVER_PROFILE",
                        workspace.dir.filePath(QStringLiteral("missing-solver.json")).toUtf8()));
    ProjectViewModel reopened;
    panta::bridge::FillController restored;
    connect_fill_plan(reopened, restored);
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    QTRY_VERIFY(restored.canEditGate());
    QTRY_COMPARE(restored.logRuns().size(), 7);
    const auto run_at = [&](const QString& path) { return find_logged_run(restored, path); };
    const auto unresolved = run_at(history.unresolvedRun);
    ASSERT_FALSE(unresolved.isEmpty()) << history.unresolvedRun.toStdString();
    EXPECT_FALSE(unresolved.value(QStringLiteral("historyError")).toString().isEmpty());
    EXPECT_TRUE(unresolved.value(QStringLiteral("resultGroups")).toList().isEmpty());
    for (const auto& [path, status] :
         {std::pair{history.stoppedRun, QStringLiteral("Stopped")},
          std::pair{history.failedRun, QStringLiteral("Failed")},
          std::pair{history.invalidFrameRun, QStringLiteral("Failed")},
          std::pair{history.invalidInputRun, QStringLiteral("Failed")}}) {
        const auto run = run_at(path);
        ASSERT_FALSE(run.isEmpty()) << path.toStdString();
        const auto restoredLog = category_text(run, QStringLiteral("analysis"));
        EXPECT_TRUE(restoredLog.startsWith(status)) << restoredLog.toStdString();
        EXPECT_TRUE(run.value(QStringLiteral("resultGroups")).toList().isEmpty());
        const auto id = run.value(QStringLiteral("id")).toString();
        EXPECT_FALSE(restored.selectResult(id, QStringLiteral("fill")));
    }
    const auto restoredRun = run_at(history.warningRun);
    const auto restoredLog = category_text(restoredRun, QStringLiteral("analysis"));
    EXPECT_TRUE(restoredLog.startsWith(QStringLiteral("Completed with warnings")));
    EXPECT_TRUE(restoredLog.contains(QStringLiteral("Flow 2 cm³/s")));
    EXPECT_TRUE(restoredLog.contains(QStringLiteral("Fixture solver diagnostic")));
    EXPECT_FALSE(restored.canAnalyze());
    EXPECT_TRUE(restored.hasFillResults());
    EXPECT_TRUE(restored.resultScale().isEmpty());
    const auto restoredLegacyRun = run_at(history.seriesRun);
    EXPECT_TRUE(category_text(restoredLegacyRun, QStringLiteral("analysis"))
                    .startsWith(QStringLiteral("Completed")));
    const auto mesh_for_run = [&](const QVariantMap& run) {
        const auto id = run.value(QStringLiteral("id"));
        const auto& groups = reopened.meshLogGroups();
        for (const auto& entry : groups) {
            const auto group = entry.toMap();
            const auto runs = group.value(QStringLiteral("runs")).toList();
            if (std::ranges::any_of(runs, [&](const QVariant& candidate) {
                    return candidate.toMap().value(QStringLiteral("id")) == id;
                }))
                return group.value(QStringLiteral("asset")).toString();
        }
        return QString{};
    };
    const auto firstMeshGroup =
        QStringLiteral("%1:%2")
            .arg(restoredLegacyRun.value(QStringLiteral("meshAsset")).toString())
            .arg(history.firstRevision);
    const auto secondMeshGroup = QStringLiteral("%1:%2")
                                     .arg(restoredRun.value(QStringLiteral("meshAsset")).toString())
                                     .arg(history.secondRevision);
    EXPECT_NE(firstMeshGroup, secondMeshGroup);
    QTRY_COMPARE(mesh_for_run(restoredLegacyRun), firstMeshGroup);
    QTRY_COMPARE(mesh_for_run(restoredRun), secondMeshGroup);
    ASSERT_TRUE(reopened.selectFillResult(restoredLegacyRun.value(QStringLiteral("id")).toString(),
                                          QStringLiteral("fill")));
    EXPECT_EQ(reopened.resultFrameCount(), 0);
    QTRY_COMPARE(reopened.resultFrameCount(), 3);
    ASSERT_TRUE(restored.showingResult());
    EXPECT_EQ(reopened.viewportAssetKey(), QStringLiteral("mesh:") + firstMeshGroup);
    EXPECT_EQ(reopened.mesh_snapshot(), restored.mesh_snapshot());
    EXPECT_EQ(reopened.viewportResultScale(), restored.resultScale());
    EXPECT_EQ(restored.frameCount(), 3);
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("meshRevision")).toULongLong(),
              history.firstRevision);

    const auto catalog_has_revision = [&] {
        return std::ranges::any_of(
            reopened.volumeMeshCatalog().value(part).toList(), [&](const QVariant& entry) {
                return entry.toMap().value(QStringLiteral("meshKey")).toString() == firstMeshGroup;
            });
    };
    QTRY_VERIFY(catalog_has_revision());
    reopened.setViewportLayerMeshVisible(-1, false);
    const auto layers = reopened.viewportLayers();
    ASSERT_FALSE(layers.isEmpty());
    EXPECT_FALSE(layers.back().toMap().value(QStringLiteral("meshVisible")).toBool());
    QSignalSpy layerChanges(&reopened, &ProjectViewModel::viewportLayersChanged);
    QSignalSpy renderedFrames(&reopened, &ProjectViewModel::meshChanged);
    QSignalSpy resultChanges(&reopened, &ProjectViewModel::viewportResultChanged);
    reopened.seekResult(1);
    resultChanges.clear(); // Ignore the seek request and count publication of the loaded frame.
    QTRY_COMPARE(reopened.resultFrame(), 1);
    EXPECT_EQ(reopened.resultFrameTime(), QStringLiteral("0.750 s"));
    EXPECT_EQ(reopened.viewportLayers(), layers);
    EXPECT_EQ(reopened.viewportLogMeshKey(), firstMeshGroup);
    EXPECT_EQ(renderedFrames.count(), 1);
    EXPECT_EQ(resultChanges.count(), 1);
    EXPECT_EQ(layerChanges.count(), 0);

    const auto restoredId = restoredRun.value(QStringLiteral("id")).toString();
    ASSERT_TRUE(restored.selectResult(restoredLegacyRun.value(QStringLiteral("id")).toString(),
                                      QStringLiteral("pressure")));
    ASSERT_TRUE(restored.selectResult(restoredId, QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());
    EXPECT_EQ(reopened.viewportAssetKey(), QStringLiteral("mesh:") + secondMeshGroup);
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("meshRevision")).toULongLong(),
              history.secondRevision);
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("unit")).toString(), QStringLiteral("%"));
    EXPECT_EQ(restored.frameCount(), 3);
    restored.seek(0);
    EXPECT_EQ(restored.frameTime(), QStringLiteral("0.000 s"));
    ASSERT_TRUE(restored.selectResult(restoredId, QStringLiteral("pressure")));
    QTRY_COMPARE(restored.mesh_snapshot()->scalar_range[0], 5.0);
    restored.seek(1);
    EXPECT_EQ(restored.frameTime(), QStringLiteral("0.750 s"));
    QTRY_COMPARE(restored.mesh_snapshot()->scalar_range[0], 2.0);
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("unit")).toString(),
              QStringLiteral("MPa"));

    ASSERT_TRUE(
        write_fixture_file(QDir(history.unresolvedRun).filePath(QStringLiteral("job-state.json")),
                           R"({"stage":"completed","detail":"","finished_ms":1000})"));
    ASSERT_TRUE(
        QFile::remove(QDir(history.seriesRun).filePath(QStringLiteral("run/results/final.vtu"))));
    restored.recordVolumeMeshStart(reopened.currentPath(), part, 1.0);
    const auto liveId = restored.logRuns().back().toMap().value(QStringLiteral("id"));
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    QTRY_VERIFY(restored.canEditGate());
    QTRY_COMPARE(restored.logRuns().size(), 8);
    EXPECT_FALSE(run_at(history.unresolvedRun).isEmpty());
    EXPECT_FALSE(
        run_at(history.seriesRun).value(QStringLiteral("historyError")).toString().isEmpty());
    EXPECT_TRUE(run_at(history.seriesRun).value(QStringLiteral("resultGroups")).toList().isEmpty());
    EXPECT_EQ(run_at(history.warningRun).value(QStringLiteral("id")), restoredId);
    restored.recordVolumeMeshFinish(QStringLiteral("Mesh finished after reopen"));
    const auto liveRun = restored.logRuns().back().toMap();
    EXPECT_EQ(liveRun.value(QStringLiteral("id")), liveId);
    EXPECT_TRUE(category_text(liveRun, QStringLiteral("mesh"))
                    .startsWith(QStringLiteral("Mesh finished after reopen")));

    const auto localWarningId =
        find_logged_run(fill, history.warningRun).value(QStringLiteral("id")).toString();
    ASSERT_FALSE(localWarningId.isEmpty());
    fill.beginProjectSession();
    QTRY_VERIFY(fill.canEditGate());
    QTRY_VERIFY(!find_logged_run(fill, history.seriesRun)
                     .value(QStringLiteral("historyError"))
                     .toString()
                     .isEmpty());
    EXPECT_FALSE(fill.selectResult(QStringLiteral("2"), QStringLiteral("fill")));
    EXPECT_EQ(find_logged_run(fill, history.warningRun).value(QStringLiteral("id")).toString(),
              localWarningId);
    EXPECT_TRUE(fill.selectResult(localWarningId, QStringLiteral("fill")));

    const QDir volumeDirectory(QDir(QFileInfo(model.currentPath()).absolutePath())
                                   .filePath(QStringLiteral("assets/meshes")));
    const auto meshes = volumeDirectory.entryList({QStringLiteral("mesh-stl-*.pmesh")});
    ASSERT_EQ(meshes.size(), 2);
    ASSERT_TRUE(QFile::remove(
        volumeDirectory.filePath(history.volumeMeshAssetId + QStringLiteral(".pmesh"))));
    restored.beginProjectSession();
    QTRY_VERIFY(restored.canEditGate());
    EXPECT_TRUE(restored.hasVolumeMesh());
    QTRY_VERIFY(!run_at(history.unresolvedRun).isEmpty());
    const auto missingMeshRun = run_at(history.unresolvedRun);
    EXPECT_TRUE(missingMeshRun.value(QStringLiteral("historyError"))
                    .toString()
                    .contains(QStringLiteral("volume mesh")));
    EXPECT_TRUE(missingMeshRun.value(QStringLiteral("resultGroups")).toList().isEmpty());
    EXPECT_TRUE(restored.selectResult(restoredId, QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());
}

TEST(ProjectViewModelExternalSyncTest,
     FillDestructionCancelsPendingValidationAndMissingMeshDisablesAnalysis) {
    FillWorkspaceFixture workspace;
    ASSERT_TRUE(workspace.init());
    auto& model = workspace.model;
    const auto& part = workspace.part;

    panta::bridge::FillController fill;
    ASSERT_TRUE(workspace.bindAndPlaceGate(fill));

    // 关闭时终场读取尚未完成。求解线程应先归档停止终态，无需等待 VTK 返回。
    auto closing = std::make_unique<BlockedFillController>();
    closing->bindPlan(model.currentPath(), model.planSettings(), part);
    ASSERT_EQ(closing->workItems.size(), 1U);
    closing->workItems[0]->release.set_value();
    QTRY_VERIFY(closing->canAnalyze());
    ASSERT_EQ(closing->workItems.size(), 2U);
    const auto archivedRead = closing->workItems.back();
    QTRY_VERIFY(archivedRead->state->entered.load());
    ASSERT_FALSE(archivedRead->state->finished.load());
    EXPECT_TRUE(closing->logRuns().isEmpty());
    ASSERT_TRUE(closing->analyze());
    QTRY_COMPARE(closing->workItems.size(), 3U);
    const auto validation = closing->workItems.back();
    QTRY_VERIFY(validation->state->entered.load());
    ASSERT_FALSE(validation->state->onGuiThread.load());
    ASSERT_TRUE(category_text(closing->logRuns().back().toMap(), QStringLiteral("analysis"))
                    .startsWith(QStringLiteral("Validating results")));
    const auto closingDirectory =
        category_text(closing->logRuns().back().toMap(), QStringLiteral("files"));
    ASSERT_FALSE(closingDirectory.isEmpty());
    QFile jobState(QDir(closingDirectory).filePath(QStringLiteral("job-state.json")));
    ASSERT_FALSE(jobState.exists());
    closing.reset();
    EXPECT_FALSE(archivedRead->state->finished.load());
    archivedRead->release.set_value();
    QTRY_VERIFY(archivedRead->state->finished.load());
    EXPECT_FALSE(validation->state->finished.load());
    QTRY_VERIFY(jobState.exists());
    EXPECT_FALSE(validation->state->finished.load());
    validation->release.set_value();
    QTRY_VERIFY(validation->state->finished.load());
    ASSERT_TRUE(jobState.open(QIODevice::ReadOnly));
    const auto state = jobState.readAll();
    EXPECT_EQ(QJsonDocument::fromJson(state).object().value(QStringLiteral("stage")).toString(),
              QStringLiteral("cancelled"))
        << state.toStdString();

    const QDir volumeDirectory(QDir(QFileInfo(model.currentPath()).absolutePath())
                                   .filePath(QStringLiteral("assets/meshes")));
    fill.refreshMeshBinding();
    QTRY_VERIFY(fill.canAnalyze());
    const auto remainingMeshes = volumeDirectory.entryList({QStringLiteral("mesh-stl-*.pmesh")});
    ASSERT_EQ(remainingMeshes.size(), 1);
    ASSERT_TRUE(QFile::remove(volumeDirectory.filePath(remainingMeshes.front())));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    const auto lastLog = category_text(fill.logRuns().back().toMap(), QStringLiteral("analysis"));
    EXPECT_TRUE(lastLog.startsWith(QStringLiteral("Failed"))) << lastLog.toStdString();
    QTRY_VERIFY(fill.canEditGate());
    EXPECT_FALSE(fill.hasVolumeMesh());
    EXPECT_EQ(fill.gateCandidateCount(), 0);
    EXPECT_FALSE(fill.canAnalyze());
}
