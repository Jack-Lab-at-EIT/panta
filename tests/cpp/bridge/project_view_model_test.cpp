/// ProjectViewModel 回归：工程命令、错误映射及任务 080 的视口文档生命周期。

#include "file_export_controller.hpp"
#include "fill_controller.hpp"
#include "mesh_frame_tracker.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta/visualization/render_scene.hpp"
#include "panta_ffi.h"
#include "project_operation_helpers.hpp"
#include "project_view_model.hpp"
#include <QColor>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QPair>
#include <QScopeGuard>
#include <QSignalSpy>
#include <QString>
#include <QTemporaryDir>
#include <QTimer>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qlogging.h>
#include <QtCore/qtestsupport_core.h>
#include <QtEnvironmentVariables>
#include <QtTest/qtest.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <future>
#include <gtest/gtest.h>
#include <memory>
#include <panta/geometry/step_import.hpp>
#include <panta/visualization/vtu_import.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <string>
#include <system_error>
#include <thread>
#include <utility>
#include <vector>
#ifdef Q_OS_UNIX
#include <sys/stat.h>
#endif
#include <qtestcase.h>

using panta::bridge::ProjectViewModel;
using panta::test::commit_stl_import;
using panta::test::finish_project_operation;
using panta::test::import_stl;
using panta::test::prepare_stl_import;
using panta::test::wait_for_active_mesh;

namespace {

bool write_fixture_file(const QString& path, const QByteArray& contents) {
    QFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(contents) == contents.size() &&
           file.flush();
}

int simulate_fill_process(const QStringList& arguments) {
    const QDir output(arguments.back());
    if (!QDir().mkpath(output.path())) {
        return 1;
    }
    const auto summary = output.filePath(QStringLiteral("run-summary.json"));
    QFile input(arguments.at(arguments.indexOf(QStringLiteral("--case")) + 1));
    if (!input.open(QIODevice::ReadOnly)) {
        return 1;
    }
    const auto testCase = input.readAll();
    if (arguments.contains(QStringLiteral("--check-input"))) {
        if (testCase.contains("invalid-input")) {
            qWarning("Fixture input diagnostic");
            return 1;
        }
        return write_fixture_file(
                   summary,
                   R"({"status":"input_initialized","completed":false,"time_advancement_calls":0})")
                   ? 0
                   : 1;
    }
    QByteArray vtu =
        R"(<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">
<UnstructuredGrid><Piece NumberOfPoints="4" NumberOfCells="1">
<CellData>
<DataArray type="Float64" Name="fill_fraction" format="ascii">0.75</DataArray>
<DataArray type="Float64" Name="pressure_gauge_Pa" format="ascii">5000000</DataArray>
<DataArray type="Float64" Name="temperature_K" format="ascii">323.15</DataArray>
</CellData>
<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">0 0 0 0.01 0 0 0 0.01 0 0 0 0.01</DataArray></Points>
<Cells>
<DataArray type="Int32" Name="connectivity" format="ascii">0 1 2 3</DataArray>
<DataArray type="Int32" Name="offsets" format="ascii">4</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">10</DataArray>
</Cells></Piece></UnstructuredGrid></VTKFile>)";
    if (testCase.contains("iteration-limit"))
        vtu.replace("0.01", "0.02");
    const auto frame = testCase.contains("invalid-frame") ? QByteArray("invalid VTU") : vtu;
    auto summaryText = QByteArray(
        R"({"schema":"example.result.v1","status":"completed","completed":true,"all_accepted_steps_converged":true,"final":{"time_s":1.5,"geometric_fill_fraction":0.75}})");
    if (testCase.contains("iteration-limit")) {
        QByteArray history;
        for (const int step : {1, 2, 3, 4, 5, 15}) {
            history += R"({"accepted":true,"physical_fields":{"time_s":)" +
                       QByteArray::number(step / 10.0) + R"(,"geometric_fill_fraction":0.75}})" +
                       '\n';
        }
        if (!write_fixture_file(output.filePath(QStringLiteral("history.jsonl")), history) ||
            !write_fixture_file(output.filePath(QStringLiteral("initial.vtu")), vtu) ||
            !write_fixture_file(output.filePath(QStringLiteral("middle.vtu")),
                                QByteArray(vtu).replace("5000000", "2000000")) ||
            !write_fixture_file(output.filePath(QStringLiteral("frames.jsonl")),
                                R"({"file":"middle.vtu","time_s":0.75})")) {
            return 1;
        }
        qWarning("Fixture solver diagnostic");
        summaryText
            .replace("\"status\":\"completed\"", "\"status\":\"completed_with_iteration_limits\"")
            .replace("\"all_accepted_steps_converged\":true",
                     "\"all_accepted_steps_converged\":false");
    }
    if (!write_fixture_file(output.filePath(QStringLiteral("final.vtu")), frame) ||
        !write_fixture_file(summary, summaryText)) {
        return 1;
    }
    if (testCase.contains("failing-after-output")) {
        qWarning("Fixture failed after writing completed outputs");
        return 1;
    }
    return 0;
}

class BackgroundSubmissionFailureViewModel : public ProjectViewModel {
  public:
    bool failNextStart = false;

  protected:
    void startBackgroundWork(std::function<void()> work) override {
        if (std::exchange(failNextStart, false)) {
            throw std::system_error(std::make_error_code(std::errc::resource_unavailable_try_again),
                                    "injected background submission failure");
        }
        ProjectViewModel::startBackgroundWork(std::move(work));
    }
};

class HeldBackgroundViewModel : public ProjectViewModel {
  public:
    bool holdWork = false;
    bool holdVtuWork = false;
    std::vector<std::function<void()>> held;

    void releaseFirst() {
        auto work = std::move(held.front());
        held.erase(held.begin());
        std::thread(std::move(work)).join();
    }

  protected:
    void startBackgroundWork(std::function<void()> work) override {
        if (holdWork) {
            held.push_back(std::move(work));
        } else {
            ProjectViewModel::startBackgroundWork(std::move(work));
        }
    }

    void startVtuResultWork(std::function<void()> work) override {
        if (holdVtuWork) {
            held.push_back(std::move(work));
        } else {
            ProjectViewModel::startVtuResultWork(std::move(work));
        }
    }
};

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

class ImportProjectionFailureViewModel : public ProjectViewModel {
  public:
    int refreshAttempts = 0;

  protected:
    bool refresh_committed_import_projection(const panta::ffi::ProjectImport&) override {
        ++refreshAttempts;
        return false;
    }
};

bool select_solid_mesh(ProjectViewModel& model) {
    const auto plan = model.planSettings();
    return finish_project_operation(
        model, model.setAnalysisMeshType(
                   model.currentPath(), plan.value(QStringLiteral("revision")).toULongLong(),
                   plan.value(QStringLiteral("importId")).toString(), QStringLiteral("solid-3d")));
}

void expect_same_plan_settings(QVariantMap actual, QVariantMap expected) {
    // 创建路径与 QUrl 重开路径在 Windows 可使用不同分隔符；比较同一文件身份。
    const auto canonical = [](const QVariantMap& settings) {
        return QFileInfo(settings.value(QStringLiteral("projectPath")).toString())
            .canonicalFilePath();
    };
    const auto actualPath = canonical(actual);
    const auto expectedPath = canonical(expected);
    ASSERT_FALSE(actualPath.isEmpty());
    ASSERT_FALSE(expectedPath.isEmpty());
    EXPECT_EQ(actualPath, expectedPath);
    actual.remove(QStringLiteral("projectPath"));
    expected.remove(QStringLiteral("projectPath"));
    EXPECT_EQ(actual, expected);
}

} // namespace

// 依赖未插桩 Rust/Qt 同步的用例注册到 ExternalSync suite，由 Linux TSan 按 suite 筛选。
TEST(ProjectViewModelExternalSyncTest, MeshTypeSelectionCommitsPerPartAndReopens) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Mesh choice"), fixture.path())));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(model, model.activeDocumentId()));
    const auto initial = model.planSettings();
    const auto part = initial.value(QStringLiteral("importId")).toString();
    EXPECT_TRUE(initial.value(QStringLiteral("meshType")).toString().isEmpty());
    EXPECT_TRUE(initial.value(QStringLiteral("canSelectSolid3d")).toBool());
    EXPECT_TRUE(initial.value(QStringLiteral("canGenerateVolumeMesh")).toBool());

    ASSERT_TRUE(model.setAnalysisMeshType(model.currentPath(),
                                          initial.value(QStringLiteral("revision")).toULongLong(),
                                          part, QStringLiteral("dual-domain")));
    QTRY_VERIFY(!model.projectOperationPending());
    EXPECT_FALSE(model.errorCode().isEmpty());
    EXPECT_EQ(model.planSettings(), initial);
    ASSERT_TRUE(select_solid_mesh(model));
    EXPECT_EQ(model.planSettings().value(QStringLiteral("meshType")).toString(),
              QStringLiteral("solid-3d"));

    ASSERT_TRUE(model.setAnalysisMeshType(model.currentPath(),
                                          initial.value(QStringLiteral("revision")).toULongLong(),
                                          part, QStringLiteral("solid-3d")));
    QTRY_VERIFY(!model.projectOperationPending());
    EXPECT_FALSE(model.errorCode().isEmpty());
    EXPECT_EQ(model.planSettings().value(QStringLiteral("meshType")).toString(),
              QStringLiteral("solid-3d"));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    EXPECT_TRUE(model.planSettings().value(QStringLiteral("meshType")).toString().isEmpty());

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    EXPECT_EQ(reopened.planSettings().value(QStringLiteral("meshType")).toString(),
              QStringLiteral("solid-3d"));
}

TEST(ProjectViewModelExternalSyncTest, CreatesOpensRenamesAndSavesThroughRustService) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    ProjectViewModel view_model;
    QSignalSpy created(&view_model, &ProjectViewModel::projectCreated);
    const QString location = QDir(fixture.path()).absolutePath();
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), location)));
    ASSERT_EQ(created.count(), 1);
    EXPECT_EQ(view_model.currentName(), QStringLiteral("Demo"));
    EXPECT_FALSE(view_model.dirty());

    const QString project_path = view_model.currentPath();
    EXPECT_TRUE(
        QDir::fromNativeSeparators(project_path).endsWith(QStringLiteral("/Demo/Demo.panta")));
    EXPECT_TRUE(QFile::exists(project_path));
    EXPECT_TRUE(view_model.renameProject(QStringLiteral("Renamed")));
    EXPECT_TRUE(view_model.dirty());
    EXPECT_TRUE(finish_project_operation(view_model, view_model.saveProject()));
    EXPECT_FALSE(view_model.dirty());

    ProjectViewModel reopened;
    QSignalSpy opened(&reopened, &ProjectViewModel::projectOpened);
    ASSERT_TRUE(finish_project_operation(
        reopened, reopened.openProjectUrl(QUrl::fromLocalFile(project_path))));
    ASSERT_EQ(opened.count(), 1);
    EXPECT_EQ(reopened.currentName(), QStringLiteral("Renamed"));
    EXPECT_FALSE(reopened.dirty());
}

TEST(ProjectViewModelExternalSyncTest,
     ProjectCommandsReturnAdmissionAndPublishWithoutBlockingGuiEvents) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    HeldBackgroundViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("First"), fixture.path())));
    ASSERT_TRUE(model.renameProject(QStringLiteral("Renamed")));
    model.holdWork = true;
    QSignalSpy finished(&model, &ProjectViewModel::projectOperationFinished);
    ASSERT_TRUE(model.saveProject());
    EXPECT_TRUE(model.projectOperationPending());
    EXPECT_TRUE(model.dirty());
    EXPECT_TRUE(finished.isEmpty());
    ASSERT_EQ(model.held.size(), 1U);
    EXPECT_FALSE(model.createProject(QStringLiteral("Conflicting"), fixture.path()));
    EXPECT_FALSE(model.renameProject(QStringLiteral("Conflicting")));
    EXPECT_FALSE(QDir(fixture.filePath(QStringLiteral("Conflicting"))).exists());
    bool guiEventDelivered = false;
    QTimer::singleShot(0, &model, [&guiEventDelivered] { guiEventDelivered = true; });
    QTRY_VERIFY(guiEventDelivered);
    EXPECT_TRUE(model.projectOperationPending());
    model.releaseFirst();
    QTRY_COMPARE(finished.count(), 1);
    EXPECT_EQ(finished.at(0).at(0).toString(), QStringLiteral("save"));
    EXPECT_TRUE(finished.at(0).at(1).toBool());
    EXPECT_FALSE(model.projectOperationPending());
    EXPECT_FALSE(model.dirty());
    EXPECT_TRUE(model.errorCode().isEmpty());
}

TEST(ProjectViewModelExternalSyncTest, ProjectWaiterStartupFailureNeverAdmitsFilesystemWork) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    BackgroundSubmissionFailureViewModel model;
    model.failNextStart = true;
    EXPECT_FALSE(model.createProject(QStringLiteral("NotCreated"), fixture.path()));
    EXPECT_FALSE(model.projectOperationPending());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.io"));
    EXPECT_FALSE(QDir(fixture.filePath(QStringLiteral("NotCreated"))).exists());
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Existing"), fixture.path())));
    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    const auto original = manifest.readAll();
    manifest.close();
    ASSERT_TRUE(model.renameProject(QStringLiteral("Dirty")));
    model.failNextStart = true;
    EXPECT_FALSE(model.saveProject());
    EXPECT_FALSE(model.projectOperationPending());
    EXPECT_TRUE(model.dirty());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    EXPECT_EQ(manifest.readAll(), original);
    manifest.close();
    model.failNextStart = true;
    EXPECT_FALSE(model.openProject(model.currentPath()));
    EXPECT_EQ(model.currentName(), QStringLiteral("Dirty"));
    ASSERT_TRUE(finish_project_operation(model, model.saveProject()));
}

TEST(ProjectViewModelExternalSyncTest, CompletionDoesNotEraseAnErrorFromTheNextReentrantCommand) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    BackgroundSubmissionFailureViewModel model;
    QSignalSpy finished(&model, &ProjectViewModel::projectOperationFinished);
    QSignalSpy created(&model, &ProjectViewModel::projectCreated);
    bool attemptedSave = false;
    bool acceptedSave = true;
    QObject::connect(&model, &ProjectViewModel::projectOperationPendingChanged, &model, [&] {
        if (model.projectOperationPending() || attemptedSave) {
            return;
        }
        attemptedSave = true;
        model.failNextStart = true;
        acceptedSave = model.saveProject();
    });
    ASSERT_TRUE(model.createProject(QStringLiteral("Completed"), fixture.path()));
    EXPECT_TRUE(model.projectOperationPending());
    QTRY_COMPARE(finished.count(), 1);
    EXPECT_EQ(finished.at(0).at(0).toString(), QStringLiteral("create"));
    EXPECT_TRUE(finished.at(0).at(1).toBool());
    EXPECT_TRUE(attemptedSave);
    EXPECT_FALSE(acceptedSave);
    EXPECT_FALSE(model.projectOperationPending());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.io"));
    EXPECT_TRUE(
        model.errorDetail().contains(QStringLiteral("injected background submission failure")));
    EXPECT_EQ(created.count(), 1);
    EXPECT_EQ(model.currentName(), QStringLiteral("Completed"));
    EXPECT_TRUE(QFile::exists(fixture.filePath(QStringLiteral("Completed/Completed.panta"))));
}

TEST(ProjectViewModelExternalSyncTest, DestroyingProjectRequestOwnerDoesNotAccessDeletedQtObjects) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    auto model = std::make_unique<HeldBackgroundViewModel>();
    model->holdWork = true;
    ASSERT_TRUE(model->createProject(QStringLiteral("Accepted"), fixture.path()));
    ASSERT_EQ(model->held.size(), 1U);
    auto work = std::move(model->held.front());
    model.reset();
    std::thread(std::move(work)).join();
    QCoreApplication::processEvents();
    EXPECT_TRUE(QFile::exists(fixture.filePath(QStringLiteral("Accepted/Accepted.panta"))));
}

