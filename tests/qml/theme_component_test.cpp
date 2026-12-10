// 主题原子组件的默认值、覆盖规则和图标资源回归。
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
#include <QMessageLogContext>
#include <QMetaType>
#include <QObject>
#include <QPointer>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickImageProvider>
#include <QQuickItem>
#include <QQuickItemGrabResult>
#include <QQuickWindow>
#include <QRect>
#include <QRegularExpression>
#include <QSignalSpy>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTranslator>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QVector>
#include <QtCore/qbytearray.h>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qobjectdefs.h>
#include <QtCore/qtmetamacros.h>
#include <QtGui/qtestsupport_gui.h>
#include <QtQml/qqmlextensionplugin.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <algorithm>
#include <icon_provider.hpp>
#include <memory>
#include <qaccessible.h>
#include <qpoint.h>

Q_IMPORT_QML_PLUGIN(Panta_ShellPlugin)
#ifdef PANTA_TEST_WITH_BRIDGE
Q_IMPORT_QML_PLUGIN(Panta_BridgePlugin)
#endif

#include "qml_component_test_helpers.hpp"
using namespace panta::test::qml;

namespace {
QStringList* captured_qml_warnings = nullptr;
QtMessageHandler previous_message_handler = nullptr;

void capture_qml_warnings(QtMsgType type, const QMessageLogContext& context,
                          const QString& message) {
    if (type == QtWarningMsg && captured_qml_warnings != nullptr) {
        captured_qml_warnings->append(message);
    }
    if (previous_message_handler != nullptr) {
        previous_message_handler(type, context, message);
    }
}

class ScopedQmlWarningCapture final {
  public:
    explicit ScopedQmlWarningCapture(QStringList& warnings) {
        captured_qml_warnings = &warnings;
        previous_message_handler = qInstallMessageHandler(capture_qml_warnings);
    }

    ~ScopedQmlWarningCapture() {
        qInstallMessageHandler(previous_message_handler);
        previous_message_handler = nullptr;
        captured_qml_warnings = nullptr;
    }

    ScopedQmlWarningCapture(const ScopedQmlWarningCapture&) = delete;
    ScopedQmlWarningCapture& operator=(const ScopedQmlWarningCapture&) = delete;
};

bool contains_icon_source(const QQuickItem& item, const QUrl& source) {
    if (item.property("source").toUrl() == source) {
        return true;
    }
    return std::ranges::any_of(item.childItems(), [&](const QQuickItem* child) {
        return contains_icon_source(*child, source);
    });
}
} // namespace

class ThemeAtomTest final : public QObject {
    Q_OBJECT

  private slots:
    void colormap_ramp_draws_stops_in_field_order_data() {
        QTest::addColumn<bool>("vertical");
        QTest::newRow("settings-preview") << false;
        QTest::newRow("result-legend") << true;
    }

    void colormap_ramp_draws_stops_in_field_order() {
        QFETCH(bool, vertical);
        QQmlEngine engine;
        QQuickWindow window;
        const auto path =
            QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ColormapRamp.qml");
        auto* ramp = qobject_cast<QQuickItem*>(create_component(engine, path, window));
        QVERIFY(ramp);
        // 重复色标节点形成纯色区，可在两个边缘与中间取样，不受像素中心插值误差影响。
        const QColor low(Qt::blue), middle(Qt::green), high(Qt::red);
        const QVariantList colors{low, low, middle, middle, high, high};
        QVERIFY(ramp->setProperty("colors", colors));
        QVERIFY(ramp->setProperty("vertical", vertical));
        const QSize size = vertical ? QSize(12, 160) : QSize(160, 12);
        ramp->setSize(size);
        ramp->setParentItem(window.contentItem());
        window.resize(size);
        QSignalSpy painted(ramp, SIGNAL(painted()));
        QVERIFY(painted.isValid());
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        // Canvas 完成绘制后再请求快照，避免取到尚未更新的透明纹理。
        QTRY_VERIFY(!painted.isEmpty());

        const auto grab = ramp->grabToImage(size);
        QVERIFY(grab);
        QSignalSpy ready(grab.get(), &QQuickItemGrabResult::ready);
        QVERIFY(ready.wait());
        const QImage image = grab->image();
        QCOMPARE(image.size(), size);
        const auto sample = [&](int fromLow) {
            return vertical ? image.pixelColor(6, 159 - fromLow) : image.pixelColor(fromLow, 6);
        };
        QCOMPARE(sample(0), low);
        QCOMPARE(sample(80), middle);
        QCOMPARE(sample(159), high);
    }

