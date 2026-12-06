#include "file_export_controller.hpp"

#include "background_worker_pool.hpp"
#include "file_exchange_backend.hpp"
#include "panta_ffi.h"
#include <QCoreApplication>
#include <QDateTime>
#include <QFileInfo>
#include <QObject>
#include <QString>
#include <QUrl>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <chrono>
#include <cstddef>
#include <exception>
#include <functional>
#include <future>
#include <memory>
#include <rust/cxx.h>
#include <utility>

namespace panta::bridge {

struct FileExportController::Outcome {
    rust::Vec<ffi::ExportChoice> choices;
    QString error;
    QString file;
};

struct FileExportController::ExchangeState {
    rust::Vec<ffi::ExportChoice> choices;
    std::shared_ptr<rust::Box<ffi::ExportCancellation>> token;
    std::future<Outcome> work;
};

namespace {

BackgroundWorkerPool& export_worker_pool() {
    static BackgroundWorkerPool pool(1);
    return pool;
}

QString export_text(const char* text) { return QCoreApplication::translate("FileExport", text); }

QString from_rust(const rust::String& text) {
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

QString export_label(const ffi::ExportChoice& row) {
    switch (row.selection.kind) {
    case ffi::ExportKind::Geometry:
        return export_text("B-rep geometry");
    case ffi::ExportKind::Surface:
        return export_text("Surface mesh");
    case ffi::ExportKind::Volume:
        return (row.analysis ? export_text("Volume mesh · r%1 · Analysis")
                             : export_text("Volume mesh · r%1"))
            .arg(row.revision);
    case ffi::ExportKind::Grid:
        return export_text("Imported grid");
    case ffi::ExportKind::ImportedResult:
        return export_text("Imported results");
    case ffi::ExportKind::FillFrame:
        return export_text("Fill · %1 · Mesh r%2")
            .arg(QDateTime::fromMSecsSinceEpoch(row.started_ms)
                     .toString(QStringLiteral("yyyy-MM-dd HH:mm:ss")))
            .arg(row.revision);
    }
    return {};
}

void publish_file_export(const QString& project, const ffi::ExportSelection& selection,
                         rust::Box<ffi::ExportDestination> target, bool overwrite,
                         const ffi::ExportCancellation& token) {
    const NativeFileExchangeBackend backend;
    ffi::export_file(project.toStdString(), selection, std::move(target), overwrite, token,
                     backend);
}

} // namespace

void run_file_export(const QString& project, const ffi::ExportSelection& selection,
                     const QString& output, bool overwrite, const ffi::ExportCancellation& token) {
    auto target =
        ffi::export_destination(project.toStdString(), selection.kind, output.toStdString());
    publish_file_export(project, selection, std::move(target), overwrite, token);
}

FileExportController::FileExportController(QObject* parent)
    : QObject(parent), m_exchange(std::make_unique<ExchangeState>()) {
    m_poll.setInterval(50);
    connect(&m_poll, &QTimer::timeout, this, &FileExportController::poll);
}

FileExportController::~FileExportController() { cancel(); }

bool FileExportController::busy() const { return m_exchange->work.valid(); }

bool FileExportController::writing() const { return m_exchange->token != nullptr; }

void FileExportController::finishBackgroundWork() { export_worker_pool().waitForDone(); }

bool FileExportController::load(const QString& project, bool results) {
    if (busy() || project.isEmpty())
        return false;
    m_project = project;
    m_exchange->choices = {};
    emit choicesChanged();
    return start([project, results] {
        return Outcome{ffi::export_catalog(project.toStdString(), results), {}, {}};
    });
}

bool FileExportController::save(int choice, int frame, const QUrl& output) {
    if (busy() || choice < 0 || static_cast<std::size_t>(choice) >= m_exchange->choices.size() ||
        frame < 0 || !output.isLocalFile())
        return false;
    const auto& source = m_exchange->choices[static_cast<std::size_t>(choice)].selection;
    ffi::ExportSelection selection{source.kind, source.part, source.key,
                                   static_cast<std::size_t>(frame)};
    const auto path = output.toLocalFile();
    std::shared_ptr<rust::Box<ffi::ExportDestination>> target;
    try {
        // 系统确认后立即固定文件身份。转换与写盘仍在后台。
        target = std::make_shared<rust::Box<ffi::ExportDestination>>(
            ffi::export_destination(m_project.toStdString(), selection.kind, path.toStdString()));
    } catch (const std::exception& error) {
        m_error = QString::fromUtf8(error.what());
        emit changed();
        return false;
    }
    m_exchange->token =
        std::make_shared<rust::Box<ffi::ExportCancellation>>(ffi::export_cancellation_new());
    return start([project = m_project, selection = std::move(selection), path,
                  target = std::move(target), token = m_exchange->token] {
        publish_file_export(project, selection, std::move(*target), true, **token);
        return Outcome{{}, {}, QFileInfo(path).fileName()};
    });
}

void FileExportController::cancel() {
    if (m_exchange->token)
        ffi::export_cancel(**m_exchange->token);
}

QVariantList FileExportController::choices() const {
    QVariantList items;
    for (const auto& row : m_exchange->choices) {
        QVariantList times;
        QVariantList extensions;
        for (const auto& extension : row.extensions)
            extensions.push_back(from_rust(extension));
        for (const auto time : row.times)
            times.push_back(time);
        items.push_back(QVariantMap{
            {QStringLiteral("part"), from_rust(row.selection.part)},
            {QStringLiteral("partName"), from_rust(row.part_name)},
            {QStringLiteral("label"), export_label(row)},
            {QStringLiteral("geometry"), row.selection.kind == ffi::ExportKind::Geometry},
            {QStringLiteral("surface"), row.selection.kind == ffi::ExportKind::Surface},
            {QStringLiteral("times"), times},
            {QStringLiteral("extensions"), extensions},
        });
    }
    return items;
}

bool FileExportController::start(std::function<Outcome()> work) {
    m_error.clear();
    auto promise = std::make_shared<std::promise<Outcome>>();
    auto completed = promise->get_future();
    try {
        export_worker_pool().start([promise, work = std::move(work)] {
            try {
                promise->set_value(work());
            } catch (const std::exception& error) {
                promise->set_value(Outcome{{}, QString::fromUtf8(error.what()), {}});
            }
        });
        m_exchange->work = std::move(completed);
        m_poll.start();
    } catch (const std::exception& error) {
        m_error = QString::fromUtf8(error.what());
        m_exchange->token.reset();
        emit changed();
        return false;
    }
    emit changed();
    return true;
}

void FileExportController::poll() {
    if (m_exchange->work.wait_for(std::chrono::seconds(0)) != std::future_status::ready)
        return;
    m_poll.stop();
    auto outcome = m_exchange->work.get();
    if (m_exchange->token) {
        if (!ffi::export_is_cancelled(**m_exchange->token))
            m_error = outcome.error;
        m_exchange->token.reset();
    } else {
        m_exchange->choices = std::move(outcome.choices);
        m_error = outcome.error;
        emit choicesChanged();
    }
    emit changed();
    if (!outcome.file.isEmpty())
        emit exported(outcome.file);
}

} // namespace panta::bridge
