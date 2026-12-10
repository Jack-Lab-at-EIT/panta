/// ProjectViewModel 回归：工程命令、错误映射及视口文档生命周期。

#include "fill_controller.hpp"
#include "import_interaction_controller.hpp"
#include "mesh_frame_tracker.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta/visualization/render_scene.hpp"
#include "project_operation_helpers.hpp"
#include "project_view_model.hpp"
#include <QColor>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLocale>
#include <QMap>
#include <QPair>
#include <QScopeGuard>
#include <QSignalSpy>
#include <QString>
#include <QTemporaryDir>
#include <QTextStream>
#include <QTimer>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtestsupport_core.h>
#include <QtEnvironmentVariables>
#include <QtTest/qtest.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <functional>
#include <future>
#include <gtest/gtest.h>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#include <system_error>
#include <thread>
#include <utility>
#include <vector>
#ifdef Q_OS_UNIX
#include <sys/stat.h>
#endif
#include "bridge_test_helpers.hpp"
#include <qtestcase.h>

using panta::bridge::ProjectViewModel;
using panta::test::commit_stl_import;
using panta::test::finish_project_operation;
using panta::test::import_stl;
using panta::test::prepare_stl_import;
using panta::test::wait_for_active_mesh;

using panta::test::bridge::HeldBackgroundViewModel;
using panta::test::bridge::select_solid_mesh;
using panta::test::bridge::write_fixture_file;

namespace {

constexpr auto kClosedTetrahedron = "vertex 10 0 0\nvertex 0 10 0\nvertex 0 0 10\n"
                                    "vertex 0 0 0\nvertex 0 0 10\nvertex 0 10 0\n"
                                    "vertex 0 0 0\nvertex 10 0 0\nvertex 0 0 10\n"
                                    "vertex 0 0 0\nvertex 0 10 0\nvertex 10 0 0\n";

bool write_subdivided_sphere_stl(const QString& path) {
    using Point = std::array<double, 3>;
    using Triangle = std::array<std::size_t, 3>;
    std::vector<Point> points{{1., 0., 0.},  {-1., 0., 0.}, {0., 1., 0.},
                              {0., -1., 0.}, {0., 0., 1.},  {0., 0., -1.}};
    std::vector<Triangle> triangles{{4, 0, 2}, {4, 2, 1}, {4, 1, 3}, {4, 3, 0},
                                    {5, 2, 0}, {5, 1, 2}, {5, 3, 1}, {5, 0, 3}};
    const auto orient_outward = [&points](Triangle& triangle) {
        const auto& a = points[triangle[0]];
        const auto& b = points[triangle[1]];
        const auto& c = points[triangle[2]];
        const std::array<double, 3> ab{b[0] - a[0], b[1] - a[1], b[2] - a[2]};
        const std::array<double, 3> ac{c[0] - a[0], c[1] - a[1], c[2] - a[2]};
        const auto cross =
            std::array<double, 3>{ab[1] * ac[2] - ab[2] * ac[1], ab[2] * ac[0] - ab[0] * ac[2],
                                  ab[0] * ac[1] - ab[1] * ac[0]};
        const double direction = cross[0] * (a[0] + b[0] + c[0]) + cross[1] * (a[1] + b[1] + c[1]) +
                                 cross[2] * (a[2] + b[2] + c[2]);
        if (direction < 0.0)
            std::swap(triangle[1], triangle[2]);
    };
    for (auto& triangle : triangles)
        orient_outward(triangle);
    for (int subdivision = 0; subdivision < 2; ++subdivision) {
        std::map<std::pair<std::size_t, std::size_t>, std::size_t> midpoints;
        const auto midpoint = [&points, &midpoints](std::size_t first, std::size_t second) {
            const auto key = std::minmax(first, second);
            if (const auto found = midpoints.find(key); found != midpoints.end())
                return found->second;
            const auto& a = points[first];
            const auto& b = points[second];
            Point point{a[0] + b[0], a[1] + b[1], a[2] + b[2]};
            const double length = std::hypot(point[0], point[1], point[2]);
            for (double& coordinate : point)
                coordinate /= length;
            const auto index = points.size();
            points.push_back(point);
            midpoints.emplace(key, index);
            return index;
        };
        std::vector<Triangle> refined;
        refined.reserve(triangles.size() * 4);
        for (const auto& triangle : triangles) {
            const auto a = triangle[0];
            const auto b = triangle[1];
            const auto c = triangle[2];
            const auto ab = midpoint(a, b);
            const auto bc = midpoint(b, c);
            const auto ca = midpoint(c, a);
            refined.insert(refined.end(), {{a, ab, ca}, {ab, b, bc}, {ca, bc, c}, {ab, bc, ca}});
        }
        triangles = std::move(refined);
    }
    std::ostringstream stl;
    stl << "solid sphere\n";
    const auto append_triangle = [&stl](const auto& a, const auto& b, const auto& c) {
        stl << "facet normal 0 0 0\nouter loop\n";
        for (const auto& vertex : {a, b, c})
            stl << "vertex " << vertex[0] << ' ' << vertex[1] << ' ' << vertex[2] << '\n';
        stl << "endloop\nendfacet\n";
    };
    for (const auto& triangle : triangles)
        append_triangle(points[triangle[0]], points[triangle[1]], points[triangle[2]]);
    stl << "endsolid sphere\n";
    const auto contents = stl.str();
    return write_fixture_file(path, QByteArray::fromStdString(contents));
}

bool simulate_fill_on_input_grid(const QFileInfo& caseFile, const QJsonObject& testCase,
                                 const QDir& output) {
    QFile input(caseFile.dir().filePath(testCase.value(QStringLiteral("mesh"))
                                            .toObject()
                                            .value(QStringLiteral("file"))
                                            .toString()));
    if (!input.open(QIODevice::ReadOnly))
        return false;
    const auto mesh = QJsonDocument::fromJson(input.readAll()).object();
    const auto nodes = mesh.value(QStringLiteral("nodes")).toArray();
    const auto tets = mesh.value(QStringLiteral("tetrahedra")).toArray();
    if (nodes.isEmpty() || tets.isEmpty())
        return false;

    QByteArray frame;
    QTextStream xml(&frame, QIODevice::WriteOnly);
    xml.setRealNumberPrecision(17);
    const auto array = [&](const char* type, const char* name, const auto& write) {
        xml << "<DataArray type=\"" << type << "\" Name=\"" << name << "\" format=\"ascii\">";
        write();
        xml << "</DataArray>";
    };
    xml << R"(<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">)"
        << "<UnstructuredGrid><Piece NumberOfPoints=\"" << nodes.size() << "\" NumberOfCells=\""
        << tets.size() << "\"><CellData>";
    const auto pressure = testCase.value(QStringLiteral("pressure_pa")).toDouble();
    const auto constant_cell_data = [&](const char* type, const char* name, double value) {
        array(type, name, [&] {
            for (qsizetype index = 0; index < tets.size(); ++index)
                xml << value << ' ';
        });
    };
    constant_cell_data("Float64", "fill_fraction", 0.75);
    constant_cell_data("Float64", "pressure_gauge_Pa", pressure);
    constant_cell_data("Float64", "temperature_K", 323.15);
    xml << R"(</CellData><Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">)";
    for (const auto& point : nodes) {
        for (const auto& coordinate : point.toArray())
            xml << coordinate.toDouble() << ' ';
    }
    xml << "</DataArray></Points><Cells>";
    array("Int64", "connectivity", [&] {
        for (const auto& cell : tets) {
            for (const auto& index : cell.toArray())
                xml << index.toInteger() << ' ';
        }
    });
    array("Int64", "offsets", [&] {
        for (qsizetype index = 1; index <= tets.size(); ++index)
            xml << 4 * index << ' ';
    });
    constant_cell_data("UInt8", "types", 10);
    xml << "</Cells></Piece></UnstructuredGrid></VTKFile>";
    xml.flush();
    const auto summary =
        QByteArray(R"({"schema":"example.result.v1","status":"completed","completed":true,)") +
        QByteArray(
            R"("all_accepted_steps_converged":true,"final":{"geometric_fill_fraction":0.75,"time_s":)") +
        QByteArray::number(testCase.value(QStringLiteral("final_time_s")).toDouble()) + "}}";
    return write_fixture_file(output.filePath(QStringLiteral("final.vtu")), frame) &&
           write_fixture_file(output.filePath(QStringLiteral("run-summary.json")), summary);
}