TEST(ProjectViewModelExternalSyncTest, ProjectShutdownDrainsWorkAfterOwnerIsDestroyed) {
    class WorkerProbe : public ProjectViewModel {
      public:
        using ProjectViewModel::startBackgroundWork;
    };
    auto owner = std::make_unique<WorkerProbe>();
    std::promise<void> releaseWork;
    const auto canFinish = releaseWork.get_future().share();
    std::atomic_bool completed = false;
    owner->startBackgroundWork([canFinish, &completed] {
        canFinish.wait();
        completed = true;
    });
    owner.reset();

    std::promise<void> startDrain;
    auto drainStarted = startDrain.get_future();
    auto drain = std::async(std::launch::async, [&startDrain] {
        startDrain.set_value();
        ProjectViewModel::finishBackgroundWork();
    });
    drainStarted.get();
    const auto whileWorkIsHeld = drain.wait_for(std::chrono::milliseconds(100));
    releaseWork.set_value();
    drain.get();
    EXPECT_EQ(whileWorkIsHeld, std::future_status::timeout);
    EXPECT_TRUE(completed);
}

TEST(ProjectViewModelExternalSyncTest,
     DisplayPreparationCoalescesSelectionAndRejectsTheOldDisplayResult) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto sourcePath = fixture.filePath(QStringLiteral("part.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();
    HeldBackgroundViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Display"), fixture.path())));
    model.holdWork = true;
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_EQ(model.held.size(), 1U);
    EXPECT_EQ(model.mesh_snapshot(), nullptr);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Truncate));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 2 0 0\nvertex 0 1 0\n"), 0);
    source.close();
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    EXPECT_EQ(model.activeDocumentId(), QStringLiteral("import-2"));
    ASSERT_EQ(model.held.size(), 1U);
    model.releaseFirst();
    QTRY_COMPARE(model.held.size(), 1U);
    EXPECT_EQ(model.mesh_snapshot(), nullptr);
    model.releaseFirst();
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-2")));
    EXPECT_EQ(model.mesh_snapshot()->vertices[1], (std::array<double, 3>{2.0, 0.0, 0.0}));
}

TEST(ProjectViewModelExternalSyncTest, StepImportReopensAndUsesSavedGeometryForMeshTool) {
#define PANTA_BRIDGE_STRINGIFY_IMPL(path) #path
#define PANTA_BRIDGE_STRINGIFY(path) PANTA_BRIDGE_STRINGIFY_IMPL(path)
    const auto fixtures = QString::fromUtf8(PANTA_BRIDGE_STRINGIFY(PANTA_BRIDGE_GEOMETRY_FIXTURES));
#undef PANTA_BRIDGE_STRINGIFY
#undef PANTA_BRIDGE_STRINGIFY_IMPL
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("solid.StP"));
    ASSERT_TRUE(QFile::copy(fixtures + QStringLiteral("/box_ap242_tessellated.step"), source));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("CAD"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_TRUE(interaction->open());
    QTRY_VERIFY(interaction->canEdit());
    ASSERT_TRUE(interaction->previewFile(source));
    QTRY_VERIFY(interaction->canSubmit());
    EXPECT_TRUE(model.importPreviewIsStep());
    EXPECT_TRUE(model.importPreviewHasBrep());
    EXPECT_TRUE(model.importPreviewHasEmbeddedMesh());
    EXPECT_EQ(model.importPreviewSourceUnits(), QStringLiteral("mm"));
    EXPECT_EQ(model.importPreviewTriangleCount(), 12U);
    ASSERT_TRUE(interaction->submit());
    QTRY_COMPARE(model.importedPartIds().size(), 1);
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    ASSERT_TRUE(QFile::remove(source));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    panta::bridge::FileExportController exporter;
    QSignalSpy exportedSignal(&exporter, &panta::bridge::FileExportController::exported);
    ASSERT_TRUE(exporter.load(reopened.currentPath(), false));
    EXPECT_TRUE(exporter.busy());
    QTRY_VERIFY(!exporter.busy());
    ASSERT_TRUE(exporter.error().isEmpty()) << exporter.error().toStdString();
    const auto choices = exporter.choices();
    const auto geometry = std::ranges::find_if(choices, [](const auto& row) {
        const auto choice = row.toMap();
        return choice.value(QStringLiteral("geometry")).toBool() &&
               choice.value(QStringLiteral("part")).toString() == QStringLiteral("import-1");
    });
    ASSERT_NE(geometry, choices.cend());
    const auto exported = fixture.filePath(QStringLiteral("exact.stp"));
    ASSERT_TRUE(exporter.save(static_cast<int>(geometry - choices.cbegin()), 0,
                              QUrl::fromLocalFile(exported)))
        << exporter.error().toStdString();
    EXPECT_TRUE(exporter.writing());
    QTRY_VERIFY(!exporter.busy());
    EXPECT_FALSE(exporter.writing());
    ASSERT_TRUE(exporter.error().isEmpty()) << exporter.error().toStdString();
    ASSERT_EQ(exportedSignal.count(), 1);
    EXPECT_EQ(exportedSignal.constFirst().value(0).toString(), QStringLiteral("exact.stp"));
    QFile file(exported);
    ASSERT_TRUE(file.open(QIODevice::ReadOnly));
    std::istringstream step(file.readAll().toStdString());
    const auto solid = panta::geometry::import_step_solid(step);
    ASSERT_EQ(solid.status, panta::geometry::StepImportStatus::kNone) << solid.detail;
    EXPECT_EQ(solid.summary.source_unit, panta::geometry::LengthUnit::kMillimetre);
    EXPECT_EQ(solid.summary.solids, 1U);
    EXPECT_EQ(solid.summary.faces, 6U);
    EXPECT_NEAR(solid.summary.bbox_max[0] - solid.summary.bbox_min[0], 10.0, 1e-5);
    panta::geometry::release_shape(solid.shape);
    reopened.openImportRecord(QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-1")));
    ASSERT_EQ(reopened.mesh_snapshot()->vertices.size(), 36U);
    ASSERT_TRUE(select_solid_mesh(reopened));
    reopened.generateVolumeMesh(8.0);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_FALSE(reopened.previewedVolumeMesh().isEmpty())
        << reopened.volumeMeshStatus().toStdString();

    const auto surface = fixture.filePath(QStringLiteral("surface.step"));
    ASSERT_TRUE(QFile::copy(fixtures + QStringLiteral("/triangle_ap242.step"), surface));
    ASSERT_TRUE(reopened.inspectPart(surface));
    reopened.cancelImportPreview();
    QSignalSpy previewFinished(&reopened, &ProjectViewModel::importPreviewFinished);
    ASSERT_TRUE(reopened.inspectPart(surface));
    QTRY_VERIFY(reopened.importPreviewReady());
    EXPECT_EQ(previewFinished.size(), 1);
    EXPECT_FALSE(reopened.importPreviewHasBrep());
    EXPECT_TRUE(reopened.importPreviewHasEmbeddedMesh());
    ASSERT_TRUE(QFile::remove(surface));
    ASSERT_TRUE(QFile::copy(fixtures + QStringLiteral("/box_mm.step"), surface));
    ASSERT_TRUE(reopened.beginImportPart(surface, {}, false));
    QTRY_VERIFY(!reopened.importPending());
    EXPECT_EQ(reopened.errorCode(), QStringLiteral("project.import_source_changed"));
    EXPECT_EQ(reopened.importedPartIds(), QStringList{QStringLiteral("import-1")});
}

TEST(ProjectViewModelExternalSyncTest, VtuImportRetainsMeshAndBothScalarAssociationsAfterReopen) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("synthetic.VTU"));
    ASSERT_TRUE(write_fixture_file(source, R"xml(<?xml version="1.0"?>
<VTKFile type="UnstructuredGrid" version="1.0" byte_order="LittleEndian">
<UnstructuredGrid><Piece NumberOfPoints="4" NumberOfCells="1">
<PointData><DataArray type="Float64" Name="temperature" format="ascii">NaN 300 310 320
<InformationKey name="UNITS_LABEL" location="vtkDataArray">K</InformationKey></DataArray></PointData>
<CellData><DataArray type="Float64" Name="pressure" format="ascii">125</DataArray></CellData>
<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">0 0 0 10 0 0 0 20 0 0 0 30</DataArray></Points>
<Cells>
<DataArray type="Int64" Name="connectivity" format="ascii">0 1 2 3</DataArray>
<DataArray type="Int64" Name="offsets" format="ascii">4</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">10</DataArray>
</Cells></Piece></UnstructuredGrid></VTKFile>)xml"));

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("VTU"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_TRUE(interaction->open());
    QTRY_VERIFY(interaction->canEdit());
    QFile original(source);
    ASSERT_TRUE(original.open(QIODevice::ReadOnly));
    auto oversized = original.readAll();
    original.close();
    oversized.replace("NaN 300 310 320", "NaN 300 310 320 330");
    const auto invalid = fixture.filePath(QStringLiteral("invalid-tuples.vtu"));
    ASSERT_TRUE(write_fixture_file(invalid, oversized));
    ASSERT_TRUE(interaction->previewFile(invalid));
    QTRY_COMPARE(model.errorCode(), QStringLiteral("project.import_parse_failed"));
    EXPECT_TRUE(model.errorDetail().contains(QStringLiteral("temperature")));
    EXPECT_TRUE(model.importedPartIds().isEmpty());
    QTRY_VERIFY(interaction->canEdit());
    ASSERT_TRUE(interaction->previewFile(source));
    QTRY_VERIFY(model.importPreviewReady());
    EXPECT_TRUE(model.importPreviewIsIndexedGrid());
    EXPECT_EQ(model.importPreviewTetrahedra(), 1U);
    EXPECT_EQ(model.importPreviewFields().size(), 2);
    EXPECT_FALSE(interaction->canSubmit());
    interaction->setCoordinateScale(1.0);
    ASSERT_TRUE(interaction->canSubmit());
    ASSERT_TRUE(interaction->submit());
    QTRY_COMPARE(model.importedPartIds().size(), 1);
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    ASSERT_TRUE(QFile::remove(source));

    HeldBackgroundViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-1")));
    const QDir assets(
        QFileInfo(reopened.currentPath()).absoluteDir().filePath(QStringLiteral("assets")));
    const QDir meshes(assets.filePath(QStringLiteral("meshes")));
    EXPECT_EQ(meshes.entryList({QStringLiteral("*.pmesh")}, QDir::Files).size(), 1);
    EXPECT_FALSE(assets.exists(QStringLiteral("vtu")));
    const QDir results(assets.filePath(QStringLiteral("results")));
    EXPECT_EQ(results.entryList({QStringLiteral("*.presult")}, QDir::Files).size(), 1);
    const auto fields = reopened.vtuResultFields();
    ASSERT_EQ(fields.size(), 2);
    EXPECT_TRUE(fields.at(0).toMap().value(QStringLiteral("pointData")).toBool());
    EXPECT_FALSE(fields.at(1).toMap().value(QStringLiteral("pointData")).toBool());

    reopened.showVtuResult(0);
    QTRY_COMPARE(reopened.selectedVtuField(), 0);
    const auto points = reopened.mesh_snapshot();
    ASSERT_NE(points->geometry, nullptr);
    ASSERT_EQ(points->geometry->points.size(), 4U);
    ASSERT_EQ(points->geometry->triangles.size(), 4U);
    ASSERT_EQ(points->point_scalars.size(), 4U);
    for (std::size_t index = 0; index < points->geometry->points.size(); ++index) {
        const auto& position = points->geometry->points[index];
        const double expected = 290.0 + position[0] + position[1] + position[2];
        if (expected == 290.0)
            EXPECT_TRUE(std::isnan(points->point_scalars[index]));
        else
            EXPECT_DOUBLE_EQ(points->point_scalars[index], expected);
    }
    reopened.showVtuResult(1);
    QTRY_COMPARE(reopened.selectedVtuField(), 1);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, std::vector<double>(4, 125.0));
    EXPECT_EQ(reopened.mesh_snapshot()->geometry, points->geometry);

    // 先冻结后台读取，再快速提交字段选择。只有最新的一条待处理请求能入队。
    reopened.holdVtuWork = true;
    reopened.showVtuResult(0);
    reopened.showVtuResult(1);
    reopened.showVtuResult(0);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.held.size(), 1U);
    EXPECT_EQ(reopened.selectedVtuField(), 1);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.selectedVtuField(), 0);
    EXPECT_EQ(reopened.vtuResultScale().value(QStringLiteral("unit")).toString(),
              QStringLiteral("K"));

    ASSERT_FALSE(reopened.openProjectUrl(QUrl(QStringLiteral("qrc:/fixture.panta"))));
    const auto reentrant = QObject::connect(&reopened, &ProjectViewModel::errorChanged, &reopened,
                                            [&reopened] { reopened.showVtuResult(1); });
    reopened.showVtuResult(0);
    QObject::disconnect(reentrant);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.selectedVtuField(), 1);

    reopened.showVtuResult(0);
    reopened.showVtuResult(1);
    reopened.clearVtuResult();
    reopened.showVtuResult(1);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.held.size(), 1U);
    EXPECT_EQ(reopened.selectedVtuField(), -1);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.selectedVtuField(), 1);
    reopened.clearVtuResult();
    EXPECT_FALSE(reopened.mesh_snapshot()->has_scalars());
    QTRY_VERIFY(!reopened.volumeMeshCatalog().value(QStringLiteral("import-1")).toList().isEmpty());
    const auto meshVersions =
        reopened.volumeMeshCatalog().value(QStringLiteral("import-1")).toList();
    ASSERT_EQ(meshVersions.size(), 1);
    const auto originalMesh = meshVersions.constFirst().toMap();
    EXPECT_EQ(originalMesh.value(QStringLiteral("tetrahedra")).toULongLong(), 1U);
    EXPECT_FALSE(originalMesh.value(QStringLiteral("analysis")).toBool());
    EXPECT_TRUE(reopened.planSettings().value(QStringLiteral("meshType")).toString().isEmpty());
    reopened.toggleVolumeMeshPreview();
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(reopened.previewedVolumeMesh(),
              originalMesh.value(QStringLiteral("asset")).toString());
    reopened.showSourceGeometry();
    const auto cancellation = panta::ffi::export_cancellation_new();
    const auto volumeExport = fixture.filePath(QStringLiteral("imported-volume.vtu"));
    panta::bridge::run_file_export(
        reopened.currentPath(),
        {panta::ffi::ExportKind::Volume, "import-1",
         originalMesh.value(QStringLiteral("asset")).toString().toStdString(), 0},
        volumeExport, false, *cancellation);
    QFile volumeFile(volumeExport);
    ASSERT_TRUE(volumeFile.open(QIODevice::ReadOnly));
    const auto analysisGrid = panta::visualization::read_vtu(volumeFile.readAll().toStdString(),
                                                             panta::ffi::vtu_source_byte_limit());
    ASSERT_FALSE(analysisGrid.cells.empty());
    EXPECT_EQ(analysisGrid.cells.front().nodes, (std::array<std::uint32_t, 4>{0, 1, 2, 3}));
    ASSERT_TRUE(select_solid_mesh(reopened));
    QTRY_VERIFY(reopened.volumeMeshCatalog()
                    .value(QStringLiteral("import-1"))
                    .toList()
                    .value(0)
                    .toMap()
                    .value(QStringLiteral("analysis"))
                    .toBool());
    reopened.generateVolumeMesh(8.0);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    QTRY_COMPARE(reopened.volumeMeshCatalog().value(QStringLiteral("import-1")).toList().size(), 2);
    reopened.showVtuResult(1);
    QTRY_COMPARE(reopened.selectedVtuField(), 1);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, std::vector<double>(4, 125.0));

    const auto exported = fixture.filePath(QStringLiteral("result.vtu"));
    panta::bridge::run_file_export(reopened.currentPath(),
                                   {panta::ffi::ExportKind::ImportedResult, "import-1", "", 0},
                                   exported, false, *cancellation);
    QFile file(exported);
    ASSERT_TRUE(file.open(QIODevice::ReadOnly));
    const auto grid = panta::visualization::read_vtu(file.readAll().toStdString(),
                                                     panta::ffi::vtu_source_byte_limit());
    ASSERT_EQ(grid.points.size(), 4U);
    ASSERT_EQ(grid.cells.size(), 1U);
    EXPECT_EQ(grid.cells.front().nodes, (std::array<std::uint32_t, 4>{0, 1, 2, 3}));
    EXPECT_EQ(grid.millimetres_per_unit, 1.0);
    ASSERT_EQ(grid.fields.size(), 2U);
    EXPECT_TRUE(grid.fields[0].point_data);
    EXPECT_EQ(grid.fields[0].units, "K");
    EXPECT_TRUE(std::isnan(grid.fields[0].values[0]));
    EXPECT_EQ(grid.fields[0].values[3], 320);
    EXPECT_FALSE(grid.fields[1].point_data);
    EXPECT_EQ(grid.fields[1].values, (std::vector<double>{125.0}));
}

