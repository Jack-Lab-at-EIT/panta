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

int boundedThreadCount(std::uint32_t value) {
    return static_cast<int>(
        std::min(value, static_cast<std::uint32_t>(std::numeric_limits<int>::max())));
}

bool validThreadChoice(int candidate, int limit, std::uint32_t stored) {
    // 保留未修改的超上限档位，便于在可用额度不同的机器间迁移设置。
    return candidate >= 0 && (candidate <= limit || candidate == boundedThreadCount(stored));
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
    return boundedThreadCount(panta::ffi::settings_service_mesh_thread_limits().maximum);
}

int Settings::automaticMeshThreads() const {
    return boundedThreadCount(panta::ffi::settings_service_mesh_thread_limits().automatic);
}

int Settings::meshThreads() const { return boundedThreadCount(currentSnapshot().mesh_threads); }

int Settings::occtPreviewThreads() const {
    return boundedThreadCount(currentSnapshot().occt_preview_threads);
}

int Settings::occtPreviewThreadLimit() const {
    return boundedThreadCount(panta::ffi::settings_service_occt_preview_thread_limits().maximum);
}

int Settings::automaticOcctPreviewThreads() const {
    return boundedThreadCount(panta::ffi::settings_service_occt_preview_thread_limits().automatic);
}

int Settings::tetQualityThreads() const {
    return boundedThreadCount(currentSnapshot().tet_quality_threads);
}

int Settings::tetQualityThreadLimit() const {
    return boundedThreadCount(panta::ffi::settings_service_tet_quality_thread_limits().maximum);
}

int Settings::automaticTetQualityThreads() const {
    return boundedThreadCount(panta::ffi::settings_service_tet_quality_thread_limits().automatic);
}

int Settings::meshVolumeThreads() const {
    return boundedThreadCount(currentSnapshot().mesh_volume_threads);
}

int Settings::meshVolumeThreadLimit() const {
    return boundedThreadCount(panta::ffi::settings_service_mesh_volume_thread_limits().maximum);
}

int Settings::automaticMeshVolumeThreads() const {
    return boundedThreadCount(panta::ffi::settings_service_mesh_volume_thread_limits().automatic);
}

bool Settings::applyPreferences(const QString& locale, const QVariantMap& resultColormaps,
                                bool invertRotationX, bool invertRotationY, int meshThreads,
                                int occtPreviewThreads, int tetQualityThreads,
                                int meshVolumeThreads) {
    const auto current = currentSnapshot();
    auto candidate = current;
    QString error;
    if (!validThreadChoice(meshThreads, meshThreadLimit(), current.mesh_threads)) {
        setSettingsError(QStringLiteral("settings.invalid_mesh_threads"));
        return false;
    }
    if (!validThreadChoice(occtPreviewThreads, occtPreviewThreadLimit(),
                           current.occt_preview_threads)) {
        setSettingsError(QStringLiteral("settings.invalid_occt_preview_threads"));
        return false;
    }
    if (!validThreadChoice(tetQualityThreads, tetQualityThreadLimit(),
                           current.tet_quality_threads)) {
        setSettingsError(QStringLiteral("settings.invalid_tet_quality_threads"));
        return false;
    }
    if (!validThreadChoice(meshVolumeThreads, meshVolumeThreadLimit(),
                           current.mesh_volume_threads)) {
        setSettingsError(QStringLiteral("settings.invalid_mesh_volume_threads"));
        return false;
    }
    if (!toRustString(locale, &candidate.language, &error) ||
        !readColormaps(resultColormaps, &candidate, &error)) {
        setSettingsError(error);
        return false;
    }

    candidate.invert_rotation_x = invertRotationX;
    candidate.invert_rotation_y = invertRotationY;
    if (meshThreads != boundedThreadCount(current.mesh_threads)) {
        candidate.mesh_threads = static_cast<std::uint32_t>(meshThreads);
    }
    if (occtPreviewThreads != boundedThreadCount(current.occt_preview_threads)) {
        candidate.occt_preview_threads = static_cast<std::uint32_t>(occtPreviewThreads);
    }
    if (tetQualityThreads != boundedThreadCount(current.tet_quality_threads)) {
        candidate.tet_quality_threads = static_cast<std::uint32_t>(tetQualityThreads);
    }
    if (meshVolumeThreads != boundedThreadCount(current.mesh_volume_threads)) {
        candidate.mesh_volume_threads = static_cast<std::uint32_t>(meshVolumeThreads);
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
    if (validated.occt_preview_threads != current.occt_preview_threads) {
        emit occtPreviewThreadsChanged();
    }
    if (validated.tet_quality_threads != current.tet_quality_threads) {
        emit tetQualityThreadsChanged();
    }
    if (validated.mesh_volume_threads != current.mesh_volume_threads) {
        emit meshVolumeThreadsChanged();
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
    record.occtPreviewThreads = snapshot.occt_preview_threads;
    record.tetQualityThreads = snapshot.tet_quality_threads;
    record.meshVolumeThreads = snapshot.mesh_volume_threads;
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
    snapshot->occt_preview_threads =
        record.occtPreviewThreads.value_or(snapshot->occt_preview_threads);
    snapshot->tet_quality_threads =
        record.tetQualityThreads.value_or(snapshot->tet_quality_threads);
    snapshot->mesh_volume_threads =
        record.meshVolumeThreads.value_or(snapshot->mesh_volume_threads);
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