int simulate_fill_process(const QStringList& arguments) {
    // 求解适配器捕获子进程的 stderr，Qt 日志在无控制台的 Windows 上可能写入调试器。
    if (arguments.contains(QStringLiteral("--check-input"))) {
        std::fputs("Desktop Fill must not invoke input prescreening\n", stderr);
        return 2;
    }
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
    if (testCase.contains("invalid-input")) {
        std::fputs("Fixture input diagnostic\n", stderr);
        return 1;
    }
    if (testCase.contains("echo-input-grid")) {
        const auto config = QJsonDocument::fromJson(testCase).object();
        return simulate_fill_on_input_grid(QFileInfo(input), config, output) ? 0 : 1;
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
    const bool warns = testCase.contains("iteration-limit");
    const bool series = testCase.contains("fixed-grid-series");
    if (warns)
        vtu.replace("0.01", "0.02");
    if (series) {
        vtu.replace(
            "<CellData>",
            R"(<PointData><DataArray type="Float64" Name="surface_marker" format="ascii">1 2 3 4</DataArray></PointData><CellData>)");
    }
    const auto frame = testCase.contains("invalid-frame") ? QByteArray("invalid VTU") : vtu;
    auto summaryText = QByteArray(
        R"({"schema":"example.result.v1","status":"completed","completed":true,"all_accepted_steps_converged":true,"final":{"time_s":1.5,"geometric_fill_fraction":0.75}})");
    if (warns || series) {
        auto initial = vtu;
        auto middle = vtu;
        middle.replace("5000000", "2000000");
        if (series) {
            initial.replace(">0.75<", ">0<");
            middle.replace(">0.75<", ">0.25<");
        }
        if (!write_fixture_file(output.filePath(QStringLiteral("initial.vtu")), initial) ||
            !write_fixture_file(output.filePath(QStringLiteral("middle.vtu")), middle) ||
            !write_fixture_file(output.filePath(QStringLiteral("frames.jsonl")),
                                R"({"file":"middle.vtu","time_s":0.75})")) {
            return 1;
        }
    }
    if (warns) {
        QByteArray history;
        for (const int step : {1, 2, 3, 4, 5, 15}) {
            history += R"({"accepted":true,"physical_fields":{"time_s":)" +
                       QByteArray::number(step / 10.0) + R"(,"geometric_fill_fraction":0.75}})" +
                       '\n';
        }
        if (!write_fixture_file(output.filePath(QStringLiteral("history.jsonl")), history)) {
            return 1;
        }
        std::fputs("Fixture solver diagnostic\n", stderr);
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
        std::fputs("Fixture failed after writing completed outputs\n", stderr);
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

class ImportProjectionFailureViewModel : public ProjectViewModel {
  public:
    int refreshAttempts = 0;

  protected:
    bool refresh_committed_import_projection() override {
        ++refreshAttempts;
        return false;
    }
};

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

TEST(ProjectViewModelExternalSyncTest, VolumeMeshPublishesAndRefreshesTheActivePartRevision) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto sourcePath = fixture.filePath(QStringLiteral("tetrahedron.stl"));
    QFile source(sourcePath);
    ASSERT_TRUE(source.open(QIODevice::WriteOnly));
    ASSERT_GT(source.write(kClosedTetrahedron), 0);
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
    ASSERT_TRUE(model.volumeWriting()) << model.volumeMeshStatus().toStdString();
    QTRY_COMPARE(fill.logRuns().size(), 1);
    EXPECT_EQ(meshLog().value(QStringLiteral("id")).toString(), QStringLiteral("mesh"));
    EXPECT_TRUE(
        meshLog().value(QStringLiteral("text")).toString().contains(QStringLiteral("2 mm")));
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Volume mesh generated.")));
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
    model.toggleVolumeMeshPreview();
    QTRY_COMPARE(model.previewedVolumeMesh(), older);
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
    ASSERT_TRUE(reopened.volumeWriting());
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
    const auto beforeCancelledCheck = model.mesh_snapshot();
    model.generateVolumeMesh(2.25);
    ASSERT_EQ(model.held.size(), 1U);
    ASSERT_TRUE(model.cancelVolumeMeshTool());
    model.releaseFirst();
    QTRY_VERIFY(!model.volumeMeshBusy());
    EXPECT_EQ(fill.logRuns().size(), 1);
    EXPECT_EQ(model.mesh_snapshot(), beforeCancelledCheck);

    model.generateVolumeMesh(2.25);
    ASSERT_EQ(model.held.size(), 1U);
    EXPECT_EQ(fill.logRuns().size(), 1);
    model.releaseFirst();
    QTRY_COMPARE(fill.logRuns().size(), 2);
    ASSERT_EQ(model.held.size(), 1U);
    const auto activeLog = meshLog().value(QStringLiteral("text")).toString();
    EXPECT_TRUE(activeLog.contains(QStringLiteral("Started ")));
    EXPECT_FALSE(activeLog.contains(QStringLiteral("Finished ")));
    QSignalSpy elapsedChanged(&fill, &panta::bridge::FillController::logsChanged);
    QTRY_VERIFY(!elapsedChanged.isEmpty());
    EXPECT_NE(meshLog().value(QStringLiteral("text")).toString(), activeLog);
    ASSERT_EQ(model.previewedVolumeMesh(), older);
    const auto priorMesh = model.mesh_snapshot();
    model.cancelVolumeMeshTool();
    EXPECT_EQ(model.previewedVolumeMesh(), older);
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Cancelling mesh generation")));
    model.releaseFirst();
    model.holdWork = false;
    QTRY_VERIFY(!model.volumeMeshBusy());
    EXPECT_EQ(model.mesh_snapshot(), priorMesh);
    EXPECT_EQ(model.previewedVolumeMesh(), older);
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
    EXPECT_EQ(reopened.volumeMeshStatus(),
              QStringLiteral("Volume mesh generation failed. See the mesh log."));
    EXPECT_EQ(fill.logRuns().back().toMap().value(QStringLiteral("contextId")).toString(),
              reopened.currentPath() + ':' + openPart);
    EXPECT_TRUE(meshLog()
                    .value(QStringLiteral("text"))
                    .toString()
                    .startsWith(QStringLiteral("Volume mesh generation failed.")));
}

TEST(ProjectViewModelExternalSyncTest, PreservedSurfacePolicyIsShownForGenerationAndReuse) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto sourcePath = fixture.filePath(QStringLiteral("sphere.stl"));
    ASSERT_TRUE(write_subdivided_sphere_stl(sourcePath));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Sphere"), fixture.path())));
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_TRUE(select_solid_mesh(model));

    QSignalSpy finished(&model, &ProjectViewModel::volumeMeshGenerationFinished);
    const auto notice = QStringLiteral("Original surface mesh was preserved. Target edge length "
                                       "applies only to newly generated cells.");
    model.generateVolumeMesh(0.35);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 30000);
    ASSERT_EQ(finished.count(), 1);
    EXPECT_TRUE(finished.last().at(0).toString().contains(notice));
    EXPECT_TRUE(model.volumeMeshStatus().contains(notice));

    model.generateVolumeMesh(0.35);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 30000);
    EXPECT_EQ(finished.count(), 1);
    EXPECT_TRUE(model.volumeMeshStatus().contains(notice));
}

