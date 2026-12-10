/// Mesh Tool 的后台生成、工程发布和视口快照投影。
#include "mesh_points.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include "vtu_result_controller.hpp"
#include <QCoreApplication>
#include <QMap>
#include <QScopedValueRollback>
#include <QString>
#include <QVariant>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qglobal.h>
#include <QtCore/qtmetamacros.h>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <exception>
#include <future>
#include <memory>
#include <optional>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>
#include <stdexcept>
#include <stop_token>
#include <utility>

namespace panta::bridge {
namespace {

QString mesh_text(const char* message) { return QCoreApplication::translate("MeshTool", message); }

QString with_preserved_surface_notice(QString message) {
    if (!message.isEmpty())
        message += u'\n';
    message += mesh_text("Original surface mesh was preserved. Target edge length applies only to "
                         "newly generated cells.");
    return message;
}

QVariantMap asset_capabilities_map(const ffi::PartAssetCapabilities& part) {
    if (part.part.empty()) {
        return {};
    }
    QVariantList meshes;
    meshes.reserve(static_cast<qsizetype>(part.meshes.size()));
    for (const auto& mesh : part.meshes) {
        meshes.append(QVariantMap{{QStringLiteral("asset"), QString::fromUtf8(mesh.asset)},
                                  {QStringLiteral("revision"), QString::number(mesh.revision)},
                                  {QStringLiteral("originalImport"), mesh.original_import},
                                  {QStringLiteral("generated"), mesh.generated},
                                  {QStringLiteral("bound"), mesh.bound},
                                  {QStringLiteral("available"), mesh.available}});
    }
    QVariantList fields;
    fields.reserve(static_cast<qsizetype>(part.result_fields.size()));
    for (const auto& field : part.result_fields) {
        QVariantMap row{{QStringLiteral("asset"), QString::fromUtf8(field.asset)},
                        {QStringLiteral("revision"), QString::number(field.revision)},
                        {QStringLiteral("frame"), QVariant::fromValue<qulonglong>(field.frame)},
                        {QStringLiteral("name"), QString::fromUtf8(field.field.name)},
                        {QStringLiteral("units"), QString::fromUtf8(field.field.units)},
                        {QStringLiteral("pointData"), field.field.point_data}};
        if (field.has_time) {
            row.insert(QStringLiteral("timeSeconds"), field.time_s);
        }
        fields.append(std::move(row));
    }
    QVariantList jobs;
    jobs.reserve(static_cast<qsizetype>(part.fill_jobs.size()));
    for (const auto& job : part.fill_jobs) {
        jobs.append(QVariantMap{{QStringLiteral("asset"), QString::fromUtf8(job.asset)},
                                {QStringLiteral("revision"), QString::number(job.revision)},
                                {QStringLiteral("directory"), QString::fromUtf8(job.directory)},
                                {QStringLiteral("meshAvailable"), job.mesh_available}});
    }
    QVariantMap view{
        {QStringLiteral("part"), QString::fromUtf8(part.part)},
        {QStringLiteral("sourceAsset"), QString::fromUtf8(part.source_asset)},
        {QStringLiteral("sourceRevision"), QString::number(part.source_revision)},
        {QStringLiteral("sourceGeometry"), QString::fromUtf8(part.source_geometry)},
        {QStringLiteral("sourceTopology"), QString::fromUtf8(part.source_topology)},
        {QStringLiteral("analysisMeshType"), QString::fromUtf8(part.analysis_mesh_type)},
        {QStringLiteral("canSelectSolid3d"), part.can_select_solid_3d},
        {QStringLiteral("canGenerateVolumeMesh"), part.can_generate_volume_mesh},
        {QStringLiteral("canReuseOriginalTet"), part.can_reuse_original_tet},
        {QStringLiteral("analysisMeshes"), meshes},
        {QStringLiteral("resultFields"), fields},
        {QStringLiteral("fillJobs"), jobs}};
    if (part.has_source_region_count) {
        view.insert(QStringLiteral("sourceRegionCount"), part.source_region_count);
    }
    return view;
}

} // namespace

ProjectViewModel::~ProjectViewModel() {
    m_vtuResult->cancelPending();
    m_assetCapabilitiesStop.request_stop();
    if (m_volumeGeneration) {
        ffi::volume_mesh_cancel(*m_volumeGeneration->cancellation);
    }
}

bool ProjectViewModel::hasActiveSolidPart() const {
    return !m_activeDocumentId.isEmpty() &&
           m_planSettings.value(QStringLiteral("importId")).toString() == m_activeDocumentId &&
           m_planSettings.value(QStringLiteral("meshType")).toString() ==
               QStringLiteral("solid-3d");
}

void ProjectViewModel::generateVolumeMesh(double sizeMm) {
    const auto ordinal = static_cast<std::uint32_t>(m_geometryOrdinal);
    const bool compatible = ordinal == 0 ? hasActiveSolidPart() : bool(m_repairSourceMesh);
    const auto unavailable = [this] {
        return volumeMeshBusy() || m_geometryPreviewPending || m_geometrySelectionPending ||
               m_geometryRepairSaving || m_repairCandidate;
    };
    if (!compatible || m_volumeGenerationTransition || unavailable()) {
        return;
    }
    // 直接连接的信号处理器可能切换来源或重新提交划分。
    const QScopedValueRollback transition(m_volumeGenerationTransition, true);
    const auto part = m_activeDocumentId;
    const auto selection = m_meshSelection;
    const auto geometryEpoch = m_geometryRepairEpoch;
    const auto currentSource = [this, selection, geometryEpoch, &unavailable] {
        return m_meshSelection == selection && m_geometryRepairEpoch == geometryEpoch &&
               !unavailable() && !m_pendingVolumePreview;
    };
    m_pendingVolumePreview.reset();
    clearError();
    if (!currentSource())
        return;
    if (!std::isfinite(sizeMm) || sizeMm <= 0.0) {
        m_volumeMeshStatus = mesh_text("Enter a positive global edge length.");
        emit volumeMeshChanged();
        return;
    }
    cancelMatchingVolumeMesh();
    if (!currentSource())
        return;
    using Request = rust::Box<ffi::VolumeMeshRequest>;
    auto input = std::make_shared<std::optional<Request>>();
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    try {
        const auto& admitted = input->emplace(
            ffi::volume_mesh_begin_from_geometry(*m_service, part.toStdString(), ordinal, sizeMm));
        m_volumeGeneration.emplace(VolumeMeshGeneration{ffi::volume_mesh_cancellation(*admitted),
                                                        currentPath(), part, ordinal, sizeMm});
        startBackgroundWork([input, result] {
            VolumeMeshWork work;
            work.preflight.emplace(ffi::volume_mesh_check_existing(std::move(**input)));
            result->set_value(std::move(work));
        });
        m_volumeWork = result->get_future();
        m_volumeDiscard = false;
        m_volumeSelection = selection;
        m_volumeMeshStatus = mesh_text("Checking for an existing mesh…");
        m_volumePoll.start();
    } catch (const std::exception& error) {
        if (*input) {
            auto completion = ffi::volume_mesh_abort(std::move(**input), error.what());
            static_cast<void>(
                ffi::project_service_finish_operation(*m_service, std::move(completion)));
        }
        m_volumeGeneration.reset();
        m_volumeMeshStatus = mesh_text(error.what());
    }
    emit volumeMeshChanged();
}

std::optional<rust::Box<ffi::ProjectOperationCompletion>>
ProjectViewModel::startVolumeMeshGeneration(rust::Box<ffi::VolumeMeshPreflight> preflight,
                                            VolumeMeshGeneration& generation,
                                            const QString& warning) {
    const auto input = std::make_shared<rust::Box<ffi::VolumeMeshPreflight>>(std::move(preflight));
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    try {
        startBackgroundWork([input, result] {
            VolumeMeshWork output;
            output.completion.emplace(ffi::volume_mesh_run(std::move(*input)));
            result->set_value(std::move(output));
        });
        m_volumeWork = result->get_future();
    } catch (const std::exception& error) {
        return ffi::volume_mesh_abort_preflight(std::move(*input), error.what());
    }
    generation.started = true;
    if (m_meshSelection == m_volumeSelection && !m_volumeDiscard) {
        m_volumeMeshStatus = mesh_text("Generating volume mesh…");
        if (!warning.isEmpty()) {
            m_volumeMeshStatus +=
                u'\n' + mesh_text("Existing mesh could not be reused: %1").arg(warning);
        }
    }
    emit volumeMeshGenerationStarted(generation.project, generation.part, generation.sizeMm);
    emit volumeMeshChanged();
    return std::nullopt;
}

void ProjectViewModel::toggleVolumeMeshPreview() {
    if (m_activeDocumentId.isEmpty() ||
        m_planSettings.value(QStringLiteral("importId")).toString() != m_activeDocumentId ||
        volumeMeshBusy() || m_geometryPreviewPending || m_geometrySelectionPending ||
        m_geometryRepairSaving || m_repairCandidate) {
        return;
    }
    m_pendingVolumePreview.reset();
    if (m_volumePreview) {
        showSourceGeometry();
        return;
    }
    clearError();
    const auto mesh = selectedGeometryVolumeMesh();
    if (!mesh.isEmpty())
        loadVolumeMeshPreview(mesh);
}

void ProjectViewModel::previewVolumeMesh(const QString& part, const QString& asset) {
    if (volumeMeshBusy() || m_repairCandidate || !m_importedPartIds.contains(part) ||
        asset.isEmpty()) {
        return;
    }
    ++m_geometrySelectionRequest;
    m_pendingGeometrySelection.reset();
    m_pendingVolumePreview.reset();
    if (m_activeDocumentId != part) {
        if (m_geometrySelectionPending || m_geometryPreviewPending)
            ++m_geometryRepairEpoch;
        clearError();
        loadPartAsset(part, ffi::volume_mesh_geometry_ordinal(*m_service, asset.toStdString()),
                      asset);
        return;
    }
    m_pendingVolumePreview = PendingVolumePreview{part, asset};
    resumeVolumeMeshPreview();
}

void ProjectViewModel::resumeVolumeMeshPreview() {
    if (!m_pendingVolumePreview || m_volumeWork.valid() || m_geometryRepairWork.valid()) {
        return;
    }
    const auto target = std::move(*m_pendingVolumePreview);
    m_pendingVolumePreview.reset();
    if (m_activeDocumentId == target.part) {
        clearError();
        loadVolumeMeshPreview(target.asset);
    }
}

void ProjectViewModel::showSourceGeometry() {
    m_pendingVolumePreview.reset();
    if (!volumeWriting()) {
        resetVolumeMeshTool();
        emit meshChanged();
    }
}

void ProjectViewModel::loadVolumeMeshPreview(const QString& asset) {
    const auto targetOrdinal = ffi::volume_mesh_geometry_ordinal(*m_service, asset.toStdString());
    loadPartAsset(m_activeDocumentId, targetOrdinal, asset);
}

void ProjectViewModel::loadPartAsset(const QString& part, std::uint32_t targetOrdinal,
                                     const QString& meshAsset, VolumeMeshMatchHandle matched) {
    std::shared_ptr<rust::Box<ffi::GeometryRepairSource>> geometrySource;
    if (part != m_activeDocumentId ||
        targetOrdinal != static_cast<std::uint32_t>(m_geometryOrdinal)) {
        try {
            geometrySource = std::make_shared<rust::Box<ffi::GeometryRepairSource>>(
                ffi::geometry_repair_begin(*m_service, part.toStdString(), targetOrdinal));
        } catch (const std::exception& error) {
            m_volumeMeshStatus = mesh_text(error.what());
            emit volumeMeshChanged();
            return;
        }
    }
    const auto expectedRevision = ffi::project_service_persisted_revision(*m_service);
    const auto request =
        part == m_activeDocumentId ? std::nullopt : std::optional{m_geometrySelectionRequest};
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    try {
        startBackgroundWork([project = m_currentPath, part, asset = meshAsset, result,
                             targetOrdinal, geometrySource, expectedRevision, request,
                             matched = std::move(matched)] {
            VolumeMeshWork work;
            work.part = part;
            work.workspaceSelectionRequest = request;
            work.matched = matched;
            try {
                std::shared_ptr<visualization::SurfaceMeshSnapshot> preview;
                if (!asset.isEmpty()) {
                    const auto matchInfo = matched ? ffi::volume_mesh_match_info(**matched)
                                                   : ffi::VolumeMeshMatchInfo{};
                    const auto previewRevision =
                        matched ? matchInfo.project_revision : expectedRevision;
                    const auto source = ffi::volume_mesh_preview(
                        project.toStdString(), part.toStdString(), asset.toStdString());
                    if (ffi::volume_preview_project_revision(*source) != previewRevision ||
                        ffi::volume_preview_geometry_ordinal(*source) != targetOrdinal ||
                        (matched && ffi::volume_preview_revision(*source) != matchInfo.revision))
                        throw std::runtime_error("Project changed while loading the mesh preview.");
                    preview = std::make_shared<visualization::SurfaceMeshSnapshot>();
                    preview->project_revision = ffi::volume_preview_revision(*source);
                    preview->geometry =
                        indexed_mesh_geometry(ffi::volume_preview_coordinates(*source),
                                              ffi::volume_preview_triangles(*source));
                    preview->draw_edges = true;
                    preview->mesh_edges_available = true;
                    const auto id = ffi::volume_preview_asset(*source);
                    work.preview.asset =
                        QString::fromUtf8(id.data(), static_cast<qsizetype>(id.size()));
                    work.preview.reusesSource = ffi::volume_preview_reuses_source(*source);
                }
                if (geometrySource) {
                    auto geometry =
                        inspectGeometrySource(**geometrySource, static_cast<int>(targetOrdinal));
                    if (geometry.diagnosis.isEmpty())
                        throw std::runtime_error(geometry.report.toStdString());
                    const auto name = ffi::geometry_repair_name(**geometrySource);
                    const auto format = ffi::geometry_repair_format(**geometrySource);
                    work.geometrySourceName =
                        QString::fromUtf8(name.data(), static_cast<qsizetype>(name.size()));
                    work.geometryFormat =
                        QString::fromUtf8(format.data(), static_cast<qsizetype>(format.size()));
                    work.geometry = std::move(geometry.mesh);
                    work.geometryOrdinal = targetOrdinal;
                    work.geometryDiagnosis = std::move(geometry.diagnosis);
                    work.geometryReport = std::move(geometry.report);
                    work.geometryCanRepair = geometry.canRepair;
                }
                work.projectRevision = expectedRevision;
                work.preview.mesh = std::move(preview);
            } catch (const std::exception& error) {
                work.error = mesh_text(error.what());
            }
            result->set_value(std::move(work));
        });
        m_volumeWork = result->get_future();
        m_volumeDiscard = false;
        m_volumeSelection = m_meshSelection;
        m_volumeMeshStatus = meshAsset.isEmpty() ? QCoreApplication::translate("MeshGeometryRepair",
                                                                               "Checking geometry…")
                                                 : mesh_text("Loading mesh preview…");
        m_volumePoll.start();
    } catch (const std::exception& error) {
        m_volumeMeshStatus = mesh_text(error.what());
    }
    emit volumeMeshChanged();
}

void ProjectViewModel::applyPartAsset(VolumeMeshWork& work) {
    if (work.geometryOrdinal) {
        const auto ordinal = static_cast<int>(*work.geometryOrdinal);
        if (ordinal != m_geometryOrdinal)
            m_matchingVolume.reset();
        m_geometryOrdinal = ordinal;
        m_repairSourceMesh = std::move(work.geometry);
        m_geometrySources = m_geometryRepairCatalog.value(m_activeDocumentId).toList();
        m_geometrySourceName = std::move(work.geometrySourceName);
        m_geometryFormat = std::move(work.geometryFormat);
        m_geometryDiagnosis = std::move(work.geometryDiagnosis);
        m_geometryInspectionReport = std::move(work.geometryReport);
        m_geometryRepairReport.clear();
        m_geometryCanRepair = work.geometryCanRepair;
    }
    m_volumeMeshStatus = work.preview ? mesh_text("Volume mesh preview") : QString{};
    if (work.preview &&
        ffi::volume_mesh_preserves_surface(*m_service, work.preview.asset.toStdString())) {
        m_volumeMeshStatus = with_preserved_surface_notice(std::move(m_volumeMeshStatus));
    }
    m_volumePreview = std::move(work.preview);
}

void ProjectViewModel::bindPreviewedVolumeMesh() {
    if (!hasActiveSolidPart() || volumeMeshBusy() || !m_volumePreview) {
        return;
    }
    m_pendingVolumePreview.reset();
    clearError();
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    try {
        startBackgroundWork([project = m_currentPath, part = m_activeDocumentId,
                             asset = m_volumePreview.asset, result] {
            VolumeMeshWork work;
            work.part = part;
            try {
                ffi::volume_mesh_bind(project.toStdString(), part.toStdString(),
                                      asset.toStdString());
            } catch (const std::exception& error) {
                work.error = mesh_text(error.what());
            }
            result->set_value(std::move(work));
        });
        m_volumeWork = result->get_future();
        m_volumeBinding = true;
        m_volumeDiscard = false;
        m_volumeSelection = m_meshSelection;
        m_volumeMeshStatus = mesh_text("Assigning analysis mesh…");
        m_volumePoll.start();
    } catch (const std::exception& error) {
        m_volumeMeshStatus = mesh_text(error.what());
    }
    emit volumeMeshChanged();
}

QVariantList ProjectViewModel::volumeMeshRows() const {
    return m_volumeCatalog.versions.value(m_activeDocumentId).toList();
}

QString ProjectViewModel::volumeMeshCatalogError() const {
    return m_volumeCatalog.error.isEmpty() ? m_volumeCatalog.partErrors.value(m_activeDocumentId)
                                           : m_volumeCatalog.error;
}

void ProjectViewModel::refreshVolumeMeshCatalog() {
    ++m_volumeCatalogRequest;
    const bool pathChanged = m_volumeCatalogPath != m_currentPath;
    m_volumeCatalogPath = m_currentPath;
    if (pathChanged) {
        m_volumeCatalog = {};
        emit volumeMeshCatalogChanged();
    }
    if (!m_volumeCatalogRead.valid() && !m_volumeCatalogPath.isEmpty()) {
        startVolumeMeshCatalogRead();
    }
    refreshRequestedAssetCapabilities();
}

void ProjectViewModel::startVolumeMeshCatalogRead() {
    auto result = std::make_shared<std::promise<VolumeMeshCatalog>>();
    m_volumeCatalogStarted = m_volumeCatalogRequest;
    const auto revision = ffi::project_service_persisted_revision(*m_service);
    try {
        startVolumeMeshCatalogWork([path = m_volumeCatalogPath, revision, result] {
            VolumeMeshCatalog catalog;
            catalog.projectRevision = revision;
            try {
                const auto parts = ffi::project_volume_mesh_catalog(path.toStdString(), revision);
                for (const auto& part : parts) {
                    const auto id = QString::fromUtf8(part.part);
                    if (!part.diagnostic.empty()) {
                        catalog.partErrors.insert(id, QString::fromUtf8(part.diagnostic));
                    }
                    QVariantList versions;
                    for (const auto& mesh : part.versions) {
                        const auto asset = QString::fromUtf8(mesh.asset);
                        QVariantMap fields{
                            {QStringLiteral("asset"), asset},
                            {QStringLiteral("revision"), QString::number(mesh.revision)},
                            {QStringLiteral("meshKey"),
                             mesh.reuses_source ? QString{} : meshVersionKey(asset, mesh.revision)},
                            {QStringLiteral("analysis"), mesh.analysis},
                            {QStringLiteral("reusesSource"), mesh.reuses_source},
                            {QStringLiteral("available"), mesh.available},
                        };
                        if (mesh.has_tetrahedra) {
                            fields.insert(QStringLiteral("tetrahedra"),
                                          QVariant::fromValue<qulonglong>(mesh.tetrahedra));
                        }
                        fields.insert(QStringLiteral("geometryOrdinal"), mesh.geometry_ordinal);
                        if (mesh.size_mm > 0.0)
                            fields.insert(QStringLiteral("sizeMm"), mesh.size_mm);
                        versions.push_back(std::move(fields));
                    }
                    catalog.versions.insert(id, versions);
                }
            } catch (const std::exception& error) {
                catalog.error = QString::fromUtf8(error.what());
            }
            result->set_value(std::move(catalog));
        });
        m_volumeCatalogRead = result->get_future();
        m_volumePoll.start();
    } catch (const std::exception& error) {
        m_volumeCatalog = {};
        m_volumeCatalog.error = QString::fromUtf8(error.what());
        emit volumeMeshCatalogChanged();
    }
}

void ProjectViewModel::pollVolumeMeshCatalog() {
    if (!m_volumeCatalogRead.valid() ||
        m_volumeCatalogRead.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto catalog = m_volumeCatalogRead.get();
    if (catalog.projectRevision != ffi::project_service_persisted_revision(*m_service)) {
        refreshVolumeMeshCatalog();
        return;
    }
    if (m_volumeCatalogStarted == m_volumeCatalogRequest) {
        m_volumeCatalog = std::move(catalog);
        retranslateGeometryLabels();
    } else if (!m_volumeCatalogPath.isEmpty()) {
        startVolumeMeshCatalogRead();
    }
}

void ProjectViewModel::requestAssetCapabilities() {
    if (!m_assetCapabilitiesRequested && !m_currentPath.isEmpty() &&
        m_importedPartIds.contains(m_activeDocumentId)) {
        m_assetCapabilitiesRequested = true;
        refreshRequestedAssetCapabilities();
    }
}

void ProjectViewModel::clearAssetCapabilities() {
    m_assetCapabilitiesStop.request_stop();
    if (!m_assetCapabilities.data.isEmpty() || !m_assetCapabilities.error.isEmpty()) {
        m_assetCapabilities = {};
        emit assetCapabilitiesChanged();
    }
}

void ProjectViewModel::resetAssetCapabilities() {
    m_assetCapabilitiesRequested = false;
    clearAssetCapabilities();
}

void ProjectViewModel::refreshRequestedAssetCapabilities() {
    if (!m_assetCapabilitiesRequested) {
        return;
    }
    clearAssetCapabilities();
    if (m_assetCapabilitiesRequested && !m_assetCapabilitiesRead.valid()) {
        startAssetCapabilitiesRead();
    }
}

void ProjectViewModel::startAssetCapabilitiesRead() {
    auto result = std::make_shared<std::promise<AssetCapabilitiesRead>>();
    m_assetCapabilitiesStop = std::stop_source{};
    m_assetCapabilitiesRevision = ffi::project_service_persisted_revision(*m_service);
    try {
        startAssetCapabilitiesWork([path = m_currentPath, part = m_activeDocumentId,
                                    revision = m_assetCapabilitiesRevision,
                                    stop = m_assetCapabilitiesStop.get_token(), result] {
            AssetCapabilitiesRead output;
            try {
                if (!stop.stop_requested()) {
                    const auto snapshot = ffi::project_part_asset_capabilities(
                        path.toStdString(), revision, part.toStdString());
                    if (!stop.stop_requested()) {
                        output.data = asset_capabilities_map(snapshot);
                    }
                }
            } catch (const std::exception& error) {
                output.error = QString::fromUtf8(error.what());
            }
            result->set_value(std::move(output));
        });
        m_assetCapabilitiesRead = result->get_future();
        m_volumePoll.start();
    } catch (const std::exception& error) {
        m_assetCapabilities.error = QString::fromUtf8(error.what());
        emit assetCapabilitiesChanged();
    }
}

void ProjectViewModel::pollAssetCapabilities() {
    if (!m_assetCapabilitiesRead.valid() ||
        m_assetCapabilitiesRead.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto output = m_assetCapabilitiesRead.get();
    if (!m_assetCapabilitiesRequested) {
        return;
    }
    if (m_assetCapabilitiesStop.stop_requested() ||
        m_assetCapabilitiesRevision != ffi::project_service_persisted_revision(*m_service)) {
        startAssetCapabilitiesRead();
        return;
    }
    m_assetCapabilities = std::move(output);
    emit assetCapabilitiesChanged();
}

void ProjectViewModel::pollVolumeMesh() {
    if (m_volumeGenerationTransition)
        return;
    pollVolumeMeshCatalog();
    pollAssetCapabilities();
    if (!m_volumeWork.valid() && !m_volumeCatalogRead.valid() && !m_assetCapabilitiesRead.valid()) {
        m_volumePoll.stop();
    }
    if (!m_volumeWork.valid() ||
        m_volumeWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    // 完成通知送达后，下一次划分才能占用当前的日志记录。
    const QScopedValueRollback transition(m_volumeGenerationTransition, true);
    auto work = m_volumeWork.get();
    if (work.preflight && m_volumeGeneration) {
        auto preflight = std::move(*work.preflight);
        const auto info = ffi::volume_mesh_preflight_info(*preflight);
        if (info.needs_generation) {
            work.completion = startVolumeMeshGeneration(std::move(preflight), *m_volumeGeneration,
                                                        QString::fromUtf8(info.warning));
            if (!work.completion)
                return;
        } else {
            // 已匹配、失败或已取消的请求只消费完成值。
            work.completion.emplace(ffi::volume_mesh_run(std::move(preflight)));
        }
    }
    const auto generation = std::exchange(m_volumeGeneration, std::nullopt);
    const auto generationPart = generation ? generation->part : QString{};
    const bool binding = std::exchange(m_volumeBinding, false);
    const auto selection = m_volumeSelection;
    const auto current = [this, selection, generationPart] {
        return m_meshSelection == selection && !m_volumeDiscard && !m_volumeWork.valid() &&
               (generationPart.isEmpty() || m_activeDocumentId == generationPart);
    };
    if (m_volumeDiscard && m_meshSelection == m_volumeSelection) {
        m_volumeMeshStatus.clear();
    }
    if (work.workspaceSelectionRequest &&
        *work.workspaceSelectionRequest != m_geometrySelectionRequest) {
        if (current())
            m_volumeMeshStatus.clear();
        emit volumeMeshChanged();
        return;
    }
    if (current() && (work.preview || work.geometryOrdinal) &&
        work.projectRevision != ffi::project_service_persisted_revision(*m_service)) {
        m_volumeMeshStatus = mesh_text("Project changed while loading the mesh preview.");
        emit volumeMeshChanged();
        resumeVolumeMeshPreview();
        return;
    }
    if (work.completion && generation) {
        const auto generated = ffi::volume_mesh_published_asset(**work.completion);
        auto matched = ffi::volume_mesh_completed_match(**work.completion);
        const auto matchInfo = ffi::volume_mesh_match_info(*matched);
        auto snapshot =
            ffi::project_service_finish_operation(*m_service, std::move(*work.completion));
        const auto withWarning = [&matchInfo](QString message) {
            if (!matchInfo.warning.empty()) {
                if (!message.isEmpty())
                    message += u'\n';
                message += mesh_text("Existing mesh could not be reused: %1")
                               .arg(QString::fromUtf8(matchInfo.warning));
            }
            return message;
        };
        if (snapshot.error.code.empty() && !matchInfo.asset.empty()) {
            if (generation->started) {
                emit volumeMeshGenerationFinished(
                    withWarning(mesh_text("An equivalent mesh was published by another request.")),
                    {}, 0);
            }
            if (current()) {
                m_matchingVolume =
                    std::make_shared<rust::Box<ffi::VolumeMeshMatch>>(std::move(matched));
                m_volumeMeshStatus = withWarning(
                    matchInfo.preserves_surface
                        ? with_preserved_surface_notice(mesh_text("Volume mesh preview"))
                        : QString{});
                emit geometryRepairChanged();
            }
        } else if (snapshot.error.code.empty()) {
            const bool preservesSurface =
                !generated.empty() && ffi::volume_mesh_preserves_surface(*m_service, generated);
            applySnapshot(snapshot.value);
            refreshPlanSettings();
            auto message = generation->ordinal == 0
                               ? mesh_text("Volume mesh generated.")
                               : mesh_text("Volume mesh generated from the repaired geometry.");
            if (preservesSurface)
                message = with_preserved_surface_notice(std::move(message));
            emit volumeMeshCommitted(generationPart);
            emit volumeMeshGenerationFinished(withWarning(std::move(message)),
                                              QString::fromUtf8(generated),
                                              snapshot.value.revision);
            if (current() && !generated.empty()) {
                loadVolumeMeshPreview(QString::fromUtf8(generated));
                return;
            }
        } else {
            const bool cancelled = QString::fromUtf8(snapshot.error.code) ==
                                   QStringLiteral("project.volume_mesh_cancelled");
            const QString error = mesh_text(snapshot.error.detail.c_str());
            const QString summary = mesh_text("Volume mesh generation failed. See the mesh log.");
            const QString message =
                cancelled ? mesh_text("Volume mesh generation cancelled.")
                          : mesh_text("Volume mesh generation failed.") + u'\n' + error;
            if (generation->started) {
                emit volumeMeshGenerationFinished(withWarning(message), {}, 0);
                if (current())
                    m_volumeMeshStatus = cancelled ? message : summary;
            } else if (current()) {
                m_volumeMeshStatus = withWarning(cancelled ? message : error);
            }
        }
    } else if (binding) {
        if (work.error.isEmpty()) {
            emit volumeMeshCommitted(work.part);
        }
        if (current()) {
            m_volumeMeshStatus = std::move(work.error);
        }
    } else if (current()) {
        if ((work.preview || work.geometryOrdinal) && work.part != m_activeDocumentId) {
            const auto target = work.part;
            m_preparedPartAsset.emplace(std::move(work));
            openImportRecord(target);
            return;
        }
        m_volumeMeshStatus = std::move(work.error);
        if (work.preview) {
            if (work.matched) {
                auto snapshot = ffi::volume_mesh_synchronize_match(*m_service, **work.matched);
                if (!snapshot.error.code.empty()) {
                    m_volumeMeshStatus = mesh_text(snapshot.error.detail.c_str());
                    emit volumeMeshChanged();
                    return;
                }
                if (snapshot.value.revision != work.projectRevision) {
                    applySnapshot(snapshot.value);
                    refreshPlanSettings();
                    refreshVolumeMeshCatalog();
                    if (!current())
                        return;
                }
            }
            applyPartAsset(work);
            const auto part = m_activeDocumentId;
            const auto asset = m_volumePreview.asset;
            m_vtuResult->clear();
            if (work.geometryOrdinal)
                emit geometryRepairChanged();
            emit volumeMeshChanged();
            emit meshChanged();
            if (current() && m_volumePreview.asset == asset)
                emit volumeMeshPreviewReady(part, asset);
            resumeVolumeMeshPreview();
            return;
        }
    }
    emit volumeMeshChanged();
    resumeVolumeMeshPreview();
}

bool ProjectViewModel::cancelVolumeMeshTool() {
    if (!m_volumeGeneration || m_volumeGeneration->part != m_activeDocumentId) {
        return false;
    }
    m_pendingVolumePreview.reset();
    ffi::volume_mesh_cancel(*m_volumeGeneration->cancellation);
    m_volumeDiscard = true;
    m_volumeMeshStatus = mesh_text("Cancelling mesh generation…");
    if (m_volumeGeneration->started)
        emit volumeMeshGenerationCancelling();
    emit volumeMeshChanged();
    return true;
}

void ProjectViewModel::resetVolumeMeshTool(bool notify) {
    m_volumeDiscard = true;
    m_volumePreview = {};
    m_volumeMeshStatus.clear();
    if (notify)
        emit volumeMeshChanged();
}

} // namespace panta::bridge
