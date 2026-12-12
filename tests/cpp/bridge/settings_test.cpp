/// 验证 Settings 跨 Rust locale、Qt translator 与 QML 翻译绑定的行为。
#include "project_view_model.hpp"
#include "settings.hpp"
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJSEngine>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonParseError>
#include <QObject>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QSettings>
#include <QSignalSpy>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QUrl>
#include <QVariant>
#include <QtQml/qqml.h>
#include <QtTest/qtest.h>
#include <cstdint>
#include <memory>
#include <panta_platform_ffi.h>
#include <qcontainerfwd.h>
#include <qtestcase.h>
#include <qtmetamacros.h>

using panta::bridge::Settings;

namespace {

bool applyCurrentPreferences(Settings& settings, const QString& locale,
                             const QVariantMap& resultColormaps, bool invertRotationX,
                             bool invertRotationY, int meshThreads) {
    return settings.applyPreferences(locale, resultColormaps, invertRotationX, invertRotationY,
                                     meshThreads, settings.occtPreviewThreads(),
                                     settings.tetQualityThreads(), settings.meshVolumeThreads());
}

} // namespace

class SettingsTest final : public QObject {
    Q_OBJECT

  private slots:
    void language_switch_retranslates_qml_and_invalid_input_preserves_state() {
        QTemporaryDir settingsDirectory;
        QVERIFY(settingsDirectory.isValid());
        const QString settingsPath = settingsDirectory.filePath(QStringLiteral("settings.ini"));
        const int settingsTypeId = qmlRegisterSingletonType<Settings>(
            "Panta.Test", 1, 0, "Settings", [settingsPath](QQmlEngine*, QJSEngine*) -> QObject* {
                return new Settings(settingsPath);
            });
        QQmlEngine engine;
        auto* settings = engine.singletonInstance<Settings*>(settingsTypeId);
        QVERIFY(settings != nullptr);

        panta::bridge::ProjectViewModel projectModel;
        engine.rootContext()->setContextProperty("projectModel", &projectModel);
        QQmlComponent errorComponent(&engine);
        errorComponent.setData("import QtQml\nimport Panta.Test 1.0\nQtObject {"
                               " property string errorText: projectModel.error;"
                               " property Connections languageConnection: Connections {"
                               " target: Settings; function onLanguageChanged() {"
                               " projectModel.retranslateError() } } }",
                               QUrl());
        std::unique_ptr<QObject> errorObject(errorComponent.create());
        QVERIFY2(errorObject != nullptr, qPrintable(errorComponent.errorString()));
        QVERIFY(projectModel.createProject(QStringLiteral("../invalid"), QDir::tempPath()));
        QTRY_VERIFY(!projectModel.projectOperationPending());
        QCOMPARE(errorObject->property("errorText").toString(),
                 QStringLiteral("Enter a valid project name."));

        QQmlComponent textComponent(&engine);
        textComponent.setData(
            "import QtQml\nQtObject { property string label: qsTranslate(\"App\", \"Ready\") }",
            QUrl());
        std::unique_ptr<QObject> textObject(textComponent.create());
        QVERIFY2(textObject != nullptr, qPrintable(textComponent.errorString()));

        QCOMPARE(settings->language(), QStringLiteral("en"));
        QVERIFY(settings->availableLanguages().contains(QStringLiteral("zh-CN")));
        QCOMPARE(textObject->property("label").toString(), QStringLiteral("Ready"));
        QSignalSpy changed(settings, &Settings::languageChanged);
        QSignalSpy errors(settings, &Settings::settingsErrorChanged);
        QVERIFY(changed.isValid());
        QVERIFY(errors.isValid());

        QVERIFY(!applyCurrentPreferences(*settings, QStringLiteral("fr"),
                                         settings->resultColormaps(), false, false,
                                         settings->meshThreads()));
        QVERIFY(settings->settingsError().startsWith(QStringLiteral("settings.invalid_language")));
        QCOMPARE(settings->language(), QStringLiteral("en"));
        QCOMPARE(changed.count(), 0);
        QCOMPARE(textObject->property("label").toString(), QStringLiteral("Ready"));

        QVERIFY2(applyCurrentPreferences(*settings, QStringLiteral("zh-CN"),
                                         settings->resultColormaps(), false, false,
                                         settings->meshThreads()),
                 qPrintable(settings->settingsError()));
        QCOMPARE(settings->language(), QStringLiteral("zh-CN"));
        QCOMPARE(changed.count(), 1);
        QCOMPARE(errors.count(), 2);
        QVERIFY(settings->settingsError().isEmpty());
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("就绪"));
        QCOMPARE(textObject->property("label").toString(), QStringLiteral("就绪"));
        QCOMPARE(errorObject->property("errorText").toString(),
                 QStringLiteral("请输入有效的工程名称。"));