TEST(ProjectViewModelExternalSyncTest,
     VolumeMeshGenerationCompletesForOriginatingPartAfterDocumentSwitch) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto sourcePath = fixture.filePath(QStringLiteral("tetrahedron.stl"));
    ASSERT_TRUE(write_fixture_file(sourcePath, kClosedTetrahedron));
    HeldBackgroundViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("VolumeSwitch"), fixture.path())));
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    const auto origin = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, origin));
    ASSERT_TRUE(select_solid_mesh(model));
    ASSERT_TRUE(import_stl(model, sourcePath, QStringLiteral("millimeters"), false));
    const auto other = model.activeDocumentId();
    ASSERT_NE(origin, other);
    ASSERT_TRUE(wait_for_active_mesh(model, other));
    ASSERT_TRUE(select_solid_mesh(model));

    model.activateDocument(origin);
    ASSERT_TRUE(wait_for_active_mesh(model, origin));
    QSignalSpy started(&model, &ProjectViewModel::volumeMeshGenerationStarted);
    QObject::connect(&model, &ProjectViewModel::volumeMeshGenerationStarted, &model,
                     [&model] { model.generateVolumeMesh(3.0); });
    QObject::connect(&model, &ProjectViewModel::volumeMeshCommitted, &model,
                     [&model] { model.generateVolumeMesh(3.0); });
    model.holdWork = true;
    model.generateVolumeMesh(2.0);
    ASSERT_TRUE(model.volumeWriting()) << model.volumeMeshStatus().toStdString();
    ASSERT_EQ(model.held.size(), 1U);

    model.holdWork = false;
    model.activateDocument(other);
    ASSERT_TRUE(wait_for_active_mesh(model, other));
    const auto displayed = model.mesh_snapshot();
    ASSERT_NE(displayed, nullptr);
    EXPECT_TRUE(model.previewedVolumeMesh().isEmpty());
    EXPECT_TRUE(model.volumeWriting());
    EXPECT_FALSE(model.cancelVolumeMeshTool());
    model.releaseFirst();
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);

    EXPECT_EQ(started.count(), 1);
    EXPECT_EQ(model.activeDocumentId(), other);
    EXPECT_EQ(model.mesh_snapshot(), displayed);
    EXPECT_TRUE(model.previewedVolumeMesh().isEmpty());

    model.activateDocument(origin);
    ASSERT_TRUE(wait_for_active_mesh(model, origin));
    model.refreshVolumeMeshCatalog();
    QTRY_COMPARE_WITH_TIMEOUT(model.volumeMeshCatalog().value(origin).toList().size(), 1, 20000);
    const auto versions = model.volumeMeshCatalog().value(origin).toList();
    ASSERT_EQ(versions.size(), 1);
    EXPECT_FALSE(versions.front().toMap().value(QStringLiteral("asset")).toString().isEmpty());
}

