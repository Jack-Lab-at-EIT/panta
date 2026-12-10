#include "mesh_points.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include <QCoreApplication>
#include <QFuture>
#include <QFutureWatcher>
#include <QObject>
#include <QPointer>
#include <QPromise>
#include <QString>
#include <QTimer>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <future>
#include <memory>
#include <optional>
#include <rust/cxx.h>
#include <stdexcept>
#include <utility>

namespace panta::bridge {

void ProjectViewModel::prepareActiveMesh() {
    // 最多一个后台显示缓冲在准备；连续选择合并为最新意图，不无限创建线程/快照。
    if (m_meshPreparationPending || m_activeDocumentId.isEmpty())
        return;
    const auto found = std::find_if(
        m_openDocuments.cbegin(), m_openDocuments.cend(), [this](const QVariant& item) {
            const auto document = item.toMap();
            return document.value(QStringLiteral("id")).toString() == m_activeDocumentId &&
                   document.value(QStringLiteral("kind")).toString() == QStringLiteral("import") &&
                   document.value(QStringLiteral("state")).toString() == QStringLiteral("ready");
        });
    if (found == m_openDocuments.cend())
        return;
    using Input = rust::Box<panta::ffi::MeshDisplayInput>;
    struct Prepared {
        std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> mesh;
        panta::ffi::ProjectDiagnostic error;
    };
    using Watcher = QFutureWatcher<void>;
    const auto gate = std::make_shared<std::promise<Input>>();
    const auto ready = std::make_shared<std::future<Input>>(gate->get_future());
    const auto output = std::make_shared<std::promise<Prepared>>();
    const auto finished = std::make_shared<QPromise<void>>();
    auto watcher = std::make_unique<Watcher>();
    finished->start();
    watcher->setFuture(finished->future());
    connect(watcher.get(), &Watcher::finished, watcher.get(), &QObject::deleteLater);
    const auto selection = m_meshSelection;
    const auto generation = m_variableGeneration;
    connect(
        watcher.get(), &Watcher::finished, this,
        [this, future = output->get_future(), selection, generation]() mutable {
            m_meshPreparationPending = false;
            auto prepared = future.get();
            if (selection != m_meshSelection || generation != m_variableGeneration) {
                prepared.mesh.reset();
                prepareActiveMesh();
                return;
            }
            if (!prepared.error.code.empty()) {
                fail(prepared.error);
                return;
            }
            const auto current = panta::ffi::project_service_current(*m_service);
            if (!current.error.code.empty())
                return;
            if (prepared.mesh && prepared.mesh->project_revision != current.value.revision) {
                prepared.mesh.reset();
                prepareActiveMesh();
                return;
            }
            m_activeMesh = std::move(prepared.mesh);
            emit meshChanged();
        },
        Qt::QueuedConnection);
    try {
        startBackgroundWork([ready, output, finished] {
            Prepared prepared{};
            const auto source = ready->get();
            prepared.error = panta::ffi::mesh_display_error(*source);
            if (prepared.error.code.empty()) {
                try {
                    auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
                    mesh->project_revision = panta::ffi::mesh_display_revision(*source);
                    mesh->vertices = mesh_points(panta::ffi::mesh_display_coordinates(*source));
                    const auto normals = panta::ffi::mesh_display_normals(*source);
                    if (!normals.empty()) {
                        if (normals.size() % 3 != 0 || normals.size() / 3 != mesh->vertices.size())
                            throw std::runtime_error("invalid mesh display corner normal buffer");
                        mesh->corner_normals.reserve(normals.size() / 3);
                        for (std::size_t i = 0; i < normals.size(); i += 3)
                            mesh->corner_normals.push_back(
                                {normals[i], normals[i + 1], normals[i + 2]});
                    }
                    prepared.mesh = std::move(mesh);
                } catch (const std::exception& error) {
                    prepared.error = {rust::String("project.mesh_allocation_failed"),
                                      rust::String("resource"), rust::String(error.what())};
                }
            }
            output->set_value(std::move(prepared));
            finished->finish();
        });
    } catch (const std::exception& error) {
        fail(QStringLiteral("project.io"), QStringLiteral("io"), QString::fromUtf8(error.what()));
        return;
    }
    watcher.release()->setParent(this);
    m_meshPreparationPending = true;
    gate->set_value(panta::ffi::project_service_mesh_display_input(
        *m_service, m_activeDocumentId.toStdString()));
}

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
            selectedMesh = selection.asset;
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
        emit meshChanged();
        if (prepared && prepared->workspaceSelectionRequest == m_geometrySelectionRequest &&
            m_activeDocumentId == nextActiveId) {
            if (!selectedMesh.isEmpty() && m_previewedVolumeMesh == selectedMesh)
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