    void defaults_use_theme() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        QObject* label = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedLabel.qml"),
            owner);
        QVERIFY(label != nullptr);
        QCOMPARE(label->property("textColor").value<QColor>(), QColor(QStringLiteral("#1c1c1c")));
        QCOMPARE(label->property("textSize").toInt(), 13);

        QObject* button = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedToolButton.qml"),
            owner);
        QVERIFY(button != nullptr);
        QCOMPARE(button->property("controlHeight").toInt(), 24);
        QCOMPARE(button->property("contentPadding").toInt(), 4);
        QCOMPARE(button->property("contentColor").value<QColor>(),
                 QColor(QStringLiteral("#4a4a4a")));
        QCOMPARE(button->property("implicitHeight").toInt(), 24);

        QObject* surface = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/PanelSurface.qml"),
            owner);
        QVERIFY(surface != nullptr);
        QCOMPARE(surface->property("surfaceColor").value<QColor>(),
                 QColor(QStringLiteral("#ffffff")));
    }
    void layers_panel_centers_checks_without_implicit_width_binding_loop() {
        QStringList warnings;
        ScopedQmlWarningCapture warningCapture(warnings);
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQuickWindow window;
        const QVariantList layers{QVariantMap{{"id", 1},
                                              {"name", QStringLiteral("Imported CAD")},
                                              {"visible", true},
                                              {"hasMesh", false},
                                              {"meshVisible", false}},
                                  QVariantMap{{"id", 2},
                                              {"name", QStringLiteral("Generated mesh")},
                                              {"visible", true},
                                              {"hasMesh", true},
                                              {"meshVisible", true}}};
        QQmlComponent component(
            &engine, QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/LayersPanel.qml")));
        QVERIFY2(component.isReady(), qPrintable(component.errorString()));
        std::unique_ptr<QObject> root(component.createWithInitialProperties(
            {{"importedPartNames", QStringList{QStringLiteral("synthetic.step")}},
             {"partName", QStringLiteral("Synthetic part")},
             {"layers", layers}}));
        QVERIFY2(root != nullptr, qPrintable(component.errorString()));
        auto* panel = qobject_cast<QQuickItem*>(root.get());
        QVERIFY(panel != nullptr);
        panel->setParentItem(window.contentItem());
        panel->setWidth(420);
        panel->setHeight(260);
        window.resize(640, 480);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));

        auto* cadVisibility = visual_item(panel, QStringLiteral("layersShowLayer_1"));
        auto* meshVisibility = visual_item(panel, QStringLiteral("layersShowLayer_2"));
        auto* meshEdges = visual_item(panel, QStringLiteral("layersShowMesh_2"));
        QVERIFY(cadVisibility && meshVisibility && meshEdges);
        const auto isCentered = [](QQuickItem* checkbox) {
            auto* indicator = checkbox->property("indicator").value<QQuickItem*>();
            return indicator != nullptr &&
                   qAbs(indicator->x() + indicator->width() / 2.0 - checkbox->width() / 2.0) < 0.5;
        };
        QTRY_VERIFY(isCentered(cadVisibility));
        QTRY_VERIFY(isCentered(meshVisibility));
        QTRY_VERIFY(isCentered(meshEdges));

        panel->setWidth(520);
        QTRY_VERIFY(isCentered(cadVisibility));
        QTRY_VERIFY(isCentered(meshVisibility));
        QTRY_VERIFY(isCentered(meshEdges));

        QSignalSpy visibilityToggled(panel, SIGNAL(layerVisibilityToggled(int, bool)));
        QSignalSpy meshToggled(panel, SIGNAL(layerMeshToggled(int, bool)));
        QVERIFY(visibilityToggled.isValid());
        QVERIFY(meshToggled.isValid());
        QVERIFY(QMetaObject::invokeMethod(cadVisibility, "click"));
        QVERIFY(QMetaObject::invokeMethod(meshEdges, "click"));
        QCOMPARE(visibilityToggled.count(), 1);
        const auto visibilityArguments = visibilityToggled.takeFirst();
        QCOMPARE(visibilityArguments.at(0).toInt(), 1);
        QVERIFY(!visibilityArguments.at(1).toBool());
        QCOMPARE(meshToggled.count(), 1);
        const auto meshArguments = meshToggled.takeFirst();
        QCOMPARE(meshArguments.at(0).toInt(), 2);
        QVERIFY(!meshArguments.at(1).toBool());

        const QRegularExpression implicitWidthLoop(
            QStringLiteral("Binding loop detected for property \\\"implicitWidth\\\""));
        for (const auto& warning : warnings) {
            QVERIFY2(!implicitWidthLoop.match(warning).hasMatch(), qPrintable(warning));
        }
    }
    void theme_switch_updates_live_bindings_and_rejects_invalid_ids() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        QQmlComponent overrideComponent(&engine);
        overrideComponent.setData(QByteArrayLiteral("import QtQuick\nimport Panta.Shell\n"
                                                    "ThemedLabel { textColor: \"#ff00ff\" }"),
                                  QUrl(QStringLiteral("inline:ThemeOverride.qml")));
        QTRY_VERIFY(overrideComponent.isReady() || overrideComponent.isError());
        QVERIFY2(overrideComponent.isReady(), qPrintable(overrideComponent.errorString()));
        QObject* label = overrideComponent.create();
        QVERIFY2(label != nullptr, qPrintable(overrideComponent.errorString()));
        label->setParent(&owner);
        QObject* boundLabel = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedLabel.qml"),
            owner);
        QVERIFY(boundLabel != nullptr);
        QObject* boundButton = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedToolButton.qml"),
            owner);
        QVERIFY(boundButton != nullptr);
        QObject* themeViewModel =
            engine.singletonInstance<QObject*>("Panta.Shell", "ThemeViewModel");
        QVERIFY(themeViewModel != nullptr);
        QSignalSpy tokensChanged(themeViewModel, SIGNAL(tokensChanged()));
        QSignalSpy activeThemeChanged(themeViewModel, SIGNAL(activeThemeChanged()));
        QVERIFY(tokensChanged.isValid());
        QVERIFY(activeThemeChanged.isValid());

        QCOMPARE(label->property("textColor").value<QColor>(), QColor(QStringLiteral("#ff00ff")));
        QCOMPARE(boundLabel->property("textColor").value<QColor>(),
                 QColor(QStringLiteral("#1c1c1c")));
        QCOMPARE(boundLabel->property("font").value<QFont>().pixelSize(), 13);
        QCOMPARE(boundButton->property("implicitHeight").toInt(), 24);
        bool selected = false;
        QVERIFY(QMetaObject::invokeMethod(themeViewModel, "selectTheme",
                                          Q_RETURN_ARG(bool, selected),
                                          Q_ARG(QString, QStringLiteral("dark"))));
        QVERIFY(selected);
        QTRY_COMPARE(boundLabel->property("textColor").value<QColor>(),
                     QColor(QStringLiteral("#f1f3f4")));
        QCOMPARE(boundLabel->property("font").value<QFont>().pixelSize(), 15);
        QCOMPARE(boundButton->property("implicitHeight").toInt(), 28);
        QCOMPARE(tokensChanged.count(), 1);
        QCOMPARE(activeThemeChanged.count(), 1);

        const QVariantMap darkTokens = themeViewModel->property("tokens").toMap();
        QVERIFY(QMetaObject::invokeMethod(themeViewModel, "selectTheme",
                                          Q_RETURN_ARG(bool, selected),
                                          Q_ARG(QString, QStringLiteral("missing"))));
        QVERIFY(!selected);
        QVERIFY(!themeViewModel->property("error").toString().isEmpty());
        QCOMPARE(themeViewModel->property("tokens").toMap(), darkTokens);
        QCOMPARE(label->property("textColor").value<QColor>(), QColor(QStringLiteral("#ff00ff")));
        QCOMPARE(tokensChanged.count(), 1);
        QCOMPARE(activeThemeChanged.count(), 1);

        const QString unpairedSurrogate(QChar(0xd800));
        QVERIFY(QMetaObject::invokeMethod(themeViewModel, "selectTheme",
                                          Q_RETURN_ARG(bool, selected),
                                          Q_ARG(QString, unpairedSurrogate)));
        QVERIFY(!selected);
        QCOMPARE(themeViewModel->property("tokens").toMap(), darkTokens);
        QCOMPARE(label->property("textColor").value<QColor>(), QColor(QStringLiteral("#ff00ff")));

        QVERIFY(QMetaObject::invokeMethod(themeViewModel, "selectTheme",
                                          Q_RETURN_ARG(bool, selected),
                                          Q_ARG(QString, QStringLiteral("light"))));
        QVERIFY(selected);
        QTRY_COMPARE(boundLabel->property("textColor").value<QColor>(),
                     QColor(QStringLiteral("#1c1c1c")));
        QCOMPARE(boundLabel->property("font").value<QFont>().pixelSize(), 13);
        QCOMPARE(boundButton->property("implicitHeight").toInt(), 24);
        QCOMPARE(label->property("textColor").value<QColor>(), QColor(QStringLiteral("#ff00ff")));
        QCOMPARE(tokensChanged.count(), 2);
        QCOMPARE(activeThemeChanged.count(), 2);
    }
    void consolidated_controls_keep_fixed_sizes_and_stable_tabs() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        const QString atomPath = QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/");
        auto* button =
            create_component(engine, atomPath + QStringLiteral("ThemedButton.qml"), owner);
        QVERIFY(button != nullptr);
        QCOMPARE(button->property("implicitWidth").toDouble(), 92.0);
        QCOMPARE(button->property("implicitHeight").toDouble(), 24.0);
        auto* combo =
            create_component(engine, atomPath + QStringLiteral("ThemedComboBox.qml"), owner);
        QVERIFY(combo != nullptr);
        QCOMPARE(combo->property("implicitHeight").toDouble(), 30.0);
        auto* check =
            create_component(engine, atomPath + QStringLiteral("ThemedCheckBox.qml"), owner);
        QVERIFY(check != nullptr);
        QCOMPARE(check->property("implicitHeight").toDouble(), 24.0);
        QCOMPARE(check->property("padding").toDouble(), 0.0);
        auto* indicator = check->property("indicator").value<QObject*>();
        QVERIFY(indicator != nullptr);
        QCOMPARE(indicator->property("implicitWidth").toDouble(), 16.0);
        QCOMPARE(indicator->property("implicitHeight").toDouble(), 16.0);
        auto* tab = create_component(engine, atomPath + QStringLiteral("MenuTabButton.qml"), owner);
        QVERIFY(tab != nullptr);
        tab->setProperty("text", QStringLiteral("Boundary Conditions"));
        const double width = tab->property("implicitWidth").toDouble();
        QVERIFY(width > 0.0);
        tab->setProperty("highlighted", true);
        QCOMPARE(tab->property("implicitWidth").toDouble(), width);
        tab->setProperty("highlighted", false);
        QCOMPARE(tab->property("implicitWidth").toDouble(), width);
    }
    void explicit_values_override_theme() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        QObject* button = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedToolButton.qml"),
            owner);
        QVERIFY(button != nullptr);
        button->setProperty("controlHeight", 48);
        button->setProperty("contentPadding", 20);
        QCOMPARE(button->property("controlHeight").toInt(), 48);
        QCOMPARE(button->property("contentPadding").toInt(), 20);
        QCOMPARE(button->property("implicitHeight").toInt(), 48);
        QCOMPARE(button->property("leftPadding").toInt(), 20);
        QCOMPARE(button->property("rightPadding").toInt(), 20);
        // 未覆盖属性仍取 Theme 默认：显式覆盖不得破坏其余绑定。
        QCOMPARE(button->property("contentColor").value<QColor>(),
                 QColor(QStringLiteral("#4a4a4a")));
    }
    void disabled_state_is_visibly_weakened() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        QObject* button = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedToolButton.qml"),
            owner);
        QVERIFY(button != nullptr);
        QCOMPARE(button->property("opacity").toDouble(), 1.0);
        button->setProperty("enabled", false);
        QCOMPARE(button->property("opacity").toDouble(), 0.4);
    }
    void button_font_size_reaches_its_label() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        auto* button = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedToolButton.qml"),
            owner);
        QVERIFY(button != nullptr);
        button->setProperty("text", QStringLiteral("Font override"));
        QObject* label = nullptr;
        for (auto* child : button->findChildren<QObject*>()) {
            if (child->property("text").toString() == QStringLiteral("Font override")) {
                label = child;
                break;
            }
        }
        QVERIFY(label != nullptr);
        QFont font = button->property("font").value<QFont>();
        font.setPixelSize(19);
        button->setProperty("font", font);
        QCOMPARE(label->property("font").value<QFont>().pixelSize(), 19);
    }
    void icon_resolves_module_resource() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QObject owner;
        QObject* icon = create_component(
            engine, QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Atoms/ThemedIcon.qml"),
            owner);
        QVERIFY(icon != nullptr);
        icon->setProperty("name", QStringLiteral("caret"));
        QCOMPARE(icon->property("source").value<QUrl>(),
                 QUrl(QStringLiteral("image://panta-icons/caret/ff4a4a4a")));
        // qtsvg 提供的 qsvg 插件可以读取模块打包的原始 SVG viewBox 尺寸。
        QImageReader reader(QStringLiteral(":/qt/qml/Panta/Shell/icons/caret.svg"));
        QVERIFY(reader.canRead());
        QCOMPARE(reader.size(), QSize(7, 5));
        icon->setProperty("color", QColor(QStringLiteral("#ffffff")));
        QCOMPARE(icon->property("source").value<QUrl>(),
                 QUrl(QStringLiteral("image://panta-icons/caret/ffffffff")));
        icon->setProperty("preserveSourceColors", true);
        icon->setProperty("name", QStringLiteral("ribbon-project"));
        QCOMPARE(icon->property("source").value<QUrl>(),
                 QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/icons/ribbon-project.svg")));
        icon->setProperty("name", QString());
        QVERIFY(icon->property("source").value<QUrl>().isEmpty());
    }
    void qml_icon_catalog_and_modes_are_consistent() {
        const QString icon_root = QStringLiteral(":/qt/qml/Panta/Shell/icons/");
        const QStringList files = QDir(icon_root).entryList({QStringLiteral("*.svg")}, QDir::Files);
        QVERIFY(!files.isEmpty());

        QSet<QString> resource_ids;
        const QRegularExpression source_symbol(
            QStringLiteral("shell\\.js 的 #i-([a-z][a-z0-9-]*)"));
        for (const QString& file_name : files) {
            QFile file(icon_root + file_name);
            QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(file_name));
            const QString svg = QString::fromUtf8(file.readAll());
            const auto match = source_symbol.match(svg);
            QVERIFY2(match.hasMatch(), qPrintable(file_name));
            const QString resource_id = QFileInfo(file_name).completeBaseName();
            QCOMPARE(match.captured(1), resource_id);
            QVERIFY2(!resource_ids.contains(resource_id), qPrintable(resource_id));
            resource_ids.insert(resource_id);
        }

        QFile reference_file(QStringLiteral(":/panta-test/shell.js"));
        QVERIFY2(reference_file.open(QIODevice::ReadOnly), qPrintable(reference_file.fileName()));
        const QString reference = QString::fromUtf8(reference_file.readAll());
        const QRegularExpression official_symbol(
            QStringLiteral("<symbol\\s+id=[\\\"']i-([a-z][a-z0-9-]*)[\\\"']"));
        QSet<QString> official_ids;
        auto symbols = official_symbol.globalMatch(reference);
        while (symbols.hasNext()) {
            const QString symbol_id = symbols.next().captured(1);
            QVERIFY2(!official_ids.contains(symbol_id), qPrintable(symbol_id));
            official_ids.insert(symbol_id);
        }
        QCOMPARE(official_ids, resource_ids);

        const QSet<QString>& monochrome_ids = panta::monochrome_icon_names();
        for (const QString& icon_id : monochrome_ids) {
            QVERIFY2(resource_ids.contains(icon_id), qPrintable(icon_id));
        }

        int referenced_icon_count = 0;
        bool qml_resources_found = false;
        QDirIterator qml_files(QStringLiteral(":/qt/qml/Panta/Shell"), {QStringLiteral("*.qml")},
                               QDir::Files, QDirIterator::Subdirectories);

        while (qml_files.hasNext()) {
            qml_resources_found = true;
            const QString path = qml_files.next();
            QFile file(path);
            QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(path));
            const QString qml = QString::fromUtf8(file.readAll());

            for (const QString& item : qml_simple_object_blocks(qml)) {
                const QString icon_id = qml_icon_literal(qml_binding(item, "icon"));
                if (icon_id.isEmpty()) {
                    continue;
                }
                ++referenced_icon_count;
                QVERIFY2(resource_ids.contains(icon_id),
                         qPrintable(path + QStringLiteral(": missing SVG for ") + icon_id));

                const QString mode = qml_binding(item, "preserveIconColors");
                const bool is_ribbon_data = path.contains(QStringLiteral("/Panels/Ribbon/"));
                const bool is_task_data = path.endsWith(QStringLiteral("/ProjectTasksPage.qml"));
                bool preserves_source = false;
                if (!mode.isEmpty()) {
                    QVERIFY2(mode == QStringLiteral("true") || mode == QStringLiteral("false"),
                             qPrintable(path + QStringLiteral(": data icon mode must be a bool: ") +
                                        icon_id));
                    preserves_source = mode == QStringLiteral("true");
                } else if (is_ribbon_data || is_task_data) {
                    // Ribbon 与导入任务模型由其视觉组件统一按资源原色呈现。
                    preserves_source = true;
                }
                QVERIFY2(preserves_source == !monochrome_ids.contains(icon_id),
                         qPrintable(path + QStringLiteral(": wrong data icon mode: ") + icon_id));
            }

            // 动态绑定在真实 delegate 上检查。此处只核对打包源码中的字面资源。
            struct IconBinding {
                const char* component;
                const char* name;
                const char* preserve_colors;
            };
            for (const IconBinding binding :
                 {IconBinding{"ThemedIcon", "name", "preserveSourceColors"},
                  IconBinding{"ThemedToolButton", "iconName", "preserveIconColors"}}) {
                for (const QString& block : qml_object_blocks(qml, binding.component)) {
                    const auto icon_id = qml_icon_literal(qml_binding(block, binding.name));
                    if (icon_id.isEmpty()) {
                        continue;
                    }
                    ++referenced_icon_count;
                    QVERIFY2(resource_ids.contains(icon_id),
                             qPrintable(path + QStringLiteral(": missing SVG for ") + icon_id));
                    const auto mode = qml_binding(block, binding.preserve_colors);
                    QVERIFY2(mode.isEmpty() || mode == QStringLiteral("false") ||
                                 mode == QStringLiteral("true"),
                             qPrintable(path + QStringLiteral(": invalid static icon mode: ") +
                                        icon_id));
                    QVERIFY2((mode == QStringLiteral("true")) == !monochrome_ids.contains(icon_id),
                             qPrintable(path + QStringLiteral(": wrong icon mode: ") + icon_id));
                }
            }
        }

        QVERIFY(qml_resources_found);
        QVERIFY(referenced_icon_count > 0);
    }
    void model_icons_load_their_display_sources_data() {
        QTest::addColumn<QString>("componentPath");
        QTest::addColumn<QVariantMap>("properties");
        QTest::addColumn<QString>("controlName");
        QTest::addColumn<QString>("expectedSource");
        const auto row = [](const char* name, const char* component, const QVariantMap& properties,
                            const char* control, const char* source) {
            QTest::newRow(name) << QString::fromLatin1(component) << properties
                                << QString::fromLatin1(control) << QString::fromLatin1(source);
        };

        row("ribbon-import", "Panels/Ribbon/HomeRibbon.qml", {}, "ribbon-import",
            "qrc:/qt/qml/Panta/Shell/icons/ribbon-import.svg");
        row("ribbon-material", "Panels/Ribbon/HomeRibbon.qml", {}, "ribbon-material",
            "qrc:/qt/qml/Panta/Shell/icons/ribbon-select-material.svg");
        const QVariantMap project{{"projectOpen", true},
                                  {"importedPartNames", QStringList{"part.stl"}},
                                  {"importedPartIds", QStringList{"part-1"}}};
        row("project", "Panels/Sidebar/ProjectTasksPage.qml", project, "projectTaskItem",
            "qrc:/qt/qml/Panta/Shell/icons/project-file.svg");
        row("plan-task", "Panels/Sidebar/ProjectTasksPage.qml", project,
            "planTaskAction_create-mesh", "qrc:/qt/qml/Panta/Shell/icons/task-mesh.svg");
        row("layer-source-color", "Panels/LayersPanel.qml", {}, "layersToolbar",
            "qrc:/qt/qml/Panta/Shell/icons/new.svg");
        row("layer-theme-color", "Panels/LayersPanel.qml", {}, "layersToolbar",
            "image://panta-icons/check/");
        row("backstage-source-color", "Panels/ApplicationBackstage.qml", {}, "backstageOpenProject",
            "qrc:/qt/qml/Panta/Shell/icons/open.svg");
        row("backstage-theme-color", "Panels/ApplicationBackstage.qml", {}, "backstageCloseCommand",
            "image://panta-icons/close/");

        const QVariantList pages{
            QVariantMap{{"routeId", "mesh"},
                        {"title", "Mesh"},
                        {"iconName", "task-mesh"},
                        {"preserveSourceColors", true}},
            QVariantMap{{"routeId", "locale"}, {"title", "Locale"}, {"iconName", "globe"}}};
        row("settings-source-color", "Dialogs/SettingsDialog.qml", {{"pages", pages}},
            "settingsPageButton_mesh", "qrc:/qt/qml/Panta/Shell/icons/task-mesh.svg");
        row("settings-default-color", "Dialogs/SettingsDialog.qml", {{"pages", pages}},
            "settingsPageButton_locale", "image://panta-icons/globe/");
    }
    void model_icons_load_their_display_sources() {
        QFETCH(QString, componentPath);
        QFETCH(QVariantMap, properties);
        QFETCH(QString, controlName);
        QFETCH(QString, expectedSource);
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        QQuickWindow host;
        QQmlComponent component(&engine,
                                QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/") + componentPath));
        std::unique_ptr<QObject> root(component.createWithInitialProperties(properties));
        QVERIFY2(root != nullptr, qPrintable(component.errorString()));
        auto* surface = qobject_cast<QQuickItem*>(root.get());
        if (surface != nullptr) {
            surface->setParentItem(host.contentItem());
        } else {
            surface = root->property("contentItem").value<QQuickItem*>();
        }
        QVERIFY(surface != nullptr);
        QTRY_VERIFY2(visual_item(surface, controlName) != nullptr, qPrintable(controlName));
        const auto* control = visual_item(surface, controlName);
        if (expectedSource.startsWith(QStringLiteral("image://"))) {
            auto* theme = engine.singletonInstance<QObject*>("Panta.Shell", "Theme");
            QVERIFY(theme != nullptr);
            const auto color = theme->property("colorIcon").value<QColor>();
            QVERIFY(color.isValid());
            expectedSource += color.name(QColor::HexArgb).mid(1);
        }
        QTRY_VERIFY2(contains_icon_source(*control, QUrl(expectedSource)),
                     qPrintable(expectedSource));
    }
    void svg_resources_render_with_caller_color() {
        QQmlEngine engine;
        panta::install_icon_provider(engine);
        auto* provider = static_cast<QQuickImageProvider*>(engine.imageProvider("panta-icons"));
        QVERIFY(provider != nullptr);
        const QString resource_root = QStringLiteral(":/qt/qml/Panta/Shell/icons/");
        const QStringList files =
            QDir(resource_root).entryList({QStringLiteral("*.svg")}, QDir::Files);
        QVERIFY(!files.isEmpty());
        for (const QString& file : files) {
            QImageReader reader(resource_root + file);
            QVERIFY2(reader.canRead(), qPrintable(file));
            QVERIFY2(reader.size().isValid(), qPrintable(file));
            QVERIFY2(!reader.read().isNull(), qPrintable(file));
        }

        QStringList monochrome_icons = panta::monochrome_icon_names().values();
        monochrome_icons.sort();
        for (const QString& name : monochrome_icons) {
            QImageReader reader(resource_root + name + QStringLiteral(".svg"));
            const QSize expected_size = reader.size();
            QVERIFY(expected_size.isValid());
            for (const int pixels : {16, 18, 24, 48}) {
                QSize original;
                const QImage frame = provider->requestImage(name + QStringLiteral("/ff2878b8"),
                                                            &original, QSize(pixels, pixels));
                QVERIFY2(!frame.isNull(), qPrintable(name));
                QCOMPARE(original, expected_size);
                QCOMPARE(frame.size(), QSize(pixels, pixels));
                int colored = 0;
                for (int y = 0; y < pixels; ++y) {
                    for (int x = 0; x < pixels; ++x) {
                        const QColor pixel = frame.pixelColor(x, y);
                        if (pixel.alpha() > 0) {
                            ++colored;
                        }
                        if (pixel.alpha() > 192) {
                            // Alpha mask 只保留几何覆盖，像素颜色必须完全来自调用方。
                            QVERIFY2(qAbs(pixel.red() - 40) <= 1, qPrintable(name));
                            QVERIFY2(qAbs(pixel.green() - 120) <= 1, qPrintable(name));
                            QVERIFY2(qAbs(pixel.blue() - 184) <= 1, qPrintable(name));
                        }
                    }
                }
                QVERIFY2(colored > 0, qPrintable(name));
            }
        }

        const QImage caret =
            provider->requestImage(QStringLiteral("caret/ff4a4a4a"), nullptr, QSize(24, 24));
        QVERIFY(!caret.isNull());
        QRect caret_bounds;
        for (int y = 0; y < caret.height(); ++y) {
            for (int x = 0; x < caret.width(); ++x) {
                if (caret.pixelColor(x, y).alpha() > 0) {
                    caret_bounds |= QRect(x, y, 1, 1);
                }
            }
        }
        QVERIFY(caret_bounds.isValid());
        QVERIFY(caret_bounds.width() < caret.width());
        QVERIFY(caret_bounds.height() < 16);

        QImageReader color_reader(resource_root + QStringLiteral("ribbon-project.svg"));
        color_reader.setScaledSize(QSize(42, 42));
        const QImage color_icon = color_reader.read();
        QVERIFY(!color_icon.isNull());
        bool has_blue = false;
        bool has_neutral = false;
        for (int y = 0; y < color_icon.height(); ++y) {
            for (int x = 0; x < color_icon.width(); ++x) {
                const QColor pixel = color_icon.pixelColor(x, y);
                has_blue = has_blue || (pixel.alpha() > 180 && pixel.blue() > pixel.red() * 1.4);
                has_neutral =
                    has_neutral || (pixel.alpha() > 180 && qAbs(pixel.red() - pixel.green()) < 5 &&
                                    qAbs(pixel.green() - pixel.blue()) < 5);
            }
        }
        QVERIFY(has_blue);
        QVERIFY(has_neutral);

        QSize original;
        const QImage white =
            provider->requestImage(QStringLiteral("close/ffffffff"), &original, QSize(24, 24));
        QVERIFY(white.pixelColor(6, 6).lightness() > 240);
        const QImage transparent =
            provider->requestImage(QStringLiteral("close/00ffffff"), nullptr, QSize(24, 24));
        QCOMPARE(transparent.pixelColor(6, 6).alpha(), 0);
        const QSize fallback_size =
            QImageReader(resource_root + QStringLiteral("close.svg")).size();
        QSize fallback_original;
        const QImage fallback =
            provider->requestImage(QStringLiteral("close/ff2878b8"), &fallback_original, {});
        QVERIFY(!fallback.isNull());
        QCOMPARE(fallback_original, fallback_size);
        QCOMPARE(fallback.size(), fallback_size);
        QVERIFY(provider->requestImage(QStringLiteral("../new/ffffffff"), nullptr, {}).isNull());
        QVERIFY(provider->requestImage(QStringLiteral("ribbon-project/ffffffff"), nullptr, {})
                    .isNull());
        QVERIFY(provider->requestImage(QStringLiteral("close/not-a-color"), nullptr, {}).isNull());
    }
};

QTEST_MAIN(ThemeAtomTest)
#include "theme_component_test.moc"