TEST(ProjectViewModelGeometryRepairTest, RepairedSourcesPublishAndMeshIndependently) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("tetrahedron.stl"));
    ASSERT_TRUE(write_fixture_file(path, kClosedTetrahedron));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Repair"), fixture.path())));
    ASSERT_TRUE(import_stl(model, path, QStringLiteral("millimeters"), false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_TRUE(select_solid_mesh(model));
    QSignalSpy meshLog(&model, &ProjectViewModel::volumeMeshGenerationFinished);
    model.generateVolumeMesh(2.0);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    const auto originalMesh = model.previewedVolumeMesh();
    ASSERT_FALSE(originalMesh.isEmpty())
        << (meshLog.isEmpty() ? model.volumeMeshStatus() : meshLog.last().at(0).toString())
               .toStdString();

    const auto canRepair = QStringLiteral("canRepair");
    const auto candidate = QStringLiteral("candidate");
    const auto candidateShown = QStringLiteral("candidateShown");
    const auto selected = QStringLiteral("selectedOrdinal");
    const auto busy = QStringLiteral("busy");
    const auto report = QStringLiteral("report");
    const auto matching = QStringLiteral("matchingMesh");
    const auto flag = [&model](const QString& key) {
        return model.geometryRepair().value(key).toBool();
    };
    for (int ordinal : {1, 2}) {
        if (ordinal > 1) {
            model.selectGeometrySource(0);
            QTRY_COMPARE(model.geometryRepair().value(selected).toInt(), 0);
        }
        QTRY_VERIFY(flag(canRepair));
        model.previewGeometryRepair(0.0);
        QTRY_VERIFY_WITH_TIMEOUT(!flag(busy), 20000);
        ASSERT_TRUE(flag(candidate))
            << model.geometryRepair().value(report).toString().toStdString();
        ASSERT_TRUE(flag(candidateShown));
        model.showGeometryRepairCandidate(false);
        EXPECT_FALSE(flag(candidateShown));
        model.showGeometryRepairCandidate(true);
        model.saveGeometryRepair();
        QTRY_VERIFY_WITH_TIMEOUT(!flag(busy), 20000);
        ASSERT_EQ(model.geometryRepair().value(selected).toInt(), ordinal)
            << model.geometryRepair().value(report).toString().toStdString();
        model.generateVolumeMesh(1.50);
        QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
        const auto generated = model.previewedVolumeMesh();
        ASSERT_FALSE(generated.isEmpty()) << model.volumeMeshStatus().toStdString();
        EXPECT_NE(generated, originalMesh);
        model.generateVolumeMesh(1.50);
        QTRY_VERIFY(!model.geometryRepair().value(matching).toString().isEmpty());
        EXPECT_FALSE(model.volumeGenerating());
        model.cancelMatchingVolumeMesh();
        EXPECT_TRUE(model.geometryRepair().value(matching).toString().isEmpty());
        EXPECT_EQ(model.previewedVolumeMesh(), generated);
    }

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    QTRY_VERIFY(reopened.geometryRepairCatalog().contains(part));
    const auto catalogSources = reopened.geometryRepairCatalog().value(part).toList();
    ASSERT_EQ(catalogSources.size(), 3);
    EXPECT_EQ(catalogSources[1].toMap().value(QStringLiteral("name")).toString(),
              QStringLiteral("Repair I"));
    EXPECT_EQ(catalogSources[2].toMap().value(QStringLiteral("name")).toString(),
              QStringLiteral("Repair II"));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    QTRY_COMPARE(reopened.geometryRepair().value(QStringLiteral("sources")).toList().size(), 3);
    reopened.selectGeometrySource(1);
    QTRY_COMPARE(reopened.geometryRepair().value(selected).toInt(), 1);
    reopened.generateVolumeMesh(1.50);
    QTRY_VERIFY(!reopened.geometryRepair().value(matching).toString().isEmpty());
    reopened.showMatchingVolumeMesh();
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_NE(reopened.previewedVolumeMesh(), originalMesh);
    EXPECT_NE(reopened.previewedVolumeMesh(), model.previewedVolumeMesh());
    QTRY_VERIFY(reopened.volumeMeshCatalog().contains(part));
    const auto versions = reopened.volumeMeshCatalog().value(part).toList();
    ASSERT_EQ(versions.size(), 3);
    QString repairedAsset;
    for (const auto& entry : versions) {
        const auto row = entry.toMap();
        if (row.value(QStringLiteral("geometryOrdinal")).toInt() == 1)
            repairedAsset = row.value(QStringLiteral("asset")).toString();
    }
    ASSERT_FALSE(repairedAsset.isEmpty());
    reopened.previewVolumeMesh(part, repairedAsset);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(reopened.geometryRepair().value(selected).toInt(), 1);
    reopened.generateVolumeMesh(1.50);
    QTRY_VERIFY(!reopened.geometryRepair().value(matching).toString().isEmpty());
    const auto matchOnFirstRepair = reopened.geometryRepair().value(matching).toString();

    reopened.selectGeometrySource(99);
    QTRY_VERIFY(!reopened.geometryRepair().value(busy).toBool());
    EXPECT_EQ(reopened.geometryRepair().value(matching).toString(), matchOnFirstRepair);
    EXPECT_EQ(reopened.geometryRepair().value(selected).toInt(), 1);

    reopened.previewVolumeMesh(part, QStringLiteral("missing-repair-mesh"));
    QTRY_VERIFY(!reopened.volumeMeshBusy());
    EXPECT_EQ(reopened.geometryRepair().value(matching).toString(), matchOnFirstRepair);
    EXPECT_EQ(reopened.previewedVolumeMesh(), repairedAsset);

    const auto otherRepairAsset = model.previewedVolumeMesh();
    reopened.previewVolumeMesh(part, otherRepairAsset);
    QTRY_COMPARE(reopened.previewedVolumeMesh(), otherRepairAsset);
    EXPECT_EQ(reopened.geometryRepair().value(selected).toInt(), 2);
    EXPECT_TRUE(reopened.geometryRepair().value(matching).toString().isEmpty());
    reopened.showMatchingVolumeMesh();
    EXPECT_FALSE(reopened.volumeMeshBusy());
    EXPECT_EQ(reopened.previewedVolumeMesh(), otherRepairAsset);

    reopened.generateVolumeMesh(1.50);
    QTRY_VERIFY(!reopened.geometryRepair().value(matching).toString().isEmpty());
    reopened.selectGeometrySource(1);
    QTRY_COMPARE(reopened.geometryRepair().value(selected).toInt(), 1);
    EXPECT_TRUE(reopened.geometryRepair().value(matching).toString().isEmpty());

    reopened.previewVolumeMesh(part, originalMesh);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(reopened.geometryRepair().value(selected).toInt(), 0);
    QSignalSpy selectedSource(&reopened, &ProjectViewModel::geometrySourceSelected);
    reopened.selectPartGeometry(part, 0);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.geometryRepair().value(QStringLiteral("busy")).toBool(),
                             20000);
    EXPECT_TRUE(reopened.previewedVolumeMesh().isEmpty());
    EXPECT_EQ(selectedSource.count(), 1);
    reopened.previewVolumeMesh(part, repairedAsset);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(reopened.geometryRepair().value(selected).toInt(), 1);
    EXPECT_EQ(reopened.previewedVolumeMesh(), repairedAsset);
    const auto repairedName =
        QStringLiteral("Mesh · %1 mm · Repair %2").arg(QLocale().toString(1.50, 'f', 2));
    QMap<int, QString> repairNames;
    for (const auto& entry : versions) {
        const auto row = entry.toMap();
        EXPECT_EQ(row.value(QStringLiteral("analysis")).toBool(),
                  row.value(QStringLiteral("asset")).toString() == originalMesh);
        const auto ordinal = row.value(QStringLiteral("geometryOrdinal")).toInt();
        if (ordinal > 0)
            repairNames.insert(ordinal, row.value(QStringLiteral("name")).toString());
    }
    EXPECT_EQ(repairNames.value(1), repairedName.arg(QStringLiteral("I")));
    EXPECT_EQ(repairNames.value(2), repairedName.arg(QStringLiteral("II")));
    const auto damagedAsset = reopened.previewedVolumeMesh();
    ASSERT_FALSE(damagedAsset.isEmpty());
    const QDir projectRoot(QFileInfo(reopened.currentPath()).absolutePath());
    QFile damaged(projectRoot.filePath(QStringLiteral("assets/meshes/") + damagedAsset +
                                       QStringLiteral(".pmesh")));
    ASSERT_TRUE(damaged.open(QIODevice::ReadWrite));
    ASSERT_EQ(damaged.write("broken!!"), 8);
    damaged.close();
    const auto projectRevision = reopened.planSettings().value(QStringLiteral("revision"));
    reopened.generateVolumeMesh(1.50);
    reopened.cancelMatchingVolumeMesh();
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(reopened.planSettings().value(QStringLiteral("revision")), projectRevision);
    EXPECT_EQ(reopened.previewedVolumeMesh(), damagedAsset);
    reopened.generateVolumeMesh(1.50);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_TRUE(reopened.geometryRepair().value(matching).toString().isEmpty());
    EXPECT_FALSE(reopened.previewedVolumeMesh().isEmpty());
    EXPECT_NE(reopened.previewedVolumeMesh(), damagedAsset);
}