TEST(ProjectViewModelExternalSyncTest,
     LegacyVtkKeepsIndexedGridAndResultsAfterBothSourcesAreRemoved) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto ascii = fixture.filePath(QStringLiteral("tetra.VTK"));
    ASSERT_TRUE(write_fixture_file(ascii, R"vtk(# vtk DataFile Version 4.2
Synthetic tetrahedron
ASCII
DATASET UNSTRUCTURED_GRID
POINTS 4 double
0 0 0 1 0 0 0 2 0 0 0 3
CELLS 1 5
4 0 1 2 3
CELL_TYPES 1
10
POINT_DATA 4
SCALARS temperature double
LOOKUP_TABLE default
290 300 310 320
CELL_DATA 1
FIELD FieldData 2
region_id 1 1 unsigned_int
17
pressure 1 1 double
125
)vtk"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Legacy VTK"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_TRUE(interaction->open());
    QTRY_VERIFY(interaction->canEdit());
    ASSERT_TRUE(interaction->previewFile(ascii));
    QTRY_VERIFY(model.importPreviewReady());
    EXPECT_TRUE(model.importPreviewIsIndexedGrid());
    EXPECT_EQ(model.importPreviewTetrahedra(), 1U);
    EXPECT_EQ(model.importPreviewFields().size(), 2);
    EXPECT_FALSE(interaction->canSubmit());
    interaction->setCoordinateScale(10.0);
    ASSERT_TRUE(interaction->submit());
    QTRY_COMPARE(model.importedPartIds().size(), 1);
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    ASSERT_TRUE(QFile::remove(ascii));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-1")));

    const auto cancellation = panta::ffi::export_cancellation_new();
    const panta::ffi::ExportSelection selection{panta::ffi::ExportKind::ImportedResult, "import-1",
                                                "", 0};
    const auto binary = fixture.filePath(QStringLiteral("result.vtk"));
    panta::bridge::run_file_export(reopened.currentPath(), selection, binary, false, *cancellation);

    auto* binaryImport = reopened.importInteraction();
    ASSERT_TRUE(binaryImport->open());
    QTRY_VERIFY(binaryImport->canEdit());
    ASSERT_TRUE(binaryImport->previewFile(binary));
    QTRY_VERIFY(reopened.importPreviewReady());
    EXPECT_DOUBLE_EQ(reopened.importPreviewCoordinateScale(), 1.0);
    ASSERT_TRUE(binaryImport->canSubmit());
    ASSERT_TRUE(binaryImport->submit());
    QTRY_COMPARE(reopened.importedPartIds().size(), 2);
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-2")));
    ASSERT_TRUE(QFile::remove(binary));

    ProjectViewModel finalProject;
    ASSERT_TRUE(
        finish_project_operation(finalProject, finalProject.openProject(reopened.currentPath())));
    finalProject.openImportRecord(QStringLiteral("import-2"));
    ASSERT_TRUE(wait_for_active_mesh(finalProject, QStringLiteral("import-2")));
    const auto xml = fixture.filePath(QStringLiteral("result.vtu"));
    panta::bridge::run_file_export(finalProject.currentPath(),
                                   {panta::ffi::ExportKind::ImportedResult, "import-2", "", 0}, xml,
                                   false, *cancellation);
    QFile exported(xml);
    ASSERT_TRUE(exported.open(QIODevice::ReadOnly));
    const auto converted = panta::visualization::read_vtu(exported.readAll().toStdString(),
                                                          panta::ffi::vtu_source_byte_limit());
    ASSERT_EQ(converted.cells.size(), 1U);
    EXPECT_TRUE(converted.cells[0].tetrahedron);
    EXPECT_EQ(converted.cells[0].nodes, (std::array<std::uint32_t, 4>{0, 1, 2, 3}));
    ASSERT_EQ(converted.points.size(), 4U);
    EXPECT_EQ(converted.points[3], (std::array<double, 3>{0, 0, 30}));
    ASSERT_EQ(converted.fields.size(), 3U);
    EXPECT_TRUE(converted.fields[0].point_data);
    EXPECT_EQ(converted.fields[0].name, "temperature");
    EXPECT_EQ(converted.fields[0].values, (std::vector<double>{290, 300, 310, 320}));
    EXPECT_FALSE(converted.fields[1].point_data);
    EXPECT_EQ(converted.fields[1].name, "region_id");
    EXPECT_EQ(converted.fields[1].values, (std::vector<double>{17}));
    EXPECT_FALSE(converted.fields[2].point_data);
    EXPECT_EQ(converted.fields[2].name, "pressure");
    EXPECT_EQ(converted.fields[2].values, (std::vector<double>{125}));
}

