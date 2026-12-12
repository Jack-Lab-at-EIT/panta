#include "settings.hpp"

#include "ffi_string_convert.hpp"
#include "panta_platform_ffi.h"
#include <QByteArray>
#include <QColor>
#include <QDebug>
#include <QLatin1Char>
#include <QMetaType>
#include <QObject>
#include <QQmlEngine>
#include <QSettings>
#include <QSize>
#include <QString>
#include <QVariant>
#include <QtCore/qlogging.h>
#include <algorithm>
#include <cstdint>
#include <limits>
#include <memory>
#include <panta/qt_adapter/system_motion_preference.hpp>
#include <panta/qt_adapter/translation_catalog.hpp>
#include <panta/qt_adapter/user_settings_store.hpp>
#include <panta/visualization/result_colormap.hpp>
#include <qcontainerfwd.h>
#include <qqml.h>
#include <qtmetamacros.h>
#include <rust/cxx.h>
#include <utility>

namespace panta::bridge {

namespace {

QString catalogResourcePath(const QString& locale) {
    QString resourceLocale = locale;
    resourceLocale.replace(QLatin1Char('-'), QLatin1Char('_'));
    return QStringLiteral(":/i18n/panta_%1.qm").arg(resourceLocale);
}

bool activateTranslation(panta::qt_adapter::TranslationCatalog& translation, const QString& locale,
                         QString* error) {
    if (locale == QStringLiteral("en")) {
        translation.clear();
        return true;
    }
    return translation.install(catalogResourcePath(locale), error);
}

bool toRustString(const QString& value, rust::String* result, QString* error) {
    return to_rust_string(value, result, error, QStringLiteral("settings.invalid_utf8"));
}

QVariantMap colormapsFromSnapshot(const panta::ffi::UserSettingsSnapshot& snapshot) {
    return {{QStringLiteral("pressure"), from_rust(snapshot.pressure_colormap)},
            {QStringLiteral("temperature"), from_rust(snapshot.temperature_colormap)},
            {QStringLiteral("fraction"), from_rust(snapshot.fraction_colormap)}};
}

bool readColormaps(const QVariantMap& values, panta::ffi::UserSettingsSnapshot* snapshot,
                   QString* error) {
    const auto read = [&](const QString& key, rust::String* id) {
        const auto value = values.value(key);
        if (value.metaType().id() != QMetaType::QString) {
            *error = QStringLiteral("settings.invalid_colormap: %1").arg(key);
            return false;
        }
        return toRustString(value.toString(), id, error);
    };
    if (values.size() != 3) {
        *error = QStringLiteral("settings.invalid_colormap");
        return false;
    }
    return read(QStringLiteral("pressure"), &snapshot->pressure_colormap) &&
           read(QStringLiteral("temperature"), &snapshot->temperature_colormap) &&
           read(QStringLiteral("fraction"), &snapshot->fraction_colormap);
}

} // namespace

Settings::Settings(QObject* parent) : Settings(QString{}, parent) {}

Settings::Settings(QString settingsFileName, QObject* parent)
    : QObject(parent), m_preference(std::make_unique<panta::qt_adapter::SystemMotionPreference>()),
      m_translation(std::make_unique<panta::qt_adapter::TranslationCatalog>()),
      m_store(settingsFileName.isEmpty() ? std::make_unique<panta::qt_adapter::UserSettingsStore>()
                                         : std::make_unique<panta::qt_adapter::UserSettingsStore>(
                                               std::move(settingsFileName), QSettings::IniFormat)),
      m_service(panta::ffi::settings_service_new()) {
    connect(m_preference.get(), &panta::qt_adapter::SystemMotionPreference::reducedMotionChanged,
            this, &Settings::reducedMotionChanged);
    static_cast<void>(loadStoredSettings());
}

Settings::~Settings() = default;

bool Settings::reducedMotion() const { return m_preference->reducedMotion(); }

QString Settings::language() const {
    return from_rust(panta::ffi::settings_service_current(*m_service).language);
}

QStringList Settings::availableLanguages() const {
    return from_rust_strings(panta::ffi::settings_service_supported_languages());
}

QVariantMap Settings::resultColormaps() const { return colormapsFromSnapshot(currentSnapshot()); }

bool Settings::invertRotationX() const { return currentSnapshot().invert_rotation_x; }

bool Settings::invertRotationY() const { return currentSnapshot().invert_rotation_y; }

QVariantMap Settings::colormapOptions() const {
    const auto options = panta::ffi::settings_service_colormap_options();
    return {{QStringLiteral("pressure"), from_rust_strings(options.pressure)},
            {QStringLiteral("temperature"), from_rust_strings(options.temperature)},
            {QStringLiteral("fraction"), from_rust_strings(options.fraction)}};
}

QVariantList Settings::colormapColors(const QString& id) const {
    QVariantList colors;
    for (const auto rgb : panta::visualization::result_colormap(id)) {
        colors.push_back(QColor::fromRgb(rgb));
    }
    return colors;
}

QString Settings::settingsError() const { return m_settingsError; }

QString Settings::themeId() const {
    return from_rust(panta::ffi::settings_service_current(*m_service).theme_id);
}

int Settings::windowWidth() const {
    return static_cast<int>(panta::ffi::settings_service_current(*m_service).window_width);
}

int Settings::windowHeight() const {
    return static_cast<int>(panta::ffi::settings_service_current(*m_service).window_height);
}

bool Settings::windowMaximized() const {
    return panta::ffi::settings_service_current(*m_service).window_maximized;
}

QStringList Settings::recentProjectPaths() const {
    return from_rust_strings(currentSnapshot().recent_project_paths);
}

int Settings::meshThreadLimit() const {
    const auto maximum = panta::ffi::settings_service_mesh_thread_limits().maximum;
    return static_cast<int>(
        std::min(maximum, static_cast<std::uint32_t>(std::numeric_limits<int>::max())));
}

int Settings::automaticMeshThreads() const {
    const auto automatic = panta::ffi::settings_service_mesh_thread_limits().automatic;
    return static_cast<int>(
        std::min(automatic, static_cast<std::uint32_t>(std::numeric_limits<int>::max())));
}

int Settings::meshThreads() const {
    const auto stored = currentSnapshot().mesh_threads;
    const auto effective =
        stored == 0 ? 0U : std::min(stored, static_cast<std::uint32_t>(meshThreadLimit()));
    return static_cast<int>(effective);
}

bool Settings::applyPreferences(const QString& locale, const QVariantMap& resultColormaps,
                                bool invertRotationX, bool invertRotationY, int meshThreads) {
    auto candidate = currentSnapshot();
    QString error;
    const int currentMeshThreads = this->meshThreads();
    const std::uint32_t storedMeshThreads = candidate.mesh_threads;
    if (meshThreads < 0 || meshThreads > meshThreadLimit()) {
        setSettingsError(QStringLiteral("settings.invalid_mesh_threads"));
        return false;
    }
    if (!toRustString(locale, &candidate.language, &error) ||
        !readColormaps(resultColormaps, &candidate, &error)) {
        setSettingsError(error);
        return false;
    }

    candidate.invert_rotation_x = invertRotationX;
    candidate.invert_rotation_y = invertRotationY;
    candidate.mesh_threads = static_cast<std::uint32_t>(meshThreads);
    if (meshThreads == currentMeshThreads && candidate.mesh_threads != storedMeshThreads) {
        candidate.mesh_threads = storedMeshThreads;
    }
    return commitCandidate(candidate);
}

bool Settings::setThemeId(const QString& id) {
    auto candidate = currentSnapshot();
    QString error;
    if (!toRustString(id, &candidate.theme_id, &error)) {
        setSettingsError(error);
        return false;
    }
    return commitCandidate(candidate);
}

bool Settings::saveWindowState(const QSize& size, bool maximized) {
    auto candidate = currentSnapshot();
    candidate.window_width = size.width() < 0 ? 0U : static_cast<std::uint32_t>(size.width());
    candidate.window_height = size.height() < 0 ? 0U : static_cast<std::uint32_t>(size.height());
    candidate.window_maximized = maximized;
    return commitCandidate(candidate);
}

bool Settings::recordRecentProject(const QString& path) {
    rust::String encoded;
    QString error;
    if (!toRustString(path, &encoded, &error)) {
        setSettingsError(error);
        return false;
    }
    try {
        const auto candidate =
            panta::ffi::settings_service_candidate_recent_project(*m_service, std::move(encoded));
        return commitCandidate(candidate);
    } catch (const rust::Error& failure) {
        setSettingsError(QString::fromUtf8(failure.what()));
        return false;
    }
}

void Settings::setSettingsError(const QString& error) {
    if (m_settingsError == error) {
        return;
    }
    m_settingsError = error;
    if (!error.isEmpty()) {
        qWarning().noquote() << "Application settings:" << error;
    }
    emit settingsErrorChanged();
}

void Settings::retranslate() {
    if (auto* engine = qmlEngine(this); engine != nullptr) {
        engine->retranslate();
    }
}

panta::ffi::UserSettingsSnapshot Settings::currentSnapshot() const {
    return panta::ffi::settings_service_current(*m_service);
}

bool Settings::commitCandidate(const panta::ffi::UserSettingsSnapshot& candidate) {
    panta::ffi::UserSettingsSnapshot validated;
    try {
        validated = panta::ffi::settings_service_validate(*m_service, candidate);
    } catch (const rust::Error& failure) {
        setSettingsError(QString::fromUtf8(failure.what()));
        return false;
    }
    if (!m_persistenceAvailable) {
        if (m_settingsError.isEmpty()) {
            setSettingsError(QStringLiteral("settings.persistence_disabled"));
        }
        return false;
    }
    const auto current = currentSnapshot();
    if (validated == current) {
        return m_settingsError.isEmpty();
    }

    const bool changingLanguage = validated.language != current.language;
    QString error;
    if (changingLanguage &&
        !activateTranslation(*m_translation, from_rust(validated.language), &error)) {
        setSettingsError(error);
        return false;
    }
    if (!persistValidated(validated)) {
        if (changingLanguage) {
            if (!activateTranslation(*m_translation, from_rust(current.language), &error)) {
                setSettingsError(
                    QStringLiteral("settings.translation_rollback_failed: %1").arg(error));
            }
            retranslate();
        }
        return false;
    }

    setSettingsError({});
    if (validated.pressure_colormap != current.pressure_colormap ||
        validated.temperature_colormap != current.temperature_colormap ||
        validated.fraction_colormap != current.fraction_colormap) {
        emit resultColormapsChanged();
    }
    if (validated.invert_rotation_x != current.invert_rotation_x ||
        validated.invert_rotation_y != current.invert_rotation_y) {
        emit viewportRotationChanged();
    }
    if (validated.mesh_threads != current.mesh_threads) {
        emit meshThreadsChanged();
    }
    emit preferencesChanged();
    if (changingLanguage) {
        emit languageChanged();
        retranslate();
    }
    return true;
}

bool Settings::persistValidated(const panta::ffi::UserSettingsSnapshot& snapshot) {
    QString error;
    if (!m_store->save(toRecord(snapshot), &error)) {
        setSettingsError(error);
        return false;
    }
    try {
        panta::ffi::settings_service_commit(*m_service, snapshot);
    } catch (const rust::Error& failure) {
        setSettingsError(QString::fromUtf8(failure.what()));
        return false;
    }
    return true;
}

bool Settings::loadStoredSettings() {
    panta::qt_adapter::UserSettingsRecord record;
    bool found = false;
    QString error;
    if (!m_store->load(&record, &found, &error)) {
        m_persistenceAvailable = false;
        setSettingsError(error);
        return false;
    }
    if (!found) {
        return true;
    }

    try {
        auto stored = currentSnapshot();
        if (!fromRecord(record, &stored, &error)) {
            m_persistenceAvailable = false;
            setSettingsError(error);
            return false;
        }
        const auto candidate = panta::ffi::settings_service_validate(*m_service, stored);
        const QString storedLocale = from_rust(candidate.language);
        if (!activateTranslation(*m_translation, storedLocale, &error)) {
            m_persistenceAvailable = false;
            setSettingsError(error);
            return false;
        }
        panta::ffi::settings_service_commit(*m_service, candidate);
    } catch (const rust::Error& failure) {
        m_persistenceAvailable = false;
        setSettingsError(QString::fromUtf8(failure.what()));
        return false;
    }
    return true;
}

panta::qt_adapter::UserSettingsRecord
Settings::toRecord(const panta::ffi::UserSettingsSnapshot& snapshot) {
    panta::qt_adapter::UserSettingsRecord record;
    record.schemaVersion = snapshot.schema_version;
    record.themeId = from_rust(snapshot.theme_id);
    record.language = from_rust(snapshot.language);
    record.windowWidth = snapshot.window_width;
    record.windowHeight = snapshot.window_height;
    record.windowMaximized = snapshot.window_maximized;
    record.recentProjectPaths = from_rust_strings(snapshot.recent_project_paths);
    record.resultColormaps = colormapsFromSnapshot(snapshot);
    record.invertRotationX = snapshot.invert_rotation_x;
    record.invertRotationY = snapshot.invert_rotation_y;
    record.meshThreads = snapshot.mesh_threads;
    return record;
}

bool Settings::fromRecord(const panta::qt_adapter::UserSettingsRecord& record,
                          panta::ffi::UserSettingsSnapshot* snapshot, QString* error) {
    if (snapshot == nullptr || error == nullptr) {
        return false;
    }
    if (!toRustString(record.themeId, &snapshot->theme_id, error) ||
        !toRustString(record.language, &snapshot->language, error) ||
        (record.resultColormaps && !readColormaps(*record.resultColormaps, snapshot, error))) {
        return false;
    }
    snapshot->schema_version = record.schemaVersion;
    snapshot->window_width = record.windowWidth;
    snapshot->window_height = record.windowHeight;
    snapshot->window_maximized = record.windowMaximized;
    snapshot->invert_rotation_x = record.invertRotationX.value_or(snapshot->invert_rotation_x);
    snapshot->invert_rotation_y = record.invertRotationY.value_or(snapshot->invert_rotation_y);
    snapshot->mesh_threads = record.meshThreads.value_or(snapshot->mesh_threads);
    for (const auto& path : record.recentProjectPaths) {
        rust::String encoded;
        if (!toRustString(path, &encoded, error)) {
            return false;
        }
        snapshot->recent_project_paths.push_back(std::move(encoded));
    }
    return true;
}

} // namespace panta::bridge

// 将 AUTOMOC 生成的元对象与 Settings 一起编译，避免无关测试链接 QML 引擎。
#include "moc_settings.cpp"