TEST(ProjectViewModelGeometryRepairTest, CrossPartGeometrySelectionWaitsForActivationInspection) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("tetrahedron.stl"));
    ASSERT_TRUE(write_fixture_file(path, kClosedTetrahedron));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("CrossPartRepair"), fixture.path())));
    ASSERT_TRUE(import_stl(model, path, QStringLiteral("millimeters"), false));
    const auto first = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, first));
    ASSERT_TRUE(import_stl(model, path, QStringLiteral("millimeters"), false));
    const auto second = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, second));

    QSignalSpy selectedSource(&model, &ProjectViewModel::geometrySourceSelected);
    model.selectPartGeometry(first, 0);
    QTRY_COMPARE_WITH_TIMEOUT(model.activeDocumentId(), first, 10000);
    QTRY_COMPARE_WITH_TIMEOUT(selectedSource.count(), 1, 10000);
    EXPECT_EQ(selectedSource.takeFirst().at(0).toString(), first);
}

TEST(ProjectViewModelGeometryRepairTest, FailedCrossPartAssetLoadsKeepTheDisplayedPart) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("tetrahedron.stl"));
    ASSERT_TRUE(write_fixture_file(path, kClosedTetrahedron));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Asset selection"), fixture.path())));
    ASSERT_TRUE(import_stl(model, path, QStringLiteral("millimeters"), false));
    const auto first = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, first));
    const auto ordinal = QStringLiteral("selectedOrdinal");
    QTRY_VERIFY(model.geometryRepair().value(QStringLiteral("canRepair")).toBool());
    model.previewGeometryRepair(0.0);
    QTRY_VERIFY(model.geometryRepair().value(QStringLiteral("candidate")).toBool());
    model.saveGeometryRepair();
    QTRY_COMPARE(model.geometryRepair().value(ordinal).toInt(), 1);
    model.generateVolumeMesh(1.50);
    QTRY_VERIFY_WITH_TIMEOUT(!model.previewedVolumeMesh().isEmpty(), 20000);
    const auto asset = model.previewedVolumeMesh();

    ASSERT_TRUE(import_stl(model, path, QStringLiteral("millimeters"), false));
    const auto second = model.activeDocumentId();
    ASSERT_NE(first, second);
    ASSERT_TRUE(wait_for_active_mesh(model, second));
    model.previewVolumeMesh(first, asset);
    QTRY_COMPARE(model.previewedVolumeMesh(), asset);
    EXPECT_EQ(model.activeDocumentId(), first);
    EXPECT_EQ(model.geometryRepair().value(ordinal).toInt(), 1);
    ASSERT_TRUE(model.mesh_snapshot()->draw_edges);

    model.selectPartGeometry(second, 0);
    ASSERT_TRUE(wait_for_active_mesh(model, second));
    QTRY_VERIFY(!model.geometryRepair().value(QStringLiteral("busy")).toBool());
    model.selectPartGeometry(first, 1);
    QTRY_COMPARE(model.activeDocumentId(), first);
    EXPECT_EQ(model.geometryRepair().value(ordinal).toInt(), 1);
    EXPECT_TRUE(model.previewedVolumeMesh().isEmpty());
    model.selectPartGeometry(second, 0);
    ASSERT_TRUE(wait_for_active_mesh(model, second));
    QTRY_VERIFY(!model.geometryRepair().value(QStringLiteral("busy")).toBool());
    const auto displayed = model.mesh_snapshot();
    const QDir root(QFileInfo(model.currentPath()).absolutePath());
    ASSERT_TRUE(write_fixture_file(
        root.filePath(QStringLiteral("assets/meshes/") + asset + QStringLiteral(".pmesh")),
        "invalid mesh"));
    model.previewVolumeMesh(first, asset);
    QTRY_VERIFY(!model.volumeMeshBusy());
    EXPECT_EQ(model.activeDocumentId(), second);
    EXPECT_EQ(model.mesh_snapshot(), displayed);
    EXPECT_FALSE(model.volumeMeshStatus().isEmpty());

    const QDir geometry(root.filePath(QStringLiteral("assets/geometry")));
    const auto repairs = geometry.entryList({QStringLiteral("geometry-repair-*.pbrep")});
    ASSERT_EQ(repairs.size(), 1);
    ASSERT_TRUE(QFile::remove(geometry.filePath(repairs.constFirst())));
    model.selectPartGeometry(first, 1);
    QTRY_VERIFY(!model.volumeMeshBusy());
    EXPECT_EQ(model.activeDocumentId(), second);
    EXPECT_EQ(model.mesh_snapshot(), displayed);
    EXPECT_EQ(model.geometryRepair().value(ordinal).toInt(), 0);
    EXPECT_FALSE(model.volumeMeshStatus().isEmpty());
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
    // 重开工程只读清单。已保存网格在激活记录后异步恢复，期间视口快照为空。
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
    EXPECT_FALSE(QFile::exists(model.currentPath() + QStringLiteral(".import-recovery.json")));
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

