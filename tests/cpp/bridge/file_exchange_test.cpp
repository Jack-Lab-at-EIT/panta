/// 几何、网格、结果导入与 FileExportController 的原生桥接测试。

#include "bridge_test_helpers.hpp"
#include "file_export_controller.hpp"
#include "panta_export_ffi.h"
#include "project_operation_helpers.hpp"
#include "project_view_model.hpp"
#include "vtu_result_controller.hpp"
#include <QColor>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIODevice>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QObject>
#include <QSignalSpy>
#include <QString>
#include <QTemporaryDir>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QtEnvironmentVariables>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <gtest/gtest.h>
#include <panta/geometry/geometry_import.hpp>
#include <panta/vtk_io/xml_grid_import.hpp>
#include <qtestsupport_core.h>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

using panta::bridge::ProjectViewModel;
using panta::test::finish_project_operation;
using panta::test::wait_for_active_mesh;
using panta::test::bridge::HeldBackgroundViewModel;
using panta::test::bridge::select_solid_mesh;
using panta::test::bridge::write_fixture_file;

namespace {

class DeferredVolumeMeshCatalogViewModel : public HeldBackgroundViewModel {
  public:
    bool catalogPending() const { return static_cast<bool>(m_catalog); }

    void deferCatalog() { m_deferCatalog = true; }

    void releaseCatalog() {
        m_deferCatalog = false;
        ProjectViewModel::startVolumeMeshCatalogWork(std::exchange(m_catalog, {}));
    }

  protected:
    void startVolumeMeshCatalogWork(std::function<void()> work) override {
        if (m_deferCatalog)
            m_catalog = std::move(work);
        else
            ProjectViewModel::startVolumeMeshCatalogWork(std::move(work));
    }

  private:
    std::function<void()> m_catalog;
    bool m_deferCatalog = true;
};

#define PANTA_BRIDGE_STRINGIFY_IMPL(path) #path
#define PANTA_BRIDGE_STRINGIFY(path) PANTA_BRIDGE_STRINGIFY_IMPL(path)

QString geometry_fixture(const QString& name) {
    const auto fixtures = QString::fromUtf8(PANTA_BRIDGE_STRINGIFY(PANTA_BRIDGE_GEOMETRY_FIXTURES));
    return QDir(fixtures).filePath(name);
}

QString vtk_fixture(const QString& name) {
    const auto fixtures = QString::fromUtf8(PANTA_BRIDGE_STRINGIFY(PANTA_BRIDGE_VTK_IO_FIXTURES));
    return QDir(fixtures).filePath(name);
}

#undef PANTA_BRIDGE_STRINGIFY
#undef PANTA_BRIDGE_STRINGIFY_IMPL

} // namespace

