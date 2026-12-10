// 已发布的零件、网格和结果汇合为一个活动视口场景。
#include "ffi_string_convert.hpp"
#include "fill_controller.hpp"
#include "mesh_points.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include <QCoreApplication>
#include <QFuture>
#include <QFutureWatcher>
#include <QLocale>
#include <QMap>
#include <QObject>
#include <QPromise>
#include <QString>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <cstddef>
#include <exception>
#include <future>
#include <memory>
#include <panta/visualization/mesh_source.hpp>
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
            refreshMeshLogGroups();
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
                    mesh->mesh_edges_available = panta::ffi::mesh_display_has_edges(*source);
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
                    const auto layerCount = panta::ffi::mesh_display_layer_count(*source);
                    mesh->layers.reserve(layerCount);
                    for (std::size_t layer = 0; layer < layerCount; ++layer) {
                        panta::visualization::SurfaceLayer converted;
                        converted.name =
                            from_rust(panta::ffi::mesh_display_layer_name(*source, layer));
                        const auto rangeCount =
                            panta::ffi::mesh_display_layer_range_count(*source, layer);
                        converted.ranges.reserve(rangeCount);
                        for (std::size_t range = 0; range < rangeCount; ++range) {
                            const auto span =
                                panta::ffi::mesh_display_layer_range(*source, layer, range);
                            converted.ranges.push_back({span.begin, span.end});
                        }
                        mesh->layers.push_back(std::move(converted));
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

ProjectViewModel::DisplayScene ProjectViewModel::display_scene() const {
    const auto& model = m_repairSourceMesh && (m_geometryOrdinal != 0 || !m_activeMesh)
                            ? m_repairSourceMesh
                            : m_activeMesh;
    if (m_geometryCandidateShown && m_repairCandidateMesh)
        return {m_repairCandidateMesh, SceneKind::Model};
    if (m_repairCandidate)
        return {model, SceneKind::Model};
    if (fillMatchesDocument() && m_fillController->showingResult())
        return {m_fillController->mesh_snapshot(), SceneKind::FillResult,
                m_fillController->displayedMeshAsset(), m_fillController->displayedMeshRevision(),
                m_fillController->displayedMeshReusesSource()};
    if (const auto imported = m_vtuResult->activeMesh())
        return {imported, SceneKind::ImportedResult};
    if (m_volumePreview)
        return {m_volumePreview.mesh, SceneKind::AnalysisMesh, m_volumePreview.asset,
                m_volumePreview.mesh->project_revision, m_volumePreview.reusesSource};
    return {model, SceneKind::Model};
}

std::shared_ptr<const visualization::SurfaceMeshSnapshot> ProjectViewModel::mesh_snapshot() const {
    return display_scene().mesh;
}

QString ProjectViewModel::result_colormap_id() const {
    const auto scene = display_scene();
    if (scene.kind == SceneKind::FillResult)
        return m_fillController->result_colormap_id();
    if (scene.kind == SceneKind::ImportedResult && scene.mesh->has_scalars())
        return sessionResultColormapId();
    return {};
}

QVariantMap ProjectViewModel::viewportResultScale() const {
    const auto scene = display_scene();
    if (scene.kind == SceneKind::FillResult)
        return m_fillController->resultScale();
    if (scene.kind == SceneKind::ImportedResult)
        return m_vtuResult->scale();
    return {};
}

FillController* ProjectViewModel::fillController() const { return m_fillController; }

void ProjectViewModel::setFillController(FillController* controller) {
    if (m_fillController == controller)
        return;
    if (m_fillController)
        disconnect(m_fillController, nullptr, this, nullptr);
    m_fillController = controller;
    if (controller) {
        connect(controller, &FillController::meshChanged, this, &ProjectViewModel::meshChanged);
        connect(controller, &FillController::changed, this,
                &ProjectViewModel::refreshViewportResult);
        connect(controller, &FillController::logsChanged, this,
                &ProjectViewModel::refreshMeshLogGroups);
        connect(controller, &QObject::destroyed, this, [this] {
            refreshMeshLogGroups();
            emit fillControllerChanged();
            emit meshChanged();
        });
    }
    refreshMeshLogGroups();
    emit fillControllerChanged();
    emit meshChanged();
}

bool ProjectViewModel::fillMatchesDocument() const {
    return m_fillController && m_fillController->matchesDocument(m_currentPath, m_activeDocumentId);
}

bool ProjectViewModel::fillControlsPlayback() const {
    return display_scene().kind == SceneKind::FillResult;
}

void ProjectViewModel::refreshViewportResult() {
    const auto scene = display_scene();
    const auto resultMesh =
        scene.kind == SceneKind::FillResult || scene.kind == SceneKind::ImportedResult ? scene.mesh
                                                                                       : nullptr;
    ViewportResultInputs current{scene.kind,        resultFrameCount(),   resultFrame(),
                                 resultFrameTime(), result_colormap_id(), resultMesh};
    const auto& previous = m_viewportResultInputs;
    if (current.kind == previous.kind && current.frameCount == previous.frameCount &&
        current.frame == previous.frame && current.time == previous.time &&
        current.colormap == previous.colormap && resultMesh == previous.mesh.lock())
        return;
    m_viewportResultInputs = std::move(current);
    emit viewportResultChanged();
}

int ProjectViewModel::resultFrameCount() const {
    if (fillControlsPlayback())
        return m_fillController->frameCount();
    if (display_scene().kind != SceneKind::ImportedResult || !m_vtuResult->hasRequestedField())
        return 0;
    return std::max(1, static_cast<int>(m_vtuResult->times().size()));
}

int ProjectViewModel::resultFrame() const {
    if (fillControlsPlayback())
        return m_fillController->displayedFrame();
    return m_vtuResult->frame();
}

QString ProjectViewModel::resultFrameTime() const {
    if (fillControlsPlayback())
        return m_fillController->displayedFrameTime();
    if (display_scene().kind != SceneKind::ImportedResult || !m_vtuResult->hasRequestedField())
        return {};
    const auto times = m_vtuResult->times();
    return times.isEmpty()
               ? QString{}
               : QCoreApplication::translate("FillWorkflow", "%1 s")
                     .arg(QLocale().toString(times.value(m_vtuResult->frame()).toDouble(), 'g',
                                             QLocale::FloatingPointShortest));
}

void ProjectViewModel::seekResult(int frame) {
    if (fillControlsPlayback())
        m_fillController->seek(frame);
    else if (resultFrameCount() > 1)
        m_vtuResult->selectFrame(frame);
}

void ProjectViewModel::playResult() {
    if (fillControlsPlayback())
        m_fillController->play();
    else if (resultFrameCount() > 1 && !m_vtuResult->playing())
        m_vtuResult->togglePlayback();
}

void ProjectViewModel::pauseResult() {
    if (fillControlsPlayback())
        m_fillController->pause();
    else if (m_vtuResult->playing())
        m_vtuResult->togglePlayback();
}

void ProjectViewModel::invalidatePartDisplaySelection() {
    ++m_meshSelection;
    ++m_geometrySelectionRequest;
    if (m_geometrySelectionPending || m_geometryPreviewPending)
        ++m_geometryRepairEpoch;
    m_pendingVolumePreview.reset();
    m_pendingGeometrySelection.reset();
    if (m_preparedPartAsset)
        cancelPartAssetActivation();
}

void ProjectViewModel::selectImportedResult(int field) {
    const bool fillActive = fillMatchesDocument();
    if (m_repairCandidate || m_geometryRepairSaving || (field < 0 && volumeMeshBusy()) ||
        (fillActive && (m_fillController->gateEditing() || m_fillController->gateSaving())) ||
        field >= m_vtuResult->fields().size())
        return;
    invalidatePartDisplaySelection();
    if (fillActive)
        m_fillController->showGeometry();
    if (field < 0) {
        m_vtuResult->clear();
        if (m_geometryOrdinal > 0)
            selectPartGeometry(m_activeDocumentId, 0);
        else
            showSourceGeometry();
    } else {
        m_vtuResult->show(field);
        refreshViewportResult();
    }
}

bool ProjectViewModel::selectFillResult(const QString& runId, const QString& field) {
    if (m_repairCandidate || m_geometryRepairSaving || !fillMatchesDocument() ||
        !m_fillController->selectResult(runId, field))
        return false;
    invalidatePartDisplaySelection();
    m_vtuResult->clear();
    return true;
}

QString ProjectViewModel::meshVersionKey(const QString& asset, quint64 revision) {
    return asset + u':' + QString::number(revision);
}

QString ProjectViewModel::DisplayScene::analysisMeshKey() const {
    if (meshAsset.isEmpty() || meshReusesSource)
        return {};
    return meshVersionKey(meshAsset, meshRevision);
}

QString ProjectViewModel::viewportLogMeshKey() const { return display_scene().analysisMeshKey(); }

QString ProjectViewModel::viewportAssetKey() const { return viewportAssetKey(display_scene()); }

QString ProjectViewModel::viewportAssetKey(const DisplayScene& scene) const {
    if (!scene.mesh)
        return {};
    if (scene.kind == SceneKind::Model) {
        if (m_geometryOrdinal > 0)
            return QStringLiteral("repair:") + QString::number(m_geometryOrdinal);
        return scene.mesh->mesh_edges_available ? QStringLiteral("source-mesh")
                                                : QStringLiteral("model");
    }
    const auto mesh = scene.analysisMeshKey();
    return mesh.isEmpty() ? QStringLiteral("source-mesh") : QStringLiteral("mesh:") + mesh;
}

void ProjectViewModel::refreshMeshLogGroups() {
    QVariantList groups;
    if (m_importedPartIds.contains(m_activeDocumentId)) {
        using MeshKey = std::pair<QString, quint64>;
        QMap<MeshKey, QVariantList> jobsByMesh;
        QVariantList importedRuns;
        if (fillMatchesDocument()) {
            for (const auto& row : m_fillController->meshLogRuns()) {
                const auto run = row.toMap();
                if (run.value(QStringLiteral("meshReusesSource")).toBool()) {
                    importedRuns.push_back(row);
                    continue;
                }
                jobsByMesh[{run.value(QStringLiteral("meshAsset")).toString(),
                            run.value(QStringLiteral("meshRevision")).toULongLong()}]
                    .push_back(row);
            }
        }
        const auto group = [](const QString& key, const QString& name, bool imported,
                              const QVariantList& runs) {
            return QVariantMap{{QStringLiteral("asset"), key},
                               {QStringLiteral("name"), name},
                               {QStringLiteral("imported"), imported},
                               {QStringLiteral("runs"), runs}};
        };
        for (const auto& entry : volumeMeshRows()) {
            const auto mesh = entry.toMap();
            const auto asset = mesh.value(QStringLiteral("asset")).toString();
            const auto revision = mesh.value(QStringLiteral("revision")).toULongLong();
            const auto jobs = jobsByMesh.take({asset, revision});
            if (mesh.value(QStringLiteral("reusesSource")).toBool()) {
                importedRuns.append(jobs);
                continue;
            }
            const auto name =
                mesh.value(QStringLiteral("name"),
                           QCoreApplication::translate("FillHistory", "Mesh revision %1")
                               .arg(revision))
                    .toString();
            groups.push_back(
                group(mesh.value(QStringLiteral("meshKey")).toString(), name, false, jobs));
        }
        const bool imported = m_activeMesh && m_activeMesh->mesh_edges_available;
        if (imported || !importedRuns.isEmpty()) {
            groups.prepend(group({}, QCoreApplication::translate("MeshWorkspace", "Imported mesh"),
                                 true, importedRuns));
        }
        for (auto job = jobsByMesh.cbegin(); job != jobsByMesh.cend(); ++job) {
            const auto& [asset, revision] = job.key();
            const auto name =
                revision > 0
                    ? QCoreApplication::translate("FillHistory", "Mesh revision %1").arg(revision)
                    : QCoreApplication::translate("FillHistory", "Unknown mesh");
            groups.push_back(group(meshVersionKey(asset, revision), name, false, job.value()));
        }
    }
    if (m_meshLogGroups != groups) {
        m_meshLogGroups = std::move(groups);
        emit meshLogGroupsChanged();
    }
}

} // namespace panta::bridge
