// Qt 文件导出选择和可取消后台作业。
#pragma once

#include <QObject>
#include <QString>
#include <QTimer>
#include <QUrl>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>
#include <functional>
#include <memory>

namespace panta::ffi {
struct ExportCancellation;
struct ExportSelection;
} // namespace panta::ffi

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

    /// 窗口关闭后等待已受理的文件写入收尾。
    static void finishBackgroundWork();

    Q_INVOKABLE bool load(const QString& project, bool results);
    Q_INVOKABLE bool save(int choice, int frame, const QUrl& output);
    Q_INVOKABLE void cancel();

    [[nodiscard]] bool busy() const;
    [[nodiscard]] bool writing() const;
    [[nodiscard]] QVariantList choices() const;
    [[nodiscard]] QString error() const { return m_error; }

  signals:
    void changed();
    void choicesChanged();
    void exported(const QString& file);

  private:
    struct Outcome;
    struct ExchangeState;

    bool start(std::function<Outcome()> work);
    void poll();

    QString m_project;
    QString m_error;
    std::unique_ptr<ExchangeState> m_exchange;
    QTimer m_poll;
};

} // namespace panta::bridge