TEST(ProjectViewModelGeometryRepairTest, ClosedStepShellIsPromotedAndMeshed) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = geometry_fixture(QStringLiteral("sewable_cube_mm.step"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Sewing"), fixture.path())));
    ASSERT_TRUE(panta::test::prepare_stl_import(model, path));
    ASSERT_TRUE(panta::test::commit_stl_import(model, path, QString{}, false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    const auto layers = model.viewportLayers();
    ASSERT_EQ(layers.size(), 1);
    EXPECT_FALSE(layers.front().toMap().value(QStringLiteral("hasMesh")).toBool());
    const auto busy = QStringLiteral("busy");
    const auto canRepair = QStringLiteral("canRepair");
    const auto candidate = QStringLiteral("candidate");
    const auto report = QStringLiteral("report");
    QTRY_VERIFY(model.geometryRepair().value(canRepair).toBool());
    EXPECT_FALSE(model.planSettings().value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    model.previewGeometryRepair(0.0001);
    EXPECT_FALSE(model.geometryRepair().value(candidate).toBool());
    EXPECT_FALSE(model.geometryRepair().value(report).toString().isEmpty());
    model.previewGeometryRepair(0.01);
    QTRY_VERIFY_WITH_TIMEOUT(!model.geometryRepair().value(busy).toBool(), 20000);
    ASSERT_TRUE(model.geometryRepair().value(candidate).toBool())
        << model.geometryRepair().value(report).toString().toStdString();
    model.discardGeometryRepair();
    EXPECT_EQ(model.geometryRepair().value(QStringLiteral("sources")).toList().size(), 1);
    model.previewGeometryRepair(0.01);
    QTRY_VERIFY_WITH_TIMEOUT(model.geometryRepair().value(candidate).toBool(), 20000);
    model.saveGeometryRepair();
    QTRY_VERIFY_WITH_TIMEOUT(!model.geometryRepair().value(busy).toBool(), 20000);
    ASSERT_EQ(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 1)
        << model.geometryRepair().value(report).toString().toStdString();
    model.selectGeometrySource(0);
    QTRY_COMPARE(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 0);
    model.selectGeometrySource(1);
    QVERIFY(model.geometryRepair().value(busy).toBool());
    model.selectImportedResult(-1);
    QTRY_VERIFY(!model.geometryRepair().value(busy).toBool());
    EXPECT_EQ(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 0);
    ASSERT_TRUE(select_solid_mesh(model));
    EXPECT_FALSE(model.planSettings().value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    model.selectGeometrySource(1);
    QTRY_COMPARE(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 1);
    model.generateVolumeMesh(0.30);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    ASSERT_FALSE(model.previewedVolumeMesh().isEmpty()) << model.volumeMeshStatus().toStdString();
    ASSERT_TRUE(model.mesh_snapshot());
    EXPECT_TRUE(model.mesh_snapshot()->draw_edges);
    model.selectImportedResult(-1);
    QTRY_COMPARE(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 0);
    const QDir projectRoot(QFileInfo(model.currentPath()).absolutePath());
    const QDir geometry(projectRoot.filePath(QStringLiteral("assets/geometry")));
    const auto repairFiles = geometry.entryList({QStringLiteral("geometry-repair-*.pbrep")});
    ASSERT_EQ(repairFiles.size(), 1);
    ASSERT_TRUE(QFile::remove(geometry.filePath(repairFiles.constFirst())));
    model.selectGeometrySource(1);
    QTRY_VERIFY(!model.geometryRepair().value(busy).toBool());
    EXPECT_EQ(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 0);
    EXPECT_FALSE(model.geometryRepair().value(report).toString().isEmpty());
}

TEST(ProjectViewModelGeometryRepairTest, SaveNotificationCanSwitchToWelcome) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = geometry_fixture(QStringLiteral("sewable_cube_mm.step"));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Sewing"), fixture.path())));
    ASSERT_TRUE(panta::test::prepare_stl_import(model, path));
    ASSERT_TRUE(panta::test::commit_stl_import(model, path, QString{}, false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    const auto canRepair = QStringLiteral("canRepair");
    const auto sources = QStringLiteral("sources");
    const auto welcome = QStringLiteral("welcome");
    QTRY_VERIFY(model.geometryRepair().value(canRepair).toBool());
    model.previewGeometryRepair(0.01);
    QTRY_VERIFY(model.geometryRepair().value(QStringLiteral("candidate")).toBool());

    const auto switchDocument =
        QObject::connect(&model, &ProjectViewModel::planSettingsChanged, &model, [&] {
            if (model.activeDocumentId() == part)
                model.activateDocument(welcome);
        });
    model.saveGeometryRepair();
    QTRY_COMPARE(model.activeDocumentId(), welcome);
    QObject::disconnect(switchDocument);
    EXPECT_TRUE(model.geometryRepair().value(sources).toList().isEmpty());
    EXPECT_FALSE(model.mesh_snapshot());

    model.activateDocument(part);
    QTRY_COMPARE(model.geometryRepair().value(sources).toList().size(), 2);
    EXPECT_EQ(model.geometryRepair().value(QStringLiteral("selectedOrdinal")).toInt(), 0);
}

TEST(ProjectViewModelExternalSyncTest, GmshMeshesAndReusesNarrowStepRing) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto path = fixture.filePath(QStringLiteral("narrow_splitring_mm.step"));
    ASSERT_TRUE(QFile::copy(geometry_fixture(QStringLiteral("narrow_splitring_mm.step")), path));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Narrow ring"), fixture.path())));
    ASSERT_TRUE(panta::test::prepare_stl_import(model, path));
    EXPECT_FALSE(model.importPreviewHasEmbeddedMesh());
    ASSERT_TRUE(panta::test::commit_stl_import(model, path, QString{}, false));
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    const auto original = model.mesh_snapshot();
    ASSERT_FALSE(original->vertices.empty());
    ASSERT_EQ(original->corner_normals.size(), original->vertices.size());
    EXPECT_TRUE(std::ranges::any_of(original->corner_normals, [](const auto& normal) {
        return normal[0] != 0.0F || normal[1] != 0.0F || normal[2] != 0.0F;
    }));
    ASSERT_TRUE(QFile::remove(path));
    ASSERT_TRUE(select_solid_mesh(model));
    QSignalSpy starts(&model, &ProjectViewModel::volumeMeshGenerationStarted);
    model.generateVolumeMesh(0.50);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 30000);
    const auto asset = model.previewedVolumeMesh();
    ASSERT_FALSE(asset.isEmpty()) << model.volumeMeshStatus().toStdString();
    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    const auto before = manifest.readAll();
    manifest.close();
    const auto assets = QJsonDocument::fromJson(before).object().value("mesh_assets").toObject();
    EXPECT_EQ(assets.value(asset).toObject().value("volume_import").toObject().value("mesher"),
              QJsonValue(QStringLiteral("gmsh-4.15.2-delaunay-r1")));
    model.generateVolumeMesh(0.5);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 30000);
    QTRY_VERIFY(!model.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
    model.cancelMatchingVolumeMesh();
    EXPECT_EQ(starts.count(), 1);
    EXPECT_EQ(model.previewedVolumeMesh(), asset);
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    EXPECT_EQ(manifest.readAll(), before);

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-1")));
    EXPECT_EQ(reopened.mesh_snapshot()->vertices, original->vertices);
    EXPECT_EQ(reopened.mesh_snapshot()->corner_normals, original->corner_normals);
    QSignalSpy reopenedStarts(&reopened, &ProjectViewModel::volumeMeshGenerationStarted);
    reopened.generateVolumeMesh(0.50);
    QTRY_VERIFY(
        !reopened.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
    reopened.showMatchingVolumeMesh();
    QTRY_COMPARE_WITH_TIMEOUT(reopened.previewedVolumeMesh(), asset, 20000);
    EXPECT_EQ(reopenedStarts.count(), 0);
    ASSERT_TRUE(reopened.mesh_snapshot()->geometry);
    EXPECT_TRUE(reopened.mesh_snapshot()->draw_edges);
    EXPECT_TRUE(reopened.mesh_snapshot()->corner_normals.empty());
    reopened.showSourceGeometry();
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-1")));
    EXPECT_EQ(reopened.mesh_snapshot()->vertices, original->vertices);
    EXPECT_EQ(reopened.mesh_snapshot()->corner_normals, original->corner_normals);
    EXPECT_FALSE(reopened.mesh_snapshot()->draw_edges);
}

TEST(ProjectViewModelExternalSyncTest, StepMeshMatchingKeepsFullEffectiveSize) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = geometry_fixture(QStringLiteral("box_mm.step"));
    DeferredVolumeMeshCatalogViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("STEP mesh sizes"), fixture.path())));
    ASSERT_TRUE(panta::test::import_stl(model, source, QString{}, false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_TRUE(select_solid_mesh(model));
    ASSERT_TRUE(model.catalogPending());
    model.releaseCatalog();
    QSignalSpy starts(&model, &ProjectViewModel::volumeMeshGenerationStarted);
    const auto matching = QStringLiteral("matchingMesh");
    ProjectViewModel openedBeforeFirstMesh;
    ASSERT_TRUE(finish_project_operation(openedBeforeFirstMesh,
                                         openedBeforeFirstMesh.openProject(model.currentPath())));
    openedBeforeFirstMesh.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(openedBeforeFirstMesh, part));
    const auto revisionBeforeFirstMesh =
        openedBeforeFirstMesh.planSettings().value(QStringLiteral("revision"));
    model.generateVolumeMesh(1.50);
    QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
    const auto initial = model.previewedVolumeMesh();
    ASSERT_FALSE(initial.isEmpty()) << model.volumeMeshStatus().toStdString();
    QTRY_COMPARE(model.volumeMeshCatalog().value(part).toList().size(), 1);
    const auto initialRow = model.volumeMeshCatalog().value(part).toList().front().toMap();
    QSignalSpy earlyStarts(&openedBeforeFirstMesh, &ProjectViewModel::volumeMeshGenerationStarted);
    QSignalSpy earlyFinishes(&openedBeforeFirstMesh,
                             &ProjectViewModel::volumeMeshGenerationFinished);
    openedBeforeFirstMesh.generateVolumeMesh(1.50);
    QTRY_VERIFY(!openedBeforeFirstMesh.geometryRepair().value(matching).toString().isEmpty());
    EXPECT_EQ(earlyStarts.count(), 0);
    EXPECT_EQ(earlyFinishes.count(), 0);
    EXPECT_EQ(openedBeforeFirstMesh.planSettings().value(QStringLiteral("revision")),
              revisionBeforeFirstMesh);
    openedBeforeFirstMesh.showMatchingVolumeMesh();
    QTRY_COMPARE(openedBeforeFirstMesh.previewedVolumeMesh(), initial);
    model.generateVolumeMesh(1.5);
    QTRY_VERIFY(!model.geometryRepair().value(matching).toString().isEmpty());
    model.cancelMatchingVolumeMesh();
    EXPECT_EQ(model.previewedVolumeMesh(), initial);
    EXPECT_EQ(starts.count(), 1);

    ProjectViewModel stale;
    ASSERT_TRUE(finish_project_operation(stale, stale.openProject(model.currentPath())));
    stale.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(stale, part));
    QTRY_COMPARE(stale.volumeMeshCatalog().value(part).toList().size(), 1);
    const auto staleRevision = stale.planSettings().value(QStringLiteral("revision")).toULongLong();

    model.deferCatalog();
    for (const auto size : {1.501, 1.504}) {
        model.generateVolumeMesh(size);
        QTRY_VERIFY_WITH_TIMEOUT(!model.volumeMeshBusy(), 20000);
        EXPECT_NE(model.previewedVolumeMesh(), initial);
    }
    EXPECT_EQ(starts.count(), 3);
    ASSERT_TRUE(model.catalogPending());
    EXPECT_EQ(model.volumeMeshCatalog().value(part).toList().size(), 1);
    model.generateVolumeMesh(1.50);
    const auto qualifiedName = QStringLiteral("%1 · Revision %2")
                                   .arg(initialRow.value(QStringLiteral("name")).toString(),
                                        initialRow.value(QStringLiteral("revision")).toString());
    QTRY_COMPARE(model.geometryRepair().value(matching).toString(), qualifiedName);
    model.cancelMatchingVolumeMesh();
    EXPECT_EQ(starts.count(), 3);
    model.releaseCatalog();
    QTRY_COMPARE(model.volumeMeshCatalog().value(part).toList().size(), 3);
    QStringList names;
    for (const auto& entry : model.volumeMeshCatalog().value(part).toList())
        names.push_back(entry.toMap().value(QStringLiteral("name")).toString());
    EXPECT_EQ(names.removeDuplicates(), 0);

    QSignalSpy staleStarts(&stale, &ProjectViewModel::volumeMeshGenerationStarted);
    stale.generateVolumeMesh(1.50);
    QTRY_VERIFY(!stale.geometryRepair().value(matching).toString().isEmpty());
    EXPECT_EQ(stale.planSettings().value(QStringLiteral("revision")).toULongLong(), staleRevision);
    stale.showMatchingVolumeMesh();
    QTRY_COMPARE(stale.previewedVolumeMesh(), initial);
    EXPECT_EQ(staleStarts.count(), 0);
    EXPECT_EQ(stale.planSettings().value(QStringLiteral("revision")).toULongLong(), staleRevision);
    const auto retained = stale.volumeMeshCatalog().value(part).toList();
    ASSERT_EQ(retained.size(), 1);
    EXPECT_EQ(retained.front().toMap().value(QStringLiteral("asset")).toString(), initial);
    EXPECT_TRUE(retained.front().toMap().value(QStringLiteral("analysis")).toBool());
}

TEST(ProjectViewModelExternalSyncTest, StepLayersSurviveSourceRemovalAndDocumentSwitch) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    QFile box(geometry_fixture(QStringLiteral("box_mm.step")));
    ASSERT_TRUE(box.open(QIODevice::ReadOnly));
    auto step = box.readAll();
    const auto end = step.lastIndexOf("ENDSEC;");
    ASSERT_GE(end, 0);
    step.insert(end, "#9001 = PRESENTATION_LAYER_ASSIGNMENT('Cavity','',(#17,#137));\n");
    const auto source = fixture.filePath(QStringLiteral("layers.step"));
    QFile output(source);
    ASSERT_TRUE(output.open(QIODevice::WriteOnly));
    ASSERT_EQ(output.write(step), step.size());
    output.close();

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("Layers"), fixture.path())));
    ASSERT_TRUE(panta::test::prepare_stl_import(model, source));
    ASSERT_TRUE(panta::test::commit_stl_import(model, source, QString{}, false));
    const auto part = model.activeDocumentId();
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_EQ(model.viewportLayers().size(), 2);
    EXPECT_EQ(model.viewportLayers().front().toMap().value(QStringLiteral("name")).toString(),
              QStringLiteral("Cavity"));
    const auto original = model.mesh_snapshot();
    model.setViewportLayerVisible(0, false);
    EXPECT_EQ(model.mesh_snapshot(), original);
    EXPECT_EQ(model.hidden_mesh_layers(*original), (std::vector<std::size_t>{0}));
    model.activateDocument(QStringLiteral("welcome"));
    model.activateDocument(part);
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    EXPECT_EQ(model.mesh_snapshot()->layers.size(), 2U);
    EXPECT_EQ(model.hidden_mesh_layers(*model.mesh_snapshot()), (std::vector<std::size_t>{0}));
    ASSERT_TRUE(QFile::remove(source));

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    EXPECT_EQ(reopened.mesh_snapshot()->layers.size(), 2U);
    EXPECT_EQ(reopened.mesh_snapshot()->layers[0].name, QStringLiteral("Cavity"));
    EXPECT_TRUE(reopened.hidden_mesh_layers(*reopened.mesh_snapshot()).empty());
}

