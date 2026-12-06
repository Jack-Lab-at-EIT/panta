#include "settings.hpp"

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
#include <cstddef>
#include <cstdint>
#include <memory>
#include <panta/qt_adapter/system_motion_preference.hpp>
#include <panta/qt_adapter/translation_catalog.hpp>
#include <panta/qt_adapter/user_settings_store.hpp>
#include <panta/visualization/result_surface.hpp>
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

QString fromRustString(const rust::String& value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

bool toRustString(const QString& value, rust::String* result, QString* error) {
    const QByteArray encoded = value.toUtf8();
    if (QString::fromUtf8(encoded) != value) {
        *error = QStringLiteral("settings.invalid_utf8");
        return false;
    }
    *result = rust::String(encoded.constData(), static_cast<std::size_t>(encoded.size()));
    return true;
}

QStringList fromRustStrings(const rust::Vec<rust::String>& values) {
    QStringList result;
    result.reserve(static_cast<qsizetype>(values.size()));
    for (const auto& value : values) {
        result.push_back(fromRustString(value));
    }
    return result;
}

QVariantMap colormapsFromSnapshot(const panta::ffi::UserSettingsSnapshot& snapshot) {
    return {{QStringLiteral("pressure"), fromRustString(snapshot.pressure_colormap)},
            {QStringLiteral("temperature"), fromRustString(snapshot.temperature_colormap)},
            {QStringLiteral("fraction"), fromRustString(snapshot.fraction_colormap)}};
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
    return fromRustString(panta::ffi::settings_service_current(*m_service).language);
}

QStringList Settings::availableLanguages() const {
    return fromRustStrings(panta::ffi::settings_service_supported_languages());
}

QVariantMap Settings::resultColormaps() const { return colormapsFromSnapshot(currentSnapshot()); }

bool Settings::invertRotationX() const { return currentSnapshot().invert_rotation_x; }

bool Settings::invertRotationY() const { return currentSnapshot().invert_rotation_y; }

QVariantMap Settings::colormapOptions() const {
    const auto options = panta::ffi::settings_service_colormap_options();
    return {{QStringLiteral("pressure"), fromRustStrings(options.pressure)},
            {QStringLiteral("temperature"), fromRustStrings(options.temperature)},
            {QStringLiteral("fraction"), fromRustStrings(options.fraction)}};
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
    return fromRustString(panta::ffi::settings_service_current(*m_service).theme_id);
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
    return fromRustStrings(currentSnapshot().recent_project_paths);
}

bool Settings::applyPreferences(const QString& locale, const QVariantMap& resultColormaps,
                                bool invertRotationX, bool invertRotationY) {
    auto candidate = currentSnapshot();
    QString error;
    if (!toRustString(locale, &candidate.language, &error) ||
        !readColormaps(resultColormaps, &candidate, &error)) {
        setSettingsError(error);
        return false;
    }

    candidate.invert_rotation_x = invertRotationX;
    candidate.invert_rotation_y = invertRotationY;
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
        !activateTranslation(*m_translation, fromRustString(validated.language), &error)) {
        setSettingsError(error);
        return false;
    }
    if (!persistValidated(validated)) {
        if (changingLanguage) {
            if (!activateTranslation(*m_translation, fromRustString(current.language), &error)) {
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
        const QString storedLocale = fromRustString(candidate.language);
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
    record.themeId = fromRustString(snapshot.theme_id);
    record.language = fromRustString(snapshot.language);
    record.windowWidth = snapshot.window_width;
    record.windowHeight = snapshot.window_height;
    record.windowMaximized = snapshot.window_maximized;
    record.recentProjectPaths = fromRustStrings(snapshot.recent_project_paths);
    record.resultColormaps = colormapsFromSnapshot(snapshot);
    record.invertRotationX = snapshot.invert_rotation_x;
    record.invertRotationY = snapshot.invert_rotation_y;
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