TEST(ProjectViewModelExternalSyncTest, UnresolvedImportRequestsReopenWithoutReportingFailure) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Recovery"), fixture.path())));
    auto* interaction = model.importInteraction();
    using State = panta::bridge::ImportInteractionController::State;
    ASSERT_TRUE(interaction->open());
    QTRY_COMPARE(interaction->state(), State::Editing);
    ASSERT_TRUE(interaction->previewFile(source));
    QTRY_COMPARE(interaction->state(), State::Ready);

    const auto project = model.currentPath();
    const auto receipt = project + QStringLiteral(".import-recovery.json");
    ASSERT_TRUE(write_fixture_file(receipt, "unreadable receipt"));
    QSignalSpy recovery(&model, &ProjectViewModel::importPublicationNeedsRecovery);
    QSignalSpy finished(&model, &ProjectViewModel::projectImportFinished);
    ASSERT_TRUE(interaction->submit());
    QTRY_COMPARE(interaction->state(), State::RecoveryRequired);
    EXPECT_EQ(recovery.count(), 1);
    EXPECT_EQ(finished.count(), 0);
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_recovery_required"));
    EXPECT_FALSE(interaction->canSubmit());
    EXPECT_TRUE(model.importedPartIds().isEmpty());
    EXPECT_FALSE(model.saveProject());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_recovery_required"));
    ASSERT_TRUE(interaction->close());
    QTRY_COMPARE(interaction->state(), State::Closed);
    ASSERT_TRUE(model.openProject(project));
    QTRY_VERIFY(!model.projectOperationPending());
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_recovery_required"));
    EXPECT_TRUE(QFile::exists(receipt));
}