TEST(ProjectViewModelExternalSyncTest, StepImportReopensAndUsesSavedGeometryForMeshTool) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("solid.StP"));
    ASSERT_TRUE(
        QFile::copy(geometry_fixture(QStringLiteral("box_ap242_tessellated.step")), source));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("CAD"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_TRUE(interaction->open());
    QTRY_VERIFY(interaction->canEdit());
    ASSERT_TRUE(interaction->previewFile(source));
    QTRY_VERIFY(interaction->canSubmit());
    EXPECT_TRUE(model.importPreviewIsGeometry());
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
    ASSERT_EQ(solid.status, panta::geometry::GeometryImportStatus::kNone) << solid.detail;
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
    ASSERT_TRUE(QFile::copy(geometry_fixture(QStringLiteral("triangle_ap242.step")), surface));
    ASSERT_TRUE(reopened.inspectPart(surface));
    reopened.cancelImportPreview();
    QSignalSpy previewFinished(&reopened, &ProjectViewModel::importPreviewFinished);
    ASSERT_TRUE(reopened.inspectPart(surface));
    QTRY_VERIFY(reopened.importPreviewReady());
    EXPECT_EQ(previewFinished.size(), 1);
    EXPECT_FALSE(reopened.importPreviewHasBrep());
    EXPECT_TRUE(reopened.importPreviewHasEmbeddedMesh());
    ASSERT_TRUE(QFile::remove(surface));
    ASSERT_TRUE(QFile::copy(geometry_fixture(QStringLiteral("box_mm.step")), surface));
    ASSERT_TRUE(reopened.beginImportPart(surface, {}, false));
    QTRY_VERIFY(!reopened.importPending());
    EXPECT_EQ(reopened.errorCode(), QStringLiteral("project.import_source_changed"));
    EXPECT_EQ(reopened.importedPartIds(), QStringList{QStringLiteral("import-1")});
}