TEST(ProjectViewModelExternalSyncTest, VolumeMeshPublishesAndRefreshesTheActivePartRevision) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto sourcePath = fixture.filePath(QStringLiteral("tetrahedron.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 10 0 0\nvertex 0 10 0\nvertex 0 0 10\n"
                           "vertex 0 0 0\nvertex 0 0 10\nvertex 0 10 0\n"
                           "vertex 0 0 0\nvertex 10 0 0\nvertex 0 0 10\n"
                           "vertex 0 0 0\nvertex 0 10 0\nvertex 10 0 0\n"),
              0);
    source.close();
    HeldBackgroundViewModel model;
    panta::bridge::FillController fill;
    QObject::connect(&model, &ProjectViewModel::volumeMeshGenerationStarted, &fill,
                     &panta::bridge::FillController::recordVolumeMeshStart);
    QObject::connect(&model, &ProjectViewModel::volumeMeshGenerationFinished, &fill,
                     &panta::bridge::FillController::recordVolumeMeshFinish);
    QObject::connect(&model, &ProjectViewModel::volumeMeshGenerationCancelling, &fill,
                     &panta::bridge::FillController::recordVolumeMeshCancelling);
    const auto meshLog = [&fill] {
        return fill.logRuns()
            .back()
            .toMap()
            .value(QStringLiteral("categories"))
            .toList()
            .front()
            .toMap();
    };
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Volume"), fixture.path())));
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(QFile::remove(sourcePath));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_TRUE(select_solid_mesh(model));
    const auto revisionKey = QStringLiteral("revision");
    const auto before = model.planSettings().value(revisionKey).toULongLong();
    model.generateVolumeMesh(2.0);
    ASSERT_TRUE(model.volumeGenerating()) << model.volumeMeshStatus().toStdString();
    ASSERT_EQ(fill.logRuns().size(), 1);
    EXPECT_EQ(meshLog().value(QStringLiteral("id")).toString(), QStringLiteral("mesh"));
    EXPECT_TRUE(
        meshLog().value(QStringLiteral("text")).toString().contains(QStringLiteral("2 mm")));
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Volume mesh generated and assigned")));
    const auto after = model.planSettings().value(revisionKey).toULongLong();
    EXPECT_EQ(after, before + 1);
    ASSERT_TRUE(model.mesh_snapshot());
    EXPECT_TRUE(model.mesh_snapshot()->draw_edges) << model.volumeMeshStatus().toStdString();
    ASSERT_NE(model.mesh_snapshot()->geometry, nullptr);
    EXPECT_GT(model.mesh_snapshot()->geometry->triangles.size(), 4U);
    const auto older = model.previewedVolumeMesh();
    ASSERT_FALSE(older.isEmpty());
    model.toggleVolumeMeshPreview();
    ASSERT_TRUE(model.mesh_snapshot());
    EXPECT_FALSE(model.mesh_snapshot()->draw_edges);
    ASSERT_TRUE(finish_project_operation(
        model, model.setAnalysisSequence(model.currentPath(), after, part,
                                         QStringLiteral("gate-location"))));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.previewVolumeMesh(part, older);
    QTRY_COMPARE_WITH_TIMEOUT(reopened.previewedVolumeMesh(), older, 20000);
    ASSERT_TRUE(reopened.mesh_snapshot());
    EXPECT_TRUE(reopened.mesh_snapshot()->draw_edges);

    ASSERT_EQ(reopened.planSettings().value(QStringLiteral("meshType")).toString(),
              QStringLiteral("solid-3d"));
    reopened.generateVolumeMesh(1.5);
    ASSERT_TRUE(reopened.volumeGenerating());
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    const auto recent = reopened.previewedVolumeMesh();
    ASSERT_NE(older, recent);

    const auto versions = [&] { return reopened.volumeMeshCatalog().value(part).toList(); };
    const auto bound = [&] {
        for (const auto& entry : versions()) {
            const auto mesh = entry.toMap();
            if (mesh.value(QStringLiteral("analysis")).toBool()) {
                return mesh;
            }
        }
        return QVariantMap{};
    };
    const auto assetKey = QStringLiteral("asset");
    const auto countKey = QStringLiteral("tetrahedra");
    reopened.refreshVolumeMeshCatalog();
    QTRY_COMPARE(versions().size(), 2);
    EXPECT_EQ(bound().value(assetKey).toString(), recent);
    const auto recentCount = bound().value(countKey).toULongLong();
    ASSERT_GT(recentCount, 0U);

    reopened.previewVolumeMesh(part, older);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    ASSERT_EQ(reopened.previewedVolumeMesh(), older);
    QSignalSpy catalogUpdated(&reopened, &ProjectViewModel::volumeMeshCatalogChanged);
    reopened.refreshVolumeMeshCatalog();
    QTRY_COMPARE(catalogUpdated.count(), 1);
    EXPECT_EQ(bound().value(assetKey).toString(), recent);

    reopened.bindPreviewedVolumeMesh();
    ASSERT_TRUE(reopened.volumeWriting());
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    reopened.refreshVolumeMeshCatalog();
    QTRY_COMPARE(bound().value(assetKey).toString(), older);
    EXPECT_GT(bound().value(countKey).toULongLong(), 0U);
    EXPECT_LT(bound().value(countKey).toULongLong(), recentCount);
    reopened.showSourceGeometry();
    EXPECT_TRUE(reopened.previewedVolumeMesh().isEmpty());
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    EXPECT_FALSE(reopened.mesh_snapshot()->draw_edges);

    const auto assetPath =
        QFileInfo(reopened.currentPath())
            .dir()
            .filePath(QStringLiteral("assets/meshes/") + older + QStringLiteral(".pmesh"));
    ASSERT_TRUE(write_fixture_file(assetPath, "corrupt sidecar"));
    reopened.refreshVolumeMeshCatalog();
    QTRY_VERIFY(reopened.volumeMeshCatalogError().contains(older));
    EXPECT_EQ(versions().size(), 2);
    EXPECT_EQ(bound().value(assetKey).toString(), older);
    EXPECT_TRUE(bound().value(QStringLiteral("available")).toBool());
    EXPECT_FALSE(bound().contains(countKey));

    model.holdWork = true;
    model.generateVolumeMesh(1.5);
    ASSERT_EQ(model.held.size(), 1U);
    const auto activeLog = meshLog().value(QStringLiteral("text")).toString();
    EXPECT_TRUE(activeLog.contains(QStringLiteral("Started ")));
    EXPECT_FALSE(activeLog.contains(QStringLiteral("Finished ")));
    QSignalSpy elapsedChanged(&fill, &panta::bridge::FillController::logsChanged);
    QTRY_VERIFY(!elapsedChanged.isEmpty());
    EXPECT_NE(meshLog().value(QStringLiteral("text")).toString(), activeLog);
    model.cancelVolumeMeshTool();
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Cancelling mesh generation")));
    model.releaseFirst();
    model.holdWork = false;
    QTRY_VERIFY(!model.volumeMeshBusy());
    ASSERT_EQ(fill.logRuns().size(), 2);
    EXPECT_TRUE(
        meshLog().value(QStringLiteral("text")).toString().contains(QStringLiteral("Finished ")));
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Volume mesh generation cancelled.")));

    const auto openSurface = fixture.filePath(QStringLiteral("open.stl"));
    ASSERT_TRUE(write_fixture_file(openSurface, "vertex 0 0 0\nvertex 0 10 0\nvertex 10 0 0\n"));
    QObject::connect(&reopened, &ProjectViewModel::volumeMeshGenerationStarted, &fill,
                     &panta::bridge::FillController::recordVolumeMeshStart);
    QObject::connect(&reopened, &ProjectViewModel::volumeMeshGenerationFinished, &fill,
                     &panta::bridge::FillController::recordVolumeMeshFinish);
    ASSERT_TRUE(import_stl(reopened, openSurface, QStringLiteral("millimeters"), false));
    const auto openPart = reopened.activeDocumentId();
    ASSERT_NE(openPart, part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, openPart));
    EXPECT_TRUE(reopened.volumeMeshCatalogError().isEmpty());
    ASSERT_TRUE(select_solid_mesh(reopened));
    reopened.generateVolumeMesh(2.0);
    QTRY_VERIFY(!reopened.volumeMeshBusy());
    ASSERT_EQ(fill.logRuns().size(), 3);
    EXPECT_EQ(fill.logRuns().back().toMap().value(QStringLiteral("contextId")).toString(),
              reopened.currentPath() + ':' + openPart);
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Volume mesh generation failed.")));
}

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
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("cavity.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 10 0 0\nvertex 0 10 0\nvertex 0 0 10\n"
                                           "vertex 0 0 0\nvertex 0 0 10\nvertex 0 10 0\n"
                                           "vertex 0 0 0\nvertex 10 0 0\nvertex 0 0 10\n"
                                           "vertex 0 0 0\nvertex 0 10 0\nvertex 10 0 0\n"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Fill"), fixture.path())));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_TRUE(select_solid_mesh(model));
    model.generateVolumeMesh(0.75);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);

    const auto executable = QFileInfo(QCoreApplication::applicationFilePath()).fileName();
    ASSERT_TRUE(QFile::copy(QCoreApplication::applicationFilePath(), fixture.filePath(executable)));
    const auto runtime = fixture.filePath(QStringLiteral("solver.json"));
    ASSERT_TRUE(write_fixture_file(
        runtime,
        QStringLiteral(R"({"version":1,"executable":"%1","summary_schema":"example.result.v1"})")
            .arg(executable)
            .toUtf8()));
    const QByteArray previous = qgetenv("PANTA_SOLID_3D_SOLVER_PROFILE");
    const auto restore = qScopeGuard([previous] {
        if (previous.isNull()) {
            qunsetenv("PANTA_SOLID_3D_SOLVER_PROFILE");
        } else {
            qputenv("PANTA_SOLID_3D_SOLVER_PROFILE", previous);
        }
    });
    ASSERT_TRUE(qputenv("PANTA_SOLID_3D_SOLVER_PROFILE", runtime.toUtf8()));
    const auto input = fixture.filePath(QStringLiteral("fill-input.json"));
    ASSERT_TRUE(write_fixture_file(
        input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"invalid-frame"}})"));

    const QVariantMap defaultColormaps{{QStringLiteral("pressure"), QStringLiteral("coolwarm")},
                                       {QStringLiteral("temperature"), QStringLiteral("inferno")},
                                       {QStringLiteral("fraction"), QStringLiteral("Blues")}};
    panta::bridge::FillController fill;
    fill.setResultColormaps(defaultColormaps);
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
    const auto category_text = [](const QVariantMap& run, const QString& id) {
        for (const auto& category : run.value(QStringLiteral("categories")).toList()) {
            const auto entry = category.toMap();
            if (entry.value(QStringLiteral("id")).toString() == id) {
                return entry.value(QStringLiteral("text")).toString();
            }
        }
        return QString{};
    };
    const auto log = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("analysis"));
    };
    const auto directory = [&] {
        return category_text(fill.logRuns().back().toMap(), QStringLiteral("files"));
    };
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed"))) << log().toStdString();
    EXPECT_TRUE(log().contains(QStringLiteral("result frame"))) << log().toStdString();
    EXPECT_FALSE(fill.selectResult(QStringLiteral("1"), QStringLiteral("fill")));
    const auto invalidFrameRun = directory();

    ASSERT_TRUE(write_fixture_file(
        input, R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Completed"))) << log().toStdString();
    EXPECT_FALSE(log().contains(QStringLiteral("Fill progress")));
    EXPECT_FALSE(log().contains(QStringLiteral("Run parameters")));
    const auto files = directory();
    const auto fillRoot = QDir(QFileInfo(model.currentPath()).absolutePath())
                              .absoluteFilePath(QStringLiteral("runs/fill/") + part);
    EXPECT_EQ(QDir(files).absolutePath(),
              QDir(fillRoot).absoluteFilePath(QFileInfo(files).fileName()));
    QFile firstFrame(QDir(files).filePath(QStringLiteral("run/results/final.vtu")));
    ASSERT_TRUE(firstFrame.open(QIODevice::ReadOnly));
    const auto firstFrameBytes = firstFrame.readAll();
    firstFrame.close();
    const auto firstRevision =
        fill.logRuns().back().toMap().value(QStringLiteral("meshRevision")).toULongLong();
    ASSERT_GT(firstRevision, 0);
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
    fill.openManualGate();
    fill.placeGate(0.12, 3.0, 0.0);
    QTRY_VERIFY(fill.gateConfirmed());

    ASSERT_TRUE(write_fixture_file(
        input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"iteration-limit","process":{"feed_temperature_K":503.15,"wall_temperature_K":323.15,"volume_flow_rate_m3_s":0.000002,"target_fill":0.75}}})"));
    ASSERT_TRUE(fill.analyze()) << fill.reason().toStdString();
    QTRY_VERIFY(!fill.busy());
    const auto summary = log();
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
    const auto warningRun = directory();
    const auto secondRevision =
        fill.logRuns().back().toMap().value(QStringLiteral("meshRevision")).toULongLong();
    EXPECT_GT(secondRevision, firstRevision);
    EXPECT_NE(warningRun, files);
    ASSERT_TRUE(firstFrame.open(QIODevice::ReadOnly));
    EXPECT_EQ(firstFrame.readAll(), firstFrameBytes);
    firstFrame.close();

    struct ExpectedFrame {
        double size_m;
        double time_s;
        double pressure_pa;
    };
    const auto export_history_frame = [&](const QString& run, std::size_t index,
                                          const QString& output, ExpectedFrame expected) {
        const auto cancellation = panta::ffi::export_cancellation_new();
        panta::bridge::run_file_export(model.currentPath(),
                                       {panta::ffi::ExportKind::FillFrame, part.toStdString(),
                                        QFileInfo(run).fileName().toStdString(), index},
                                       output, false, *cancellation);
        QFile exportFile(output);
        ASSERT_TRUE(exportFile.open(QIODevice::ReadOnly));
        const auto data = panta::visualization::read_vtu(exportFile.readAll().toStdString(),
                                                         panta::ffi::vtu_source_byte_limit());
        ASSERT_EQ(data.points.size(), 4U);
        EXPECT_EQ(data.points[1][0], expected.size_m);
        ASSERT_EQ(data.cells.size(), 1U);
        EXPECT_TRUE(data.cells.front().tetrahedron);
        EXPECT_EQ(data.millimetres_per_unit, 1000.0);
        EXPECT_EQ(data.time, expected.time_s);
        ASSERT_EQ(data.fields.size(), 3U);
        EXPECT_EQ(data.fields[1].name, "pressure_gauge_Pa");
        EXPECT_EQ(data.fields[1].units, "Pa");
        EXPECT_FALSE(data.fields[1].point_data);
        EXPECT_EQ(data.fields[1].values, (std::vector<double>{expected.pressure_pa}));
    };
    export_history_frame(files, 0, fixture.filePath(QStringLiteral("old.vtu")), {0.01, 1.5, 5e6});
    export_history_frame(warningRun, 1, fixture.filePath(QStringLiteral("new.vtu")),
                         {0.02, 0.75, 2e6});

    ASSERT_TRUE(write_fixture_file(
        input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"invalid-input","process":{"feed_temperature_K":483.15,"target_fill":0.98}}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed")));
    EXPECT_TRUE(log().contains(QStringLiteral("Run parameters\nMelt 210 °C · Fill target 98%")));
    EXPECT_TRUE(log().contains(QStringLiteral("Fixture input diagnostic")));
    const auto invalidInputRun = directory();
    QTRY_VERIFY(fill.canAnalyze());

    ASSERT_TRUE(write_fixture_file(
        input, R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{}})"));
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
    const auto stoppedRun = directory();
    EXPECT_TRUE(QDir(stoppedRun).exists(QStringLiteral("run/results/final.vtu")));

    ASSERT_TRUE(write_fixture_file(
        input,
        R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"failing-after-output"}})"));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed"))) << log().toStdString();
    EXPECT_TRUE(log().contains(QStringLiteral("Fixture failed after writing completed outputs")));
    const auto failedRun = directory();
    EXPECT_TRUE(QDir(failedRun).exists(QStringLiteral("run/results/final.vtu")));
    QTRY_VERIFY(fill.canAnalyze());

    // 两份同样的求解输出只有旧格式允许在缺少 Panta 终态时恢复。
    const QDir legacyRun(files);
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
    ASSERT_TRUE(write_fixture_file(provenanceFile.fileName(), QJsonDocument(provenance).toJson()));
    ASSERT_TRUE(QFile::remove(legacyRun.filePath(QStringLiteral("job-state.json"))));

    // 新窗口无需本地求解器即可从不同网格修订的作业恢复帧。
    ASSERT_TRUE(qputenv("PANTA_SOLID_3D_SOLVER_PROFILE",
                        fixture.filePath(QStringLiteral("missing-solver.json")).toUtf8()));
    ProjectViewModel reopened;
    panta::bridge::FillController restored;
    restored.setResultColormaps(defaultColormaps);
    QObject::connect(&reopened, &ProjectViewModel::projectOpened, &restored,
                     &panta::bridge::FillController::beginProjectSession);
    const auto bind = [&] {
        restored.bindPlan(reopened.currentPath(), reopened.planSettings(),
                          reopened.activeDocumentId());
    };
    QObject::connect(&reopened, &ProjectViewModel::planSettingsChanged, &restored, bind);
    QObject::connect(&reopened, &ProjectViewModel::activeDocumentChanged, &restored, bind);
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    QTRY_VERIFY(restored.canEditGate());
    QTRY_COMPARE(restored.logRuns().size(), 7);
    const auto find_logged_run = [&](const panta::bridge::FillController& controller,
                                     const QString& path) {
        const auto runs = controller.logRuns();
        for (const auto& entry : runs) {
            const auto run = entry.toMap();
            if (category_text(run, QStringLiteral("files")) == path) {
                return run;
            }
        }
        return QVariantMap{};
    };
    const auto run_at = [&](const QString& path) { return find_logged_run(restored, path); };
    const auto unresolved = run_at(unresolvedRun.path());
    ASSERT_FALSE(unresolved.isEmpty());
    EXPECT_FALSE(unresolved.value(QStringLiteral("historyError")).toString().isEmpty());
    EXPECT_TRUE(unresolved.value(QStringLiteral("resultGroups")).toList().isEmpty());
    for (const auto& [path, status] : {std::pair{stoppedRun, QStringLiteral("Stopped")},
                                       std::pair{failedRun, QStringLiteral("Failed")},
                                       std::pair{invalidFrameRun, QStringLiteral("Failed")},
                                       std::pair{invalidInputRun, QStringLiteral("Failed")}}) {
        const auto run = run_at(path);
        ASSERT_FALSE(run.isEmpty()) << path.toStdString();
        const auto restoredLog = category_text(run, QStringLiteral("analysis"));
        EXPECT_TRUE(restoredLog.startsWith(status)) << restoredLog.toStdString();
        EXPECT_TRUE(run.value(QStringLiteral("resultGroups")).toList().isEmpty());
        const auto id = run.value(QStringLiteral("id")).toString();
        EXPECT_FALSE(restored.selectResult(id, QStringLiteral("fill")));
    }
    const auto restoredRun = run_at(warningRun);
    const auto restoredLog = category_text(restoredRun, QStringLiteral("analysis"));
    EXPECT_TRUE(restoredLog.startsWith(QStringLiteral("Completed with warnings")));
    EXPECT_TRUE(restoredLog.contains(QStringLiteral("Flow 2 cm³/s")));
    EXPECT_TRUE(restoredLog.contains(QStringLiteral("Fixture solver diagnostic")));
    EXPECT_FALSE(restored.canAnalyze());
    EXPECT_TRUE(restored.hasFillResults());
    EXPECT_TRUE(restored.resultScale().isEmpty());
    const auto restoredLegacyRun = run_at(legacyRun.path());
    EXPECT_TRUE(category_text(restoredLegacyRun, QStringLiteral("analysis"))
                    .startsWith(QStringLiteral("Completed")));
    ASSERT_TRUE(restored.selectResult(restoredLegacyRun.value(QStringLiteral("id")).toString(),
                                      QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());
    EXPECT_EQ(restored.frameCount(), 1);
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("meshRevision")).toULongLong(),
              firstRevision);

    const auto restoredId = restoredRun.value(QStringLiteral("id")).toString();
    ASSERT_TRUE(restored.selectResult(restoredLegacyRun.value(QStringLiteral("id")).toString(),
                                      QStringLiteral("pressure")));
    ASSERT_TRUE(restored.selectResult(restoredId, QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("meshRevision")).toULongLong(),
              secondRevision);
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
    const auto currentMesh = restored.mesh_snapshot();
    auto selectedColormaps = defaultColormaps;
    QSignalSpy meshChanged(&restored, &panta::visualization::MeshSource::meshChanged);
    restored.setResultColormaps(selectedColormaps);
    selectedColormaps[QStringLiteral("fraction")] = QStringLiteral("cividis");
    restored.setResultColormaps(selectedColormaps);
    EXPECT_EQ(meshChanged.count(), 0);
    selectedColormaps[QStringLiteral("pressure")] = QStringLiteral("viridis");
    restored.setResultColormaps(selectedColormaps);
    EXPECT_EQ(meshChanged.count(), 1);
    const auto firstColor = [&restored] {
        return restored.resultScale()
            .value(QStringLiteral("colors"))
            .toList()
            .value(0)
            .value<QColor>()
            .name();
    };
    EXPECT_EQ(firstColor(), QStringLiteral("#440154"));
    EXPECT_EQ(restored.mesh_snapshot(), currentMesh);
    EXPECT_EQ(restored.frameTime(), QStringLiteral("0.750 s"));
    auto invalidColormaps = selectedColormaps;
    invalidColormaps[QStringLiteral("pressure")] = QStringLiteral("unknown");
    restored.setResultColormaps(invalidColormaps);
    EXPECT_EQ(restored.resultColormaps(), selectedColormaps);
    EXPECT_EQ(firstColor(), QStringLiteral("#440154"));
    ASSERT_TRUE(restored.selectResult(restoredId, QStringLiteral("temperature")));
    selectedColormaps[QStringLiteral("temperature")] = QStringLiteral("hot");
    restored.setResultColormaps(selectedColormaps);
    EXPECT_EQ(firstColor(), QStringLiteral("#440154"));
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("unit")).toString(),
              QStringLiteral("MPa"));
    QTRY_COMPARE(restored.mesh_snapshot()->scalar_range[0], 50.0);
    EXPECT_EQ(firstColor(), QStringLiteral("#0a0000"));
    EXPECT_EQ(restored.resultScale().value(QStringLiteral("unit")).toString(),
              QStringLiteral("°C"));
    restored.showGeometry();
    EXPECT_TRUE(restored.resultScale().isEmpty());
    restored.refreshMeshBinding();
    QTRY_VERIFY(restored.canEditGate());
    EXPECT_EQ(restored.logRuns().size(), 7);

    const auto middlePath = QDir(warningRun).filePath(QStringLiteral("run/results/middle.vtu"));
    QFile middle(middlePath);
    ASSERT_TRUE(middle.open(QIODevice::ReadOnly));
    const auto middleBytes = middle.readAll();
    middle.close();
    ASSERT_TRUE(write_fixture_file(middlePath, "invalid VTU"));
    ASSERT_TRUE(restored.selectResult(restoredId, QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());
    restored.seek(1);
    QTRY_VERIFY(!restored.resultReady());
    EXPECT_FALSE(restored.showingResult());
    EXPECT_TRUE(run_at(warningRun)
                    .value(QStringLiteral("historyError"))
                    .toString()
                    .contains(QStringLiteral("frame is unreadable")));
    EXPECT_FALSE(restored.selectResult(restoredId, QStringLiteral("fill")));
    ASSERT_TRUE(restored.selectResult(restoredLegacyRun.value(QStringLiteral("id")).toString(),
                                      QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());
    ASSERT_TRUE(write_fixture_file(middlePath, middleBytes));

    // 同一窗口重开同一路径前，磁盘上新增一个终态，另一份旧作业的终场已不可用。
    ASSERT_TRUE(write_fixture_file(unresolvedRun.filePath(QStringLiteral("job-state.json")),
                                   R"({"stage":"completed","detail":"","finished_ms":1000})"));
    ASSERT_TRUE(QFile::remove(legacyRun.filePath(QStringLiteral("run/results/final.vtu"))));
    restored.recordVolumeMeshStart(reopened.currentPath(), part, 1.0);
    const auto liveId = restored.logRuns().back().toMap().value(QStringLiteral("id"));
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    QTRY_VERIFY(restored.canEditGate());
    QTRY_COMPARE(restored.logRuns().size(), 8);
    EXPECT_FALSE(run_at(unresolvedRun.path()).isEmpty());
    EXPECT_FALSE(
        run_at(legacyRun.path()).value(QStringLiteral("historyError")).toString().isEmpty());
    EXPECT_TRUE(run_at(legacyRun.path()).value(QStringLiteral("resultGroups")).toList().isEmpty());
    EXPECT_EQ(run_at(warningRun).value(QStringLiteral("id")), restoredId);
    restored.recordVolumeMeshFinish(QStringLiteral("Mesh finished after reopen"));
    const auto liveRun = restored.logRuns().back().toMap();
    EXPECT_EQ(liveRun.value(QStringLiteral("id")), liveId);
    EXPECT_TRUE(category_text(liveRun, QStringLiteral("mesh"))
                    .startsWith(QStringLiteral("Mesh finished after reopen")));

    // 启动作业的原窗口也须重验终场，并沿用仍有效的作业 ID。
    const auto localWarningId =
        find_logged_run(fill, warningRun).value(QStringLiteral("id")).toString();
    ASSERT_FALSE(localWarningId.isEmpty());
    fill.beginProjectSession();
    QTRY_VERIFY(fill.canEditGate());
    QTRY_VERIFY(!find_logged_run(fill, legacyRun.path())
                     .value(QStringLiteral("historyError"))
                     .toString()
                     .isEmpty());
    EXPECT_FALSE(fill.selectResult(QStringLiteral("2"), QStringLiteral("fill")));
    EXPECT_EQ(find_logged_run(fill, warningRun).value(QStringLiteral("id")).toString(),
              localWarningId);
    EXPECT_TRUE(fill.selectResult(localWarningId, QStringLiteral("fill")));

    const QDir volumeDirectory(QDir(QFileInfo(model.currentPath()).absolutePath())
                                   .filePath(QStringLiteral("assets/meshes")));
    const auto meshes = volumeDirectory.entryList({QStringLiteral("mesh-stl-*.pmesh")});
    ASSERT_EQ(meshes.size(), 2);
    const auto firstAsset = provenance.value(QStringLiteral("asset_id")).toString();
    ASSERT_TRUE(QFile::remove(volumeDirectory.filePath(firstAsset + QStringLiteral(".pmesh"))));
    restored.beginProjectSession();
    QTRY_VERIFY(restored.canEditGate());
    EXPECT_TRUE(restored.hasVolumeMesh());
    QTRY_VERIFY(!run_at(unresolvedRun.path()).isEmpty());
    const auto missingMeshRun = run_at(unresolvedRun.path());
    EXPECT_TRUE(missingMeshRun.value(QStringLiteral("historyError"))
                    .toString()
                    .contains(QStringLiteral("volume mesh")));
    EXPECT_TRUE(missingMeshRun.value(QStringLiteral("resultGroups")).toList().isEmpty());
    EXPECT_TRUE(restored.selectResult(restoredId, QStringLiteral("fill")));
    QTRY_VERIFY(restored.showingResult());

    ASSERT_TRUE(qputenv("PANTA_SOLID_3D_SOLVER_PROFILE", runtime.toUtf8()));

    // 关闭时终场读取尚未完成。求解线程应先归档停止终态，无需等待 VTK 返回。
    ASSERT_TRUE(write_fixture_file(
        input, R"({"version":1,"mesh_schema":"example.mesh.v1","case_template":{}})"));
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

    fill.refreshMeshBinding();
    QTRY_VERIFY(fill.canAnalyze());
    const auto remainingMeshes = volumeDirectory.entryList({QStringLiteral("mesh-stl-*.pmesh")});
    ASSERT_EQ(remainingMeshes.size(), 1);
    ASSERT_TRUE(QFile::remove(volumeDirectory.filePath(remainingMeshes.front())));
    ASSERT_TRUE(fill.analyze());
    QTRY_VERIFY(!fill.busy());
    EXPECT_TRUE(log().startsWith(QStringLiteral("Failed"))) << log().toStdString();
    QTRY_VERIFY(fill.canEditGate());
    EXPECT_FALSE(fill.hasVolumeMesh());
    EXPECT_EQ(fill.gateCandidateCount(), 0);
    EXPECT_FALSE(fill.canAnalyze());
}

TEST(ProjectViewModelExternalSyncTest, GpuSamplingRejectsEmptyFramesAndWaitsForTheTargetScene) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("part.stl"));
    QFile source(path);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();
    HeldBackgroundViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("GpuSampling"), fixture.path())));
    for (int index = 1; index <= 2; ++index) {
        ASSERT_TRUE(import_stl(model, path, QStringLiteral("millimeters"), false));
        ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-%1").arg(index)));
    }

    panta::test::MeshFrameTracker frames;
    panta::visualization::SceneRevision revision = 0;
    QObject::connect(&model, &ProjectViewModel::meshChanged, &model, [&] {
        const auto mesh = model.mesh_snapshot();
        frames.record_scene(++revision, mesh);
        // 模拟离屏渲染：清空场景立即完成，目标模型帧由下方显式交付。
        if (!mesh)
            frames.record_frame(revision);
    });
    model.holdWork = true;
    for (const auto& id : {QStringLiteral("import-1"), QStringLiteral("import-2")}) {
        const auto before = frames.frame_count();
        model.activateDocument(id);
        ASSERT_EQ(model.held.size(), 1U);
        ASSERT_GT(frames.frame_count(), before); // 旧的“帧数增长”判定已被空帧满足。
        const auto emptyRevision = revision;
        EXPECT_TRUE(frames.scene_complete());
        EXPECT_FALSE(frames.ready(model.mesh_snapshot()));

        model.releaseFirst();
        ASSERT_TRUE(wait_for_active_mesh(model, id));
        EXPECT_GT(revision, emptyRevision);
        EXPECT_FALSE(frames.scene_complete());
        EXPECT_FALSE(frames.ready(model.mesh_snapshot()));
        // DTO 已就绪仍不够；先收到上一场景帧也不能结束目标等待。
        frames.record_frame(emptyRevision);
        EXPECT_FALSE(frames.ready(model.mesh_snapshot()));
        frames.record_frame(revision);
        EXPECT_TRUE(frames.ready(model.mesh_snapshot()));
        EXPECT_FALSE(frames.ready(std::make_shared<panta::visualization::SurfaceMeshSnapshot>()));
    }
    std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> prior = model.mesh_snapshot();
    model.activateDocument(QStringLiteral("welcome"));
    EXPECT_TRUE(prior.expired());
    EXPECT_FALSE(frames.ready(nullptr));
    EXPECT_TRUE(frames.scene_complete());
}

