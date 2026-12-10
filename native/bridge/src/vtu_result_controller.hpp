/// 持有索引网格导入结果的选帧、异步读取与色阶展示状态；工程快照仍由 ProjectViewModel 协调。
#pragma once

#include <QObject>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <atomic>
#include <cstdint>
#include <future>
#include <memory>
#include <optional>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>

namespace panta::ffi {
struct VtuDisplayInput;
} // namespace panta::ffi

namespace panta::bridge {

class ProjectSessionHost;

class VtuResultController final : public QObject {
    Q_OBJECT
    QML_ANONYMOUS
    Q_PROPERTY(QVariantList fields READ fields NOTIFY changed)
    Q_PROPERTY(QVariantList times READ times NOTIFY timesChanged)
    Q_PROPERTY(int frame READ frame NOTIFY changed)
    Q_PROPERTY(bool playing READ playing NOTIFY changed)
    Q_PROPERTY(int selectedField READ selectedField NOTIFY changed)
    Q_PROPERTY(QString unavailableField READ unavailableField NOTIFY changed)
    Q_PROPERTY(QVariantMap scale READ scale NOTIFY changed)

  public:
    explicit VtuResultController(ProjectSessionHost* host, QObject* parent = nullptr);
    ~VtuResultController() override;

    [[nodiscard]] QVariantList fields() const { return m_displayed.fields; }
    [[nodiscard]] QVariantList times() const { return m_times; }
    [[nodiscard]] int frame() const { return m_displayed.index; }
    [[nodiscard]] bool hasRequestedField() const { return m_preferredField.has_value(); }
    [[nodiscard]] bool playing() const { return m_playback.isActive(); }
    [[nodiscard]] int selectedField() const { return m_displayed.field; }
    [[nodiscard]] QString unavailableField() const { return m_unavailableField; }
    [[nodiscard]] QVariantMap scale() const { return m_scale; }
    [[nodiscard]] std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot>
    activeMesh() const {
        return m_mesh;
    }

    Q_INVOKABLE void show(int field);
    Q_INVOKABLE void selectFrame(int frame);
    Q_INVOKABLE void togglePlayback();
    Q_INVOKABLE void clear();

    void notifyFieldsChanged();
    void cancelPending();

  signals:
    void changed();
    void timesChanged();

  private:
    struct FieldIdentity {
        explicit FieldIdentity(const QVariantMap& field);

        QString name;
        bool pointData;

        [[nodiscard]] bool matches(const QVariantMap& field) const;
    };

    struct Frame {
        QVariantList fields;
        int index = 0;
        int field = -1;
    };

    struct Request {
        rust::Box<panta::ffi::VtuDisplayInput> input;
        Frame frame;
        quint64 selection;
    };

    struct WorkResult {
        std::shared_ptr<visualization::SurfaceMeshSnapshot> mesh;
        QString error;
        Frame frame;
        quint64 selection = 0;
    };

    [[nodiscard]] QVariantList fields_at(int frame) const;
    void request_frame(int index);
    void present_frame(Frame frame, std::shared_ptr<const visualization::SurfaceMeshSnapshot> mesh);
    void fail_display(const QString& detail);
    void invalidate_requests();
    void advance_frame();
    void start_work(Request request);
    void finish_work();

    ProjectSessionHost* m_host = nullptr;
    std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> m_mesh;
    std::shared_ptr<std::atomic_bool> m_cancelled;
    std::future<WorkResult> m_work;
    std::optional<Request> m_pending;
    quint64 m_sequence = 0;
    QTimer m_poll;
    QTimer m_playback;
    QVariantList m_times;
    Frame m_displayed;
    QVariantMap m_scale;
    QString m_unavailableField;
    std::optional<FieldIdentity> m_preferredField;
    int m_requestedFrame = 0;
};

} // namespace panta::bridge
