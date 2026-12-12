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
#include <cmath>
#include <cstdint>
#include <memory>
#include <string>

namespace panta::bridge {

using detail::vtu_field_catalog;

bool ProjectViewModel::beginImportPart(const QString& rawPath, const QString& rawUnits,
                                       bool showImportLog, double scale) {
    if (!m_importPreviewReady || m_previewRequest == 0) {
        return fail(QStringLiteral("project.import_parse_failed"), QStringLiteral("validation"),
                    QStringLiteral("file preview is unavailable"));
    }

    std::string path;
    std::string units;
    QString conversionError;
    if (!toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(rawPath.trimmed())), &path,
                        &conversionError) ||
        !toBoundaryText(rawUnits.trimmed(), &units, &conversionError)) {
        return fail(conversionError);
    }

    const auto previewRequest = m_previewRequest;
    const auto result = panta::ffi::project_service_confirm_import_preview(
        *m_service, previewRequest, path, units, showImportLog, scale);
    if (!result.error.code.empty()) {
        fail(result.error);
        if (m_previewRequest == previewRequest &&
            !panta::ffi::project_service_import_preview_ready(*m_service, previewRequest)) {
            m_previewRequest = 0;
            clear_import_preview_state();
        }
        return false;
    }

    m_previewRequest = 0;
    return accept_import_request(result);
}

bool ProjectViewModel::accept_import_request(const panta::ffi::ImportRequestResult& result) {
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    if (result.value == 0) {
        return fail(QStringLiteral("project.io"), QStringLiteral("io"),
                    QStringLiteral("import request was not assigned an identifier"));
    }
    m_importRequest = result.value;
    m_importPending = true;
    m_importPoll.start();
    clearError();
    emit importPendingChanged();
    return true;
}

bool ProjectViewModel::cancelImport() {
    if (!m_importPending || m_importRequest == 0) {
        return false;
    }
    if (!panta::ffi::project_service_cancel_import(*m_service, m_importRequest)) {
        return false;
    }
    m_importPoll.stop();
    m_importRequest = 0;
    m_importPending = false;
    emit importPendingChanged();
    return true;
}

void ProjectViewModel::finish_import() {
    const auto request = m_importRequest;
    if (!m_importPending || request == 0) {
        m_importPoll.stop();
        return;
    }
    const auto result = panta::ffi::project_service_finish_import(*m_service, request);
    if (!result.ready && result.error.code.empty()) {
        return;
    }
    m_importPoll.stop();
    m_importRequest = 0;
    m_importPending = false;
    const bool recoveryRequired =
        QString::fromUtf8(result.error.code) == QStringLiteral("project.import_recovery_required");
    bool operationSucceeded = false;
    bool projectionUpdated = false;
    if (!result.error.code.empty()) {
        fail(result.error);
        if (m_previewRequest == 0) {
            clear_import_preview_state();
        }
    } else {
        operationSucceeded = true;
        projectionUpdated = refresh_committed_import_projection();
        if (!projectionUpdated) {
            projectionUpdated = refresh_committed_import_projection();
            if (projectionUpdated) {
                clearError();
            }
        }
        if (projectionUpdated) {
            emit projectImported();
        }
        // 目录跟随已提交修订，工作区投影暂时失败也不影响其读取。
        refreshVolumeMeshCatalog();
    }
    if (recoveryRequired) {
        emit importPublicationNeedsRecovery(request);
    } else {
        emit projectImportFinished(request, operationSucceeded, projectionUpdated);
    }
    emit importPendingChanged();
}

bool ProjectViewModel::refresh_committed_import_projection() {
    const auto snapshot = panta::ffi::project_service_current(*m_service);
    if (!applySnapshot(snapshot) || !refreshImports()) {
        return false;
    }
    refresh_workspace();
    return true;
}

void ProjectViewModel::clear_import_preview_state() {
    const bool changed = m_importPreviewPending || m_importPreviewReady ||
                         m_importPreviewIsGeometry || m_importPreviewIsIndexedGrid ||
                         m_importPreviewCoordinateScale != 0.0 || m_importPreviewTetrahedra != 0 ||
                         !m_importPreviewFields.isEmpty() ||
                         !m_importPreviewSkippedFields.isEmpty() || m_importPreviewHasBrep ||
                         m_importPreviewHasEmbeddedMesh || !m_importPreviewSourceUnits.isEmpty() ||
                         !m_importPreviewName.isEmpty() || !m_importPreviewDimensions.isEmpty() ||
                         m_importPreviewTriangleCount != 0 || m_importPreviewLargeMeshWarning ||
                         m_importPreviewExpandedBytes != 0;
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
    if (changed) {
        emit importPreviewChanged();
    }
}