        QVERIFY(!applyCurrentPreferences(*settings, QStringLiteral("zh_CN"),
                                         settings->resultColormaps(), false, false,
                                         settings->meshThreads()));
        QCOMPARE(settings->language(), QStringLiteral("zh-CN"));
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("就绪"));
        QCOMPARE(textObject->property("label").toString(), QStringLiteral("就绪"));

        const QString invalidEncoding(QChar(0xD800));
        QVERIFY(!applyCurrentPreferences(*settings, invalidEncoding, settings->resultColormaps(),
                                         false, false, settings->meshThreads()));
        QCOMPARE(settings->settingsError(), QStringLiteral("settings.invalid_utf8"));
        QCOMPARE(settings->language(), QStringLiteral("zh-CN"));
        QCOMPARE(textObject->property("label").toString(), QStringLiteral("就绪"));

        QVERIFY(applyCurrentPreferences(*settings, QStringLiteral("en"),
                                        settings->resultColormaps(), false, false,
                                        settings->meshThreads()));
        QCOMPARE(settings->language(), QStringLiteral("en"));
        QCOMPARE(changed.count(), 2);
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("Ready"));
        QCOMPARE(textObject->property("label").toString(), QStringLiteral("Ready"));
        QCOMPARE(errorObject->property("errorText").toString(),
                 QStringLiteral("Enter a valid project name."));

        QVERIFY(settings->setThemeId(QStringLiteral("dark")));
        QVERIFY(settings->saveWindowState(QSize(1600, 900), false));
        QVERIFY(
            settings->recordRecentProject(settingsDirectory.filePath(QStringLiteral("one.panta"))));

        Settings restored(settingsPath);
        QCOMPARE(restored.language(), QStringLiteral("en"));
        QCOMPARE(restored.themeId(), QStringLiteral("dark"));
        QCOMPARE(restored.windowWidth(), 1600);
        QCOMPARE(restored.windowHeight(), 900);
        QVERIFY(!restored.windowMaximized());
        QCOMPARE(restored.recentProjectPaths(),
                 QStringList{settingsDirectory.filePath(QStringLiteral("one.panta"))});
        QVERIFY(restored.settingsError().isEmpty());
    }

    void non_default_language_restores_after_service_restart() {
        QTemporaryDir settingsDirectory;
        QVERIFY(settingsDirectory.isValid());
        const QString settingsPath = settingsDirectory.filePath(QStringLiteral("settings.ini"));

        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("Ready"));
        {
            Settings writer(settingsPath);
            QVERIFY(applyCurrentPreferences(writer, QStringLiteral("zh-CN"),
                                            writer.resultColormaps(), false, false,
                                            writer.meshThreads()));
            QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("就绪"));
        }
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("Ready"));

        {
            Settings restored(settingsPath);
            QCOMPARE(restored.language(), QStringLiteral("zh-CN"));
            QVERIFY(restored.settingsError().isEmpty());
            QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("就绪"));
        }
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("Ready"));
    }

    void previous_preferences_load_with_field_defaults_and_save_together() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("settings.ini"));
        const QString key = QStringLiteral("preferences/snapshot");
        const QString original = QStringLiteral(
            R"({"schemaVersion":1,"themeId":"dark","language":"en","windowWidth":1560,"windowHeight":840,"windowMaximized":false,"recentProjectPaths":[]})");
        {
            QSettings stored(file, QSettings::IniFormat);
            stored.setValue(key, original);
        }

        const QVariantMap defaults{{QStringLiteral("pressure"), QStringLiteral("coolwarm")},
                                   {QStringLiteral("temperature"), QStringLiteral("inferno")},
                                   {QStringLiteral("fraction"), QStringLiteral("Blues")}};
        auto selected = defaults;
        selected[QStringLiteral("temperature")] = QStringLiteral("hot");
        selected[QStringLiteral("fraction")] = QStringLiteral("turbo");
        {
            Settings settings(file);
            QCOMPARE(settings.resultColormaps(), defaults);
            QVERIFY(!settings.invertRotationX());
            QVERIFY(!settings.invertRotationY());
            QCOMPARE(settings.themeId(), QStringLiteral("dark"));
            QCOMPARE(settings.windowWidth(), 1560);
            QCOMPARE(settings.meshThreads(), 0);
            QCOMPARE(settings.occtPreviewThreads(), 0);
            QCOMPARE(settings.tetQualityThreads(), 0);
            QCOMPARE(settings.meshVolumeThreads(), 0);
            QCOMPARE(QSettings(file, QSettings::IniFormat).value(key).toString(), original);
            const auto choices = settings.colormapOptions();
            QCOMPARE(choices.keys(), defaults.keys());
            for (const auto& field : choices.keys()) {
                const auto options = choices.value(field).toStringList();
                QVERIFY(!options.isEmpty());
                QCOMPARE(options.first(), defaults.value(field).toString());
                for (const auto& option : options) {
                    QVERIFY2(settings.colormapColors(option).size() >= 2, qPrintable(option));
                }
            }

            QSignalSpy changed(&settings, &Settings::resultColormapsChanged);
            QSignalSpy rotation_changed(&settings, &Settings::viewportRotationChanged);
            auto invalid = selected;
            invalid[QStringLiteral("pressure")] = QStringLiteral("inferno");
            QVERIFY(!applyCurrentPreferences(settings, QStringLiteral("zh-CN"), invalid, true, true,
                                             settings.meshThreads()));
            QCOMPARE(settings.language(), QStringLiteral("en"));
            QCOMPARE(settings.resultColormaps(), defaults);
            QCOMPARE(QSettings(file, QSettings::IniFormat).value(key).toString(), original);
            QCOMPARE(changed.count(), 0);
            QCOMPARE(rotation_changed.count(), 0);
            QVERIFY(!settings.invertRotationX());
            QVERIFY(!settings.invertRotationY());

            QVERIFY(applyCurrentPreferences(settings, QStringLiteral("zh-CN"), selected, true,
                                            false, settings.meshThreads()));
            QCOMPARE(settings.language(), QStringLiteral("zh-CN"));
            QCOMPARE(settings.resultColormaps(), selected);
            QCOMPARE(changed.count(), 1);
            QCOMPARE(rotation_changed.count(), 1);
            QVERIFY(settings.invertRotationX());
            QVERIFY(!settings.invertRotationY());
            QVERIFY(settings.setThemeId(QStringLiteral("light")));
            QCOMPARE(changed.count(), 1);
            QCOMPARE(rotation_changed.count(), 1);
        }
        Settings restored(file);
        QVERIFY(restored.settingsError().isEmpty());
        QCOMPARE(restored.language(), QStringLiteral("zh-CN"));
        QCOMPARE(restored.windowWidth(), 1560);
        QCOMPARE(restored.resultColormaps(), selected);
        QVERIFY(restored.invertRotationX());
        QVERIFY(!restored.invertRotationY());
        selected[QStringLiteral("pressure")] = QStringLiteral("viridis");
        QVERIFY(applyCurrentPreferences(restored, restored.language(), selected, true, true,
                                        restored.meshThreads()));
        QCOMPARE(restored.resultColormaps(), selected);
        QVERIFY(restored.invertRotationY());
    }

    void mesh_thread_preference_validates_round_trips_and_preserves_portable_values() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("settings.ini"));
        const auto limits = panta::ffi::settings_service_mesh_thread_limits();
        QVERIFY(limits.maximum >= 1);
        QVERIFY(limits.automatic >= 1);
        {
            Settings settings(file);
            QCOMPARE(settings.meshThreads(), 0);
            QCOMPARE(settings.meshThreadLimit(), static_cast<int>(limits.maximum));
            QCOMPARE(settings.automaticMeshThreads(), static_cast<int>(limits.automatic));
            const int selected = limits.maximum >= 2 ? 2 : 1;
            QVERIFY(applyCurrentPreferences(settings, settings.language(),
                                            settings.resultColormaps(), settings.invertRotationX(),
                                            settings.invertRotationY(), selected));
            QCOMPARE(settings.meshThreads(), selected);
            QVERIFY(!applyCurrentPreferences(settings, settings.language(),
                                             settings.resultColormaps(), false, false, -1));
            QVERIFY(!applyCurrentPreferences(settings, settings.language(),
                                             settings.resultColormaps(), false, false,
                                             settings.meshThreadLimit() + 1));
            QCOMPARE(settings.meshThreads(), selected);
        }
        {
            Settings restored(file);
            QCOMPARE(restored.meshThreads(), limits.maximum >= 2 ? 2 : 1);
            QVERIFY(restored.settingsError().isEmpty());
        }

        const QString key = QStringLiteral("preferences/snapshot");
        {
            QSettings stored(file, QSettings::IniFormat);
            QJsonParseError parseError;
            auto object =
                QJsonDocument::fromJson(stored.value(key).toString().toUtf8(), &parseError)
                    .object();
            QVERIFY(parseError.error == QJsonParseError::NoError);
            object.insert(QStringLiteral("meshThreads"), static_cast<double>(limits.maximum + 100));
            stored.setValue(
                key, QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact)));
            stored.sync();
        }
        {
            Settings portable(file);
            QCOMPARE(portable.meshThreads(), static_cast<int>(limits.maximum + 100));
            QVERIFY(applyCurrentPreferences(portable, QStringLiteral("zh-CN"),
                                            portable.resultColormaps(), portable.invertRotationX(),
                                            portable.invertRotationY(), portable.meshThreads()));
            QSettings stored(file, QSettings::IniFormat);
            const auto object =
                QJsonDocument::fromJson(stored.value(key).toString().toUtf8()).object();
            QCOMPARE(object.value(QStringLiteral("meshThreads")).toInt(),
                     static_cast<int>(limits.maximum + 100));
        }
    }

    void additional_thread_preferences_validate_round_trip_and_preserve_portable_values() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("settings.ini"));
        const auto occtLimits = panta::ffi::settings_service_occt_preview_thread_limits();
        const auto qualityLimits = panta::ffi::settings_service_tet_quality_thread_limits();
        const auto volumeLimits = panta::ffi::settings_service_mesh_volume_thread_limits();
        QVERIFY(occtLimits.maximum >= 1);
        QVERIFY(qualityLimits.maximum >= 1);
        QVERIFY(volumeLimits.maximum >= 1);
        QVERIFY(occtLimits.automatic >= 1);
        QVERIFY(qualityLimits.automatic >= 1);
        QVERIFY(volumeLimits.automatic >= 1);

        const auto choose = [](std::uint32_t maximum) {
            return static_cast<int>(maximum >= 2 ? 2 : 1);
        };
        const int occt = choose(occtLimits.maximum);
        const int quality = choose(qualityLimits.maximum);
        const int volume = choose(volumeLimits.maximum);
        {
            Settings settings(file);
            QCOMPARE(settings.occtPreviewThreadLimit(), static_cast<int>(occtLimits.maximum));
            QCOMPARE(settings.automaticOcctPreviewThreads(),
                     static_cast<int>(occtLimits.automatic));
            QCOMPARE(settings.tetQualityThreadLimit(), static_cast<int>(qualityLimits.maximum));
            QCOMPARE(settings.automaticTetQualityThreads(),
                     static_cast<int>(qualityLimits.automatic));
            QCOMPARE(settings.meshVolumeThreadLimit(), static_cast<int>(volumeLimits.maximum));
            QCOMPARE(settings.automaticMeshVolumeThreads(),
                     static_cast<int>(volumeLimits.automatic));
            QCOMPARE(settings.occtPreviewThreads(), 0);
            QCOMPARE(settings.tetQualityThreads(), 0);
            QCOMPARE(settings.meshVolumeThreads(), 0);
            QSignalSpy occtChanged(&settings, &Settings::occtPreviewThreadsChanged);
            QSignalSpy qualityChanged(&settings, &Settings::tetQualityThreadsChanged);
            QSignalSpy volumeChanged(&settings, &Settings::meshVolumeThreadsChanged);

            QVERIFY(settings.applyPreferences(
                settings.language(), settings.resultColormaps(), settings.invertRotationX(),
                settings.invertRotationY(), settings.meshThreads(), occt, quality, volume));
            QCOMPARE(settings.occtPreviewThreads(), occt);
            QCOMPARE(settings.tetQualityThreads(), quality);
            QCOMPARE(settings.meshVolumeThreads(), volume);
            QCOMPARE(occtChanged.count(), 1);
            QCOMPARE(qualityChanged.count(), 1);
            QCOMPARE(volumeChanged.count(), 1);

            QVERIFY(!settings.applyPreferences(
                settings.language(), settings.resultColormaps(), false, false,
                settings.meshThreads(), settings.occtPreviewThreadLimit() + 1, quality, volume));
            QVERIFY(!settings.applyPreferences(settings.language(), settings.resultColormaps(),
                                               false, false, settings.meshThreads(), -1, quality,
                                               volume));
            QVERIFY(!settings.applyPreferences(settings.language(), settings.resultColormaps(),
                                               false, false, settings.meshThreads(), occt,
                                               settings.tetQualityThreadLimit() + 1, volume));
            QVERIFY(!settings.applyPreferences(settings.language(), settings.resultColormaps(),
                                               false, false, settings.meshThreads(), occt, -1,
                                               volume));
            QVERIFY(!settings.applyPreferences(settings.language(), settings.resultColormaps(),
                                               false, false, settings.meshThreads(), occt, quality,
                                               settings.meshVolumeThreadLimit() + 1));
            QVERIFY(!settings.applyPreferences(settings.language(), settings.resultColormaps(),
                                               false, false, settings.meshThreads(), occt, quality,
                                               -1));
            QCOMPARE(settings.occtPreviewThreads(), occt);
            QCOMPARE(settings.tetQualityThreads(), quality);
            QCOMPARE(settings.meshVolumeThreads(), volume);
            QCOMPARE(occtChanged.count(), 1);
            QCOMPARE(qualityChanged.count(), 1);
            QCOMPARE(volumeChanged.count(), 1);
        }
        {
            Settings restored(file);
            QCOMPARE(restored.occtPreviewThreads(), occt);
            QCOMPARE(restored.tetQualityThreads(), quality);
            QCOMPARE(restored.meshVolumeThreads(), volume);
            QVERIFY(restored.settingsError().isEmpty());
        }

        const QString key = QStringLiteral("preferences/snapshot");
        const auto storedOcct = occtLimits.maximum + 100;
        const auto storedQuality = qualityLimits.maximum + 100;
        const auto storedVolume = volumeLimits.maximum + 100;
        {
            QSettings stored(file, QSettings::IniFormat);
            QJsonParseError parseError;
            auto object =
                QJsonDocument::fromJson(stored.value(key).toString().toUtf8(), &parseError)
                    .object();
            QVERIFY(parseError.error == QJsonParseError::NoError);
            object.insert(QStringLiteral("occtPreviewThreads"), static_cast<double>(storedOcct));
            object.insert(QStringLiteral("tetQualityThreads"), static_cast<double>(storedQuality));
            object.insert(QStringLiteral("meshVolumeThreads"), static_cast<double>(storedVolume));
            stored.setValue(
                key, QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact)));
        }
        Settings portable(file);
        QCOMPARE(portable.occtPreviewThreads(), static_cast<int>(storedOcct));
        QCOMPARE(portable.tetQualityThreads(), static_cast<int>(storedQuality));
        QCOMPARE(portable.meshVolumeThreads(), static_cast<int>(storedVolume));
        QVERIFY(applyCurrentPreferences(portable, QStringLiteral("zh-CN"),
                                        portable.resultColormaps(), portable.invertRotationX(),
                                        portable.invertRotationY(), portable.meshThreads()));
        const auto object =
            QJsonDocument::fromJson(
                QSettings(file, QSettings::IniFormat).value(key).toString().toUtf8())
                .object();
        QCOMPARE(object.value(QStringLiteral("occtPreviewThreads")).toInt(),
                 static_cast<int>(storedOcct));
        QCOMPARE(object.value(QStringLiteral("tetQualityThreads")).toInt(),
                 static_cast<int>(storedQuality));
        QCOMPARE(object.value(QStringLiteral("meshVolumeThreads")).toInt(),
                 static_cast<int>(storedVolume));
        QVERIFY(portable.applyPreferences(
            portable.language(), portable.resultColormaps(), portable.invertRotationX(),
            portable.invertRotationY(), portable.meshThreads(), portable.occtPreviewThreadLimit(),
            portable.tetQualityThreads(), portable.meshVolumeThreads()));
        Settings reloaded(file);
        QCOMPARE(reloaded.occtPreviewThreads(), portable.occtPreviewThreadLimit());
        QCOMPARE(reloaded.tetQualityThreads(), static_cast<int>(storedQuality));
    }

    void corrupt_colormaps_are_preserved_data() {
        QTest::addColumn<QString>("colormaps");
        QTest::newRow("wrong container") << QStringLiteral("null");
        QTest::newRow("partial record") << QStringLiteral(R"({"pressure":"coolwarm"})");
        QTest::newRow("wrong type")
            << QStringLiteral(R"({"pressure":1,"temperature":"hot","fraction":"Blues"})");
        QTest::newRow("wrong field palette")
            << QStringLiteral(R"({"pressure":"inferno","temperature":"hot","fraction":"Blues"})");
    }

    void corrupt_colormaps_are_preserved() {
        QFETCH(QString, colormaps);
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("settings.ini"));
        const QString key = QStringLiteral("preferences/snapshot");
        const QString original =
            QStringLiteral(
                R"({"schemaVersion":1,"themeId":"dark","language":"en","windowWidth":1560,"windowHeight":840,"windowMaximized":false,"recentProjectPaths":[],"resultColormaps":%1})")
                .arg(colormaps);
        {
            QSettings stored(file, QSettings::IniFormat);
            stored.setValue(key, original);
        }
        Settings settings(file);
        QVERIFY(!settings.settingsError().isEmpty());
        QVERIFY(!applyCurrentPreferences(settings, QStringLiteral("zh-CN"),
                                         settings.resultColormaps(), false, false,
                                         settings.meshThreads()));
        QCOMPARE(QSettings(file, QSettings::IniFormat).value(key).toString(), original);
    }

    void invalid_stored_snapshot_is_preserved_and_disables_writes() {
        QTemporaryDir settingsDirectory;
        QVERIFY(settingsDirectory.isValid());
        const QString settingsPath = settingsDirectory.filePath(QStringLiteral("settings.ini"));
        {
            QSettings stored(settingsPath, QSettings::IniFormat);
            stored.beginGroup(QStringLiteral("preferences"));
            stored.setValue(QStringLiteral("snapshot"),
                            QStringLiteral("{\"schemaVersion\":99,\"themeId\":\"light\","
                                           "\"language\":\"en\",\"windowWidth\":1280,"
                                           "\"windowHeight\":720,\"windowMaximized\":true,"
                                           "\"recentProjectPaths\":[]}"));
            stored.endGroup();
            stored.sync();
            QCOMPARE(stored.status(), QSettings::NoError);
        }

        Settings settings(settingsPath);
        QCOMPARE(settings.themeId(), QStringLiteral("light"));
        QVERIFY(
            settings.settingsError().startsWith(QStringLiteral("settings.unsupported_version")));
        QVERIFY(!settings.setThemeId(QStringLiteral("dark")));

        QSettings stored(settingsPath, QSettings::IniFormat);
        QVERIFY(stored.value(QStringLiteral("preferences/snapshot"))
                    .toString()
                    .contains(QStringLiteral("\"schemaVersion\":99")));
        QVERIFY(
            settings.settingsError().startsWith(QStringLiteral("settings.unsupported_version")));
    }

    void failed_language_write_restores_translation_and_persisted_preference() {
        QTemporaryDir settingsDirectory;
        QVERIFY(settingsDirectory.isValid());
        const QString settingsPath = settingsDirectory.filePath(QStringLiteral("settings.ini"));
        Settings settings(settingsPath);
        QVERIFY(settings.settingsError().isEmpty());
        QVERIFY(applyCurrentPreferences(settings, QStringLiteral("zh-CN"),
                                        settings.resultColormaps(), true, false,
                                        settings.meshThreads()));
        QCOMPARE(settings.language(), QStringLiteral("zh-CN"));
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("就绪"));

        const QString backupPath =
            settingsDirectory.filePath(QStringLiteral("settings.ini.backup"));
        QVERIFY(QFile::rename(settingsPath, backupPath));
        QVERIFY(QDir().mkdir(settingsPath));

        const auto previousMaps = settings.resultColormaps();
        auto nextMaps = previousMaps;
        nextMaps[QStringLiteral("fraction")] = QStringLiteral("cividis");
        QVERIFY(!applyCurrentPreferences(settings, QStringLiteral("en"), nextMaps, false, true,
                                         settings.meshThreads()));
        QCOMPARE(settings.resultColormaps(), previousMaps);
        QVERIFY(settings.invertRotationX());
        QVERIFY(!settings.invertRotationY());
        QCOMPARE(settings.language(), QStringLiteral("zh-CN"));
        QCOMPARE(QCoreApplication::translate("App", "Ready"), QStringLiteral("就绪"));
        const QString write_error = settings.settingsError();
        QVERIFY(write_error.startsWith(QStringLiteral("settings.storage_access_error")));

        QVERIFY(!settings.setThemeId(QStringLiteral("light")));
        QCOMPARE(settings.settingsError(), write_error);

        QSettings stored(backupPath, QSettings::IniFormat);
        QVERIFY(stored.value(QStringLiteral("preferences/snapshot"))
                    .toString()
                    .contains(QStringLiteral("\"language\":\"zh-CN\"")));
    }
};

QTEST_GUILESS_MAIN(SettingsTest)
#include "settings_test.moc"
