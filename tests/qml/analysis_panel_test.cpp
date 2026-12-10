// 分析日志、结果树与侧栏面板的显示和交互回归。
#include "../support/qml/quick_item_helpers.hpp"
#if defined(PANTA_TEST_WITH_BRIDGE)
#include "project_view_model.hpp"
using panta::bridge::ProjectViewModel;
#endif
#include <QColor>
#include <QCoreApplication>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QFont>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QJSValue>
#include <QLocale>
#include <QMetaType>
#include <QObject>
#include <QPointer>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQmlPropertyMap>
#include <QQuickImageProvider>
#include <QQuickItem>
#include <QQuickItemGrabResult>
#include <QQuickWindow>
#include <QRect>
#include <QRegularExpression>
#include <QSignalSpy>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTranslator>
#include <QUrl>
#include <QVariantMap>
#include <QVector>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qobjectdefs.h>
#include <QtCore/qtmetamacros.h>
#include <QtQml/qqmlextensionplugin.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <icon_provider.hpp>
#include <qaccessible.h>
#include <qtestkeyboard.h>

Q_IMPORT_QML_PLUGIN(Panta_ShellPlugin)
#ifdef PANTA_TEST_WITH_BRIDGE
Q_IMPORT_QML_PLUGIN(Panta_BridgePlugin)
#endif

#include "qml_component_test_helpers.hpp"
using namespace panta::test::qml;

class AnalysisPanelTest final : public QObject {
    Q_OBJECT

  private slots:
    void logs_preserve_history_and_isolate_contexts() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        auto* panel = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/AnalysisLogPanel.qml"), owner);
        QVERIFY(panel != nullptr);
        auto* root = qobject_cast<QQuickItem*>(panel);
        auto* history = visual_item(root, QStringLiteral("analysisLogRunChoice"));
        auto* close = visual_item(root, QStringLiteral("analysisLogClose"));
        QVERIFY(history && close);
        QCOMPARE(panel->property("selectedRunIndex").toInt(), -1);
        QCOMPARE(panel->property("currentText").toString(),
                 QStringLiteral("No analysis logs yet."));
        QVERIFY(!history->property("enabled").toBool());

        const QVariantList runs{
            output_run(QStringLiteral("part-a"), QStringLiteral("run-1"), QStringLiteral("A1")),
            output_run(QStringLiteral("part-a"), QStringLiteral("run-2"), QStringLiteral("A2")),
            output_run(QStringLiteral("part-b"), QStringLiteral("run-2"), QStringLiteral("B2"))};
        panel->setProperty("contextId", QStringLiteral("part-a"));
        panel->setProperty("runs", runs);
        QTRY_COMPARE(panel->property("currentText").toString(), QStringLiteral("A2"));
        QCOMPARE(history->property("count").toInt(), 2);
        QVERIFY(QMetaObject::invokeMethod(history, "activated", Q_ARG(int, 0)));
        QTRY_COMPARE(panel->property("currentText").toString(), QStringLiteral("A1"));

        QSignalSpy closed(panel, SIGNAL(closeRequested()));
        QVERIFY(closed.isValid());
        QVERIFY(QMetaObject::invokeMethod(close, "clicked"));
        QCOMPARE(closed.count(), 1);
        panel->setProperty("visible", false);
        panel->setProperty("visible", true);
        QCOMPARE(panel->property("currentText").toString(), QStringLiteral("A1"));
        panel->setProperty("runs", runs);
        QCOMPARE(panel->property("currentText").toString(), QStringLiteral("A1"));