TEST(ProjectViewModelExternalSyncTest,
     DestroyingDisplayPreparationOwnerDoesNotAccessDeletedQtObjects) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto sourcePath = fixture.filePath(QStringLiteral("part.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();
    auto model = std::make_unique<HeldBackgroundViewModel>();
    ASSERT_TRUE(finish_project_operation(
        *model, model->createProject(QStringLiteral("Display"), fixture.path())));
    model->holdWork = true;
    ASSERT_TRUE(import_stl(*model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_EQ(model->held.size(), 1U);
    auto work = std::move(model->held.front());
    model.reset();
    std::thread(std::move(work)).join();
    QCoreApplication::processEvents();
}

TEST(ProjectViewModelExternalSyncTest, CreatesAndOpensProjectThroughUnicodeFilesystemPaths) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString location = QDir(fixture.path()).filePath(QStringLiteral("项目资料"));
    ProjectViewModel created;
    ASSERT_TRUE(finish_project_operation(
        created, created.createProject(QStringLiteral("工程-测试"), location)))
        << created.errorCode().toStdString() << ": " << created.errorDetail().toStdString();

    const QString projectPath = created.currentPath();
    ASSERT_TRUE(QFile::exists(projectPath));
    EXPECT_EQ(QDir::fromNativeSeparators(projectPath),
              QDir::fromNativeSeparators(
                  QDir(location).filePath(QStringLiteral("工程-测试/工程-测试.panta"))));

    ProjectViewModel reopened;
    const QUrl projectUrl = QUrl::fromLocalFile(projectPath);
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProjectUrl(projectUrl)))
        << reopened.errorCode().toStdString() << ": " << reopened.errorDetail().toStdString();
    EXPECT_EQ(reopened.currentName(), QStringLiteral("工程-测试"));
    EXPECT_EQ(QFileInfo(reopened.currentPath()).canonicalFilePath(),
              QFileInfo(projectPath).canonicalFilePath());
}

TEST(ProjectViewModelExternalSyncTest, VariableDocumentsPreserveDiagnosticsAndRejectStaleUpdates) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Variables"), fixture.path())));
    QSignalSpy finished(&model, &ProjectViewModel::variableDocumentFinished);
    const QString source = QStringLiteral(
        "version: 1\nkind: variables\n\nvalues:\n  count: int = 12\n  doubled: int = count * 2\n");
    ASSERT_TRUE(model.beginSaveVariableDocument(source, model.variableGeneration(), 0))
        << model.errorCode().toStdString() << ": " << model.errorDetail().toStdString();
    EXPECT_EQ(model.variableRevision(), 0U);
    QTRY_VERIFY(!finished.isEmpty());
    ASSERT_TRUE(finished.takeFirst().at(1).toBool());
    EXPECT_EQ(model.variableRevision(), 1U);
    EXPECT_EQ(model.variableSource(), source);
    ASSERT_EQ(model.variableValues().size(), 2);
    const auto doubled = model.variableValues().at(1).toMap();
    EXPECT_EQ(doubled.value(QStringLiteral("name")).toString(), QStringLiteral("doubled"));
    EXPECT_EQ(doubled.value(QStringLiteral("type")).toString(), QStringLiteral("int"));
    EXPECT_EQ(doubled.value(QStringLiteral("value")).toString(), QStringLiteral("24"));

    QFile variableFile(QDir(QFileInfo(model.currentPath()).absolutePath())
                           .filePath(QStringLiteral("variables.pa")));
    ASSERT_TRUE(variableFile.open(QIODevice::ReadOnly));
    const QByteArray previousFile = variableFile.readAll();
    variableFile.close();

    const QString staleSource =
        QStringLiteral("version: 1\nkind: variables\n\nvalues:\n  count: int = 99\n");
    EXPECT_FALSE(model.beginSaveVariableDocument(staleSource, model.variableGeneration(), 0));
    EXPECT_EQ(model.errorCode(), QStringLiteral("variables.stale_revision"));
    EXPECT_EQ(model.variableRevision(), 1U);
    EXPECT_EQ(model.variableValues().at(0).toMap().value(QStringLiteral("value")).toString(),
              QStringLiteral("12"));
    ASSERT_TRUE(variableFile.open(QIODevice::ReadOnly));
    EXPECT_EQ(variableFile.readAll(), previousFile);
    variableFile.close();

    const QString invalidSource =
        QStringLiteral("version: 1\nkind: variables\n\nvalues:\n  count: int = unknown-name\n");
    ASSERT_TRUE(model.beginSaveVariableDocument(invalidSource, model.variableGeneration(), 1));
    QTRY_VERIFY(!finished.isEmpty());
    EXPECT_FALSE(finished.takeFirst().at(1).toBool());
    ASSERT_EQ(model.variableDiagnostics().size(), 1);
    const auto diagnostic = model.variableDiagnostics().constFirst().toMap();
    EXPECT_EQ(diagnostic.value(QStringLiteral("code")).toString(),
              QStringLiteral("variables.unknown_reference"));
    EXPECT_EQ(diagnostic.value(QStringLiteral("line")).toULongLong(), 5U);
    EXPECT_EQ(model.variableRevision(), 1U);
    EXPECT_EQ(model.variableValues().at(0).toMap().value(QStringLiteral("value")).toString(),
              QStringLiteral("12"));

    const QString invalidResource = QStringLiteral(
        "version: 1\nkind: variables\n\nvalues:\n  mesh: resource = project:/../outside.stl\n");
    ASSERT_TRUE(model.beginSaveVariableDocument(invalidResource, model.variableGeneration(), 1));
    QTRY_VERIFY(!finished.isEmpty());
    EXPECT_FALSE(finished.takeFirst().at(1).toBool());
    ASSERT_EQ(model.variableDiagnostics().size(), 1);
    const auto resourceDiagnostic = model.variableDiagnostics().constFirst().toMap();
    EXPECT_EQ(resourceDiagnostic.value(QStringLiteral("code")).toString(),
              QStringLiteral("variables.invalid_resource"));
    EXPECT_EQ(resourceDiagnostic.value(QStringLiteral("line")).toULongLong(), 5U);
    EXPECT_EQ(model.variableRevision(), 1U);
    ASSERT_TRUE(variableFile.open(QIODevice::ReadOnly));
    EXPECT_EQ(variableFile.readAll(), previousFile);
    variableFile.close();

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    QSignalSpy loaded(&reopened, &ProjectViewModel::variableDocumentFinished);
    ASSERT_TRUE(reopened.beginLoadVariableDocument(reopened.variableGeneration(), 0))
        << reopened.errorCode().toStdString() << ": " << reopened.errorDetail().toStdString();
    ASSERT_TRUE(loaded.wait(5000));
    EXPECT_TRUE(loaded.takeFirst().at(1).toBool());
    EXPECT_EQ(reopened.variableRevision(), 1U);
    EXPECT_EQ(reopened.variableValues().size(), 2);
    EXPECT_EQ(reopened.variableSource(), source);
}

TEST(ProjectViewModelExternalSyncTest, OldVariableRequestCannotWriteIntoAnotherProject) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("First"), fixture.path())));
    const auto oldGeneration = model.variableGeneration();
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Second"), fixture.path())));
    EXPECT_NE(model.variableGeneration(), oldGeneration);

    const QString source =
        QStringLiteral("version: 1\nkind: variables\n\nvalues:\n  count: int = 7\n");
    EXPECT_FALSE(model.beginSaveVariableDocument(source, oldGeneration, 0));
    EXPECT_EQ(model.errorCode(), QStringLiteral("variables.stale_generation"));
    EXPECT_EQ(model.variableRevision(), 0U);
    EXPECT_TRUE(model.variableValues().isEmpty());
    EXPECT_FALSE(QFileInfo(QDir(QFileInfo(model.currentPath()).absolutePath())
                               .filePath(QStringLiteral("variables.pa")))
                     .exists());
}

TEST(ProjectViewModelExternalSyncTest, VariableWaiterStartupFailureDoesNotSubmitOrFreezeProject) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    BackgroundSubmissionFailureViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("First"), fixture.path())));
    QSignalSpy finished(&model, &ProjectViewModel::variableDocumentFinished);
    const QString source =
        QStringLiteral("version: 1\nkind: variables\n\nvalues:\n  count: int = 7\n");
    ASSERT_TRUE(model.beginSaveVariableDocument(source, model.variableGeneration(), 0));
    QTRY_VERIFY(!finished.isEmpty());
    ASSERT_TRUE(finished.takeFirst().at(1).toBool());
    QFile variableFile(QDir(QFileInfo(model.currentPath()).absolutePath())
                           .filePath(QStringLiteral("variables.pa")));
    ASSERT_TRUE(variableFile.open(QIODevice::ReadOnly));
    const auto original = variableFile.readAll();
    variableFile.close();

    model.failNextStart = true;
    EXPECT_FALSE(model.beginSaveVariableDocument(
        QStringLiteral("version: 1\nkind: variables\nvalues:\n  count: int = 99\n"),
        model.variableGeneration(), 1));
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.io"));
    EXPECT_EQ(model.variableRevision(), 1U);
    EXPECT_EQ(model.variableSource(), source);
    ASSERT_TRUE(variableFile.open(QIODevice::ReadOnly));
    EXPECT_EQ(variableFile.readAll(), original);
    variableFile.close();
    model.failNextStart = true;
    EXPECT_FALSE(model.beginLoadVariableDocument(model.variableGeneration(), 1));
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.io"));
    QCoreApplication::processEvents();
    EXPECT_TRUE(finished.isEmpty());

    // 两类启动失败均未准入 Rust 任务；工程可切换，后续请求仍能正常完成。
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Second"), fixture.path())));
    ASSERT_TRUE(model.beginSaveVariableDocument(source, model.variableGeneration(), 0));
    QTRY_VERIFY(!finished.isEmpty());
    EXPECT_TRUE(finished.takeFirst().at(1).toBool());
    EXPECT_EQ(model.variableRevision(), 1U);
    ASSERT_TRUE(variableFile.open(QIODevice::ReadOnly));
    EXPECT_EQ(variableFile.readAll(), original);
}

TEST(ProjectViewModelExternalSyncTest, VariableSaveRejectsConflictingSwitchUntilQueuedCompletion) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("First"), fixture.path())));
    QSignalSpy finished(&model, &ProjectViewModel::variableDocumentFinished);
    const QString source =
        QStringLiteral("version: 1\nkind: variables\n\nvalues:\n  count: int = 7\n");
    ASSERT_TRUE(model.beginSaveVariableDocument(source, model.variableGeneration(), 0));
    // 即使 worker 已完成，GUI 尚未消费回执，冻结的候选仍不能被工程切换或另一次保存覆盖。
    EXPECT_EQ(model.variableRevision(), 0U);
    EXPECT_FALSE(finish_project_operation(
        model, model.createProject(QStringLiteral("Second"), fixture.path())));
    EXPECT_EQ(model.currentName(), QStringLiteral("First"));
    EXPECT_FALSE(model.beginSaveVariableDocument(source, model.variableGeneration(), 0));
    QTRY_VERIFY(!finished.isEmpty());
    EXPECT_TRUE(finished.takeFirst().at(1).toBool());
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Second"), fixture.path())));
}

TEST(ProjectViewModelExternalSyncTest,
     VariableReadCompletionFromOldProjectDoesNotReplaceNewProjection) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("First"), fixture.path())));
    QSignalSpy finished(&model, &ProjectViewModel::variableDocumentFinished);
    const QString source =
        QStringLiteral("version: 1\nkind: variables\n\nvalues:\n  count: int = 7\n");
    ASSERT_TRUE(model.beginSaveVariableDocument(source, model.variableGeneration(), 0));
    QTRY_VERIFY(!finished.isEmpty());
    finished.clear();
    const auto oldGeneration = model.variableGeneration();
    ASSERT_TRUE(model.beginLoadVariableDocument(oldGeneration, 1));
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Second"), fixture.path())));
    const auto nextGeneration = model.variableGeneration();
    QTRY_VERIFY(!finished.isEmpty());
    const auto completion = finished.takeFirst();
    EXPECT_EQ(completion.at(0).toULongLong(), oldGeneration);
    EXPECT_FALSE(completion.at(1).toBool());
    EXPECT_EQ(model.variableGeneration(), nextGeneration);
    EXPECT_EQ(model.variableRevision(), 0U);
    EXPECT_TRUE(model.variableSource().isEmpty());
    EXPECT_TRUE(model.variableValues().isEmpty());
    EXPECT_TRUE(model.errorCode().isEmpty());
}

