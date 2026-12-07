#include "file_exchange_backend.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include "project_view_model_pools.hpp"
#include <QDir>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>
#include <QtCore/qtmetamacros.h>
#include <chrono>
#include <cmath>
#include <exception>
#include <future>
#include <memory>
#include <optional>
#include <string>
#include <utility>

namespace panta::bridge {

using detail::native_preview_pool;
using detail::vtu_field_catalog;

bool ProjectViewModel::beginImportStl( // NOLINT(bugprone-easily-swappable-parameters)
    const QString& rawPath, const QString& rawUnits, bool showImportLog) {
    clearError();
    std::string path;
    std::string units;
    QString conversionError;
    if (!toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(rawPath.trimmed())), &path,
                        &conversionError) ||
        !toBoundaryText(rawUnits.trimmed(), &units, &conversionError)) {
        return fail(conversionError);
    }
    const auto result =
        panta::ffi::project_service_begin_stl_import(*m_service, path, units, showImportLog);
    return accept_import_request(result);
}

bool ProjectViewModel::beginImportPart(const QString& path, const QString& units,
                                       bool showImportLog, double scale) {
    const auto format = ffi::file_import_format(path.trimmed().toStdString());
    if (format != ffi::FileImportFormat::Geometry && format != ffi::FileImportFormat::IndexedGrid)
        return beginImportStl(path, units, showImportLog);
    clearError();
    if (!m_nativePreview ||
        (format == ffi::FileImportFormat::IndexedGrid) != m_importPreviewIsIndexedGrid) {
        return fail(QStringLiteral("project.import_parse_failed"), QStringLiteral("validation"),
                    QStringLiteral("file preview is unavailable"));
    }
    auto preview = std::move(*m_nativePreview);
    m_nativePreview.reset();
    return accept_import_request(ffi::project_service_begin_native_import(
        *m_service, std::move(preview), showImportLog, scale));
}

bool ProjectViewModel::accept_import_request(const ffi::StlPreviewRequestResult& result) {
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    m_importRequest = result.value;
    m_importPending = true;
    m_stlImportPoll.start();
    emit importPendingChanged();
    return true;
}

bool ProjectViewModel::cancelImport() {
    if (!m_importPending || m_importRequest == 0) {
        return false;
    }
    if (!panta::ffi::project_service_cancel_stl_import(*m_service, m_importRequest)) {
        return false;
    }
    m_stlImportPoll.stop();
    m_importRequest = 0;
    m_importPending = false;
    emit importPendingChanged();
    return true;
}

void ProjectViewModel::finish_stl_import() {
    const auto request = m_importRequest;
    if (!m_importPending || request == 0) {
        m_stlImportPoll.stop();
        return;
    }
    const auto result = panta::ffi::project_service_finish_stl_import(*m_service, request);
    if (!result.ready) {
        return;
    }
    m_stlImportPoll.stop();
    m_importRequest = 0;
    m_importPending = false;
    bool operationSucceeded = false;
    bool projectionUpdated = false;
    if (!result.error.code.empty()) {
        fail(result.error);
        cancelImportPreview();
    } else {
        operationSucceeded = true;
        projectionUpdated = refresh_committed_import_projection(result.value);
        if (!projectionUpdated) {
            projectionUpdated = refresh_committed_import_projection(result.value);
            if (projectionUpdated)
                clearError();
        }
        if (projectionUpdated)
            emit projectImported();
    }
    emit projectImportFinished(request, operationSucceeded, projectionUpdated);
    emit importPendingChanged();
}

bool ProjectViewModel::refresh_committed_import_projection(
    const panta::ffi::ProjectImport& imported) {
    const auto snapshot = panta::ffi::project_service_current(*m_service);
    if (!applySnapshot(snapshot) || !refreshImports()) {
        return false;
    }
    panta::ffi::project_service_workspace_publish_import(*m_service, imported.id,
                                                         imported.display_name);
    refresh_workspace();
    return true;
}

void ProjectViewModel::cancelImportPreview() {
    m_importPreviewPoll.stop();
    if (m_stlPreviewRequest != 0) {
        panta::ffi::project_service_cancel_stl_preview(*m_service, m_stlPreviewRequest);
        m_stlPreviewRequest = 0;
    }
    m_previewRequest = 0;
    if (m_nativePreviewCancellation) {
        ffi::native_import_cancel(**m_nativePreviewCancellation);
        m_nativePreviewCancellation.reset();
    }
    m_nativePreviewWork = {};
    m_nativePreview.reset();
    const bool changed = m_importPreviewPending || m_importPreviewReady ||
                         m_importPreviewIsGeometry || m_importPreviewIsIndexedGrid;
    m_importPreviewPending = false;
    m_importPreviewReady = false;
    m_importPreviewIsGeometry = false;
    m_importPreviewIsIndexedGrid = false;
    m_importPreviewCoordinateScale = 0.0;
    m_importPreviewTetrahedra = 0;
    m_importPreviewFields.clear();
    m_importPreviewSkippedFields.clear();
    m_unscaledImportDimensions = {};
    m_importPreviewHasBrep = false;
    m_importPreviewHasEmbeddedMesh = false;
    m_importPreviewSourceUnits.clear();
    m_importPreviewName.clear();
    m_importPreviewDimensions.clear();
    m_importPreviewTriangleCount = 0;
    m_importPreviewLargeMeshWarning = false;
    m_importPreviewExpandedBytes = 0;
    if (changed)
        emit importPreviewChanged();
}