        panel->setProperty("contextId", QStringLiteral("part-b"));
        QTRY_COMPARE(panel->property("currentText").toString(), QStringLiteral("B2"));
        QCOMPARE(history->property("count").toInt(), 1);
        panel->setProperty("contextId", QStringLiteral("missing"));
        QTRY_COMPARE(panel->property("currentText").toString(),
                     QStringLiteral("No analysis logs yet."));
        QCOMPARE(panel->property("selectedRunIndex").toInt(), -1);
        QVERIFY(!history->property("enabled").toBool());
    }
    void logs_accept_empty_categories_and_change_tabs() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        auto* panel = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/AnalysisLogPanel.qml"), owner);
        QVERIFY(panel != nullptr);
        auto run =
            output_run(QStringLiteral("part"), QStringLiteral("run"), QStringLiteral("analysis"));
        run[QStringLiteral("categories")] = QVariantList{};
        panel->setProperty("contextId", QStringLiteral("part"));
        panel->setProperty("runs", QVariantList{run});
        QTRY_COMPARE(panel->property("currentText").toString(),
                     QStringLiteral("No analysis logs yet."));
        run[QStringLiteral("categories")] =
            QVariantList{QVariantMap{{QStringLiteral("id"), QStringLiteral("mesh")},
                                     {QStringLiteral("sourceText"), QStringLiteral("Mesh Log")},
                                     {QStringLiteral("text"), QStringLiteral("mesh text")}},
                         QVariantMap{{QStringLiteral("id"), QStringLiteral("analysis")},
                                     {QStringLiteral("sourceText"), QStringLiteral("Analysis Log")},
                                     {QStringLiteral("text"), QStringLiteral("analysis text")}}};
        panel->setProperty("runs", QVariantList{run});
        auto* tabs =
            visual_item(qobject_cast<QQuickItem*>(panel), QStringLiteral("analysisLogTabs"));
        QVERIFY(tabs != nullptr);
        QVERIFY(QMetaObject::invokeMethod(tabs, "tabActivated", Q_ARG(int, 0)));
        QTRY_COMPARE(panel->property("currentText").toString(), QStringLiteral("mesh text"));
        QVERIFY(QMetaObject::invokeMethod(tabs, "tabActivated", Q_ARG(int, 1)));
        QTRY_COMPARE(panel->property("currentText").toString(), QStringLiteral("analysis text"));
    }
    void log_updates_keep_the_reading_position() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQuickWindow window;
        window.resize(430, 180);
        QObject owner;
        auto* panel = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/AnalysisLogPanel.qml"), owner);
        QVERIFY(panel);
        auto* root = qobject_cast<QQuickItem*>(panel);
        QVERIFY(root);
        root->setParentItem(window.contentItem());
        root->setSize(window.size());
        window.show();
        auto* scroll = visual_item(root, QStringLiteral("analysisLogScroll"));
        QVERIFY(scroll);
        auto* viewport = scroll->property("contentItem").value<QQuickItem*>();
        QVERIFY(viewport);

        const auto part = QStringLiteral("part");
        const auto run = QStringLiteral("run");
        const auto history = QStringLiteral("\nRecent accepted step").repeated(40);
        panel->setProperty("contextId", part);
        panel->setProperty("runs",
                           QVariantList{output_run(part, run, QStringLiteral("Preparing"))});
        panel->setProperty(
            "runs", QVariantList{output_run(part, run, QStringLiteral("Running") + history)});
        QTRY_VERIFY(viewport->property("contentHeight").toReal() > viewport->height() + 60.0);
        const auto top = viewport->property("originY").toReal();
        QCOMPARE(viewport->property("contentY").toReal(), top);

        QVERIFY(viewport->setProperty("contentY", top + 60.0));
        panel->setProperty(
            "runs", QVariantList{output_run(part, run, QStringLiteral("Completed") + history)});
        QTRY_COMPARE(viewport->property("contentY").toReal(), top + 60.0);
    }
    void results_are_exclusive_across_groups_and_remember_runs() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQuickWindow window;
        window.resize(400, 300);
        QObject owner;
        auto run =
            output_run(QStringLiteral("part"), QStringLiteral("run-1"), QStringLiteral("log"));
        const QVariantList groups{
            QVariantMap{
                {QStringLiteral("sourceText"), QStringLiteral("Flow")},
                {QStringLiteral("results"),
                 QVariantList{
                     QVariantMap{{QStringLiteral("id"), QStringLiteral("fill")},
                                 {QStringLiteral("sourceText"), QStringLiteral("Fill time")}},
                     QVariantMap{
                         {QStringLiteral("id"), QStringLiteral("temperature")},
                         {QStringLiteral("sourceText"), QStringLiteral("Bulk temperature")}}}}},
            QVariantMap{{QStringLiteral("sourceText"), QString{}},
                        {QStringLiteral("results"),
                         QVariantList{QVariantMap{{QStringLiteral("id"), QStringLiteral("gate")},
                                                  {QStringLiteral("sourceText"),
                                                   QStringLiteral("Gating suitability")}}}}}};
        run[QStringLiteral("resultGroups")] = groups;
        QQmlComponent component(
            &engine,
            QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/AnalysisResultsTree.qml")));
        QVERIFY2(component.isReady(), qPrintable(component.errorString()));
        auto* tree = component.createWithInitialProperties({{QStringLiteral("run"), run}});
        QVERIFY2(tree != nullptr, qPrintable(component.errorString()));
        tree->setParent(&owner);
        auto* root = qobject_cast<QQuickItem*>(tree);
        root->setParentItem(window.contentItem());
        root->setWidth(400);
        QTRY_VERIFY(tree->property("selectedResultId").toString().isEmpty());
        auto* fill = visual_item(root, QStringLiteral("analysisResult_fill"));
        auto* temperature = visual_item(root, QStringLiteral("analysisResult_temperature"));
        auto* gate = visual_item(root, QStringLiteral("analysisResult_gate"));
        QVERIFY(fill && temperature && gate);
        QVERIFY(!fill->property("checked").toBool());
        QSignalSpy selected(tree, SIGNAL(resultSelected(QString)));
        QVERIFY(selected.isValid());
        QVERIFY(QMetaObject::invokeMethod(gate, "clicked"));
        QTRY_VERIFY(gate->property("checked").toBool());
        QVERIFY(!fill->property("checked").toBool());
        QCOMPARE(selected.constLast().constFirst().toString(), QStringLiteral("gate"));

        window.show();
        temperature->forceActiveFocus(Qt::TabFocusReason);
        QTest::keyClick(&window, Qt::Key_Space);
        QTRY_COMPARE(tree->property("selectedResultId").toString(), QStringLiteral("temperature"));
        QVERIFY(!gate->property("checked").toBool());
        QVERIFY(QMetaObject::invokeMethod(temperature, "clicked"));
        QVERIFY(temperature->property("checked").toBool());

        auto other = run;
        other[QStringLiteral("id")] = QStringLiteral("run-2");
        tree->setProperty("run", other);
        QTRY_VERIFY(tree->property("selectedResultId").toString().isEmpty());
        tree->setProperty("run", run);
        QTRY_COMPARE(tree->property("selectedResultId").toString(), QStringLiteral("temperature"));
        tree->setProperty("run", QVariant{});
        QTRY_VERIFY(tree->property("selectedResultId").toString().isEmpty());
    }
    void mesh_logs_tree_groups_imported_fields_and_fill_jobs() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQmlPropertyMap model;
        QObject owner;
        auto* panel = qobject_cast<QQuickItem*>(create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/SidebarPanel.qml"), owner));
        QVERIFY(panel != nullptr);
        panel->setProperty("projectOpen", true);
        panel->setProperty("importedPartIds", QStringList{QStringLiteral("part")});
        panel->setProperty("importedPartNames", QStringList{QStringLiteral("synthetic.stl")});
        panel->setProperty("activeDocumentId", QStringLiteral("part"));
        panel->setProperty("fillModel", QVariant::fromValue(static_cast<QObject*>(&model)));

        const QVariantList fields{
            QVariantMap{{QStringLiteral("id"), QStringLiteral("fill")},
                        {QStringLiteral("sourceText"), QStringLiteral("Fill time")}}};
        auto fill = output_run(QStringLiteral("part"), QStringLiteral("fill-1"), {});
        fill[QStringLiteral("startedAt")] = QStringLiteral("2026-01-01 00:00:00");
        fill[QStringLiteral("status")] = QStringLiteral("Completed");
        fill[QStringLiteral("resultGroups")] =
            QVariantList{QVariantMap{{QStringLiteral("sourceText"), QStringLiteral("Flow")},
                                     {QStringLiteral("results"), fields}}};
        const QVariantMap sourceMesh{{QStringLiteral("asset"), QString{}},
                                     {QStringLiteral("name"), QStringLiteral("Imported mesh")},
                                     {QStringLiteral("imported"), true},
                                     {QStringLiteral("runs"), QVariantList{}}};
        const QVariantMap generatedMesh{
            {QStringLiteral("asset"), QStringLiteral("generated-asset:7")},
            {QStringLiteral("name"), QStringLiteral("Mesh · 1.50 mm")},
            {QStringLiteral("imported"), false},
            {QStringLiteral("runs"), QVariantList{fill}}};
        panel->setProperty("meshLogGroups", QVariantList{sourceMesh, generatedMesh});

        const auto resultName = QStringLiteral("analysisResult_fill");
        const auto logsToggleName = QStringLiteral("meshLogsNodeAction_generated-asset:7");
        auto* result = visual_item(panel, resultName);
        auto* meshLogsToggle = visual_item(panel, logsToggleName);
        QVERIFY(result && result->isVisible());
        QVERIFY(meshLogsToggle);
        QVERIFY(QMetaObject::invokeMethod(meshLogsToggle, "clicked"));
        QVERIFY(!result->isVisible());
        panel->setProperty("viewportLogMeshKey", QStringLiteral("generated-asset:7"));
        QVERIFY(QMetaObject::invokeMethod(panel, "revealCurrentLogs"));
        QTRY_VERIFY(result->isVisible());
        QVERIFY(QMetaObject::invokeMethod(meshLogsToggle, "clicked"));

        panel->setProperty(
            "volumeMeshCatalog",
            QVariantMap{
                {QStringLiteral("part"),
                 QVariantList{
                     QVariantMap{{QStringLiteral("asset"), QStringLiteral("source-alias")},
                                 {QStringLiteral("meshKey"), QStringLiteral("source-alias:3")},
                                 {QStringLiteral("revision"), 3},
                                 {QStringLiteral("name"), QStringLiteral("Reused source mesh")},
                                 {QStringLiteral("available"), true},
                                 {QStringLiteral("analysis"), true},
                                 {QStringLiteral("reusesSource"), true}},
                     QVariantMap{{QStringLiteral("asset"), QStringLiteral("generated-asset")},
                                 {QStringLiteral("meshKey"), QStringLiteral("generated-asset:7")},
                                 {QStringLiteral("revision"), 7},
                                 {QStringLiteral("name"), QStringLiteral("Mesh · 1.50 mm")},
                                 {QStringLiteral("available"), true},
                                 {QStringLiteral("analysis"), false}}}}});
        QCOMPARE(visual_items(panel, logsToggleName).size(), 1);
        result = visual_item(panel, resultName);
        meshLogsToggle = visual_item(panel, logsToggleName);
        QVERIFY(result && !result->isVisible());
        QVERIFY(meshLogsToggle);
        QVERIFY(QMetaObject::invokeMethod(meshLogsToggle, "clicked"));
        QVERIFY(result->isVisible());

        QVERIFY(visual_item(panel, QStringLiteral("meshLogsNode_source:part")) != nullptr);
        QVERIFY(visual_item(panel, QStringLiteral("meshLogsNode_generated-asset:7")) != nullptr);
        QVERIFY(visual_item(panel, QStringLiteral("volumeMeshRevision_source-alias")) == nullptr);
        QVERIFY(visual_item(panel, QStringLiteral("fillLogRun_fill-1")) != nullptr);
        QVERIFY(visual_item(panel, QStringLiteral("importedVtuMesh_source:part")) != nullptr);
        QVERIFY(panel->setProperty("vtuResultFields", fields));
        auto* importedField = visual_item(panel, QStringLiteral("importedVtuField_source:part_0"));
        QVERIFY(importedField != nullptr);
        auto* sourceGroup = visual_item(panel, QStringLiteral("meshLogsNodeAction_source:part"));
        QVERIFY(sourceGroup != nullptr);
        QVERIFY(QMetaObject::invokeMethod(sourceGroup, "clicked"));
        QVERIFY(!importedField->isVisible());
        auto changedMesh = generatedMesh;
        auto changedRun = fill;
        changedRun[QStringLiteral("status")] = QStringLiteral("Completed with warnings");
        changedMesh[QStringLiteral("runs")] = QVariantList{changedRun};
        QVERIFY(panel->setProperty("meshLogGroups", QVariantList{sourceMesh, changedMesh}));
        importedField = visual_item(panel, QStringLiteral("importedVtuField_source:part_0"));
        QVERIFY(importedField != nullptr);
        QVERIFY(!importedField->isVisible());
        sourceGroup = visual_item(panel, QStringLiteral("meshLogsNodeAction_source:part"));
        QVERIFY(sourceGroup != nullptr);
        QVERIFY(QMetaObject::invokeMethod(sourceGroup, "clicked"));
        QVERIFY(importedField->isVisible());
        auto* sourceMeshToggle = visual_item(panel, QStringLiteral("meshNodeToggle_source:part"));
        QVERIFY(sourceMeshToggle != nullptr);
        QVERIFY(QMetaObject::invokeMethod(sourceMeshToggle, "clicked"));
        QVERIFY(!importedField->isVisible());
        QVERIFY(QMetaObject::invokeMethod(sourceMeshToggle, "clicked"));
        QVERIFY(importedField->isVisible());
        QSignalSpy fieldSelected(panel, SIGNAL(vtuResultSelected(int)));
        QVERIFY(fieldSelected.isValid());
        QVERIFY(QMetaObject::invokeMethod(importedField, "clicked"));
        QCOMPARE(fieldSelected.size(), 1);
        QCOMPARE(fieldSelected.constFirst().constFirst().toInt(), 0);

        QSignalSpy logSelected(panel, SIGNAL(logRunSelected(QString)));
        QVERIFY(logSelected.isValid());
        result = visual_item(panel, resultName);
        QVERIFY(result != nullptr);
        QCOMPARE(result->property("text").toString(),
                 QStringLiteral("Fill job · 2026-01-01 00:00:00 · Fill time"));
        QVERIFY(result->isVisible());
        QVERIFY(QMetaObject::invokeMethod(result, "clicked"));
        QCOMPARE(logSelected.size(), 0);
        auto* detailsAction = visual_item(panel, QStringLiteral("fillLogDetailsAction_fill-1"));
        QVERIFY(detailsAction != nullptr);
        QVERIFY(QMetaObject::invokeMethod(detailsAction, "clicked"));
        QCOMPARE(logSelected.size(), 1);
        QCOMPARE(logSelected.constFirst().constFirst().toString(), QStringLiteral("fill-1"));
        meshLogsToggle = visual_item(panel, logsToggleName);
        QVERIFY(meshLogsToggle != nullptr);
        auto* generatedMeshToggle =
            visual_item(panel, QStringLiteral("meshNodeToggle_generated-asset:7"));
        QVERIFY(generatedMeshToggle != nullptr);
        QVERIFY(QMetaObject::invokeMethod(generatedMeshToggle, "clicked"));
        QVERIFY(!result->isVisible());
        QVERIFY(QMetaObject::invokeMethod(generatedMeshToggle, "clicked"));
        QVERIFY(result->isVisible());
        QVERIFY(QMetaObject::invokeMethod(meshLogsToggle, "clicked"));
        QVERIFY(!result->isVisible());
        QVERIFY(QMetaObject::invokeMethod(meshLogsToggle, "clicked"));
        QVERIFY(result->isVisible());
        QSignalSpy selected(panel, SIGNAL(resultSelected(QString, QString)));
        QVERIFY(selected.isValid());
        QVERIFY(QMetaObject::invokeMethod(result, "clicked"));
        QCOMPARE(selected.size(), 1);
        QCOMPARE(selected.first().at(0).toString(), QStringLiteral("fill-1"));
        auto* partToggle = visual_item(panel, QStringLiteral("projectTreePartToggle_part"));
        QVERIFY(partToggle != nullptr);
        QVERIFY(QMetaObject::invokeMethod(partToggle, "clicked"));
        QVERIFY(!result->isVisible());
        QVERIFY(QMetaObject::invokeMethod(panel, "revealCurrentLogs"));
        QTRY_VERIFY(result->isVisible());
        QVERIFY(visual_item(panel, QStringLiteral("meshLogsNode_source:part")) != nullptr);
    }
    void logs_are_nested_in_project_tree_not_plan_tasks() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        auto* panel = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/SidebarPanel.qml"), owner);
        QVERIFY(panel != nullptr);
        auto* root = qobject_cast<QQuickItem*>(panel);
        panel->setProperty("projectOpen", true);
        panel->setProperty("importedPartNames", QStringList{QStringLiteral("part.stl")});
        panel->setProperty("importedPartIds", QStringList{QStringLiteral("part")});
        panel->setProperty("activeDocumentId", QStringLiteral("part"));
        const QVariantMap meshA{{QStringLiteral("asset"), QStringLiteral("mesh-a")},
                                {QStringLiteral("meshKey"), QStringLiteral("mesh-a:3")},
                                {QStringLiteral("revision"), 3},
                                {QStringLiteral("name"), QStringLiteral("Mesh A")},
                                {QStringLiteral("available"), true},
                                {QStringLiteral("analysis"), false},
                                {QStringLiteral("reusesSource"), false}};
        const QVariantMap meshB{{QStringLiteral("asset"), QStringLiteral("mesh-b")},
                                {QStringLiteral("meshKey"), QStringLiteral("mesh-b:8")},
                                {QStringLiteral("revision"), 8},
                                {QStringLiteral("name"), QStringLiteral("Mesh B")},
                                {QStringLiteral("available"), true},
                                {QStringLiteral("analysis"), false},
                                {QStringLiteral("reusesSource"), false}};
        const QVariantMap original{{QStringLiteral("asset"), QStringLiteral("imported-tet")},
                                   {QStringLiteral("available"), true},
                                   {QStringLiteral("analysis"), false},
                                   {QStringLiteral("reusesSource"), true}};
        panel->setProperty(
            "volumeMeshCatalog",
            QVariantMap{{QStringLiteral("part"), QVariantList{meshA, meshB, original}}});
        panel->setProperty("previewedVolumeMesh", QStringLiteral("mesh-b"));
        panel->setProperty("viewportAssetKey", QStringLiteral("mesh:mesh-a:3"));
        auto* meshARow = visual_item(root, QStringLiteral("volumeMeshRevision_mesh-a"));
        auto* meshBRow = visual_item(root, QStringLiteral("volumeMeshRevision_mesh-b"));
        QVERIFY(meshARow && meshBRow);
        QVERIFY(meshARow->property("primaryAction").toBool());
        QVERIFY(!meshBRow->property("primaryAction").toBool());
        QCOMPARE(panel->property("previewedVolumeMesh").toString(), QStringLiteral("mesh-b"));
        QVERIFY(panel->setProperty(
            "meshLogGroups", QVariantList{QVariantMap{{QStringLiteral("asset"), QString{}},
                                                      {QStringLiteral("imported"), true},
                                                      {QStringLiteral("runs"), QVariantList{}}}}));
        panel->setProperty("viewportAssetKey", QStringLiteral("source-mesh"));
        auto* sourceMeshRow = visual_item(root, QStringLiteral("sourceMeshLogsAction_part"));
        QVERIFY(sourceMeshRow);
        QVERIFY(sourceMeshRow->property("primaryAction").toBool());
        QSignalSpy preview(panel, SIGNAL(volumeMeshPreviewRequested(QString, QString)));
        QVERIFY(preview.isValid());
        QVERIFY(QMetaObject::invokeMethod(sourceMeshRow, "clicked"));
        QCOMPARE(preview.size(), 1);
        QCOMPARE(preview.first().at(0).toString(), QStringLiteral("part"));
        QCOMPARE(preview.first().at(1).toString(), QStringLiteral("imported-tet"));
        QVERIFY(visual_item(root, QStringLiteral("planTaskAction_logs")) == nullptr);
        QVERIFY(visual_item(root, QStringLiteral("meshLogsNodeAction_source:part")) != nullptr);

        auto unavailable = meshB;
        unavailable.insert(QStringLiteral("available"), false);
        panel->setProperty(
            "volumeMeshCatalog",
            QVariantMap{{QStringLiteral("part"), QVariantList{meshA, unavailable, original}}});
        QTRY_VERIFY(visual_item(root, QStringLiteral("volumeMeshRevision_mesh-b")));
        meshBRow = visual_item(root, QStringLiteral("volumeMeshRevision_mesh-b"));
        auto* availableRow = visual_item(root, QStringLiteral("volumeMeshRevision_mesh-a"));
        QVERIFY(availableRow);
        QVERIFY(availableRow->property("enabled").toBool());
        QVERIFY(!meshBRow->property("enabled").toBool());
        QVERIFY(!meshBRow->property("dimText").toString().isEmpty());
    }
    void mesh_tool_requires_create_mesh_action() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        QObject* panel = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/SidebarPanel.qml"), owner);
        QVERIFY(panel != nullptr);
        auto* tabs = panel->findChild<QObject*>(QStringLiteral("panelTabs"));
        auto* information = panel->findChild<QObject*>(QStringLiteral("toolsInformation"));
        auto* mesh_tool = panel->findChild<QObject*>(QStringLiteral("meshToolPanel"));
        QVERIFY(tabs != nullptr);
        QVERIFY(information != nullptr);
        QVERIFY(mesh_tool != nullptr);

        tabs->setProperty("currentIndex", 1);
        QVERIFY(information->property("visible").toBool());
        QVERIFY(!mesh_tool->property("visible").toBool());

        tabs->setProperty("currentIndex", 0);
        QVERIFY(QMetaObject::invokeMethod(
            panel->findChild<QObject*>(QStringLiteral("projectTasksPage")), "openPlanTask",
            Q_ARG(QVariant, QVariant(QStringLiteral("create-mesh")))));
        QCOMPARE(tabs->property("currentIndex").toInt(), 1);
        QVERIFY(!information->property("visible").toBool());
        QVERIFY(mesh_tool->property("visible").toBool());
        const auto* edgeLength =
            mesh_tool->findChild<QObject*>(QStringLiteral("globalEdgeLengthField"));
        QVERIFY(edgeLength != nullptr);
        QCOMPARE(QLocale().toDouble(edgeLength->property("text").toString()), 1.5);

        QVERIFY(QMetaObject::invokeMethod(tabs, "tabActivated", Q_ARG(int, 1)));
        QVERIFY(information->property("visible").toBool());
        QVERIFY(!mesh_tool->property("visible").toBool());

        tabs->setProperty("currentIndex", 0);
        tabs->setProperty("currentIndex", 1);
        QVERIFY(information->property("visible").toBool());
        QVERIFY(!mesh_tool->property("visible").toBool());
    }
    void sidebar_tabs_match_empty_and_open_project_states() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQuickWindow window;
        QObject owner;
        auto* panel = qobject_cast<QQuickItem*>(create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/SidebarPanel.qml"), owner));
        QVERIFY(panel != nullptr);
        panel->setWidth(420);
        panel->setHeight(520);
        panel->setParentItem(window.contentItem());
        window.resize(640, 600);
        window.show();
        QTRY_VERIFY(panel->isVisible());

        auto* tabs = panel->findChild<QObject*>(QStringLiteral("panelTabs"));
        auto* tasks = visual_item(panel, QStringLiteral("projectTasksPage"));
        auto* tools = panel->findChild<QObject*>(QStringLiteral("toolsInformation"));
        auto* shared = panel->findChild<QObject*>(QStringLiteral("sharedViewsInformation"));
        QVERIFY(tabs && tasks && tools && shared);
        QCOMPARE(tabs->property("currentIndex").toInt(), 0);
        QVERIFY(tasks->property("visible").toBool());
        QVERIFY(!tools->property("visible").toBool());
        QVERIFY(!shared->property("visible").toBool());

        auto* openProject = visual_item(panel, QStringLiteral("openProjectTaskAction"));
        auto* newProject = visual_item(panel, QStringLiteral("newProjectTaskAction"));
        auto* projectEntry = visual_item(panel, QStringLiteral("projectTaskItem"));
        QVERIFY(openProject && newProject && projectEntry);
        QVERIFY(openProject->property("visible").toBool());
        QVERIFY(newProject->property("visible").toBool());
        QVERIFY(!projectEntry->property("visible").toBool());

        tabs->setProperty("currentIndex", 1);
        QTRY_VERIFY(tools->property("visible").toBool());
        QVERIFY(!tasks->property("visible").toBool());
        QVERIFY(!shared->property("visible").toBool());
        QCOMPARE(tools->property("titleText").toString(), QStringLiteral("Information"));
        const QStringList toolMessages{
            QStringLiteral("Use the tools above to access each tool."),
            QStringLiteral("Open a tool's help to learn how to use it."),
            QStringLiteral("Hold Ctrl while clicking to select multiple entities.")};
        QCOMPARE(tools->property("messages").toStringList(), toolMessages);

        tabs->setProperty("currentIndex", 2);
        QTRY_VERIFY(shared->property("visible").toBool());
        QVERIFY(!tasks->property("visible").toBool());
        QVERIFY(!tools->property("visible").toBool());
        QCOMPARE(shared->property("titleText").toString(), QStringLiteral("Information"));
        QCOMPARE(shared->property("messages").toStringList(),
                 QStringList{
                     QStringLiteral("Access Shared Views from the Shared panel on the Home tab.")});

        tabs->setProperty("currentIndex", 0);
        panel->setProperty("projectOpen", true);
        panel->setProperty("projectName", QStringLiteral("sample"));
        panel->setProperty("importedPartNames", QStringList{QStringLiteral("part.stl")});
        panel->setProperty("importedPartIds", QStringList{QStringLiteral("import-1")});
        QTRY_VERIFY(projectEntry->property("visible").toBool());
        QVERIFY(!openProject->property("visible").toBool());
        QVERIFY(!newProject->property("visible").toBool());

        QVERIFY(tasks->property("visible").toBool());
        QVERIFY(!tools->property("visible").toBool());
        QVERIFY(!shared->property("visible").toBool());
        auto* planTask = visual_item(panel, QStringLiteral("planTaskItem_imported-part"));
        auto* logsTask = visual_item(panel, QStringLiteral("planTaskAction_logs"));
        QVERIFY(planTask);
        QVERIFY(!logsTask);
        QVERIFY(planTask->property("visible").toBool());
        QVERIFY(visual_item(panel, QStringLiteral("meshLogsNodeAction_source:import-1")) !=
                nullptr);
    }
    void mesh_tool_scrolls_in_narrow_dock() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQuickWindow window;
        window.resize(320, 120);
        QObject owner;
        auto* mesh_tool = qobject_cast<QQuickItem*>(create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/MeshToolPanel.qml"), owner));
        QVERIFY(mesh_tool);
        mesh_tool->setParentItem(window.contentItem());
        mesh_tool->setProperty("toolMode", QStringLiteral("repair"));
        mesh_tool->setProperty(
            "geometryRepair",
            QVariantMap{{QStringLiteral("canRepair"), true},
                        {QStringLiteral("diagnosis"),
                         QStringLiteral("Open shell · Free edges across the source")},
                        {QStringLiteral("report"),
                         QStringLiteral("The repair preview preserves the source. Check the "
                                        "candidate before saving it.")}});
        mesh_tool->setSize(window.size());
        window.show();
        QTRY_VERIFY(mesh_tool->property("contentHeight").toReal() > mesh_tool->height());
    }

    void mesh_ribbon_keeps_diagnosis_navigation_available_while_mesh_actions_are_busy() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        auto* ribbon = qobject_cast<QQuickItem*>(create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/RibbonPanel.qml"), owner));
        QVERIFY(ribbon);
        ribbon->setProperty("activeRibbonTab", QStringLiteral("mesh"));
        ribbon->setProperty("meshCanGenerate", true);
        ribbon->setProperty("meshPreviewAvailable", true);
        ribbon->setProperty("cameraNavigationAvailable", true);
        auto button = [ribbon](const QString& action) {
            return visual_item(ribbon, QStringLiteral("ribbon-") + action);
        };
        const auto repair = QStringLiteral("repair");
        const auto check = QStringLiteral("geometry-check");
        QVERIFY(button(repair) && button(check));
        QVERIFY(!button(repair)->isEnabled());
        QVERIFY(!button(check)->isEnabled());
        ribbon->setProperty("meshHasImportedParts", true);
        ribbon->setProperty("meshHasGeometrySources", true);
        QSignalSpy requested(ribbon, SIGNAL(meshCommandRequested(QString)));
        QVERIFY(requested.isValid());
        const QStringList actions{QStringLiteral("generate"),   QStringLiteral("preview"),
                                  QStringLiteral("statistics"), QStringLiteral("geometry-check"),
                                  QStringLiteral("repair"),     QStringLiteral("source"),
                                  QStringLiteral("settings"),   QStringLiteral("fit-model")};
        for (const auto& action : actions) {
            auto* actionButton = button(action);
            QVERIFY2(actionButton && actionButton->isEnabled(), qPrintable(action));
            QVERIFY(QMetaObject::invokeMethod(actionButton, "clicked"));
            QCOMPARE(requested.takeFirst().constFirst().toString(), action);
        }
        ribbon->setProperty("meshBusy", true);
        ribbon->setProperty("meshHasGeometrySources", false);
        QVERIFY(button(repair) && button(check));
        QVERIFY(button(repair)->isEnabled());
        QVERIFY(button(check)->isEnabled());
        QVERIFY(!button(QStringLiteral("generate"))->isEnabled());
        QVERIFY(!button(QStringLiteral("source"))->isEnabled());
        QVERIFY(QMetaObject::invokeMethod(button(repair), "clicked"));
        QCOMPARE(requested.count(), 1);
        QCOMPARE(requested.takeFirst().constFirst().toString(), repair);
    }

    void tools_page_routes_contextual_modes_and_rejects_ineligible_mesh_sources() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        auto* tools = qobject_cast<QQuickItem*>(create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/Sidebar/ToolsPage.qml"), owner));
        QVERIFY(tools);
        auto* information = visual_item(tools, QStringLiteral("toolsInformation"));
        auto* diagnosis = visual_item(tools, QStringLiteral("geometryDiagnosis"));
        auto* repair = visual_item(tools, QStringLiteral("geometryRepairAction"));
        auto* generation = visual_item(tools, QStringLiteral("meshGenerationSection"));
        auto* statistics = visual_item(tools, QStringLiteral("meshStatisticsSection"));
        auto* edgeLength = visual_item(tools, QStringLiteral("globalEdgeLengthField"));
        auto* generate = visual_item(tools, QStringLiteral("meshAction"));
        auto* cancelGeneration = visual_item(tools, QStringLiteral("meshCancelAction"));
        auto* meshType = visual_item(tools, QStringLiteral("analysisMeshTypeSelect"));
        QVERIFY(information && diagnosis && repair && generation && statistics && edgeLength &&
                generate && cancelGeneration && meshType);
        QVERIFY(information->isVisible());
        QVERIFY(!meshType->isVisible());
        QVERIFY(!visual_item(tools, QStringLiteral("geometryRepairSourceSelect")));
        QVERIFY(!visual_item(tools, QStringLiteral("meshPreviewAction")));

        tools->setProperty("meshToolOpen", true);
        tools->setProperty("toolMode", QStringLiteral("generate"));
        tools->setProperty("canGenerateVolumeMesh", true);
        tools->setProperty("meshActionsAvailable", true);
        tools->setProperty("sourceDescription", QStringLiteral("Part.step"));
        tools->setProperty("geometryRepair",
                           QVariantMap{{QStringLiteral("sourceName"), QStringLiteral("Part.step")},
                                       {QStringLiteral("displayName"), QStringLiteral("Body 1")}});
        tools->setProperty("meshPlan",
                           QVariantMap{{QStringLiteral("projectPath"), QStringLiteral("/project")},
                                       {QStringLiteral("revision"), 7},
                                       {QStringLiteral("importId"), QStringLiteral("part-1")},
                                       {QStringLiteral("meshType"), QStringLiteral("shell-2d")}});
        tools->setProperty(
            "meshTypes",
            QVariantList{QVariantMap{{QStringLiteral("id"), QStringLiteral("shell-2d")},
                                     {QStringLiteral("sourceText"), QStringLiteral("Shell 2D")}},
                         QVariantMap{{QStringLiteral("id"), QStringLiteral("solid-3d")},
                                     {QStringLiteral("sourceText"), QStringLiteral("Solid 3D")}}});
        tools->setProperty("meshTypeSelectionAvailable", true);
        QVERIFY(generation->isVisible());
        QVERIFY(edgeLength->isVisible());
        QVERIFY(generate->isEnabled());
        QVERIFY(meshType && meshType->isVisible() && meshType->isEnabled());
        QCOMPARE(meshType->property("count").toInt(), 2);
        QCOMPARE(meshType->property("currentIndex").toInt(), 0);
        QVERIFY(cancelGeneration->isVisible());
        QSignalSpy meshTypeRequested(
            tools, SIGNAL(analysisMeshTypeRequested(QString, double, QString, QString)));
        QVERIFY(meshTypeRequested.isValid());
        QVERIFY(QMetaObject::invokeMethod(meshType, "activated", Q_ARG(int, 0)));
        QCOMPARE(meshTypeRequested.count(), 0);
        QVERIFY(QMetaObject::invokeMethod(meshType, "activated", Q_ARG(int, 1)));
        QCOMPARE(meshTypeRequested.count(), 1);
        QCOMPARE(meshTypeRequested.takeFirst(),
                 QVariantList({QStringLiteral("/project"), 7.0, QStringLiteral("part-1"),
                               QStringLiteral("solid-3d")}));
        QCOMPARE(meshType->property("currentIndex").toInt(), 0);
        QCOMPARE(visual_item(tools, QStringLiteral("meshToolTitle"))->property("text").toString(),
                 QStringLiteral("Generate Mesh"));
        QCOMPARE(visual_item(tools, QStringLiteral("meshSourceName"))->property("text").toString(),
                 QStringLiteral("Part.step · Body 1"));
        QVERIFY(!information->isVisible());
        QVERIFY(!diagnosis->isVisible());
        QVERIFY(!statistics->isVisible());
        edgeLength->setProperty("text", QStringLiteral("2.75"));
        QSignalSpy generated(tools, SIGNAL(generateRequested(double)));
        QVERIFY(generated.isValid());
        QVERIFY(QMetaObject::invokeMethod(generate, "clicked"));
        QCOMPARE(generated.takeFirst().constFirst().toDouble(), 2.75);

        tools->setProperty("meshBusy", true);
        QVERIFY(cancelGeneration && cancelGeneration->isVisible());
        QVERIFY(generate->isVisible());
        QVERIFY(!generate->isEnabled());
        QSignalSpy cancelled(tools, SIGNAL(cancelRequested()));
        QVERIFY(QMetaObject::invokeMethod(cancelGeneration, "clicked"));
        QCOMPARE(cancelled.count(), 1);
        tools->setProperty("meshBusy", false);

        const auto unsupported = QStringLiteral("Tessellated STEP · No solid geometry");
        tools->setProperty("canGenerateVolumeMesh", false);
        tools->setProperty("meshActionsAvailable", false);
        tools->setProperty("sourceDescription", unsupported);
        QVERIFY(generation->isVisible());
        QVERIFY(edgeLength->isVisible());
        QVERIFY(!edgeLength->isEnabled());
        QVERIFY(!generate->isEnabled());
        QCOMPARE(visual_item(tools, QStringLiteral("meshSourceDescription"))
                     ->property("text")
                     .toString(),
                 unsupported);

        tools->setProperty("geometryRepair",
                           QVariantMap{{QStringLiteral("busy"), true},
                                       {QStringLiteral("sourceName"), QStringLiteral("part.step")},
                                       {QStringLiteral("displayName"), QStringLiteral("Body 1")}});
        tools->setProperty("toolMode", QStringLiteral("diagnosis"));
        QVERIFY(!generation->isVisible());
        QVERIFY(!statistics->isVisible());
        QVERIFY(diagnosis->isVisible());
        QVERIFY(!repair->isVisible());
        QCOMPARE(visual_item(tools, QStringLiteral("meshToolTitle"))->property("text").toString(),
                 QStringLiteral("Geometry Check"));
        QCOMPARE(diagnosis->property("text").toString(), QStringLiteral("Checking geometry…"));
        QCOMPARE(
            visual_item(tools, QStringLiteral("geometrySourceName"))->property("text").toString(),
            QStringLiteral("part.step · Body 1"));

        tools->setProperty(
            "geometryRepair",
            QVariantMap{{QStringLiteral("diagnosis"), unsupported},
                        {QStringLiteral("report"), QStringLiteral("No closed solid was found.")}});
        QCOMPARE(diagnosis->property("text").toString(), unsupported);
        auto* report = visual_item(tools, QStringLiteral("geometryDiagnosisReport"));
        QVERIFY(report && report->isVisible());
        QCOMPARE(report->property("text").toString(), QStringLiteral("No closed solid was found."));
        tools->setProperty("toolMode", QStringLiteral("repair"));
        QVERIFY(diagnosis->isVisible());
        QVERIFY(!generation->isVisible());
        QCOMPARE(visual_item(tools, QStringLiteral("meshToolTitle"))->property("text").toString(),
                 QStringLiteral("Repair Geometry"));
        tools->setProperty("geometryRepair", QVariantMap{{QStringLiteral("canRepair"), true}});
        QVERIFY(repair->isVisible());
        QVERIFY(repair->isEnabled());
        auto* tolerance = visual_item(tools, QStringLiteral("geometryRepairToleranceField"));
        QVERIFY(tolerance && tolerance->isVisible());
        tolerance->setProperty("text", QStringLiteral("0.2"));
        QVERIFY(!repair->isEnabled());
        QVERIFY(visual_item(tools, QStringLiteral("geometryRepairToleranceError"))->isVisible());
        tolerance->setProperty("text", QStringLiteral("0.02"));
        QVERIFY(repair->isEnabled());
        QSignalSpy requested(tools, SIGNAL(repairRequested(double)));
        QVERIFY(requested.isValid());
        QVERIFY(QMetaObject::invokeMethod(repair, "clicked"));
        QCOMPARE(requested.takeFirst().constFirst().toDouble(), 0.02);

        tools->setProperty(
            "geometryRepair",
            QVariantMap{{QStringLiteral("candidate"), true},
                        {QStringLiteral("report"), QStringLiteral("Repair candidate is valid.")}});
        auto* confirm = visual_item(tools, QStringLiteral("geometryRepairSaveAction"));
        auto* discard = visual_item(tools, QStringLiteral("geometryRepairDiscardAction"));
        QVERIFY(confirm && discard && confirm->isVisible() && discard->isVisible());
        QSignalSpy saved(tools, SIGNAL(repairSavedRequested()));
        QSignalSpy discarded(tools, SIGNAL(repairDiscardedRequested()));
        QVERIFY(QMetaObject::invokeMethod(confirm, "clicked"));
        QVERIFY(QMetaObject::invokeMethod(discard, "clicked"));
        QCOMPARE(saved.count(), 1);
        QCOMPARE(discarded.count(), 1);

        tools->setProperty("toolMode", QStringLiteral("diagnosis"));
        QVERIFY(!report->isVisible());
        tools->setProperty("toolMode", QStringLiteral("generate"));
        tools->setProperty("geometryRepair", QVariantMap{{QStringLiteral("matchingMesh"),
                                                          QStringLiteral("Mesh · 1.50 mm")}});
        auto* matching = visual_item(tools, QStringLiteral("matchingMeshActions"));
        auto* jump = visual_item(tools, QStringLiteral("matchingMeshJumpAction"));
        auto* cancel = visual_item(tools, QStringLiteral("matchingMeshCancelAction"));
        QVERIFY(matching && matching->isVisible() && jump && cancel);
        QVERIFY(!generate->isVisible());
        QVERIFY(!cancelGeneration->isVisible());
        QSignalSpy matched(tools, SIGNAL(matchingMeshRequested()));
        QSignalSpy matchCancelled(tools, SIGNAL(matchingMeshCancelled()));
        QVERIFY(QMetaObject::invokeMethod(jump, "clicked"));
        QVERIFY(QMetaObject::invokeMethod(cancel, "clicked"));
        QCOMPARE(matched.count(), 1);
        QCOMPARE(matchCancelled.count(), 1);

        tools->setProperty("toolMode", QStringLiteral("statistics"));
        tools->setProperty(
            "volumeMeshes",
            QVariantList{QVariantMap{{QStringLiteral("asset"), QStringLiteral("mesh-1")},
                                     {QStringLiteral("name"), QStringLiteral("Mesh · 1.50 mm")},
                                     {QStringLiteral("tetrahedra"), 4800},
                                     {QStringLiteral("available"), true}}});
        tools->setProperty("previewedMeshAsset", QStringLiteral("mesh-1"));
        QVERIFY(!generation->isVisible());
        QVERIFY(!diagnosis->isVisible());
        QVERIFY(statistics->isVisible());
        QCOMPARE(visual_item(tools, QStringLiteral("meshToolTitle"))->property("text").toString(),
                 QStringLiteral("Mesh Statistics"));
        const auto statisticsText =
            visual_item(tools, QStringLiteral("meshStatistics"))->property("text").toString();
        QVERIFY(statisticsText.contains(QStringLiteral("Mesh · 1.50 mm")));
        QString statisticsDigits;
        for (const auto character : statisticsText) {
            if (character.isDigit())
                statisticsDigits.append(character);
        }
        QVERIFY(statisticsDigits.endsWith(QStringLiteral("4800")));
    }
};

QTEST_MAIN(AnalysisPanelTest)
#include "analysis_panel_test.moc"
