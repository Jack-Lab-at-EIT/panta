/// QML 设置入口：把 Rust 拥有的 locale 状态与 Qt 平台偏好适配为稳定属性。
#pragma once

#include <QObject>
#include <QSize>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <memory>
#include <panta/qt_adapter/user_settings_store.hpp>
#include <rust/cxx.h>

namespace panta::ffi {
struct UserSettingsService;
struct UserSettingsSnapshot;
} // namespace panta::ffi

namespace panta::qt_adapter {
class SystemMotionPreference;
class TranslationCatalog;
} // namespace panta::qt_adapter

namespace panta::bridge {

/// 应用 QML 引擎内唯一的设置入口；避免多个实例持有互相冲突的语言状态。
class Settings : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(bool reducedMotion READ reducedMotion NOTIFY reducedMotionChanged)
    Q_PROPERTY(QString language READ language NOTIFY languageChanged)
    Q_PROPERTY(QStringList availableLanguages READ availableLanguages CONSTANT)
    Q_PROPERTY(QVariantMap resultColormaps READ resultColormaps NOTIFY resultColormapsChanged)
    Q_PROPERTY(bool invertRotationX READ invertRotationX NOTIFY viewportRotationChanged)
    Q_PROPERTY(bool invertRotationY READ invertRotationY NOTIFY viewportRotationChanged)
    Q_PROPERTY(QVariantMap colormapOptions READ colormapOptions CONSTANT)
    Q_PROPERTY(QString settingsError READ settingsError NOTIFY settingsErrorChanged)
    Q_PROPERTY(QString themeId READ themeId NOTIFY preferencesChanged)
    Q_PROPERTY(int windowWidth READ windowWidth NOTIFY preferencesChanged)
    Q_PROPERTY(int windowHeight READ windowHeight NOTIFY preferencesChanged)
    Q_PROPERTY(bool windowMaximized READ windowMaximized NOTIFY preferencesChanged)
    Q_PROPERTY(QStringList recentProjectPaths READ recentProjectPaths NOTIFY preferencesChanged)
    Q_PROPERTY(int meshThreads READ meshThreads NOTIFY meshThreadsChanged)
    Q_PROPERTY(int meshThreadLimit READ meshThreadLimit CONSTANT)
    Q_PROPERTY(int automaticMeshThreads READ automaticMeshThreads CONSTANT)
    Q_PROPERTY(int occtPreviewThreads READ occtPreviewThreads NOTIFY occtPreviewThreadsChanged)
    Q_PROPERTY(int occtPreviewThreadLimit READ occtPreviewThreadLimit CONSTANT)
    Q_PROPERTY(int automaticOcctPreviewThreads READ automaticOcctPreviewThreads CONSTANT)
    Q_PROPERTY(int tetQualityThreads READ tetQualityThreads NOTIFY tetQualityThreadsChanged)
    Q_PROPERTY(int tetQualityThreadLimit READ tetQualityThreadLimit CONSTANT)
    Q_PROPERTY(int automaticTetQualityThreads READ automaticTetQualityThreads CONSTANT)
    Q_PROPERTY(int meshVolumeThreads READ meshVolumeThreads NOTIFY meshVolumeThreadsChanged)
    Q_PROPERTY(int meshVolumeThreadLimit READ meshVolumeThreadLimit CONSTANT)
    Q_PROPERTY(int automaticMeshVolumeThreads READ automaticMeshVolumeThreads CONSTANT)

  public:
    explicit Settings(QObject* parent = nullptr);
    explicit Settings(QString settingsFileName, QObject* parent = nullptr);
    ~Settings() override;

    [[nodiscard]] bool reducedMotion() const;
    [[nodiscard]] QString language() const;
    [[nodiscard]] QStringList availableLanguages() const;
    [[nodiscard]] QVariantMap resultColormaps() const;
    [[nodiscard]] bool invertRotationX() const;
    [[nodiscard]] bool invertRotationY() const;
    [[nodiscard]] QVariantMap colormapOptions() const;
    /// 按低值到高值返回 VTK 使用的有序色点。未知色图返回空列表。
    Q_INVOKABLE QVariantList colormapColors(const QString& id) const;
    [[nodiscard]] QString settingsError() const;
    [[nodiscard]] QString themeId() const;
    [[nodiscard]] int windowWidth() const;
    [[nodiscard]] int windowHeight() const;
    [[nodiscard]] bool windowMaximized() const;
    [[nodiscard]] QStringList recentProjectPaths() const;
    /// 0 表示自动；超出本机上限的可移植配置仅在此属性中显示为上限。
    [[nodiscard]] int meshThreads() const;
    [[nodiscard]] int meshThreadLimit() const;
    [[nodiscard]] int automaticMeshThreads() const;
    [[nodiscard]] int occtPreviewThreads() const;
    [[nodiscard]] int occtPreviewThreadLimit() const;
    [[nodiscard]] int automaticOcctPreviewThreads() const;
    [[nodiscard]] int tetQualityThreads() const;
    [[nodiscard]] int tetQualityThreadLimit() const;
    [[nodiscard]] int automaticTetQualityThreads() const;
    [[nodiscard]] int meshVolumeThreads() const;
    [[nodiscard]] int meshVolumeThreadLimit() const;
    [[nodiscard]] int automaticMeshVolumeThreads() const;

    /// 同时保存语言、色图、视口旋转及线程偏好；线程值 0 表示自动，其余须处于对应宿主上限内。
    Q_INVOKABLE bool applyPreferences(const QString& locale, const QVariantMap& resultColormaps,
                                      bool invertRotationX, bool invertRotationY, int meshThreads,
                                      int occtPreviewThreads, int tetQualityThreads,
                                      int meshVolumeThreads);
    Q_INVOKABLE bool setThemeId(const QString& id);
    Q_INVOKABLE bool saveWindowState(const QSize& size, bool maximized);
    Q_INVOKABLE bool recordRecentProject(const QString& path);

  signals:
    void reducedMotionChanged();
    void languageChanged();
    void resultColormapsChanged();
    void viewportRotationChanged();
    void settingsErrorChanged();
    void preferencesChanged();
    void meshThreadsChanged();
    void occtPreviewThreadsChanged();
    void tetQualityThreadsChanged();
    void meshVolumeThreadsChanged();

  private:
    void setSettingsError(const QString& error);
    void retranslate();
    [[nodiscard]] panta::ffi::UserSettingsSnapshot currentSnapshot() const;
    [[nodiscard]] bool commitCandidate(const panta::ffi::UserSettingsSnapshot& candidate);
    [[nodiscard]] bool persistValidated(const panta::ffi::UserSettingsSnapshot& snapshot);
    [[nodiscard]] bool loadStoredSettings();
    [[nodiscard]] static panta::qt_adapter::UserSettingsRecord
    toRecord(const panta::ffi::UserSettingsSnapshot& snapshot);
    [[nodiscard]] static bool fromRecord(const panta::qt_adapter::UserSettingsRecord& record,
                                         panta::ffi::UserSettingsSnapshot* snapshot,
                                         QString* error);

    std::unique_ptr<panta::qt_adapter::SystemMotionPreference> m_preference;
    std::unique_ptr<panta::qt_adapter::TranslationCatalog> m_translation;
    std::unique_ptr<panta::qt_adapter::UserSettingsStore> m_store;
    rust::Box<panta::ffi::UserSettingsService> m_service;
    QString m_settingsError;
    bool m_persistenceAvailable = true;
};

} // namespace panta::bridge