TEST(ProjectViewModelExternalSyncTest, IgesGeometryReopensAndExportsWithOriginalCapabilities) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("IGES"), fixture.path())));

    struct Case {
        QString fixtureName;
        QString sourceName;
        QString units;
        QString part;
        bool canMeshSolid;
        std::uint32_t solids;
        std::uint32_t faces;
        std::array<double, 3> dimensions;
    };
    const std::array samples = {
        Case{QStringLiteral("box_in.iges"),
             QStringLiteral("solid.IGES"),
             QStringLiteral("in"),
             QStringLiteral("import-1"),
             true,
             1,
             6,
             {25.4, 50.8, 76.2}},
        Case{QStringLiteral("cylinder_surface_mm.igs"),
             QStringLiteral("curved.IGS"),
             QStringLiteral("mm"),
             QStringLiteral("import-2"),
             false,
             0,
             1,
             {10.0, 10.0, 20.0}},
        Case{QStringLiteral("box_with_detached_face.igs"),
             QStringLiteral("mixed.IGS"),
             QStringLiteral("mm"),
             QStringLiteral("import-3"),
             false,
             1,
             7,
             {40.0, 20.0, 30.0}},
    };
    auto* interaction = model.importInteraction();
    for (const auto& sample : samples) {
        SCOPED_TRACE(sample.sourceName.toStdString());
        const auto source = fixture.filePath(sample.sourceName);
        ASSERT_TRUE(QFile::copy(geometry_fixture(sample.fixtureName), source));
        ASSERT_TRUE(interaction->open());
        QTRY_VERIFY(interaction->canEdit());
        ASSERT_TRUE(interaction->previewFile(source));
        QTRY_VERIFY(interaction->canSubmit());
        EXPECT_TRUE(model.importPreviewIsGeometry());
        EXPECT_TRUE(model.importPreviewHasBrep());
        EXPECT_FALSE(model.importPreviewHasEmbeddedMesh());
        EXPECT_EQ(model.importPreviewSourceUnits(), sample.units);
        EXPECT_GT(model.importPreviewTriangleCount(), 0U);
        ASSERT_TRUE(interaction->submit());
        QTRY_VERIFY(model.importedPartIds().contains(sample.part));
        ASSERT_TRUE(wait_for_active_mesh(model, sample.part));
        ASSERT_TRUE(QFile::remove(source));
    }

    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    const auto imports = QJsonDocument::fromJson(manifest.readAll())
                             .object()
                             .value(QStringLiteral("imports"))
                             .toArray();
    manifest.close();
    const auto sampleCount = static_cast<qsizetype>(samples.size());
    ASSERT_EQ(imports.size(), sampleCount);
    for (qsizetype index = 0; index < imports.size(); ++index) {
        const auto& sample = samples[index];
        const auto record = imports.at(index).toObject();
        EXPECT_EQ(record.value(QStringLiteral("id")).toString(), sample.part);
        EXPECT_EQ(record.value(QStringLiteral("format")).toString(), QStringLiteral("iges"));
        EXPECT_EQ(record.value(QStringLiteral("source_name")).toString(), sample.sourceName);
        EXPECT_EQ(record.value(QStringLiteral("units")).toString(), sample.units);
        EXPECT_TRUE(record.value(QStringLiteral("source_digest"))
                        .toString()
                        .startsWith(QStringLiteral("sha256:")));
    }
    const QDir package(QFileInfo(model.currentPath()).absolutePath());
    const QDir geometryAssets(package.filePath(QStringLiteral("assets/geometry")));
    EXPECT_EQ(geometryAssets.entryList({QStringLiteral("*.pbrep")}, QDir::Files).size(),
              sampleCount);

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    for (const auto& sample : samples) {
        SCOPED_TRACE(sample.part.toStdString());
        reopened.openImportRecord(sample.part);
        ASSERT_TRUE(wait_for_active_mesh(reopened, sample.part));
        const auto settings = reopened.planSettings();
        EXPECT_EQ(settings.value(QStringLiteral("canSelectSolid3d")).toBool(), sample.canMeshSolid);
        EXPECT_EQ(settings.value(QStringLiteral("canGenerateVolumeMesh")).toBool(),
                  sample.canMeshSolid);
        QTRY_COMPARE(reopened.geometryRepair().value(QStringLiteral("diagnosis")).toString(),
                     QStringLiteral("Repair is unavailable for this source format."));
        EXPECT_FALSE(reopened.geometryRepair().value(QStringLiteral("canRepair")).toBool());

        const auto exported = fixture.filePath(sample.part + QStringLiteral(".step"));
        const auto cancellation = panta::ffi::export_cancellation_new();
        panta::bridge::run_file_export(
            reopened.currentPath(),
            {panta::ffi::ExportKind::Geometry, sample.part.toStdString(), "", 0}, exported, false,
            *cancellation);
        QFile file(exported);
        ASSERT_TRUE(file.open(QIODevice::ReadOnly));
        std::istringstream step(file.readAll().toStdString());
        const auto roundTrip = panta::geometry::prepare_step_asset(step);
        ASSERT_EQ(roundTrip.status, panta::geometry::GeometryImportStatus::kNone)
            << roundTrip.detail;
        EXPECT_EQ(roundTrip.summary.source_unit, panta::geometry::LengthUnit::kMillimetre);
        EXPECT_EQ(roundTrip.summary.solids, sample.solids);
        EXPECT_EQ(roundTrip.summary.faces, sample.faces);
        EXPECT_EQ(roundTrip.can_mesh_solid, sample.canMeshSolid);
        ASSERT_FALSE(roundTrip.brep.empty());
        for (std::size_t axis = 0; axis < sample.dimensions.size(); ++axis) {
            EXPECT_NEAR(roundTrip.summary.bbox_max[axis] - roundTrip.summary.bbox_min[axis],
                        sample.dimensions[axis], 1e-5);
        }
    }

    reopened.openImportRecord(QStringLiteral("import-1"));
    ASSERT_TRUE(wait_for_active_mesh(reopened, QStringLiteral("import-1")));
    ASSERT_TRUE(select_solid_mesh(reopened));
    reopened.generateVolumeMesh(20.0);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_FALSE(reopened.previewedVolumeMesh().isEmpty())
        << reopened.volumeMeshStatus().toStdString();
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

    const auto part = model.activeDocumentId();
    QTRY_VERIFY(!model.volumeMeshCatalog().value(part).toList().isEmpty());
    const auto sourceVolume = model.volumeMeshCatalog().value(part).toList().front().toMap();
    ASSERT_TRUE(sourceVolume.value(QStringLiteral("reusesSource")).toBool());
    const auto alias = sourceVolume.value(QStringLiteral("asset")).toString();
    DeferredVolumeMeshCatalogViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    ASSERT_TRUE(reopened.catalogPending());
    reopened.setViewportLayerMeshVisible(-1, false);
    reopened.previewVolumeMesh(part, alias);
    QTRY_COMPARE(reopened.previewedVolumeMesh(), alias);
    const auto aliasPreview = reopened.mesh_snapshot();
    ASSERT_TRUE(aliasPreview && aliasPreview->geometry);
    ASSERT_TRUE(reopened.volumeMeshCatalog().value(part).toList().isEmpty());
    EXPECT_EQ(reopened.viewportAssetKey(), QStringLiteral("source-mesh"));
    EXPECT_TRUE(reopened.viewportLogMeshKey().isEmpty());
    EXPECT_FALSE(reopened.mesh_edges_visible(*aliasPreview));
    reopened.setViewportLayerVisible(-1, false);
    reopened.releaseCatalog();
    QTRY_VERIFY(!reopened.volumeMeshCatalog().value(part).toList().isEmpty());
    EXPECT_EQ(reopened.mesh_snapshot(), aliasPreview);
    EXPECT_FALSE(reopened.mesh_visible(*aliasPreview));
    EXPECT_FALSE(reopened.mesh_edges_visible(*aliasPreview));
    reopened.showSourceGeometry();
    ASSERT_TRUE(reopened.mesh_snapshot());
    EXPECT_FALSE(reopened.mesh_visible(*reopened.mesh_snapshot()));
    reopened.setViewportLayerVisible(-1, true);
    const QDir assets(
        QFileInfo(reopened.currentPath()).absoluteDir().filePath(QStringLiteral("assets")));
    const QDir meshes(assets.filePath(QStringLiteral("meshes")));
    EXPECT_EQ(meshes.entryList({QStringLiteral("*.pmesh")}, QDir::Files).size(), 1);
    EXPECT_FALSE(assets.exists(QStringLiteral("vtu")));
    const QDir results(assets.filePath(QStringLiteral("results")));
    EXPECT_EQ(results.entryList({QStringLiteral("*.presult")}, QDir::Files).size(), 1);
    const auto fields = reopened.vtuResult()->fields();
    ASSERT_EQ(fields.size(), 2);
    EXPECT_TRUE(fields.at(0).toMap().value(QStringLiteral("pointData")).toBool());
    EXPECT_FALSE(fields.at(1).toMap().value(QStringLiteral("pointData")).toBool());

    reopened.vtuResult()->show(0);
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 0);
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
    reopened.vtuResult()->show(1);
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 1);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, std::vector<double>(4, 125.0));
    EXPECT_EQ(reopened.mesh_snapshot()->geometry, points->geometry);

    // 先冻结后台读取，再快速提交字段选择。只有最新的一条待处理请求能入队。
    reopened.holdVtuWork = true;
    reopened.vtuResult()->show(0);
    reopened.vtuResult()->show(1);
    reopened.vtuResult()->show(0);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.held.size(), 1U);
    EXPECT_EQ(reopened.vtuResult()->selectedField(), 1);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 0);
    EXPECT_EQ(reopened.vtuResult()->scale().value(QStringLiteral("unit")).toString(),
              QStringLiteral("K"));

    ASSERT_FALSE(reopened.openProjectUrl(QUrl(QStringLiteral("qrc:/fixture.panta"))));
    const auto reentrant = QObject::connect(&reopened, &ProjectViewModel::errorChanged, &reopened,
                                            [&reopened] { reopened.vtuResult()->show(1); });
    reopened.vtuResult()->show(0);
    QObject::disconnect(reentrant);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 1);

    reopened.vtuResult()->show(0);
    reopened.vtuResult()->show(1);
    reopened.vtuResult()->clear();
    reopened.vtuResult()->show(1);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.held.size(), 1U);
    EXPECT_EQ(reopened.vtuResult()->selectedField(), -1);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 1);
    reopened.vtuResult()->clear();
    EXPECT_FALSE(reopened.mesh_snapshot()->has_scalars());
    QTRY_VERIFY(!reopened.volumeMeshCatalog().value(QStringLiteral("import-1")).toList().isEmpty());
    reopened.requestAssetCapabilities();
    QTRY_COMPARE(reopened.assetCapabilities().value(QStringLiteral("part")).toString(),
                 QStringLiteral("import-1"));
    const auto capabilities = reopened.assetCapabilities();
    EXPECT_EQ(capabilities.value(QStringLiteral("sourceTopology")).toString(),
              QStringLiteral("tet4-single-region"));
    EXPECT_EQ(capabilities.value(QStringLiteral("sourceRegionCount")).toUInt(), 1U);
    EXPECT_TRUE(capabilities.value(QStringLiteral("canReuseOriginalTet")).toBool());
    EXPECT_TRUE(capabilities.value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    const auto resultFields = capabilities.value(QStringLiteral("resultFields")).toList();
    ASSERT_GE(resultFields.size(), 2);
    for (const auto& field : resultFields) {
        EXPECT_EQ(field.toMap().value(QStringLiteral("asset")),
                  capabilities.value(QStringLiteral("sourceAsset")));
        EXPECT_EQ(field.toMap().value(QStringLiteral("revision")),
                  capabilities.value(QStringLiteral("sourceRevision")));
    }
    const auto meshVersions =
        reopened.volumeMeshCatalog().value(QStringLiteral("import-1")).toList();
    ASSERT_EQ(meshVersions.size(), 1);
    const auto originalMesh = meshVersions.constFirst().toMap();
    EXPECT_EQ(originalMesh.value(QStringLiteral("tetrahedra")).toULongLong(), 1U);
    EXPECT_TRUE(originalMesh.value(QStringLiteral("reusesSource")).toBool());
    EXPECT_FALSE(originalMesh.value(QStringLiteral("analysis")).toBool());
    EXPECT_TRUE(reopened.planSettings().value(QStringLiteral("meshType")).toString().isEmpty());
    reopened.setViewportLayerMeshVisible(-1, false);
    reopened.toggleVolumeMeshPreview();
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(reopened.previewedVolumeMesh(),
              originalMesh.value(QStringLiteral("asset")).toString());
    ASSERT_TRUE(reopened.mesh_snapshot()->geometry);
    EXPECT_FALSE(reopened.mesh_edges_visible(*reopened.mesh_snapshot()));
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
    const auto analysisGrid = panta::vtk_io::read_vtu(volumeFile.readAll().toStdString(),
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
    QSignalSpy starts(&reopened, &ProjectViewModel::volumeMeshGenerationStarted);
    QSignalSpy finishes(&reopened, &ProjectViewModel::volumeMeshGenerationFinished);
    reopened.generateVolumeMesh(8.0);
    reopened.generateVolumeMesh(8.00);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    QTRY_COMPARE(reopened.volumeMeshCatalog().value(QStringLiteral("import-1")).toList().size(), 2);
    const auto generated = reopened.previewedVolumeMesh();
    ASSERT_FALSE(generated.isEmpty());
    EXPECT_EQ(starts.count(), 1);
    EXPECT_NE(generated, alias);
    EXPECT_TRUE(reopened.viewportAssetKey().startsWith(QStringLiteral("mesh:") + generated + u':'));
    reopened.selectImportedResult(1);
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 1);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, std::vector<double>(4, 125.0));
    EXPECT_EQ(reopened.viewportAssetKey(), QStringLiteral("source-mesh"));
    EXPECT_EQ(reopened.previewedVolumeMesh(), generated);
    reopened.previewVolumeMesh(part, alias);
    QTRY_COMPARE(reopened.previewedVolumeMesh(), alias);
    EXPECT_EQ(reopened.viewportAssetKey(), QStringLiteral("source-mesh"));
    const auto savedRevision = reopened.planSettings().value(QStringLiteral("revision"));
    const auto beforeMatch = reopened.mesh_snapshot();
    reopened.generateVolumeMesh(8.00);
    QTRY_VERIFY(
        !reopened.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
    reopened.cancelMatchingVolumeMesh();
    EXPECT_EQ(reopened.mesh_snapshot(), beforeMatch);
    EXPECT_EQ(reopened.planSettings().value(QStringLiteral("revision")), savedRevision);
    reopened.generateVolumeMesh(8.0);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    QTRY_VERIFY(
        !reopened.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
    reopened.showMatchingVolumeMesh();
    QTRY_COMPARE(reopened.previewedVolumeMesh(), generated);
    EXPECT_EQ(starts.count(), 1);
    EXPECT_EQ(reopened.planSettings().value(QStringLiteral("revision")), savedRevision);
    EXPECT_TRUE(reopened.viewportAssetKey().startsWith(QStringLiteral("mesh:") + generated + u':'));
    ASSERT_TRUE(reopened.mesh_snapshot());
    EXPECT_TRUE(reopened.mesh_edges_visible(*reopened.mesh_snapshot()));

    reopened.previewVolumeMesh(part, alias);
    QTRY_COMPARE(reopened.previewedVolumeMesh(), alias);
    ProjectViewModel beforeRegeneration;
    ASSERT_TRUE(finish_project_operation(beforeRegeneration,
                                         beforeRegeneration.openProject(reopened.currentPath())));
    beforeRegeneration.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(beforeRegeneration, part));
    const auto beforeMissingMatch = reopened.mesh_snapshot();
    reopened.generateVolumeMesh(8.0);
    QTRY_VERIFY(
        !reopened.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
    const auto path = meshes.filePath(generated + QStringLiteral(".pmesh"));
    ASSERT_TRUE(QFile::remove(path));
    reopened.showMatchingVolumeMesh();
    QTRY_VERIFY(!reopened.volumeMeshBusy());
    EXPECT_EQ(reopened.mesh_snapshot(), beforeMissingMatch);
    EXPECT_FALSE(reopened.volumeMeshStatus().isEmpty());
    EXPECT_EQ(reopened.planSettings().value(QStringLiteral("revision")), savedRevision);
    EXPECT_EQ(starts.count(), 1);
    reopened.generateVolumeMesh(8.0);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_EQ(starts.count(), 2);
    ASSERT_EQ(finishes.count(), 2);
    EXPECT_TRUE(finishes.last().first().toString().contains(generated));
    EXPECT_NE(reopened.previewedVolumeMesh(), generated);
    QTRY_COMPARE(reopened.volumeMeshCatalog().value(part).toList().size(), 3);
    const auto versions = reopened.volumeMeshCatalog().value(part).toList();
    const auto oldRevision = std::ranges::find_if(versions, [&generated](const QVariant& row) {
        return row.toMap().value(QStringLiteral("asset")) == generated;
    });
    ASSERT_NE(oldRevision, versions.end());
    EXPECT_FALSE(oldRevision->toMap().value(QStringLiteral("available")).toBool());
    const auto regenerated = reopened.previewedVolumeMesh();
    const auto replacementRow = std::ranges::find_if(versions, [&regenerated](const QVariant& row) {
        return row.toMap().value(QStringLiteral("asset")) == regenerated;
    });
    ASSERT_NE(replacementRow, versions.end());
    const auto replacementName = replacementRow->toMap().value(QStringLiteral("name")).toString();
    EXPECT_TRUE(replacementName.contains(QStringLiteral(" · Revision ")));
    QSignalSpy staleStarts(&beforeRegeneration, &ProjectViewModel::volumeMeshGenerationStarted);
    beforeRegeneration.generateVolumeMesh(8.0);
    QTRY_COMPARE(
        beforeRegeneration.geometryRepair().value(QStringLiteral("matchingMesh")).toString(),
        replacementName);
    EXPECT_EQ(staleStarts.count(), 0);
    beforeRegeneration.showMatchingVolumeMesh();
    QTRY_COMPARE(beforeRegeneration.previewedVolumeMesh(), regenerated);
    reopened.previewVolumeMesh(part, alias);
    QTRY_COMPARE(reopened.previewedVolumeMesh(), alias);
    reopened.bindPreviewedVolumeMesh();
    QTRY_VERIFY(!reopened.volumeMeshBusy());
    QTRY_VERIFY(std::ranges::any_of(reopened.volumeMeshCatalog().value(part).toList(),
                                    [&alias](const QVariant& item) {
                                        const auto row = item.toMap();
                                        return row.value(QStringLiteral("asset")) == alias &&
                                               row.value(QStringLiteral("analysis")).toBool();
                                    }));

    const auto exported = fixture.filePath(QStringLiteral("result.vtu"));
    panta::bridge::run_file_export(reopened.currentPath(),
                                   {panta::ffi::ExportKind::ImportedResult, "import-1", "", 0},
                                   exported, false, *cancellation);
    QFile file(exported);
    ASSERT_TRUE(file.open(QIODevice::ReadOnly));
    const auto grid =
        panta::vtk_io::read_vtu(file.readAll().toStdString(), panta::ffi::vtu_source_byte_limit());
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

    ProjectViewModel retry;
    ASSERT_TRUE(finish_project_operation(retry, retry.openProject(reopened.currentPath())));
    retry.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(retry, part));
    const auto reopenedRevision = retry.planSettings().value(QStringLiteral("revision"));
    const auto beforeRepeat = retry.mesh_snapshot();
    QSignalSpy retries(&retry, &ProjectViewModel::volumeMeshGenerationStarted);
    retry.generateVolumeMesh(8.00);
    QTRY_VERIFY(!retry.geometryRepair().value(QStringLiteral("matchingMesh")).toString().isEmpty());
    retry.cancelMatchingVolumeMesh();
    EXPECT_EQ(retries.count(), 0);
    EXPECT_EQ(retry.mesh_snapshot(), beforeRepeat);
    EXPECT_EQ(retry.planSettings().value(QStringLiteral("revision")), reopenedRevision);
}