#ifdef Q_OS_UNIX
TEST(ProjectViewModelExternalSyncTest, VariableReadKeepsGuiResponsiveWhileFilesystemIsBlocked) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("BlockedRead"), fixture.path())));
    const auto variablePath = QDir(QFileInfo(model.currentPath()).absolutePath())
                                  .filePath(QStringLiteral("variables.pa"));
    const auto nativePath = QFile::encodeName(variablePath);
    ASSERT_EQ(::mkfifo(nativePath.constData(), 0600), 0);
    QSignalSpy finished(&model, &ProjectViewModel::variableDocumentFinished);
    // FIFO 的 open/read 直到 GUI 发出下一事件才获准完成，捕捉把 I/O 移回 GUI 的回归。
    ASSERT_TRUE(model.beginLoadVariableDocument(model.variableGeneration(), 0));
    EXPECT_EQ(model.variableRevision(), 0U);
    bool guiEventDelivered = false;
    std::jthread writer;
    QTimer::singleShot(0, &model, [&] {
        guiEventDelivered = true;
        writer = std::jthread([variablePath] {
            QFile stream(variablePath);
            if (stream.open(QIODevice::WriteOnly)) {
                stream.write("version: 1\nkind: variables\nvalues:\n  count: int = 7\n");
            }
        });
    });
    QTRY_VERIFY(!finished.isEmpty());
    EXPECT_TRUE(guiEventDelivered);
    EXPECT_TRUE(finished.takeFirst().at(1).toBool());
    EXPECT_EQ(model.variableRevision(), 1U);
}
#endif

TEST(ProjectViewModelExternalSyncTest, DestroyingVariableRequestOwnerDoesNotWaitForQtCompletion) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    auto model = std::make_unique<ProjectViewModel>();
    ASSERT_TRUE(finish_project_operation(
        *model, model->createProject(QStringLiteral("Dropped"), fixture.path())));
    ASSERT_TRUE(model->beginLoadVariableDocument(model->variableGeneration(), 0));
    model.reset();
    // worker 不拥有 Qt 对象；销毁后排队的完成通知由连接的 context 自动撤销。
    QTest::qWait(20);
    QCoreApplication::processEvents();
}

TEST(ProjectViewModelExternalSyncTest, MapsRustErrorsWithoutCreatingInvalidTargets) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    ProjectViewModel view_model;
    const QString location = QDir(fixture.path()).absolutePath();

    EXPECT_FALSE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("../escape"), location)));
    EXPECT_EQ(view_model.errorCode(), QStringLiteral("project.invalid_name"));
    EXPECT_EQ(view_model.errorCategory(), QStringLiteral("validation"));
    EXPECT_EQ(view_model.errorDetail(), QStringLiteral("../escape"));
    EXPECT_FALSE(view_model.error().isEmpty());
    EXPECT_FALSE(QDir(fixture.path()).exists(QStringLiteral("escape")));

    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), location)));
    EXPECT_TRUE(view_model.errorCategory().isEmpty());
    EXPECT_TRUE(view_model.errorDetail().isEmpty());
    EXPECT_FALSE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), location)));
    EXPECT_EQ(view_model.errorCode(), QStringLiteral("project.already_exists"));
    EXPECT_EQ(view_model.errorCategory(), QStringLiteral("conflict"));
    EXPECT_FALSE(view_model.errorDetail().isEmpty());

    ProjectViewModel empty;
    EXPECT_FALSE(finish_project_operation(empty, empty.saveProject()));
    EXPECT_EQ(empty.errorCode(), QStringLiteral("project.no_project"));
    EXPECT_EQ(empty.errorCategory(), QStringLiteral("state"));
    EXPECT_TRUE(empty.errorDetail().isEmpty());
}

TEST(ProjectViewModelTest, ExposesRustProcessConstraintsAndPerFieldDraftErrors) {
    ProjectViewModel view_model;
    const auto plan = view_model.planSettings();
    const auto constraints = plan.value(QStringLiteral("processConstraints")).toMap();
    const auto temperature = constraints.value(QStringLiteral("temperature")).toMap();
    const auto flow = constraints.value(QStringLiteral("flowRate")).toMap();
    const auto pressure = constraints.value(QStringLiteral("holdingPressure")).toMap();
    const auto gate_count = constraints.value(QStringLiteral("numberOfGates")).toMap();
    EXPECT_DOUBLE_EQ(temperature.value(QStringLiteral("minimum")).toDouble(), -273.15);
    EXPECT_FALSE(flow.value(QStringLiteral("minimumInclusive")).toBool());
    EXPECT_DOUBLE_EQ(pressure.value(QStringLiteral("maximum")).toDouble(), 200.0);
    EXPECT_TRUE(gate_count.value(QStringLiteral("integer")).toBool());

    auto fill = plan.value(QStringLiteral("fillSettings")).toMap();
    fill.insert(QStringLiteral("flowRate"), 0.0);
    const auto fill_result = view_model.validateFillSettingsDraft(fill);
    EXPECT_FALSE(fill_result.value(QStringLiteral("valid")).toBool());
    EXPECT_TRUE(fill_result.value(QStringLiteral("errors"))
                    .toStringList()
                    .contains(QStringLiteral("flowRate")));

    auto gate = plan.value(QStringLiteral("gateLocationSettings")).toMap();
    gate.insert(QStringLiteral("numberOfGates"), 1.5);
    const auto gate_result = view_model.validateGateLocationSettingsDraft(gate);
    EXPECT_FALSE(gate_result.value(QStringLiteral("valid")).toBool());
    EXPECT_TRUE(gate_result.value(QStringLiteral("errors"))
                    .toStringList()
                    .contains(QStringLiteral("numberOfGates")));

    const auto profile_result = view_model.validateHoldingProfileDraft(
        {QVariantMap{{QStringLiteral("duration"), 0.0}, {QStringLiteral("pressure"), 201.0}}});
    EXPECT_FALSE(profile_result.value(QStringLiteral("valid")).toBool());
    EXPECT_TRUE(profile_result.value(QStringLiteral("errors"))
                    .toStringList()
                    .contains(QStringLiteral("holdingProfile.0.pressure")));
}

TEST(ProjectViewModelExternalSyncTest,
     StructuredImportFailuresPreserveTheCommittedProjectAndViewport) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const QString sourcePath = fixture.filePath(QStringLiteral("零件 sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(model, model.activeDocumentId()));
    const auto mesh = model.mesh_snapshot();
    ASSERT_NE(mesh, nullptr);
    const auto settings = model.planSettings();
    const auto documents = model.openDocuments();
    const auto parts = model.importedPartNames();
    const auto active = model.activeDocumentId();
    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    const auto before = manifest.readAll();
    manifest.close();
    QSignalSpy imported(&model, &ProjectViewModel::projectImported);

    // 参数本身包含冒号及中文，不能通过拼接文案还原诊断字段。
    ASSERT_TRUE(prepare_stl_import(model, sourcePath));
    EXPECT_FALSE(model.beginImportPart(sourcePath, QStringLiteral("unknown:单位"), false));
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_unsupported_units"));
    EXPECT_EQ(model.errorCategory(), QStringLiteral("format"));
    EXPECT_EQ(model.errorDetail(), QStringLiteral("unknown:单位"));
    EXPECT_EQ(model.error(), QStringLiteral("Choose valid STL import options."));
    EXPECT_EQ(imported.count(), 0);
    EXPECT_EQ(model.mesh_snapshot(), mesh);
    EXPECT_EQ(model.planSettings(), settings);
    EXPECT_EQ(model.openDocuments(), documents);
    EXPECT_EQ(model.importedPartNames(), parts);
    EXPECT_EQ(model.activeDocumentId(), active);
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    EXPECT_EQ(manifest.readAll(), before);
    manifest.close();

    for (const auto& extension :
         {QStringLiteral("stl"), QStringLiteral("step"), QStringLiteral("vtu")}) {
        const QString missing = fixture.filePath(QStringLiteral("不存在 sample.") + extension);
        ASSERT_TRUE(model.inspectPart(missing));
        QTRY_VERIFY(!model.importPreviewPending());
        EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_file_missing"));
        EXPECT_EQ(model.errorCategory(), QStringLiteral("missing"));
        EXPECT_EQ(model.errorDetail(), missing);
        EXPECT_FALSE(model.importPreviewReady());
    }
    const auto invalidVtu = fixture.filePath(QStringLiteral("invalid.vtu"));
    ASSERT_TRUE(write_fixture_file(invalidVtu, QByteArray{}));
    ASSERT_TRUE(model.inspectPart(invalidVtu));
    QTRY_VERIFY(!model.importPreviewPending());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_parse_failed"));
    EXPECT_EQ(model.errorCategory(), QStringLiteral("format"));
    EXPECT_FALSE(model.errorDetail().isEmpty());
    EXPECT_FALSE(model.importPreviewReady());
    EXPECT_EQ(model.mesh_snapshot(), mesh);
    EXPECT_EQ(model.planSettings(), settings);

    const auto revision = settings.value(QStringLiteral("revision")).toULongLong();
    const auto importId = settings.value(QStringLiteral("importId")).toString();
    QSignalSpy materialFinished(&model, &ProjectViewModel::materialConfirmationFinished);
    QSignalSpy fillFinished(&model, &ProjectViewModel::fillSettingsConfirmationFinished);
    QSignalSpy gateFinished(&model, &ProjectViewModel::gateLocationSettingsConfirmationFinished);
    const auto expectStaleRequest = [&model](bool accepted) {
        EXPECT_FALSE(accepted);
        EXPECT_EQ(model.errorCode(), QStringLiteral("project.command_invalid"));
        EXPECT_EQ(model.errorCategory(), QStringLiteral("validation"));
        EXPECT_EQ(model.errorDetail(), QStringLiteral("plan settings changed"));
    };
    expectStaleRequest(finish_project_operation(
        model, model.setAnalysisSequence(model.currentPath(), revision + 1, importId,
                                         QStringLiteral("fill"))));
    expectStaleRequest(
        model.setMaterial(model.currentPath(), revision + 1, importId,
                          model.defaultMaterial().value(QStringLiteral("id")).toString()));
    expectStaleRequest(
        model.setFillSettings(model.currentPath(), revision + 1, importId,
                              settings.value(QStringLiteral("fillSettings")).toMap()));
    expectStaleRequest(model.setGateLocationSettings(
        model.currentPath(), revision + 1, importId,
        settings.value(QStringLiteral("gateLocationSettings")).toMap()));
    EXPECT_FALSE(model.materialConfirmationPending());
    EXPECT_FALSE(model.fillSettingsConfirmationPending());
    EXPECT_FALSE(model.gateLocationSettingsConfirmationPending());
    EXPECT_EQ(materialFinished.count(), 0);
    EXPECT_EQ(fillFinished.count(), 0);
    EXPECT_EQ(gateFinished.count(), 0);
    EXPECT_EQ(model.planSettings(), settings);
    EXPECT_EQ(model.mesh_snapshot(), mesh);

    EXPECT_FALSE(finish_project_operation(
        model, model.openProject(fixture.filePath(QStringLiteral("missing.panta")))));
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.file_missing"));
    EXPECT_EQ(model.errorCategory(), QStringLiteral("missing"));
    EXPECT_EQ(model.planSettings(), settings);
    EXPECT_EQ(model.mesh_snapshot(), mesh);
    EXPECT_EQ(model.openDocuments(), documents);

    // 临时把资产目录替换为普通文件，稳定触发 sidecar 目录创建失败。
    const QString projectRoot = QFileInfo(model.currentPath()).absolutePath();
    const QString assetsDirectory = projectRoot + QStringLiteral("/assets");
    const QString parkedAssetsDirectory = projectRoot + QStringLiteral("/assets-parked");
    ASSERT_TRUE(QDir().rename(assetsDirectory, parkedAssetsDirectory));
    QFile assetsBlocker(assetsDirectory);
    ASSERT_TRUE(assetsBlocker.open(QIODevice::WriteOnly));
    assetsBlocker.write("not a directory");
    assetsBlocker.close();
    ASSERT_TRUE(prepare_stl_import(model, sourcePath));
    QSignalSpy importFinished(&model, &ProjectViewModel::projectImportFinished);
    ASSERT_TRUE(model.beginImportPart(sourcePath, QStringLiteral("millimeters"), false));
    QTRY_COMPARE(importFinished.count(), 1);
    EXPECT_FALSE(importFinished.at(0).at(1).toBool());
    EXPECT_FALSE(importFinished.at(0).at(2).toBool());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_asset_write_failed"));
    EXPECT_EQ(model.errorCategory(), QStringLiteral("io"));
    EXPECT_EQ(imported.count(), 0);
    EXPECT_EQ(model.planSettings(), settings);
    EXPECT_EQ(model.mesh_snapshot(), mesh);
    EXPECT_EQ(model.importedPartNames(), parts);
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    EXPECT_EQ(manifest.readAll(), before);
    manifest.close();
    ASSERT_TRUE(QFile::remove(assetsDirectory));
    ASSERT_TRUE(QDir().rename(parkedAssetsDirectory, assetsDirectory));

    ASSERT_TRUE(model.inspectPart(sourcePath));
    EXPECT_TRUE(model.importPreviewPending());
    QTRY_VERIFY(!model.importPreviewPending());
    EXPECT_TRUE(model.error().isEmpty());
    EXPECT_TRUE(model.errorCode().isEmpty());
    EXPECT_TRUE(model.errorCategory().isEmpty());
    EXPECT_TRUE(model.errorDetail().isEmpty());
    EXPECT_TRUE(model.importPreviewReady());
}

TEST(ProjectViewModelExternalSyncTest, PreviewsImportsAndPersistsLatestRecord) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid sample\n"
                           "facet normal 0 0 1\n"
                           " outer loop\n"
                           "  vertex 0 0 0\n"
                           "  vertex 1 0 0\n"
                           "  vertex 0 1 0\n"
                           " endloop\n"
                           "endfacet\n"
                           "endsolid sample\n"),
              0);
    source.close();

    ProjectViewModel view_model;
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));
    EXPECT_TRUE(view_model.importedPartNames().isEmpty());
    ASSERT_TRUE(view_model.inspectPart(sourcePath));
    EXPECT_TRUE(view_model.importPreviewPending());
    QTRY_VERIFY(!view_model.importPreviewPending());
    EXPECT_TRUE(view_model.importPreviewReady());
    EXPECT_EQ(view_model.importPreviewName(), QStringLiteral("sample.stl"));
    EXPECT_EQ(view_model.importPreviewDimensions(), QStringLiteral("1.00 × 1.00 × 0.00"));
    EXPECT_EQ(view_model.importPreviewTriangleCount(), 1U);

    ASSERT_TRUE(commit_stl_import(view_model, sourcePath, QStringLiteral("millimeters"), true));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    EXPECT_EQ(view_model.importedPartNames(), QStringList{QStringLiteral("sample")});
    const auto mesh = view_model.mesh_snapshot();
    ASSERT_NE(mesh, nullptr);
    EXPECT_EQ(mesh->vertices.size(), 3U);
    EXPECT_EQ(mesh->vertices[1], (std::array<double, 3>{1.0, 0.0, 0.0}));

    const auto firstPlan = view_model.planSettings();
    QSignalSpy planChanged(&view_model, &ProjectViewModel::planSettingsChanged);
    EXPECT_EQ(firstPlan.value(QStringLiteral("meshType")).toString(), QString{});
    ASSERT_TRUE(finish_project_operation(
        view_model,
        view_model.setAnalysisSequence(
            view_model.currentPath(), firstPlan.value(QStringLiteral("revision")).toULongLong(),
            firstPlan.value(QStringLiteral("importId")).toString(), QStringLiteral("fill-pack"))));
    EXPECT_EQ(view_model.planSettings().value(QStringLiteral("sequenceId")).toString(),
              QStringLiteral("fill-pack"));
    EXPECT_EQ(planChanged.count(), 1);

    const QString secondSourcePath =
        QDir(fixture.path()).filePath(QStringLiteral("sample-second.stl"));
    ASSERT_TRUE(QFile::copy(sourcePath, secondSourcePath));
    ASSERT_TRUE(import_stl(view_model, secondSourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    EXPECT_EQ(view_model.importedPartNames(),
              QStringList({QStringLiteral("sample"), QStringLiteral("sample-second")}));

    EXPECT_EQ(view_model.planSettings().value(QStringLiteral("meshType")).toString(), QString{});
    EXPECT_EQ(view_model.planSettings().value(QStringLiteral("sequenceId")).toString(),
              QStringLiteral("fill"));
    view_model.activateDocument(firstPlan.value(QStringLiteral("importId")).toString());
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    EXPECT_EQ(view_model.planSettings().value(QStringLiteral("meshType")).toString(), QString{});
    EXPECT_EQ(view_model.planSettings().value(QStringLiteral("sequenceId")).toString(),
              QStringLiteral("fill-pack"));
    view_model.activateDocument(QStringLiteral("welcome"));
    EXPECT_EQ(view_model.planSettings().value(QStringLiteral("meshType")).toString(), QString{});

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(view_model.currentPath())));
    EXPECT_EQ(reopened.importedPartNames(),
              QStringList({QStringLiteral("sample"), QStringLiteral("sample-second")}));
    // 打开工程只读清单（073/080）：已保存网格须经只读 FSM 激活异步恢复，
    // 重开后视口快照为空；记录投影与修订不变。
    const auto reopened_mesh = reopened.mesh_snapshot();
    EXPECT_EQ(reopened_mesh, nullptr);

    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Truncate | QIODevice::Text));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 2 0 0\nvertex 0 1 0\n"), 0);
    source.close();
    QSignalSpy mesh_changed(&view_model, &panta::visualization::MeshSource::meshChanged);
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    EXPECT_EQ(view_model.importedPartNames(),
              QStringList({QStringLiteral("sample"), QStringLiteral("sample-second"),
                           QStringLiteral("sample")}));
    EXPECT_EQ(mesh_changed.count(), 2);
    const auto replacement = view_model.mesh_snapshot();
    ASSERT_NE(replacement, nullptr);
    EXPECT_EQ(replacement->vertices[1], (std::array<double, 3>{2.0, 0.0, 0.0}));
    EXPECT_EQ(mesh->vertices[1], (std::array<double, 3>{1.0, 0.0, 0.0}));
    ASSERT_TRUE(view_model.inspectPart(sourcePath));
    EXPECT_TRUE(view_model.importPreviewPending());
    QTRY_VERIFY(!view_model.importPreviewPending());
    ASSERT_TRUE(view_model.inspectPart(fixture.filePath(QStringLiteral("missing.stl"))));
    QTRY_VERIFY(!view_model.importPreviewPending());
    EXPECT_EQ(view_model.errorCode(), QStringLiteral("project.import_file_missing"));
    EXPECT_FALSE(view_model.importPreviewReady());
    EXPECT_EQ(view_model.importedPartNames().size(), 3);
}