void ProjectViewModel::cancelImportPreview() {
    m_importPreviewPoll.stop();
    const auto request = m_previewRequest;
    m_previewRequest = 0;
    if (request != 0) {
        panta::ffi::project_service_cancel_import_preview(*m_service, request);
    }
    clear_import_preview_state();
}

bool ProjectViewModel::inspectPart(const QString& rawPath) {
    cancelImportPreview();
    clearError();
    std::string path;
    QString conversionError;
    if (!toBoundaryText(QDir::cleanPath(QDir::fromNativeSeparators(rawPath.trimmed())), &path,
                        &conversionError)) {
        return fail(conversionError);
    }
    const auto result = panta::ffi::project_service_begin_import_preview(
        *m_service, path, std::make_unique<NativeFileExchangeBackend>(),
        m_occtPreviewThreads > 0 ? static_cast<std::uint32_t>(m_occtPreviewThreads) : 0U);
    if (!result.error.code.empty()) {
        return fail(result.error);
    }
    if (result.value == 0) {
        return fail(QStringLiteral("project.io"), QStringLiteral("io"),
                    QStringLiteral("preview request was not assigned an identifier"));
    }
    m_previewRequest = result.value;
    const auto format = panta::ffi::file_import_format(path);
    m_importPreviewIsGeometry = format == panta::ffi::FileImportFormat::Geometry;
    m_importPreviewIsIndexedGrid = format == panta::ffi::FileImportFormat::IndexedGrid;
    m_importPreviewPending = true;
    m_importPreviewPoll.start();
    emit importPreviewChanged();
    return true;
}

void ProjectViewModel::finish_import_preview() {
    const auto request = m_previewRequest;
    if (!m_importPreviewPending || request == 0) {
        m_importPreviewPoll.stop();
        return;
    }
    auto result = panta::ffi::project_service_finish_import_preview(*m_service, request);
    if (!result.ready && result.error.code.empty()) {
        return;
    }
    m_importPreviewPoll.stop();
    m_importPreviewPending = false;
    bool succeeded = result.error.code.empty();
    if (succeeded) {
        const auto& info = result.value;
        switch (info.format) {
        case panta::ffi::FileImportFormat::Stl:
            break;
        case panta::ffi::FileImportFormat::Geometry:
            m_importPreviewIsGeometry = true;
            break;
        case panta::ffi::FileImportFormat::IndexedGrid:
            m_importPreviewIsIndexedGrid = true;
            break;
        case panta::ffi::FileImportFormat::Unsupported:
            succeeded = false;
            break;
        }
        if (succeeded) {
            const auto& surface = info.surface;
            m_importPreviewHasBrep = info.has_brep;
            m_importPreviewHasEmbeddedMesh = info.has_embedded_mesh;
            m_importPreviewSourceUnits = QString::fromUtf8(info.source_units);
            m_importPreviewFields = vtu_field_catalog(info.fields);
            m_importPreviewCoordinateScale = info.coordinate_scale_mm;
            m_importPreviewTetrahedra = info.tetrahedra;
            for (const auto& field : info.skipped_arrays) {
                m_importPreviewSkippedFields.append(QString::fromUtf8(field));
            }
            m_importPreviewReady = true;
            m_importPreviewName = QString::fromUtf8(surface.source_name);
            m_unscaledImportDimensions = {surface.size_x, surface.size_y, surface.size_z};
            m_importPreviewDimensions = QString::fromUtf8(panta::ffi::format_project_dimensions(
                surface.size_x, surface.size_y, surface.size_z, ""));
            m_importPreviewTriangleCount = surface.triangle_count;
            m_importPreviewLargeMeshWarning = surface.large_mesh_warning;
            m_importPreviewExpandedBytes = surface.expanded_mesh_bytes;
        }
    }
    if (!succeeded) {
        if (!result.error.code.empty()) {
            fail(result.error);
        } else {
            fail(QStringLiteral("project.import_parse_failed"));
        }
    }
    // 错误或属性通知可重入并替换请求；旧完成事件不能再驱动新表单。
    if (m_previewRequest != request) {
        return;
    }
    emit importPreviewChanged();
    if (m_previewRequest == request) {
        emit importPreviewFinished(request, succeeded);
    }
}

QString ProjectViewModel::vtuPreviewDimensions(double scale) const {
    if (!m_importPreviewReady || scale <= 0.0 || !std::isfinite(scale)) {
        return {};
    }
    return QString::fromUtf8(panta::ffi::format_project_dimensions(
        m_unscaledImportDimensions[0] * scale, m_unscaledImportDimensions[1] * scale,
        m_unscaledImportDimensions[2] * scale, "mm"));
}

} // namespace panta::bridge