TEST(ProjectViewModelExternalSyncTest, ReopeningRecoveredImportRestoresDocumentOnce) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("RecoverPublished"), fixture.path())));
    const auto project = model.currentPath();
    const auto identity = [&project] {
        QFile manifest(project);
        if (!manifest.open(QIODevice::ReadOnly)) {
            return QJsonObject{};
        }
        const auto bytes = manifest.readAll();
        const auto hash = QCryptographicHash::hash(bytes, QCryptographicHash::Sha256).toHex();
        return QJsonObject{
            {QStringLiteral("sha256"), QStringLiteral("sha256:") + QString::fromLatin1(hash)},
            {QStringLiteral("revision"),
             QJsonDocument::fromJson(bytes).object().value(QStringLiteral("revision"))}};
    };
    const auto old = identity();
    ASSERT_FALSE(old.isEmpty());
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    const auto candidate = identity();
    ASSERT_NE(candidate, old);
    const auto receipt = project + QStringLiteral(".import-recovery.json");
    const auto pending = QJsonDocument(QJsonObject{
        {QStringLiteral("version"), 1},
        {QStringLiteral("old"), old},
        {QStringLiteral("candidate"), candidate},
        {QStringLiteral("import_id"), QStringLiteral("import-1")},
        {QStringLiteral("old_import_ids"), QJsonArray{}},
        {QStringLiteral("candidate_created"), QJsonArray{}},
    });
    ASSERT_TRUE(write_fixture_file(receipt, pending.toJson()));
    model.requestAssetCapabilities();
    QTRY_VERIFY(!model.assetCapabilitiesError().isEmpty());
    EXPECT_TRUE(QFile::exists(receipt));

    ProjectViewModel recovered;
    ASSERT_TRUE(finish_project_operation(recovered, recovered.openProject(project)));
    QTRY_COMPARE(recovered.activeDocumentId(), QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(recovered, QStringLiteral("import-1")));
    EXPECT_EQ(recovered.openDocuments().size(), 2);
    EXPECT_FALSE(QFile::exists(receipt));
    ASSERT_TRUE(finish_project_operation(recovered, recovered.openProject(project)));
    EXPECT_EQ(recovered.openDocuments().size(), 1);
    EXPECT_EQ(recovered.importedPartIds(), QStringList{QStringLiteral("import-1")});
}

TEST(ProjectViewModelExternalSyncTest, AssetCapabilitiesDiscardReadAcrossSave) {
    class DeferredCapabilitiesViewModel final : public ProjectViewModel {
      public:
        bool deferNext = false;
        std::function<void()> deferred;

        void release() { ProjectViewModel::startAssetCapabilitiesWork(std::move(deferred)); }

      protected:
        void startAssetCapabilitiesWork(std::function<void()> work) override {
            if (std::exchange(deferNext, false)) {
                deferred = std::move(work);
                return;
            }
            ProjectViewModel::startAssetCapabilitiesWork(std::move(work));
        }
    };

    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    DeferredCapabilitiesViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("CatalogRevision"), fixture.path())));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    const auto partKey = QStringLiteral("part");
    QTRY_VERIFY(!model.volumeMeshCatalog().isEmpty());
    model.requestAssetCapabilities();
    QTRY_COMPARE(model.assetCapabilities().value(partKey).toString(), QStringLiteral("import-1"));

    model.deferNext = true;
    model.refreshRequestedAssetCapabilities();
    ASSERT_TRUE(model.deferred);
    EXPECT_TRUE(model.assetCapabilities().isEmpty());
    bool displayedStaleError = false;
    QObject::connect(&model, &ProjectViewModel::assetCapabilitiesChanged, &model,
                     [&] { displayedStaleError |= !model.assetCapabilitiesError().isEmpty(); });
    ASSERT_TRUE(model.renameProject(QStringLiteral("Saved revision")));
    ASSERT_TRUE(finish_project_operation(model, model.saveProject()));
    model.release();
    QTRY_COMPARE(model.assetCapabilities().value(partKey).toString(), QStringLiteral("import-1"));
    EXPECT_FALSE(displayedStaleError);

    model.deferNext = true;
    model.refreshRequestedAssetCapabilities();
    ASSERT_TRUE(model.deferred);
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Another project"), fixture.path())));
    model.release();
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    EXPECT_TRUE(model.assetCapabilities().isEmpty());
    model.requestAssetCapabilities();
    QTRY_COMPARE(model.assetCapabilities().value(partKey).toString(), QStringLiteral("import-1"));
    EXPECT_FALSE(displayedStaleError);
}

TEST(ProjectViewModelExternalSyncTest, DocumentSwitchReusesVolumeCatalogAndDefersCapabilities) {
    class CountingCatalogViewModel final : public ProjectViewModel {
      public:
        int reads = 0;
        int capabilityReads = 0;

      protected:
        void startVolumeMeshCatalogWork(std::function<void()> work) override {
            ++reads;
            ProjectViewModel::startVolumeMeshCatalogWork(std::move(work));
        }
        void startAssetCapabilitiesWork(std::function<void()> work) override {
            ++capabilityReads;
            ProjectViewModel::startAssetCapabilitiesWork(std::move(work));
        }
    };

    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    CountingCatalogViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("CatalogDemand"), fixture.path())));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    const auto first = QStringLiteral("import-1");
    const auto second = QStringLiteral("import-2");
    QTRY_VERIFY(model.volumeMeshCatalog().contains(second));
    const auto catalog = model.volumeMeshCatalog();
    const auto initialReads = model.reads;

    model.activateDocument(first);
    QTRY_COMPARE(model.activeDocumentId(), first);
    model.activateDocument(second);
    QTRY_COMPARE(model.activeDocumentId(), second);
    model.refreshRequestedAssetCapabilities();
    EXPECT_EQ(model.reads, initialReads);
    EXPECT_EQ(model.volumeMeshCatalog(), catalog);
    EXPECT_TRUE(model.assetCapabilities().isEmpty());

    model.requestAssetCapabilities();
    QTRY_COMPARE(model.assetCapabilities().value(QStringLiteral("part")).toString(), second);
    EXPECT_EQ(model.capabilityReads, 1);
    model.requestAssetCapabilities();
    EXPECT_EQ(model.reads, initialReads);
    EXPECT_EQ(model.capabilityReads, 1);
    model.activateDocument(first);
    QTRY_COMPARE(model.activeDocumentId(), first);
    EXPECT_TRUE(model.assetCapabilities().isEmpty());
    EXPECT_EQ(model.reads, initialReads);
    EXPECT_EQ(model.capabilityReads, 1);
    EXPECT_EQ(model.volumeMeshCatalog(), catalog);
}