TEST(ProjectViewModelExternalSyncTest, ClosedVtuSurfaceCanGenerateWhereOpenSurfaceCannot) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const QString grid = QStringLiteral(R"xml(<?xml version="1.0"?>
<VTKFile type="UnstructuredGrid" version="1.0" byte_order="LittleEndian">
<UnstructuredGrid><Piece NumberOfPoints="4" NumberOfCells="%1">
<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">0 0 0 6 0 0 0 6 0 0 0 6</DataArray></Points>
<Cells>
<DataArray type="Int64" Name="connectivity" format="ascii">%2</DataArray>
<DataArray type="Int64" Name="offsets" format="ascii">%3</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">%4</DataArray>
</Cells></Piece></UnstructuredGrid></VTKFile>)xml");
    const auto open = fixture.filePath(QStringLiteral("open.vtu"));
    const auto closed = fixture.filePath(QStringLiteral("closed.vtu"));
    ASSERT_TRUE(write_fixture_file(
        open, grid.arg(1)
                  .arg(QStringLiteral("0 2 1"), QStringLiteral("3"), QStringLiteral("5"))
                  .toUtf8()));
    ASSERT_TRUE(
        write_fixture_file(closed, grid.arg(4)
                                       .arg(QStringLiteral("0 2 1 0 1 3 0 3 2 1 2 3"),
                                            QStringLiteral("3 6 9 12"), QStringLiteral("5 5 5 5"))
                                       .toUtf8()));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("VTU surfaces"), fixture.path())));
    const auto importSurface = [&model](const QString& path) {
        auto* interaction = model.importInteraction();
        if (!interaction->open() || !QTest::qWaitFor([&] { return interaction->canEdit(); }) ||
            !interaction->previewFile(path) ||
            !QTest::qWaitFor([&] { return model.importPreviewReady(); }))
            return false;
        interaction->setCoordinateScale(1.0);
        return interaction->canSubmit() && interaction->submit();
    };
    ASSERT_TRUE(importSurface(open)) << model.errorDetail().toStdString();
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-1")));
    EXPECT_FALSE(model.planSettings().value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    EXPECT_EQ(model.planSettings().value(QStringLiteral("volumeMeshBlockedReason")).toString(),
              QStringLiteral("indexed-open-surface"));
    EXPECT_NE(model.mesh_snapshot(), nullptr);

    ASSERT_TRUE(importSurface(closed)) << model.errorDetail().toStdString();
    ASSERT_TRUE(wait_for_active_mesh(model, QStringLiteral("import-2")));
    EXPECT_TRUE(model.planSettings().value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    EXPECT_TRUE(
        model.planSettings().value(QStringLiteral("volumeMeshBlockedReason")).toString().isEmpty());

    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    auto legacy = QJsonDocument::fromJson(manifest.readAll()).object();
    manifest.close();
    auto assets = legacy.value(QStringLiteral("mesh_assets")).toObject();
    for (const auto& key : assets.keys()) {
        auto asset = assets.value(key).toObject();
        auto indexed = asset.value(QStringLiteral("indexed_import")).toObject();
        ASSERT_TRUE(indexed.contains(QStringLiteral("remesh")));
        indexed.remove(QStringLiteral("remesh"));
        asset.insert(QStringLiteral("indexed_import"), indexed);
        assets.insert(key, asset);
    }
    legacy.insert(QStringLiteral("mesh_assets"), assets);
    const auto folder = QFileInfo(manifest).dir();
    const auto legacyPath = folder.filePath(QStringLiteral("Legacy surfaces.panta"));
    ASSERT_TRUE(write_fixture_file(legacyPath, QJsonDocument(legacy).toJson()));
    const auto part = QStringLiteral("import-2");
    const auto records = legacy.value(QStringLiteral("imports")).toArray();
    ASSERT_EQ(records.size(), 2);
    const auto closedAsset = records.last().toObject().value(QStringLiteral("mesh_asset_id"));
    const auto relative = assets.value(closedAsset.toString())
                              .toObject()
                              .value(QStringLiteral("relative_path"))
                              .toString();
    ASSERT_FALSE(relative.isEmpty());
    const auto payload = folder.filePath(relative);
    const auto unavailable = payload + QStringLiteral(".unavailable");
    ASSERT_TRUE(QFile::rename(payload, unavailable));
    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(legacyPath)));
    EXPECT_FALSE(reopened.planSettings().value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    ASSERT_TRUE(QFile::rename(unavailable, payload));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    QTRY_VERIFY(reopened.planSettings().value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    ASSERT_TRUE(select_solid_mesh(reopened));
    reopened.generateVolumeMesh(1.5);
    QTRY_VERIFY_WITH_TIMEOUT(!reopened.volumeMeshBusy(), 20000);
    EXPECT_FALSE(reopened.previewedVolumeMesh().isEmpty())
        << reopened.volumeMeshStatus().toStdString();
    EXPECT_EQ(reopened.importedPartIds().size(), 2);
}

TEST(ProjectViewModelExternalSyncTest, VtpSurfaceAndFieldsSurviveSourceRemovalAndVtuExport) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto source = fixture.filePath(QStringLiteral("surface.VTP"));
    ASSERT_TRUE(QFile::copy(vtk_fixture(QStringLiteral("indexed_surface.vtp")), source));
    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("VTP"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_TRUE(interaction->open());
    QTRY_VERIFY(interaction->canEdit());
    ASSERT_TRUE(interaction->previewFile(source));
    QTRY_VERIFY(model.importPreviewReady());
    EXPECT_TRUE(model.importPreviewIsIndexedGrid());
    EXPECT_EQ(model.importPreviewTriangleCount(), 3U);
    EXPECT_EQ(model.importPreviewTetrahedra(), 0U);
    EXPECT_EQ(model.importPreviewFields().size(), 2);
    EXPECT_FALSE(interaction->canSubmit());
    interaction->setCoordinateScale(25.4);
    ASSERT_TRUE(interaction->submit());
    const auto part = QStringLiteral("import-1");
    QTRY_COMPARE(model.importedPartIds(), QStringList{part});
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    ASSERT_TRUE(QFile::remove(source));

    QFile manifest(model.currentPath());
    ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
    const auto imports = QJsonDocument::fromJson(manifest.readAll())
                             .object()
                             .value(QStringLiteral("imports"))
                             .toArray();
    manifest.close();
    ASSERT_EQ(imports.size(), 1);
    EXPECT_EQ(imports.at(0).toObject().value(QStringLiteral("format")).toString(),
              QStringLiteral("vtp"));
    const QDir assets(
        QFileInfo(model.currentPath()).absoluteDir().filePath(QStringLiteral("assets")));
    EXPECT_EQ(QDir(assets.filePath(QStringLiteral("meshes")))
                  .entryList({QStringLiteral("*.pmesh")}, QDir::Files)
                  .size(),
              1);
    EXPECT_EQ(QDir(assets.filePath(QStringLiteral("results")))
                  .entryList({QStringLiteral("*.presult")}, QDir::Files)
                  .size(),
              1);

    ProjectViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    const auto settings = reopened.planSettings();
    EXPECT_FALSE(settings.value(QStringLiteral("canSelectSolid3d")).toBool());
    EXPECT_FALSE(settings.value(QStringLiteral("canGenerateVolumeMesh")).toBool());
    reopened.vtuResult()->show(0);
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 0);
    const auto points = reopened.mesh_snapshot();
    ASSERT_NE(points->geometry, nullptr);
    ASSERT_EQ(points->geometry->points.size(), 6U);
    EXPECT_EQ(points->geometry->points[0], points->geometry->points[4]);
    ASSERT_EQ(points->point_scalars.size(), 6U);
    EXPECT_TRUE(std::isnan(points->point_scalars[0]));
    EXPECT_EQ(points->point_scalars[4], 330);
    reopened.vtuResult()->show(1);
    QTRY_COMPARE(reopened.vtuResult()->selectedField(), 1);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, (std::vector<double>{101, 202, 303}));

    const auto output = fixture.filePath(QStringLiteral("surface-results.vtu"));
    const auto cancellation = panta::ffi::export_cancellation_new();
    panta::bridge::run_file_export(reopened.currentPath(),
                                   {panta::ffi::ExportKind::ImportedResult, "import-1", "", 0},
                                   output, false, *cancellation);
    QFile exported(output);
    ASSERT_TRUE(exported.open(QIODevice::ReadOnly));
    const auto roundTrip = panta::vtk_io::read_vtu(exported.readAll().toStdString(),
                                                   panta::ffi::vtu_source_byte_limit());
    ASSERT_EQ(roundTrip.points.size(), 6U);
    EXPECT_EQ(roundTrip.points[0], roundTrip.points[4]);
    EXPECT_EQ(roundTrip.points[5], (std::array<double, 3>{50.8, 0.0, 0.0}));
    ASSERT_EQ(roundTrip.cells.size(), 3U);
    EXPECT_EQ(roundTrip.cells[0].nodes, (std::array<std::uint32_t, 4>{0, 1, 2, 0}));
    EXPECT_EQ(roundTrip.cells[1].nodes, (std::array<std::uint32_t, 4>{1, 3, 2, 0}));
    EXPECT_EQ(roundTrip.cells[2].nodes, (std::array<std::uint32_t, 4>{4, 5, 3, 0}));
    EXPECT_EQ(roundTrip.millimetres_per_unit, 1.0);
    EXPECT_EQ(roundTrip.time, 1.25);
    ASSERT_EQ(roundTrip.fields.size(), 3U);
    EXPECT_TRUE(roundTrip.fields[0].point_data);
    EXPECT_EQ(roundTrip.fields[0].units, "K");
    ASSERT_EQ(roundTrip.fields[0].values.size(), 6U);
    EXPECT_TRUE(std::isnan(roundTrip.fields[0].values[0]));
    EXPECT_EQ(roundTrip.fields[0].values[4], 330);
    EXPECT_EQ(roundTrip.fields[1].name, "source_face_id");
    EXPECT_EQ(roundTrip.fields[1].values, (std::vector<double>{7, 9, 11}));
    EXPECT_FALSE(roundTrip.fields[2].point_data);
    EXPECT_EQ(roundTrip.fields[2].units, "Pa");
    EXPECT_EQ(roundTrip.fields[2].values, (std::vector<double>{101, 202, 303}));
}