TEST(ProjectViewModelExternalSyncTest,
     PreviewCancellationReplacementAndProjectSwitchIgnoreOldResults) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto a = fixture.filePath(QStringLiteral("a.stl"));
    const auto b = fixture.filePath(QStringLiteral("b.stl"));
    for (const auto& path : {a, b}) {
        QFile source(path);
        ASSERT_TRUE(source.open(QIODevice::WriteOnly));
        ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    }
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Demo"), fixture.path())));
    const auto plan = model.planSettings();
    QSignalSpy finished(&model, &ProjectViewModel::importPreviewFinished);
    ASSERT_TRUE(model.inspectPart(a));
    EXPECT_TRUE(model.importPreviewPending());
    EXPECT_FALSE(model.importPreviewReady());
    model.cancelImportPreview();
    EXPECT_FALSE(model.importPreviewPending());
    EXPECT_FALSE(model.importPreviewReady());
    ASSERT_TRUE(model.inspectPart(a));
    ASSERT_TRUE(model.inspectPart(b));
    QTRY_VERIFY(!model.importPreviewPending());
    ASSERT_TRUE(model.importPreviewReady());
    EXPECT_EQ(model.importPreviewName(), QStringLiteral("b.stl"));
    ASSERT_EQ(finished.count(), 1);
    EXPECT_TRUE(finished.at(0).at(1).toBool());
    EXPECT_EQ(model.planSettings(), plan);
    EXPECT_TRUE(model.importedPartNames().isEmpty());
    ASSERT_TRUE(model.inspectPart(a));
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Other"), fixture.path())));
    EXPECT_FALSE(model.importPreviewPending());
    EXPECT_FALSE(model.importPreviewReady());
    finished.clear();
    ASSERT_TRUE(model.inspectPart(b));
    QTRY_VERIFY(!model.importPreviewPending());
    EXPECT_EQ(model.importPreviewName(), QStringLiteral("b.stl"));
    EXPECT_EQ(finished.count(), 1);
    EXPECT_EQ(model.currentName(), QStringLiteral("Other"));
}

TEST(ProjectViewModelExternalSyncTest, ConfirmedImportCompletesThroughBackgroundViewModelRequest) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("part.stl"));
    QFile source(path);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(model.inspectPart(path));
    QTRY_VERIFY(!model.importPreviewPending());
    ASSERT_TRUE(model.importPreviewReady());
    QSignalSpy finished(&model, &ProjectViewModel::projectImportFinished);

    ASSERT_TRUE(model.beginImportPart(path, QStringLiteral("millimeters"), false));
    EXPECT_TRUE(model.importPending() || finished.count() == 1);
    QTRY_COMPARE(finished.count(), 1);
    EXPECT_TRUE(finished.at(0).at(1).toBool());
    EXPECT_TRUE(finished.at(0).at(2).toBool());
    EXPECT_FALSE(model.importPending());
    EXPECT_EQ(model.importedPartNames(), QStringList{QStringLiteral("part")});
    EXPECT_EQ(model.openDocuments().size(), 2);
    EXPECT_EQ(model.activeDocumentId(), QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    EXPECT_NE(model.mesh_snapshot(), nullptr);
    EXPECT_EQ(model.errorCode(), QString{});

    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    const auto data = manifest.readAll();
    EXPECT_TRUE(data.contains("\"id\": \"import-1\""));
    EXPECT_TRUE(
        QFile::exists(QDir(fixture.filePath(QStringLiteral("Demo")))
                          .filePath(QStringLiteral("assets/meshes/mesh-import-1-r1.pmesh"))));
}

TEST(ProjectViewModelExternalSyncTest, ImportInteractionStateMachineGatesAndSerializesCommands) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("state-machine.stl"));
    QFile source(path);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("StateMachine"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_NE(interaction, nullptr);

    EXPECT_TRUE(interaction->open());
    EXPECT_TRUE(interaction->open());
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Editing);
    const auto staleSelection = interaction->beginFileSelection();
    ASSERT_NE(staleSelection, 0);
    QTRY_COMPARE(interaction->state(),
                 panta::bridge::ImportInteractionController::State::ChoosingFile);
    interaction->detachWindow();
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Editing);
    EXPECT_TRUE(interaction->open());
    EXPECT_FALSE(interaction->previewFileForSelection(path, staleSelection));

    const auto supersededSelection = interaction->beginFileSelection();
    ASSERT_NE(supersededSelection, 0);
    QTRY_COMPARE(interaction->state(),
                 panta::bridge::ImportInteractionController::State::ChoosingFile);
    EXPECT_TRUE(interaction->close());
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Closed);
    EXPECT_TRUE(interaction->open());
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Editing);
    EXPECT_FALSE(interaction->previewFileForSelection(path, supersededSelection));

    EXPECT_TRUE(interaction->previewFile(path + QStringLiteral(".missing")));
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Editing);
    EXPECT_FALSE(model.error().isEmpty());
    EXPECT_TRUE(interaction->previewFile(path));
    EXPECT_FALSE(interaction->previewFile(path));
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Ready);
    EXPECT_TRUE(interaction->canSubmit());
    const auto cancelledSelection = interaction->beginFileSelection();
    ASSERT_NE(cancelledSelection, 0);
    QTRY_COMPARE(interaction->state(),
                 panta::bridge::ImportInteractionController::State::ChoosingFile);
    EXPECT_TRUE(interaction->cancelFileSelection(cancelledSelection));
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Ready);
    const auto selectedPath = interaction->sourcePath();
    EXPECT_TRUE(interaction->open());
    EXPECT_EQ(interaction->sourcePath(), selectedPath);
    EXPECT_EQ(interaction->state(), panta::bridge::ImportInteractionController::State::Ready);

    EXPECT_TRUE(interaction->submit());
    EXPECT_FALSE(interaction->submit());
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Closed);
    EXPECT_EQ(model.importedPartNames(), QStringList{QStringLiteral("state-machine")});
    EXPECT_FALSE(model.importPending());
}

TEST(ProjectViewModelExternalSyncTest, ImportProjectionRefreshFailureDoesNotRepeatCommittedImport) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("projection-failure.stl"));
    QFile source(path);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();

    ImportProjectionFailureViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("ProjectionFailure"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_NE(interaction, nullptr);
    ASSERT_TRUE(interaction->open());
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Editing);
    ASSERT_TRUE(interaction->previewFile(path));
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Ready);

    QSignalSpy finished(&model, &ProjectViewModel::projectImportFinished);
    ASSERT_TRUE(finished.isValid());
    ASSERT_TRUE(interaction->submit());
    EXPECT_FALSE(interaction->submit());
    QTRY_COMPARE(interaction->state(),
                 panta::bridge::ImportInteractionController::State::ProjectionRefreshFailed);
    ASSERT_EQ(finished.count(), 1);
    EXPECT_TRUE(finished.at(0).at(1).toBool());
    EXPECT_FALSE(finished.at(0).at(2).toBool());
    EXPECT_EQ(model.refreshAttempts, 2);
    EXPECT_FALSE(interaction->canSubmit());
    EXPECT_FALSE(interaction->submit());

    const QString projectPath = model.currentPath();
    QFile manifest(projectPath);
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    EXPECT_TRUE(manifest.readAll().contains("projection-failure"));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(
        reopened, reopened.openProjectUrl(QUrl::fromLocalFile(projectPath))));
    EXPECT_EQ(reopened.importedPartNames(), QStringList{QStringLiteral("projection-failure")});
}

TEST(ProjectViewModelTest, ImportInteractionQueuesOpenBeforeStateMachineStarts) {
    ProjectViewModel model;
    auto* interaction = model.importInteraction();
    ASSERT_NE(interaction, nullptr);
    QSignalSpy closed(interaction, &panta::bridge::ImportInteractionController::closed);
    ASSERT_TRUE(closed.isValid());

    EXPECT_TRUE(interaction->open());
    QTRY_COMPARE(interaction->state(), panta::bridge::ImportInteractionController::State::Editing);
    EXPECT_EQ(closed.count(), 0);
}

TEST(ProjectViewModelTest, ImportInteractionQueuesCloseDuringPendingOpen) {
    ProjectViewModel model;
    auto* interaction = model.importInteraction();
    ASSERT_NE(interaction, nullptr);
    QSignalSpy closed(interaction, &panta::bridge::ImportInteractionController::closed);
    ASSERT_TRUE(closed.isValid());

    EXPECT_TRUE(interaction->open());
    EXPECT_TRUE(interaction->close());
    EXPECT_FALSE(interaction->open());
    QTRY_COMPARE(closed.count(), 1);
    EXPECT_EQ(interaction->state(), panta::bridge::ImportInteractionController::State::Closed);
}

TEST(ProjectViewModelExternalSyncTest, PreviewNotificationsCanReplaceOrCancelTheCompletedRequest) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("preview.stl"));
    QFile source(path);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();
    ProjectViewModel model;
    QSignalSpy finished(&model, &ProjectViewModel::importPreviewFinished);
    bool replaced = false;
    const auto replacement =
        QObject::connect(&model, &ProjectViewModel::importPreviewChanged, &model, [&] {
            if (!replaced && model.importPreviewReady()) {
                replaced = true;
                EXPECT_TRUE(model.inspectPart(path));
            }
        });
    ASSERT_TRUE(model.inspectPart(path));
    QTRY_VERIFY(!model.importPreviewPending());
    EXPECT_TRUE(replaced);
    EXPECT_TRUE(model.importPreviewReady());
    EXPECT_EQ(finished.count(), 1);
    QObject::disconnect(replacement);
    const auto cancellation =
        QObject::connect(&model, &ProjectViewModel::errorChanged, &model, [&] {
            if (!model.errorCode().isEmpty())
                model.cancelImportPreview();
        });
    ASSERT_TRUE(model.inspectPart(fixture.filePath(QStringLiteral("missing.stl"))));
    QTRY_VERIFY(!model.errorCode().isEmpty());
    EXPECT_FALSE(model.importPreviewPending());
    EXPECT_FALSE(model.importPreviewReady());
    EXPECT_EQ(finished.count(), 1);
    QObject::disconnect(cancellation);
}

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    const auto arguments = QCoreApplication::arguments();
    if (arguments.contains(QStringLiteral("--output")) &&
        arguments.contains(QStringLiteral("--case"))) {
        return simulate_fill_process(arguments);
    }
    ::testing::InitGoogleTest(&argc, argv);
    const int result = RUN_ALL_TESTS();
    panta::bridge::FillController::finishBackgroundWork();
    return result;
}

TEST(ProjectViewModelExternalSyncTest, DocumentTabsFollowWelcomeImportAndClose) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid sample\n"
                           "facet normal 0 0 1\n"
                           " outer loop\n"
                           "  vertex 0 0 0\n"
                           "  vertex 1 0 0\n"
                           "  vertex 0 1 0\n"
                           " endloop\n"
                           "endfacet\n"
                           "endsolid sample\n"),
              0);
    source.close();

    ProjectViewModel view_model;
    QSignalSpy documentsChanged(&view_model, &ProjectViewModel::documentsChanged);
    QSignalSpy activeChanged(&view_model, &ProjectViewModel::activeDocumentChanged);
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));

    // 进入工程工作区：默认只有就绪 Welcome 且为活动文档。
    EXPECT_EQ(view_model.openDocuments().size(), 1);
    const auto welcome = view_model.openDocuments().front().toMap();
    EXPECT_EQ(welcome[QStringLiteral("id")].toString(), QStringLiteral("welcome"));
    EXPECT_EQ(welcome[QStringLiteral("state")].toString(), QStringLiteral("ready"));
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("welcome"));
    EXPECT_EQ(view_model.activeDocumentTitle(), QStringLiteral("Welcome"));
    EXPECT_EQ(view_model.mesh_snapshot(), nullptr);

    // 导入成功：自动新增并激活就绪导入页签，快照复用导入产物。
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    ASSERT_EQ(view_model.openDocuments().size(), 2);
    const auto imported = view_model.openDocuments()[1].toMap();
    EXPECT_EQ(imported[QStringLiteral("id")].toString(), QStringLiteral("import-1"));
    EXPECT_EQ(imported[QStringLiteral("state")].toString(), QStringLiteral("ready"));
    EXPECT_EQ(imported[QStringLiteral("title")].toString(), QStringLiteral("sample"));
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("import-1"));
    EXPECT_EQ(view_model.activeDocumentTitle(), QStringLiteral("sample"));
    EXPECT_EQ(activeChanged.count(), 2);
    EXPECT_NE(view_model.mesh_snapshot(), nullptr);

    // 关闭非活动 Welcome：不改变当前视口。
    documentsChanged.clear();
    view_model.closeDocument(QStringLiteral("welcome"));
    EXPECT_EQ(documentsChanged.count(), 1);
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("import-1"));
    EXPECT_NE(view_model.mesh_snapshot(), nullptr);

    // 关闭最后一个活动页签后进入空白视口。
    view_model.closeDocument(QStringLiteral("import-1"));
    EXPECT_EQ(view_model.openDocuments().size(), 0);
    EXPECT_EQ(view_model.activeDocumentId(), QString{});
    EXPECT_EQ(view_model.mesh_snapshot(), nullptr);
}

