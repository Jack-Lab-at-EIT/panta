#include "panta_ffi.h"
#include "project_view_model.hpp"
#include <QCoreApplication>
#include <QObject>
#include <QString>
#include <QTimer>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <cstdint>
#include <optional>
#include <rust/cxx.h>
#include <utility>

namespace panta::bridge {

QVariantList ProjectViewModel::openDocuments() const { return m_openDocuments; }

QString ProjectViewModel::activeDocumentId() const { return m_activeDocumentId; }

QString ProjectViewModel::activeDocumentTitle() const {
    for (const auto& item : m_openDocuments) {
        const auto document = item.toMap();
        if (document.value(QStringLiteral("id")).toString() == m_activeDocumentId) {
            return document.value(QStringLiteral("title")).toString();
        }
    }
    return QString{};
}

void ProjectViewModel::refresh_workspace(bool forceActiveNotification) {
    const auto snapshot = panta::ffi::project_service_workspace_snapshot(*m_service);
    QVariantList nextDocuments;
    nextDocuments.reserve(static_cast<qsizetype>(snapshot.documents.size()));
    for (const auto& document : snapshot.documents) {
        QVariantMap diagnostic;
        if (!document.diagnostic_code.empty()) {
            diagnostic = {
                {QStringLiteral("code"), QString::fromUtf8(document.diagnostic_code)},
                {QStringLiteral("category"), QString::fromUtf8(document.diagnostic_category)},
                {QStringLiteral("detail"), QString::fromUtf8(document.diagnostic_detail)}};
        }
        const auto kind = QString::fromUtf8(document.kind);
        nextDocuments.append(QVariantMap{
            {QStringLiteral("id"), QString::fromUtf8(document.id)},
            {QStringLiteral("kind"), kind},
            {QStringLiteral("state"), QString::fromUtf8(document.state)},
            {QStringLiteral("title"),
             kind == QStringLiteral("welcome") ? tr("Welcome") : QString::fromUtf8(document.title)},
            {QStringLiteral("message"), QString::fromUtf8(document.message_key)},
            {QStringLiteral("diagnostic"), diagnostic},
            {QStringLiteral("displayOrdinal"),
             QVariant::fromValue<qulonglong>(document.display_ordinal)},
            {QStringLiteral("displayCount"),
             QVariant::fromValue<qulonglong>(document.display_count)}});
    }

    const bool documentsChangedValue = m_openDocuments != nextDocuments;
    const QString nextActiveId = QString::fromUtf8(snapshot.active_document_id);
    const bool activeChanged = forceActiveNotification || m_activeDocumentId != nextActiveId;
    m_openDocuments = std::move(nextDocuments);
    QString selectedMesh;
    int selectedRepair = 0;
    std::optional<VolumeMeshWork> prepared;
    if (m_preparedPartAsset && m_preparedPartAsset->part == nextActiveId && activeChanged) {
        const auto& selection = *m_preparedPartAsset;
        if (selection.projectRevision == ffi::project_service_persisted_revision(*m_service)) {
            selectedMesh = selection.preview.asset;
            selectedRepair = static_cast<int>(selection.geometryOrdinal.value_or(0));
            prepared.emplace(std::move(*m_preparedPartAsset));
            m_preparedPartAsset.reset();
        }
    }
    if (activeChanged) {
        const bool assetPrepared = prepared.has_value();
        if (!assetPrepared)
            m_vtuResult->clear();
        resetVolumeMeshTool(!assetPrepared);
        m_activeDocumentId = nextActiveId;
        if (!assetPrepared)
            resetAssetCapabilities();
        ++m_meshSelection;
        m_activeMesh.reset();
        resetGeometryRepair(!assetPrepared);
        if (prepared) {
            applyPartAsset(*prepared);
            m_vtuResult->clear();
            resetAssetCapabilities();
            emit geometryRepairChanged();
            emit volumeMeshChanged();
        }
        prepareActiveMesh();
        emit activeDocumentChanged();
        m_vtuResult->notifyFieldsChanged();
        refreshMeshLogGroups();
        emit meshChanged();
        if (prepared && prepared->workspaceSelectionRequest == m_geometrySelectionRequest &&
            m_activeDocumentId == nextActiveId) {
            if (!selectedMesh.isEmpty() && m_volumePreview.asset == selectedMesh)
                emit volumeMeshPreviewReady(nextActiveId, selectedMesh);
            else if (selectedMesh.isEmpty() && selectedRepair > 0 &&
                     m_geometryOrdinal == selectedRepair)
                emit geometrySourceSelected(nextActiveId, selectedRepair);
        }
    }
    if (m_preparedPartAsset) {
        const auto target = std::ranges::find_if(m_openDocuments, [this](const QVariant& item) {
            return item.toMap().value(QStringLiteral("id")).toString() == m_preparedPartAsset->part;
        });
        if (target == m_openDocuments.end() ||
            target->toMap().value(QStringLiteral("state")).toString() !=
                QStringLiteral("loading")) {
            const bool targetActive = m_preparedPartAsset->part == m_activeDocumentId;
            m_preparedPartAsset.reset();
            m_volumeMeshStatus =
                targetActive
                    ? QCoreApplication::translate("MeshTool",
                                                  "Project changed while loading the mesh preview.")
                    : QCoreApplication::translate("MeshTool", "Could not load the selected part.");
            emit volumeMeshChanged();
        }
    }
    if (documentsChangedValue) {
        emit documentsChanged();
    }
    sync_activation_poll();
    resumeVolumeMeshPreview();
    const bool pendingPartReady =
        m_pendingGeometrySelection &&
        std::ranges::any_of(m_openDocuments, [this](const QVariant& item) {
            const auto document = item.toMap();
            return document.value(QStringLiteral("id")).toString() ==
                       m_pendingGeometrySelection->part &&
                   document.value(QStringLiteral("state")).toString() == QStringLiteral("ready");
        });
    if (m_pendingGeometrySelection && m_pendingGeometrySelection->part == m_activeDocumentId &&
        pendingPartReady && !m_geometryRepairWork.valid()) {
        const auto pending = *m_pendingGeometrySelection;
        m_pendingGeometrySelection.reset();
        QTimer::singleShot(0, this, [this, pending] {
            if (pending.request != m_geometrySelectionRequest ||
                pending.part != m_activeDocumentId || pending.epoch != m_geometryRepairEpoch)
                return;
            selectPartGeometry(pending.part, pending.ordinal);
        });
    } else if (m_pendingGeometrySelection &&
               m_pendingGeometrySelection->part != m_activeDocumentId) {
        const bool loading = std::ranges::any_of(m_openDocuments, [this](const QVariant& item) {
            const auto document = item.toMap();
            return document.value(QStringLiteral("id")).toString() ==
                       m_pendingGeometrySelection->part &&
                   document.value(QStringLiteral("state")).toString() == QStringLiteral("loading");
        });
        if (!loading)
            m_pendingGeometrySelection.reset();
    } else if (m_pendingGeometrySelection &&
               m_pendingGeometrySelection->part == m_activeDocumentId && !pendingPartReady) {
        m_pendingGeometrySelection.reset();
    } else if (m_pendingGeometrySelection) {
        m_pendingGeometrySelection->epoch = m_geometryRepairEpoch;
    }
}

void ProjectViewModel::activateDocument(const QString& documentId) {
    ++m_geometrySelectionRequest;
    m_pendingGeometrySelection.reset();
    m_pendingVolumePreview.reset();
    if (m_preparedPartAsset && m_preparedPartAsset->part != documentId)
        cancelPartAssetActivation();
    panta::ffi::project_service_workspace_activate(*m_service, documentId.toStdString());
    refresh_workspace(!m_activeMesh);
}

void ProjectViewModel::closeDocument(const QString& documentId) {
    m_documentLayerSettings.remove(documentId);
    if (m_pendingGeometrySelection && m_pendingGeometrySelection->part == documentId) {
        ++m_geometrySelectionRequest;
        m_pendingGeometrySelection.reset();
    }
    if (m_pendingVolumePreview && m_pendingVolumePreview->part == documentId) {
        m_pendingVolumePreview.reset();
    }
    if (m_preparedPartAsset && m_preparedPartAsset->part == documentId) {
        m_preparedPartAsset.reset();
        m_volumeMeshStatus.clear();
        emit volumeMeshChanged();
    }
    panta::ffi::project_service_workspace_close(*m_service, documentId.toStdString());
    refresh_workspace();
}

void ProjectViewModel::openImportRecord(const QString& recordId) {
    if (m_pendingGeometrySelection && m_pendingGeometrySelection->part != recordId) {
        ++m_geometrySelectionRequest;
        m_pendingGeometrySelection.reset();
    }
    m_pendingVolumePreview.reset();
    if (m_preparedPartAsset && m_preparedPartAsset->part != recordId)
        cancelPartAssetActivation();
    const qsizetype index = m_importedPartIds.indexOf(recordId);
    if (index < 0) {
        return;
    }
    panta::ffi::project_service_workspace_open_import(
        *m_service, recordId.toStdString(), m_importedPartNames.value(index).toStdString());
    refresh_workspace();
}

void ProjectViewModel::cancelPartAssetActivation() {
    if (!m_preparedPartAsset)
        return;
    const auto part = std::move(m_preparedPartAsset->part);
    m_preparedPartAsset.reset();
    ffi::project_service_workspace_cancel_activation(*m_service, part.toStdString());
    m_volumeMeshStatus.clear();
    emit volumeMeshChanged();
}

void ProjectViewModel::moveDocument(int fromIndex, int toIndex) {
    panta::ffi::project_service_workspace_move(*m_service, static_cast<std::uint64_t>(fromIndex),
                                               static_cast<std::uint64_t>(toIndex));
    refresh_workspace();
}

void ProjectViewModel::drain_activations() {
    if (m_preparedPartAsset && m_preparedPartAsset->projectRevision !=
                                   ffi::project_service_persisted_revision(*m_service)) {
        cancelPartAssetActivation();
        m_volumeMeshStatus = QCoreApplication::translate(
            "MeshTool", "Project changed while loading the mesh preview.");
        refresh_workspace();
        emit volumeMeshChanged();
    }
    if (panta::ffi::project_service_drain_workspace_activations(*m_service))
        refresh_workspace();
}

void ProjectViewModel::sync_activation_poll() {
    const bool loading =
        std::any_of(m_openDocuments.cbegin(), m_openDocuments.cend(), [](const QVariant& item) {
            return item.toMap().value(QStringLiteral("state")) == QStringLiteral("loading");
        });
    if (loading && !m_activationPoll.isActive()) {
        m_activationPoll.start();
    } else if (!loading && m_activationPoll.isActive()) {
        m_activationPoll.stop();
    }
}

} // namespace panta::bridge