TEST(ProjectViewModelExternalSyncTest, ParallelVtkReopensAndExportsMergedTopologyAndFields) {
    for (const bool volume : {true, false}) {
        SCOPED_TRACE(volume ? "PVTU" : "PVTP");
        QTemporaryDir fixture;
        ASSERT_TRUE(fixture.isValid());
        const auto prefix = volume ? QStringLiteral("volume") : QStringLiteral("surface");
        const auto pieceSuffix = volume ? QStringLiteral("vtu") : QStringLiteral("vtp");
        const auto indexName =
            QStringLiteral("partitioned-") + prefix + QStringLiteral(".p") + pieceSuffix;
        const auto source = fixture.filePath(indexName);
        const auto first = prefix + QStringLiteral("-0.") + pieceSuffix;
        const auto last = prefix + QStringLiteral("-1.") + pieceSuffix;
        for (const auto& name : {indexName, first, last}) {
            ASSERT_TRUE(QFile::copy(vtk_fixture(QStringLiteral("partitioned/") + name),
                                    fixture.filePath(name)));
        }
        ProjectViewModel model;
        ASSERT_TRUE(finish_project_operation(
            model, model.createProject(QStringLiteral("Parallel"), fixture.path())));
        ASSERT_TRUE(model.inspectPart(source));
        QTRY_VERIFY(model.importPreviewReady());
        EXPECT_TRUE(model.importPreviewIsIndexedGrid());
        EXPECT_EQ(model.importPreviewTetrahedra(), volume ? 3U : 0U);
        EXPECT_EQ(model.importPreviewTriangleCount(), volume ? 10U : 3U);
        EXPECT_EQ(model.importPreviewFields().size(), 4);
        ASSERT_TRUE(model.beginImportPart(source, {}, false, 25.4));
        const auto part = QStringLiteral("import-1");
        QTRY_COMPARE(model.importedPartIds(), QStringList{part});
        for (const auto& name : {indexName, first, last}) {
            ASSERT_TRUE(QFile::remove(fixture.filePath(name)));
        }

        QFile manifest(model.currentPath());
        ASSERT_TRUE(manifest.open(QIODevice::ReadOnly));
        const auto imports = QJsonDocument::fromJson(manifest.readAll())
                                 .object()
                                 .value(QStringLiteral("imports"))
                                 .toArray();
        ASSERT_EQ(imports.size(), 1);
        EXPECT_EQ(imports.at(0).toObject().value(QStringLiteral("format")).toString(),
                  QStringLiteral("p") + pieceSuffix);
        const QDir assets(
            QFileInfo(model.currentPath()).absoluteDir().filePath(QStringLiteral("assets")));
        EXPECT_EQ(QDir(assets.filePath(QStringLiteral("meshes")))
                      .entryList({QStringLiteral("*.pmesh")}, QDir::Files)
                      .size(),
                  1);
        EXPECT_EQ(QDir(assets.filePath(QStringLiteral("results")))
                      .entryList({QStringLiteral("*.presult")}, QDir::Files)
                      .size(),
                  1);

        ProjectViewModel reopened;
        ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
        reopened.openImportRecord(part);
        ASSERT_TRUE(wait_for_active_mesh(reopened, part));
        EXPECT_EQ(reopened.planSettings().value(QStringLiteral("canSelectSolid3d")).toBool(),
                  volume);
        reopened.vtuResult()->show(3);
        QTRY_COMPARE(reopened.vtuResult()->selectedField(), 3);
        const auto displayed = reopened.mesh_snapshot()->cell_scalars;
        EXPECT_EQ(displayed.size(), volume ? 10U : 3U);
        EXPECT_NE(std::ranges::find(displayed, 303.0), displayed.cend());
        EXPECT_EQ(std::ranges::find(displayed, 999.0), displayed.cend());

        const auto output = fixture.filePath(QStringLiteral("round-trip.vtu"));
        const auto cancellation = panta::ffi::export_cancellation_new();
        panta::bridge::run_file_export(reopened.currentPath(),
                                       {panta::ffi::ExportKind::ImportedResult, "import-1", "", 0},
                                       output, false, *cancellation);
        QFile exported(output);
        ASSERT_TRUE(exported.open(QIODevice::ReadOnly));
        const auto grid = panta::vtk_io::read_vtu(exported.readAll().toStdString(),
                                                  panta::ffi::vtu_source_byte_limit());
        ASSERT_EQ(grid.points.size(), volume ? 9U : 6U);
        if (volume) {
            EXPECT_EQ(grid.points[3], grid.points[5]);
            EXPECT_EQ(grid.points[4], grid.points[8]);
            EXPECT_EQ(grid.points[4], (std::array<double, 3>{0.0, 0.0, -25.4}));
        } else {
            EXPECT_EQ(grid.points[1], grid.points[4]);
            EXPECT_EQ(grid.points[5], (std::array<double, 3>{25.4, -25.4, 0.0}));
        }
        EXPECT_EQ(grid.points[1], (std::array<double, 3>{50.8, 0.0, 0.0}));
        ASSERT_EQ(grid.cells.size(), 3U);
        using Nodes = std::array<std::uint32_t, 4>;
        EXPECT_EQ(grid.cells[0].nodes, (volume ? Nodes{0, 1, 2, 3} : Nodes{0, 1, 2, 0}));
        EXPECT_EQ(grid.cells[1].nodes, (volume ? Nodes{0, 2, 1, 4} : Nodes{1, 3, 2, 0}));
        EXPECT_EQ(grid.cells[2].nodes, (volume ? Nodes{6, 5, 7, 8} : Nodes{0, 5, 4, 0}));
        EXPECT_EQ(grid.millimetres_per_unit, 1.0);
        EXPECT_EQ(grid.time, 1.25);
        ASSERT_EQ(grid.fields.size(), 5U);
        EXPECT_EQ(grid.fields[0].name, "GlobalNodeId");
        const auto nodeIds = volume ? std::vector<double>{10, 11, 12, 13, 14, 15, 16, 17, 18}
                                    : std::vector<double>{10, 11, 12, 14, 15, 16};
        EXPECT_EQ(grid.fields[0].values, nodeIds);
        EXPECT_EQ(grid.fields[1].name, "Temperature");
        EXPECT_EQ(grid.fields[1].units, "K");
        ASSERT_EQ(grid.fields[1].values.size(), grid.points.size());
        EXPECT_TRUE(std::isnan(grid.fields[1].values.front()));
        EXPECT_EQ(grid.fields[1].values[volume ? 5U : 4U], 350);
        EXPECT_EQ(grid.fields[2].name, volume ? "region_id" : "source_face_id");
        EXPECT_EQ(grid.fields[2].values,
                  (volume ? std::vector<double>{1, 1, 1} : std::vector<double>{7, 9, 11}));
        EXPECT_EQ(grid.fields[3].name, "GlobalElementId");
        EXPECT_EQ(grid.fields[3].values, (std::vector<double>{40, 41, 42}));
        EXPECT_EQ(grid.fields[4].name, "Pressure");
        EXPECT_EQ(grid.fields[4].units, "Pa");
        EXPECT_EQ(grid.fields[4].values, (std::vector<double>{101, 202, 303}));
    }
}