TEST(ProjectViewModelExternalSyncTest, ReorderingAndClosingDocumentsPreservesActiveMeshSelection) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid sample\n"
                           "facet normal 0 0 1\n"
                           " outer loop\n"
                           "  vertex 0 0 0\n"
                           "  vertex 1 0 0\n"
                           "  vertex 0 1 0\n"
                           " endloop\n"
                           "endfacet\n"
                           "endsolid sample\n"),
              0);
    source.close();

    ProjectViewModel view_model;
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));

    view_model.activateDocument(QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    const auto first_mesh = view_model.mesh_snapshot();
    ASSERT_NE(first_mesh, nullptr);
    view_model.activateDocument(QStringLiteral("import-2"));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    const auto second_mesh = view_model.mesh_snapshot();
    ASSERT_NE(second_mesh, nullptr);
    ASSERT_NE(first_mesh.get(), second_mesh.get());

    // 拖拽改变显示顺序时，活动身份及视口快照仍按稳定 ID 保持。
    view_model.moveDocument(2, 0);
    const auto reordered = view_model.openDocuments();
    ASSERT_EQ(reordered.size(), 3);
    EXPECT_EQ(reordered[0].toMap()[QStringLiteral("id")].toString(), QStringLiteral("import-2"));
    EXPECT_EQ(reordered[1].toMap()[QStringLiteral("id")].toString(), QStringLiteral("welcome"));
    EXPECT_EQ(reordered[2].toMap()[QStringLiteral("id")].toString(), QStringLiteral("import-1"));
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("import-2"));
    EXPECT_EQ(view_model.mesh_snapshot().get(), second_mesh.get());

    // 关闭非活动页签不改变场景；关闭活动页签优先激活右邻就绪文档。
    view_model.closeDocument(QStringLiteral("welcome"));
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("import-2"));
    EXPECT_EQ(view_model.mesh_snapshot().get(), second_mesh.get());
    view_model.closeDocument(QStringLiteral("import-2"));
    ASSERT_TRUE(wait_for_active_mesh(view_model, QStringLiteral("import-1")));
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("import-1"));
    EXPECT_NE(view_model.mesh_snapshot().get(), first_mesh.get());
    EXPECT_EQ(view_model.mesh_snapshot()->vertices, first_mesh->vertices);

    view_model.closeDocument(QStringLiteral("import-1"));
    EXPECT_TRUE(view_model.activeDocumentId().isEmpty());
    EXPECT_TRUE(view_model.openDocuments().isEmpty());
    EXPECT_EQ(view_model.mesh_snapshot(), nullptr);
}

TEST(ProjectViewModelExternalSyncTest, ReopenLoadsWelcomeOnlyAndActivatesSavedRecordOnDemand) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid sample\n"
                           "facet normal 0 0 1\n"
                           " outer loop\n"
                           "  vertex 0 0 0\n"
                           "  vertex 2 0 0\n"
                           "  vertex 0 1 0\n"
                           " endloop\n"
                           "endfacet\n"
                           "endsolid sample\n"),
              0);
    source.close();

    ProjectViewModel view_model;
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    ASSERT_TRUE(finish_project_operation(view_model, view_model.saveProject()));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(view_model.currentPath())));
    // 重开工程只保留 Welcome 页签；不继承旧会话活动文档。
    EXPECT_EQ(reopened.openDocuments().size(), 1);
    EXPECT_EQ(reopened.activeDocumentId(), QStringLiteral("welcome"));
    EXPECT_EQ(reopened.mesh_snapshot(), nullptr);

    // 点击工程树未打开记录：Loading 页签先建立，激活仍由成功结果驱动。
    reopened.openImportRecord(QStringLiteral("import-1"));
    ASSERT_EQ(reopened.openDocuments().size(), 2);
    const auto loading = reopened.openDocuments()[1].toMap();
    EXPECT_EQ(loading[QStringLiteral("id")].toString(), QStringLiteral("import-1"));
    EXPECT_EQ(reopened.activeDocumentId(), QStringLiteral("welcome"));
    QTRY_COMPARE(reopened.openDocuments()[1].toMap()[QStringLiteral("state")].toString(),
                 QStringLiteral("ready"));
    QTRY_COMPARE(reopened.activeDocumentId(), QStringLiteral("import-1"));
    QTRY_VERIFY(reopened.mesh_snapshot() != nullptr);
    EXPECT_EQ(reopened.mesh_snapshot()->vertices.size(), 3U);

    // 未知记录同步拒绝，不建页签。
    const auto before = reopened.openDocuments().size();
    reopened.openImportRecord(QStringLiteral("import-99"));
    EXPECT_EQ(reopened.openDocuments().size(), before);

    // 关闭 Welcome 和网格页签后从空白视口重新打开，不依赖占位页签存在。
    reopened.closeDocument(QStringLiteral("import-1"));
    EXPECT_EQ(reopened.openDocuments().size(), 1);
    EXPECT_EQ(reopened.activeDocumentId(), QStringLiteral("welcome"));
    reopened.closeDocument(QStringLiteral("welcome"));
    EXPECT_TRUE(reopened.openDocuments().isEmpty());
    EXPECT_TRUE(reopened.activeDocumentId().isEmpty());
    EXPECT_FALSE(reopened.placeholder_visible());
    reopened.openImportRecord(QStringLiteral("import-1"));
    QTRY_COMPARE(reopened.activeDocumentId(), QStringLiteral("import-1"));
    QTRY_VERIFY(reopened.mesh_snapshot() != nullptr);
}

TEST(ProjectViewModelExternalSyncTest,
     DuplicateImportOrdinalsFollowImportOrderAcrossActivationAndClose) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("part.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    source.close();

    ProjectViewModel project;
    ASSERT_TRUE(finish_project_operation(
        project, project.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(project, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(project, project.activeDocumentId()));
    ASSERT_TRUE(import_stl(project, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(project, project.activeDocumentId()));
    ASSERT_TRUE(finish_project_operation(project, project.saveProject()));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(project.currentPath())));
    reopened.openImportRecord(QStringLiteral("import-2"));
    QTRY_COMPARE(reopened.activeDocumentId(), QStringLiteral("import-2"));
    reopened.openImportRecord(QStringLiteral("import-1"));
    QTRY_COMPARE(reopened.activeDocumentId(), QStringLiteral("import-1"));

    const auto ordinal_for = [&reopened](const QString& id) {
        for (const auto& entry : reopened.openDocuments()) {
            const auto document = entry.toMap();
            if (document.value(QStringLiteral("id")).toString() == id) {
                return qMakePair(document.value(QStringLiteral("displayOrdinal")).toInt(),
                                 document.value(QStringLiteral("displayCount")).toInt());
            }
        }
        return qMakePair(0, 0);
    };
    EXPECT_EQ(ordinal_for(QStringLiteral("import-1")), qMakePair(1, 2));
    EXPECT_EQ(ordinal_for(QStringLiteral("import-2")), qMakePair(2, 2));

    reopened.closeDocument(QStringLiteral("import-1"));
    EXPECT_EQ(ordinal_for(QStringLiteral("import-2")), qMakePair(2, 2));
}

TEST(ProjectViewModelExternalSyncTest,
     ClosedDocumentsReleaseTheirMeshSnapshotsAfterRepeatedSwitching) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid sample\n"
                           "facet normal 0 0 1\n"
                           " outer loop\n"
                           "  vertex 0 0 0\n"
                           "  vertex 1 0 0\n"
                           "  vertex 0 1 0\n"
                           " endloop\n"
                           "endfacet\n"
                           "endsolid sample\n"),
              0);
    source.close();

    ProjectViewModel view_model;
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    const std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> first_snapshot =
        view_model.mesh_snapshot();
    ASSERT_FALSE(first_snapshot.expired());

    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    const std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> second_snapshot =
        view_model.mesh_snapshot();
    ASSERT_FALSE(second_snapshot.expired());
    EXPECT_TRUE(first_snapshot.expired());

    for (int round = 0; round < 32; ++round) {
        view_model.activateDocument(QStringLiteral("import-1"));
        ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
        ASSERT_NE(view_model.mesh_snapshot(), nullptr);
        EXPECT_TRUE(second_snapshot.expired());
        view_model.activateDocument(QStringLiteral("import-2"));
        ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
        ASSERT_NE(view_model.mesh_snapshot(), nullptr);
        EXPECT_TRUE(first_snapshot.expired());
    }
    EXPECT_TRUE(first_snapshot.expired());
    EXPECT_TRUE(second_snapshot.expired());

    view_model.closeDocument(QStringLiteral("import-1"));
    EXPECT_TRUE(first_snapshot.expired());
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("import-2"));
    EXPECT_NE(view_model.mesh_snapshot(), nullptr);

    const std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> active_snapshot =
        view_model.mesh_snapshot();
    view_model.closeDocument(QStringLiteral("import-2"));
    EXPECT_TRUE(active_snapshot.expired());
    EXPECT_EQ(view_model.activeDocumentId(), QStringLiteral("welcome"));
    EXPECT_EQ(view_model.mesh_snapshot(), nullptr);
}

TEST(ProjectViewModelExternalSyncTest, ClosingLastTabFlipsPlaceholderVisibility) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    ProjectViewModel view_model;
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));

    EXPECT_TRUE(view_model.placeholder_visible());
    view_model.closeDocument(QStringLiteral("welcome"));

    EXPECT_FALSE(view_model.placeholder_visible());
    EXPECT_TRUE(view_model.activeDocumentId().isEmpty());
    EXPECT_EQ(view_model.mesh_snapshot(), nullptr);
}

TEST(ProjectViewModelExternalSyncTest, FailedLoadRetainsTabAndCloseReleasesActivationState) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());

    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("sample.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid sample\n"
                           "facet normal 0 0 1\n"
                           " outer loop\n"
                           "  vertex 0 0 0\n"
                           "  vertex 1 0 0\n"
                           "  vertex 0 1 0\n"
                           " endloop\n"
                           "endfacet\n"
                           "endsolid sample\n"),
              0);
    source.close();

    ProjectViewModel view_model;
    ASSERT_TRUE(finish_project_operation(
        view_model, view_model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(view_model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(view_model, view_model.activeDocumentId()));
    ASSERT_TRUE(finish_project_operation(view_model, view_model.saveProject()));
    const auto assetPath = QDir(QFileInfo(view_model.currentPath()).absolutePath())
                               .filePath(QStringLiteral("assets/meshes/mesh-import-1-r1.pmesh"));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(view_model.currentPath())));

    // 资产损坏 → 加载失败：页签保留 Failed 态并携带原因，视口保持 Welcome。
    ASSERT_TRUE(QFile::rename(assetPath, assetPath + QStringLiteral(".bak")));
    reopened.openImportRecord(QStringLiteral("import-1"));
    QTRY_COMPARE(reopened.openDocuments().size(), 2);
    QTRY_COMPARE(reopened.openDocuments()[1].toMap()[QStringLiteral("state")].toString(),
                 QStringLiteral("failed"));
    EXPECT_EQ(reopened.openDocuments()[1].toMap()[QStringLiteral("message")].toString(),
              QStringLiteral("The saved mesh asset is missing from the project package."));
    const auto diagnostic =
        reopened.openDocuments()[1].toMap().value(QStringLiteral("diagnostic")).toMap();
    EXPECT_EQ(diagnostic.value(QStringLiteral("code")).toString(),
              QStringLiteral("project.asset_missing"));
    EXPECT_EQ(diagnostic.value(QStringLiteral("category")).toString(), QStringLiteral("missing"));
    EXPECT_FALSE(diagnostic.value(QStringLiteral("detail")).toString().isEmpty());
    EXPECT_EQ(reopened.activeDocumentId(), QStringLiteral("welcome"));
    EXPECT_EQ(reopened.mesh_snapshot(), nullptr);

    // 关闭 Failed 页签：释放激活簿记，页签栏回到仅 Welcome。
    reopened.closeDocument(QStringLiteral("import-1"));
    EXPECT_EQ(reopened.openDocuments().size(), 1);
    EXPECT_EQ(reopened.activeDocumentId(), QStringLiteral("welcome"));

    // 资产恢复后重新打开：新 attempt 加载成功并激活。
    ASSERT_TRUE(QFile::rename(assetPath + QStringLiteral(".bak"), assetPath));
    reopened.openImportRecord(QStringLiteral("import-1"));
    QTRY_COMPARE(reopened.activeDocumentId(), QStringLiteral("import-1"));
    QTRY_VERIFY(reopened.mesh_snapshot() != nullptr);
    EXPECT_EQ(reopened.mesh_snapshot()->vertices.size(), 3U);
    EXPECT_TRUE(
        reopened.openDocuments()[1].toMap().value(QStringLiteral("diagnostic")).toMap().isEmpty());
}

TEST(ProjectViewModelExternalSyncTest, FillSettingsConfirmAsynchronouslyAndReopenFromRust) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const QString sourcePath = QDir(fixture.path()).filePath(QStringLiteral("part.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly | QIODevice::Text));
    ASSERT_GT(source.write("solid case\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 "
                           "0\nvertex 0 1 0\nendloop\nendfacet\nendsolid case\n"),
              0);
    source.close();
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(model, model.activeDocumentId()));
    const auto initial = model.planSettings();
    auto candidate = initial.value(QStringLiteral("fillSettings")).toMap();
    candidate.insert(QStringLiteral("meltTemperature"), 235.0);
    QSignalSpy finished(&model, &ProjectViewModel::fillSettingsConfirmationFinished);
    ASSERT_TRUE(model.setFillSettings(
        model.currentPath(), model.planSettings().value(QStringLiteral("revision")).toULongLong(),
        initial.value(QStringLiteral("importId")).toString(), candidate));
    EXPECT_TRUE(model.fillSettingsConfirmationPending());
    EXPECT_EQ(model.planSettings(), initial);
    EXPECT_FALSE(model.setFillSettings(
        model.currentPath(), model.planSettings().value(QStringLiteral("revision")).toULongLong(),
        initial.value(QStringLiteral("importId")).toString(), candidate));
    QTRY_VERIFY(!finished.isEmpty());
    ASSERT_EQ(finished.count(), 1);
    EXPECT_TRUE(finished.at(0).at(0).toBool());
    EXPECT_FALSE(model.fillSettingsConfirmationPending());
    EXPECT_TRUE(model.planSettings().value(QStringLiteral("fillSettingsConfirmed")).toBool());
    EXPECT_EQ(model.planSettings().value(QStringLiteral("fillSettings")).toMap(), candidate);
    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(
        reopened, reopened.openProjectUrl(QUrl::fromLocalFile(model.currentPath()))));
    expect_same_plan_settings(reopened.planSettings(), model.planSettings());
    candidate.insert(QStringLiteral("flowRate"), -1.0);
    ASSERT_TRUE(model.setFillSettings(
        model.currentPath(), model.planSettings().value(QStringLiteral("revision")).toULongLong(),
        initial.value(QStringLiteral("importId")).toString(), candidate));
    QTRY_COMPARE(finished.count(), 2);
    EXPECT_FALSE(finished.at(1).at(0).toBool());
    EXPECT_FALSE(model.fillSettingsConfirmationPending());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.manifest_invalid"));
    EXPECT_EQ(model.errorCategory(), QStringLiteral("format"));
    EXPECT_FALSE(model.errorDetail().isEmpty());
    expect_same_plan_settings(reopened.planSettings(), model.planSettings());

    candidate = model.planSettings().value(QStringLiteral("fillSettings")).toMap();
    candidate.insert(QStringLiteral("meltTemperature"), 240.0);
    ASSERT_TRUE(model.setFillSettings(
        model.currentPath(), model.planSettings().value(QStringLiteral("revision")).toULongLong(),
        initial.value(QStringLiteral("importId")).toString(), candidate));
    QTRY_COMPARE(finished.count(), 3);
    ASSERT_EQ(finished.count(), 3);
    EXPECT_TRUE(finished.at(2).at(0).toBool());
    EXPECT_FALSE(model.fillSettingsConfirmationPending());
    EXPECT_TRUE(model.errorCode().isEmpty());
    EXPECT_TRUE(model.errorCategory().isEmpty());
    EXPECT_TRUE(model.errorDetail().isEmpty());
}