bool ProjectViewModel::inspectStl(const QString& rawPath) {
    cancelImportPreview();
    clearError();
    std::string path;
    QString conversionError;
    if (!toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(rawPath.trimmed())), &path,
                        &conversionError)) {
        return fail(conversionError);
    }
    const auto result = panta::ffi::project_service_begin_stl_preview(*m_service, path);
    if (!result.error.code.empty())
        return fail(result.error);
    m_stlPreviewRequest = result.value;
    m_previewRequest = ++m_previewSequence;
    m_importPreviewPending = true;
    m_importPreviewPoll.start();
    emit importPreviewChanged();
    return true;
}

bool ProjectViewModel::inspectPart(const QString& rawPath) {
    const auto format = ffi::file_import_format(rawPath.trimmed().toStdString());
    const bool isIndexedGrid = format == ffi::FileImportFormat::IndexedGrid;
    if (!isIndexedGrid && format != ffi::FileImportFormat::Geometry)
        return inspectStl(rawPath);
    cancelImportPreview();
    clearError();
    std::string path;
    QString conversionError;
    if (!toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(rawPath.trimmed())), &path,
                        &conversionError)) {
        return fail(conversionError);
    }
    try {
        auto scope = ffi::native_import_scope(*m_service);
        const auto error = ffi::native_import_scope_diagnostic(*scope);
        if (!error.code.empty())
            return fail(error);
        auto cancellation = ffi::native_import_cancellation(*scope);
        auto result = std::make_shared<std::promise<NativePreviewWork>>();
        auto completed = result->get_future();
        native_preview_pool().start([scope = std::move(scope), result, path]() mutable {
            NativePreviewWork work;
            try {
                const NativeFileExchangeBackend backend;
                work.preview.emplace(ffi::native_import_prepare(std::move(scope), path, backend));
            } catch (const std::exception& error) {
                work.errorDetail = QString::fromUtf8(error.what());
            }
            result->set_value(std::move(work));
        });
        m_nativePreviewCancellation = std::move(cancellation);
        m_nativePreviewWork = std::move(completed);
    } catch (const std::exception& error) {
        return fail(QStringLiteral("project.io"), QStringLiteral("io"),
                    QString::fromUtf8(error.what()));
    }
    m_previewRequest = ++m_previewSequence;
    m_importPreviewIsGeometry = !isIndexedGrid;
    m_importPreviewIsIndexedGrid = isIndexedGrid;
    m_importPreviewPending = true;
    m_importPreviewPoll.start();
    emit importPreviewChanged();
    return true;
}

void ProjectViewModel::finish_import_preview() {
    const auto request = m_previewRequest;
    ffi::StlImportPreview value;
    ffi::ProjectDiagnostic error;
    if (m_nativePreviewWork.valid()) {
        if (m_nativePreviewWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready)
            return;
        auto work = m_nativePreviewWork.get();
        if (work.preview) {
            auto preview = ffi::native_import_preview(**work.preview);
            error = std::move(preview.error);
            if (error.code.empty()) {
                m_nativePreview = std::move(work.preview);
                value = std::move(preview.surface);
                m_importPreviewHasBrep = preview.has_brep;
                m_importPreviewHasEmbeddedMesh = preview.has_embedded_mesh;
                m_importPreviewSourceUnits = QString::fromUtf8(preview.source_units);
                m_importPreviewFields = vtu_field_catalog(preview.fields);
                m_importPreviewCoordinateScale = preview.coordinate_scale_mm;
                m_importPreviewTetrahedra = preview.tetrahedra;
                for (const auto& field : preview.skipped_arrays)
                    m_importPreviewSkippedFields.append(QString::fromUtf8(field));
            }
        } else {
            error.code = "project.io";
            error.category = "io";
            error.detail = work.errorDetail.toStdString();
        }
    } else {
        auto result = ffi::project_service_finish_stl_preview(*m_service, m_stlPreviewRequest);
        if (!result.ready && result.error.code.empty())
            return;
        error = std::move(result.error);
        value = std::move(result.value);
    }
    m_importPreviewPoll.stop();
    m_importPreviewPending = false;
    const bool succeeded = error.code.empty();
    if (succeeded) {
        m_importPreviewReady = true;
        m_importPreviewName = QString::fromUtf8(value.source_name);
        m_unscaledImportDimensions = {value.size_x, value.size_y, value.size_z};
        m_importPreviewDimensions = QString::fromUtf8(
            panta::ffi::format_project_dimensions(value.size_x, value.size_y, value.size_z, ""));
        m_importPreviewTriangleCount = value.triangle_count;
        m_importPreviewLargeMeshWarning = value.large_mesh_warning;
        m_importPreviewExpandedBytes = value.expanded_mesh_bytes;
    } else {
        fail(error);
    }
    // 错误或属性通知可重入并替换请求；旧完成事件不能再驱动新表单。
    if (m_previewRequest != request)
        return;
    emit importPreviewChanged();
    if (m_previewRequest == request)
        emit importPreviewFinished(request, succeeded);
}

QString ProjectViewModel::vtuPreviewDimensions(double scale) const {
    if (!m_importPreviewReady || scale <= 0.0 || !std::isfinite(scale))
        return {};
    return QString::fromUtf8(ffi::format_project_dimensions(
        m_unscaledImportDimensions[0] * scale, m_unscaledImportDimensions[1] * scale,
        m_unscaledImportDimensions[2] * scale, "mm"));
}

} // namespace panta::bridge