TEST(ProjectViewModelExternalSyncTest, PvdPlaysSharedMeshAfterReopenAndExportsSelectedFrame) {
    QTemporaryDir fixture;
    ASSERT_TRUE(fixture.isValid());
    const auto index = fixture.filePath(QStringLiteral("series.PVD"));
    ASSERT_TRUE(write_fixture_file(index, R"xml(<VTKFile type="Collection"><Collection>
<DataSet timestep="0" file="first.vtu"/>
<DataSet timestep="0.0001" file="next.vtu"/>
<DataSet timestep="0.0002" file="missing-pressure.vtu"/>
<DataSet timestep="1.5" file="last.vtu"/>
</Collection></VTKFile>)xml"));
    const auto frame_xml = QStringLiteral(R"xml(
<VTKFile type="UnstructuredGrid" byte_order="LittleEndian"><UnstructuredGrid>
<Piece NumberOfPoints="4" NumberOfCells="1">
<PointData GlobalIds="node_ids">
<DataArray type="Int64" Name="node_ids" format="ascii">10 11 12 13</DataArray>
<DataArray type="Float64" Name="temperature" format="ascii">280 290 300 310</DataArray>
</PointData>
<CellData><DataArray type="Float64" Name="pressure" format="ascii">%1</DataArray></CellData>
<Points><DataArray type="Float64" NumberOfComponents="3" format="ascii">0 0 0 1 0 0 0 1 0 0 0 1</DataArray></Points>
<Cells>
<DataArray type="Int64" Name="connectivity" format="ascii">0 1 2 3</DataArray>
<DataArray type="Int64" Name="offsets" format="ascii">4</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">10</DataArray>
</Cells></Piece></UnstructuredGrid></VTKFile>)xml");
    const auto first = fixture.filePath(QStringLiteral("first.vtu"));
    const auto next = fixture.filePath(QStringLiteral("next.vtu"));
    const auto missing = fixture.filePath(QStringLiteral("missing-pressure.vtu"));
    const auto last = fixture.filePath(QStringLiteral("last.vtu"));
    ASSERT_TRUE(write_fixture_file(first, frame_xml.arg(100).toUtf8()));
    ASSERT_TRUE(write_fixture_file(next, frame_xml.arg(200).toUtf8()));
    auto missing_pressure = frame_xml.arg(3);
    missing_pressure.replace(QStringLiteral(R"(Name="pressure")"),
                             QStringLiteral(R"(Name="stress")"));
    missing_pressure.replace(QStringLiteral(R"(Name="temperature")"),
                             QStringLiteral(R"(Name="pressure")"));
    ASSERT_TRUE(write_fixture_file(missing, missing_pressure.toUtf8()));
    ASSERT_TRUE(write_fixture_file(last, frame_xml.arg(300).toUtf8()));

    ProjectViewModel model;
    ASSERT_TRUE(finish_project_operation(
        model, model.createProject(QStringLiteral("PVD"), fixture.path())));
    auto* interaction = model.importInteraction();
    ASSERT_TRUE(interaction->open());
    QTRY_VERIFY(interaction->canEdit());
    auto invalid_numbering = frame_xml.arg(200);
    invalid_numbering.replace(QStringLiteral(R"( GlobalIds="node_ids")"), QString());
    invalid_numbering.replace(QStringLiteral(R"(Name="node_ids")"),
                              QStringLiteral(R"(Name="GlobalNodeId")"));
    invalid_numbering.replace(QStringLiteral("10 11 12 13"),
                              QStringLiteral("9007199254740992 9007199254740993 12 13"));
    ASSERT_TRUE(write_fixture_file(next, invalid_numbering.toUtf8()));
    ASSERT_TRUE(interaction->previewFile(index));
    QTRY_COMPARE(model.errorCode(), QStringLiteral("project.import_parse_failed"));
    EXPECT_TRUE(model.errorDetail().contains(
        QStringLiteral("PVD frame 0.0001 (next.vtu): unsupported identity array GlobalNodeId")));
    EXPECT_TRUE(model.importedPartIds().isEmpty());
    QTRY_VERIFY(interaction->canEdit());

    ASSERT_TRUE(write_fixture_file(next, frame_xml.arg(200).toUtf8()));
    ASSERT_TRUE(interaction->previewFile(index));
    QTRY_VERIFY(model.importPreviewReady());
    EXPECT_TRUE(model.importPreviewIsIndexedGrid());
    EXPECT_FALSE(interaction->canSubmit());
    interaction->setCoordinateScale(25.4);
    ASSERT_TRUE(interaction->submit());
    const auto part = QStringLiteral("import-1");
    QTRY_COMPARE(model.importedPartIds(), QStringList{part});
    ASSERT_TRUE(wait_for_active_mesh(model, part));
    for (const auto& path : {index, first, next, missing, last})
        ASSERT_TRUE(QFile::remove(path));

    const QDir assets(
        QFileInfo(model.currentPath()).absoluteDir().filePath(QStringLiteral("assets")));
    EXPECT_EQ(QDir(assets.filePath(QStringLiteral("meshes")))
                  .entryList({QStringLiteral("*.pmesh")}, QDir::Files)
                  .size(),
              1);
    EXPECT_EQ(QDir(assets.filePath(QStringLiteral("results")))
                  .entryList({QStringLiteral("*.presult")}, QDir::Files)
                  .size(),
              4);
    HeldBackgroundViewModel reopened;
    ASSERT_TRUE(finish_project_operation(reopened, reopened.openProject(model.currentPath())));
    reopened.openImportRecord(part);
    ASSERT_TRUE(wait_for_active_mesh(reopened, part));
    auto* const result = reopened.vtuResult();
    EXPECT_EQ(result->times(), (QVariantList{0.0, 0.0001, 0.0002, 1.5}));
    EXPECT_EQ(result->frame(), 0);
    const auto catalog = result->fields();
    const auto pressure = std::ranges::find_if(catalog, [](const auto& field) {
        return field.toMap().value(QStringLiteral("name")).toString() == QStringLiteral("pressure");
    });
    ASSERT_NE(pressure, catalog.end());
    const auto field_index = static_cast<int>(pressure - catalog.begin());
    EXPECT_EQ(reopened.resultFrameCount(), 0);
    reopened.selectImportedResult(field_index);
    QTRY_COMPARE(result->selectedField(), field_index);
    const auto first_snapshot = reopened.mesh_snapshot();
    ASSERT_TRUE(first_snapshot->mesh_edges_available);
    EXPECT_EQ(reopened.resultFrameCount(), 4);
    EXPECT_EQ(reopened.resultFrame(), 0);
    EXPECT_TRUE(reopened.mesh_edges_visible(*first_snapshot));
    reopened.setViewportLayerMeshVisible(-1, false);
    EXPECT_FALSE(reopened.mesh_edges_visible(*first_snapshot));
    EXPECT_EQ(reopened.mesh_snapshot(), first_snapshot);
    reopened.setViewportLayerVisible(-1, false);
    EXPECT_FALSE(reopened.mesh_visible(*first_snapshot));
    reopened.setViewportLayerVisible(-1, true);
    EXPECT_TRUE(reopened.mesh_visible(*first_snapshot));
    EXPECT_FALSE(reopened.mesh_edges_visible(*first_snapshot));
    const auto geometry = first_snapshot->geometry;
    const auto first_scale = result->scale();
    EXPECT_EQ(first_snapshot->cell_scalars, (std::vector<double>{100, 100, 100, 100}));

    const auto layers = reopened.viewportLayers();
    QSignalSpy layerChanges(&reopened, &ProjectViewModel::viewportLayersChanged);
    QSignalSpy resultChanges(&reopened, &ProjectViewModel::viewportResultChanged);
    reopened.holdVtuWork = true;
    reopened.seekResult(1);
    ASSERT_EQ(reopened.held.size(), 1U);
    EXPECT_EQ(result->frame(), 0);
    EXPECT_EQ(reopened.resultFrame(), 0);
    EXPECT_EQ(result->selectedField(), field_index);
    EXPECT_EQ(result->scale(), first_scale);
    EXPECT_EQ(reopened.mesh_snapshot(), first_snapshot);

    // 旧请求仍在执行。跳到最后一帧时，结果及色阶只发布最新请求。
    result->selectFrame(3);
    ASSERT_EQ(reopened.held.size(), 1U);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.held.size(), 1U);
    EXPECT_EQ(result->frame(), 0);
    EXPECT_EQ(reopened.mesh_snapshot(), first_snapshot);
    reopened.releaseFirst();
    QTRY_COMPARE(reopened.resultFrame(), 3);
    EXPECT_EQ(resultChanges.count(), 1);
    EXPECT_EQ(layerChanges.count(), 0);
    EXPECT_EQ(reopened.viewportLayers(), layers);
    EXPECT_FALSE(reopened.mesh_edges_visible(*reopened.mesh_snapshot()));
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, (std::vector<double>{300, 300, 300, 300}));
    EXPECT_EQ(reopened.mesh_snapshot()->geometry, geometry);
    reopened.holdVtuWork = false;

    // 缺少的是单元场。即使出现同名点场，也要保留原先的压力字段选择。
    result->selectFrame(2);
    QCOMPARE(result->frame(), 2);
    EXPECT_EQ(result->selectedField(), -1);
    EXPECT_EQ(result->unavailableField(), QStringLiteral("pressure"));
    EXPECT_EQ(reopened.mesh_snapshot()->geometry, geometry);
    EXPECT_FALSE(reopened.mesh_snapshot()->has_scalars());
    EXPECT_TRUE(result->scale().isEmpty());

    reopened.playResult();
    QVERIFY(result->playing());
    QTRY_VERIFY(!result->playing());
    EXPECT_EQ(result->frame(), 3);
    EXPECT_EQ(result->selectedField(), field_index);
    EXPECT_TRUE(result->unavailableField().isEmpty());
    EXPECT_EQ(reopened.mesh_snapshot()->geometry, geometry);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, (std::vector<double>{300, 300, 300, 300}));

    result->selectFrame(1);
    QTRY_COMPARE(result->frame(), 1);
    EXPECT_EQ(result->selectedField(), field_index);
    EXPECT_EQ(reopened.mesh_snapshot()->cell_scalars, (std::vector<double>{200, 200, 200, 200}));

    const auto output = fixture.filePath(QStringLiteral("middle.vtu"));
    const auto cancellation = panta::ffi::export_cancellation_new();
    panta::bridge::run_file_export(reopened.currentPath(),
                                   {panta::ffi::ExportKind::ImportedResult, "import-1", "", 1},
                                   output, false, *cancellation);
    QFile exported(output);
    ASSERT_TRUE(exported.open(QIODevice::ReadOnly));
    const auto grid = panta::vtk_io::read_vtu(exported.readAll().toStdString(),
                                              panta::ffi::vtu_source_byte_limit());
    EXPECT_EQ(grid.time, 0.0001);
    EXPECT_EQ(grid.millimetres_per_unit, 1.0);
    ASSERT_GE(grid.points.size(), 2U);
    EXPECT_EQ(grid.points[1], (std::array<double, 3>{25.4, 0.0, 0.0}));
    const auto exported_pressure = std::ranges::find_if(
        grid.fields, [](const auto& field) { return field.name == "pressure"; });
    ASSERT_NE(exported_pressure, grid.fields.end());
    EXPECT_FALSE(exported_pressure->point_data);
    EXPECT_EQ(exported_pressure->values, (std::vector<double>{200}));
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
    const auto converted = panta::vtk_io::read_vtu(exported.readAll().toStdString(),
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
