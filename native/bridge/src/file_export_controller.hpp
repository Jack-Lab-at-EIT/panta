// Qt 文件导出选择和可取消后台作业。
#pragma once

#include "panta_ffi.h"
#include <QObject>
#include <QString>
#include <QTimer>
#include <QUrl>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>
#include <functional>
#include <future>
#include <memory>
#include <rust/cxx.h>

namespace panta::bridge {

void run_file_export(const QString& project, const ffi::ExportSelection& selection,
                     const QString& output, bool overwrite, const ffi::ExportCancellation& token);

class FileExportController : public QObject {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(bool writing READ writing NOTIFY changed)
    Q_PROPERTY(QVariantList choices READ choices NOTIFY choicesChanged)
    Q_PROPERTY(QString error READ error NOTIFY changed)

  public:
    explicit FileExportController(QObject* parent = nullptr);
    ~FileExportController() override;

    Q_INVOKABLE bool load(const QString& project, bool results);
    Q_INVOKABLE bool save(int choice, int frame, const QUrl& output);
    Q_INVOKABLE void cancel();

    [[nodiscard]] bool busy() const { return m_work.valid(); }
    [[nodiscard]] bool writing() const { return m_token != nullptr; }
    [[nodiscard]] QVariantList choices() const;
    [[nodiscard]] QString error() const { return m_error; }

  signals:
    void changed();
    void choicesChanged();
    void exported(const QString& file);

  private:
    struct Outcome {
        rust::Vec<ffi::ExportChoice> choices;
        QString error;
        QString file;
    };

    bool start(std::function<Outcome()> work);
    void poll();

    QString m_project;
    QString m_error;
    rust::Vec<ffi::ExportChoice> m_choices;
    std::shared_ptr<rust::Box<ffi::ExportCancellation>> m_token;
    std::future<Outcome> m_work;
    QTimer m_poll;
};

} // namespace panta::bridge