TEST(ProjectViewModelExternalSyncTest, CatalogPublishesWhileCapabilitiesWorkerIsOccupied) {
    struct Gate {
        std::promise<void> entered;
        std::promise<void> release;
        std::shared_future<void> released = release.get_future().share();
        std::atomic_bool opened = false;

        void open() {
            if (!opened.exchange(true)) {
                release.set_value();
            }
        }
    };
    class GatedCapabilitiesViewModel final : public ProjectViewModel {
      public:
        bool gateNextCapabilitiesRead = false;
        std::shared_ptr<Gate> gate;

      protected:
        void startAssetCapabilitiesWork(std::function<void()> work) override {
            if (std::exchange(gateNextCapabilitiesRead, false)) {
                gate = std::make_shared<Gate>();
                const auto activeGate = gate;
                ProjectViewModel::startAssetCapabilitiesWork([work = std::move(work), activeGate] {
                    activeGate->entered.set_value();
                    activeGate->released.wait();
                    work();
                });
                return;
            }
            ProjectViewModel::startAssetCapabilitiesWork(std::move(work));
        }
    };

    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("part.stl"));
    ASSERT_TRUE(write_fixture_file(source, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    GatedCapabilitiesViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("OccupiedCapabilities"), fixture.path())));
    ASSERT_TRUE(import_stl(model, source, QStringLiteral("millimeters"), false));
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    QTRY_VERIFY(!model.volumeMeshCatalog().isEmpty());
    model.requestAssetCapabilities();
    QTRY_VERIFY(!model.assetCapabilities().isEmpty());

    model.gateNextCapabilitiesRead = true;
    model.refreshRequestedAssetCapabilities();
    const auto gate = model.gate;
    ASSERT_NE(gate, nullptr);
    const auto releaseGate = qScopeGuard([gate] { gate->open(); });
    ASSERT_EQ(gate->entered.get_future().wait_for(std::chrono::seconds(10)),
              std::future_status::ready);
    ASSERT_TRUE(model.assetCapabilities().isEmpty());

    QSignalSpy catalogChanged(&model, &ProjectViewModel::volumeMeshCatalogChanged);
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("CatalogWhileBusy"), fixture.path())));
    // 工程切换会先清空目录，再由独立 worker 发布成功读取结果。
    QTRY_VERIFY(catalogChanged.count() >= 2);
    EXPECT_TRUE(model.volumeMeshCatalog().isEmpty());
    EXPECT_TRUE(model.volumeMeshCatalogError().isEmpty());

    gate->open();
    ProjectViewModel::finishBackgroundWork();
    EXPECT_TRUE(model.assetCapabilities().isEmpty());
}

TEST(ProjectViewModelExternalSyncTest, SameFormatMismatchedConfirmationKeepsThePreviewReady) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto previewPath = fixture.filePath(QStringLiteral("preview.stl"));
    const auto otherPath = fixture.filePath(QStringLiteral("other.stl"));
    for (const auto& path : {previewPath, otherPath}) {
        QFile source(path);
        ASSERT_TRUE(source.open(QIODevice::WriteOnly));
        ASSERT_GT(source.write("vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"), 0);
    }

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Demo"), fixture.path())));
    ASSERT_TRUE(model.inspectPart(previewPath));
    QTRY_VERIFY(!model.importPreviewPending());
    ASSERT_TRUE(model.importPreviewReady());

    EXPECT_FALSE(model.beginImportPart(otherPath, QStringLiteral("millimeters"), false));
    EXPECT_EQ(model.errorCode(), QStringLiteral("project.import_source_changed"));
    EXPECT_TRUE(model.importPreviewReady());

    QSignalSpy finished(&model, &ProjectViewModel::projectImportFinished);
    ASSERT_TRUE(model.beginImportPart(previewPath, QStringLiteral("millimeters"), false));
    QTRY_COMPARE(finished.count(), 1);
    EXPECT_TRUE(finished.at(0).at(1).toBool());
    EXPECT_EQ(model.importedPartNames(), QStringList{QStringLiteral("preview")});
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

TEST(ProjectViewModelExternalSyncTest, ClosingBeforeImportAdmissionDoesNotStartAWrite) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("cancel-before-admission.stl"));
    ASSERT_TRUE(write_fixture_file(path, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n"));
    using Interaction = panta::bridge::ImportInteractionController;

    enum class CloseAt : std::uint8_t { StateNotification, ErrorNotification };
    for (const auto closeAt : {CloseAt::StateNotification, CloseAt::ErrorNotification}) {
        SCOPED_TRACE(static_cast<int>(closeAt));
        bool acceptedClose = false;
        ProjectViewModel model;
        const auto name = QStringLiteral("Admission%1").arg(static_cast<int>(closeAt));
        ASSERT_TRUE(finish_project_operation(model, model.createProject(name, fixture.path())));
        auto* interaction = model.importInteraction();
        ASSERT_TRUE(interaction->open());
        QTRY_COMPARE(interaction->state(), Interaction::State::Editing);
        ASSERT_TRUE(interaction->previewFile(path));
        QTRY_COMPARE(interaction->state(), Interaction::State::Ready);

        if (closeAt == CloseAt::StateNotification) {
            QObject::connect(
                interaction, &Interaction::stateChanged, &model, [interaction, &acceptedClose] {
                    if (interaction->state() == Interaction::State::Submitting && !acceptedClose) {
                        acceptedClose = interaction->close();
                    }
                });
        } else {
            ASSERT_FALSE(model.beginImportPart(path, QStringLiteral("invalid"), false));
            ASSERT_FALSE(model.errorCode().isEmpty());
            ASSERT_TRUE(model.importPreviewReady());
            QObject::connect(&model, &ProjectViewModel::errorChanged, &model,
                             [&model, interaction, &acceptedClose] {
                                 if (model.errorCode().isEmpty() && !acceptedClose) {
                                     acceptedClose = interaction->close();
                                 }
                             });
        }
        QSignalSpy pending(&model, &ProjectViewModel::importPendingChanged);
        ASSERT_TRUE(interaction->submit());
        QTRY_COMPARE(interaction->state(), Interaction::State::Closed);
        EXPECT_TRUE(acceptedClose);
        EXPECT_EQ(pending.count(), 0);
        EXPECT_TRUE(model.importedPartNames().isEmpty());
    }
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
