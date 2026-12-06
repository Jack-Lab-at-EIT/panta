/// 持有 VTU 导入结果场的异步读取、取消与色阶展示状态；工程快照仍由 ProjectViewModel 协调。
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
    Q_PROPERTY(int selectedField READ selectedField NOTIFY changed)
    Q_PROPERTY(QVariantMap scale READ scale NOTIFY changed)

  public:
    explicit VtuResultController(ProjectSessionHost* host, QObject* parent = nullptr);
    ~VtuResultController() override;

    [[nodiscard]] QVariantList fields() const;
    [[nodiscard]] int selectedField() const { return m_selectedField; }
    [[nodiscard]] QVariantMap scale() const { return m_scale; }
    [[nodiscard]] std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot>
    activeMesh() const {
        return m_mesh;
    }

    Q_INVOKABLE void show(int field);
    Q_INVOKABLE void clear();

    void notifyFieldsChanged();
    void cancelPending();

  signals:
    void changed();

  private:
    struct Request {
        rust::Box<panta::ffi::VtuDisplayInput> input;
        QString name;
        QString units;
        quint64 selection;
        int field;
    };

    struct WorkResult {
        std::shared_ptr<panta::visualization::SurfaceMeshSnapshot> mesh;
        QString error;
        QString name;
        QString units;
        quint64 selection = 0;
        int field = -1;
    };

    void start_work(Request request);
    void finish_work();

    ProjectSessionHost* m_host = nullptr;
    std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> m_mesh;
    std::shared_ptr<std::atomic_bool> m_cancelled;
    std::future<WorkResult> m_work;
    std::optional<Request> m_pending;
    quint64 m_sequence = 0;
    QTimer m_poll;
    QVariantMap m_scale;
    int m_selectedField = -1;
};

} // namespace panta::bridge
