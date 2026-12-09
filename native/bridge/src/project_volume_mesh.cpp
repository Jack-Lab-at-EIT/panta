/// Mesh Tool 的后台生成、工程发布和视口快照投影。
#include "mesh_points.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include "vtu_result_controller.hpp"
#include <QCoreApplication>
#include <QMap>
#include <QString>
#include <QVariant>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qglobal.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <chrono>
#include <cmath>
#include <exception>
#include <future>
#include <ios>
#include <memory>
#include <optional>
#include <panta/geometry/geometry_import.hpp>
#include <panta/mesh/mesh_ir.hpp>
#include <panta/mesh/netgen_mesher.hpp>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <stop_token>
#include <string>
#include <utility>

namespace panta::bridge {
namespace {

QString mesh_text(const char* message) { return QCoreApplication::translate("MeshTool", message); }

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
        {QStringLiteral("displayAvailable"), part.display_available},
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

mesh::TetMeshGenerationResult generate_volume(const ffi::VolumeMeshRequest& request, double size) {
    const auto brep = ffi::volume_mesh_brep(request);
    if (brep.empty())
        return mesh::generate_tet_mesh(mesh_points(ffi::volume_mesh_source(request)), {size});

    std::istringstream source(std::string(reinterpret_cast<const char*>(brep.data()), brep.size()),
                              std::ios::binary);
    const auto restored = geometry::restore_brep(source);
    if (restored.status != geometry::GeometryImportStatus::kNone)
        throw std::runtime_error(restored.detail);
    const struct ShapeGuard {
        geometry::ShapeRef shape;
        ~ShapeGuard() { geometry::release_shape(shape); }
    } guard{restored.shape};
    return mesh::generate_tet_mesh(guard.shape, {size});
}

} // namespace

ProjectViewModel::~ProjectViewModel() {
    m_vtuResult->cancelPending();
    m_assetCapabilitiesStop.request_stop();
    if (m_volumeCancellation) {
        ffi::volume_mesh_cancel(**m_volumeCancellation);
    }
}

bool ProjectViewModel::hasActiveSolidPart() const {
    return !m_activeDocumentId.isEmpty() &&
           m_planSettings.value(QStringLiteral("importId")).toString() == m_activeDocumentId &&
           m_planSettings.value(QStringLiteral("meshType")).toString() ==
               QStringLiteral("solid-3d");
}

void ProjectViewModel::generateVolumeMesh(double sizeMm) {
    if (!hasActiveSolidPart() || m_volumeWork.valid()) {
        return;
    }
    m_pendingVolumePreview.reset();
    clearError();
    if (!std::isfinite(sizeMm) || sizeMm <= 0.0) {
        m_volumeMeshStatus = mesh_text("Enter a positive global edge length.");
        emit volumeMeshChanged();
        return;
    }
    using Request = rust::Box<ffi::VolumeMeshRequest>;
    auto input = std::make_shared<std::optional<Request>>();
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    emit volumeMeshGenerationStarted(currentPath(), m_activeDocumentId, sizeMm);
    try {
        const auto& started = input->emplace(
            ffi::volume_mesh_begin(*m_service, m_activeDocumentId.toStdString(), sizeMm));
        m_volumeCancellation.emplace(ffi::volume_mesh_cancellation(*started));
        startBackgroundWork([input, result, sizeMm] {
            auto request = std::move(**input);
            ffi::TetMeshData data{};
            std::string error;
            try {
                const auto built = generate_volume(*request, sizeMm);
                if (built.status == mesh::TetMeshGenerationStatus::kNone) {
                    data = mesh::to_rust_tet_mesh_data(built.mesh);
                } else {
                    error = built.detail;
                }
            } catch (const std::exception& exception) {
                error = exception.what();
            }
            VolumeMeshWork work;
            work.completion.emplace(
                ffi::volume_mesh_finish(std::move(request), std::move(data), error));
            result->set_value(std::move(work));
        });
        m_volumeWork = result->get_future();
        m_volumeDiscard = false;
        m_volumeSelection = m_meshSelection;
        m_volumeMeshStatus = mesh_text("Generating volume mesh…");
        m_volumePoll.start();
    } catch (const std::exception& error) {
        if (*input) {
            auto completion = ffi::volume_mesh_finish(std::move(**input), {}, error.what());
            static_cast<void>(
                ffi::project_service_finish_operation(*m_service, std::move(completion)));
        }
        m_volumeCancellation.reset();
        m_volumeMeshStatus = mesh_text(error.what());
        emit volumeMeshGenerationFinished(mesh_text("Volume mesh generation failed.") +
                                          QStringLiteral("\n") + m_volumeMeshStatus);
    }
    emit volumeMeshChanged();
}

void ProjectViewModel::toggleVolumeMeshPreview() {
    if (m_activeDocumentId.isEmpty() ||
        m_planSettings.value(QStringLiteral("importId")).toString() != m_activeDocumentId ||
        m_volumeWork.valid()) {
        return;
    }
    m_pendingVolumePreview.reset();
    if (m_volumePreview) {
        showSourceGeometry();
        return;
    }
    clearError();
    loadVolumeMeshPreview();
}

void ProjectViewModel::previewVolumeMesh(const QString& part, const QString& asset) {
    if (m_volumeWork.valid() || !m_importedPartIds.contains(part) || asset.isEmpty()) {
        return;
    }
    m_pendingVolumePreview.reset();
    if (m_activeDocumentId != part) {
        openImportRecord(part);
    }
    if (m_activeDocumentId == part) {
        clearError();
        loadVolumeMeshPreview(asset);
    } else {
        m_pendingVolumePreview = PendingVolumePreview{part, asset};
        resumeVolumeMeshPreview();
    }
}

void ProjectViewModel::resumeVolumeMeshPreview() {
    if (!m_pendingVolumePreview || m_volumeWork.valid()) {
        return;
    }
    const auto& target = *m_pendingVolumePreview;
    if (m_activeDocumentId == target.part) {
        const auto asset = target.asset;
        m_pendingVolumePreview.reset();
        clearError();
        loadVolumeMeshPreview(asset);
        return;
    }
    const bool loading = std::ranges::any_of(m_openDocuments, [&target](const QVariant& item) {
        const auto document = item.toMap();
        return document.value(QStringLiteral("id")).toString() == target.part &&
               document.value(QStringLiteral("state")).toString() == QStringLiteral("loading");
    });
    if (!loading) {
        m_pendingVolumePreview.reset();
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
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    try {
        startBackgroundWork([project = m_currentPath, part = m_activeDocumentId, asset, result] {
            VolumeMeshWork work;
            try {
                const auto source = ffi::volume_mesh_preview(
                    project.toStdString(), part.toStdString(), asset.toStdString());
                auto preview = std::make_shared<visualization::SurfaceMeshSnapshot>();
                preview->project_revision = ffi::volume_preview_revision(*source);
                preview->geometry = indexed_mesh_geometry(ffi::volume_preview_coordinates(*source),
                                                          ffi::volume_preview_triangles(*source));
                preview->draw_edges = true;
                work.preview = std::move(preview);
                const auto id = ffi::volume_preview_asset(*source);
                work.asset = QString::fromUtf8(id.data(), static_cast<qsizetype>(id.size()));
            } catch (const std::exception& error) {
                work.error = mesh_text(error.what());
            }
            result->set_value(std::move(work));
        });
        m_volumeWork = result->get_future();
        m_volumeDiscard = false;
        m_volumeSelection = m_meshSelection;
        m_volumeMeshStatus = mesh_text("Loading mesh preview…");
        m_volumePoll.start();
    } catch (const std::exception& error) {
        m_volumeMeshStatus = mesh_text(error.what());
    }
    emit volumeMeshChanged();
}

void ProjectViewModel::bindPreviewedVolumeMesh() {
    if (!hasActiveSolidPart() || m_volumeWork.valid() || m_previewedVolumeMesh.isEmpty()) {
        return;
    }
    m_pendingVolumePreview.reset();
    clearError();
    auto result = std::make_shared<std::promise<VolumeMeshWork>>();
    try {
        startBackgroundWork([project = m_currentPath, part = m_activeDocumentId,
                             asset = m_previewedVolumeMesh, result] {
            VolumeMeshWork work;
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
    m_volumeCatalogRevision = ffi::project_service_persisted_revision(*m_service);
    try {
        startVolumeMeshCatalogWork([path = m_volumeCatalogPath, revision = m_volumeCatalogRevision,
                                    result] {
            VolumeMeshCatalog catalog;
            try {
                const auto parts = ffi::project_volume_mesh_catalog(path.toStdString(), revision);
                for (const auto& part : parts) {
                    const auto id = QString::fromUtf8(part.part);
                    if (!part.diagnostic.empty()) {
                        catalog.partErrors.insert(id, QString::fromUtf8(part.diagnostic));
                    }
                    QVariantList versions;
                    for (const auto& mesh : part.versions) {
                        QVariantMap fields{
                            {QStringLiteral("asset"), QString::fromUtf8(mesh.asset)},
                            {QStringLiteral("revision"), QString::number(mesh.revision)},
                            {QStringLiteral("analysis"), mesh.analysis},
                            {QStringLiteral("available"), mesh.available},
                        };
                        if (mesh.has_tetrahedra) {
                            fields.insert(QStringLiteral("tetrahedra"),
                                          QVariant::fromValue<qulonglong>(mesh.tetrahedra));
                        }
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
    if (m_volumeCatalogRevision != ffi::project_service_persisted_revision(*m_service)) {
        refreshVolumeMeshCatalog();
        return;
    }
    if (m_volumeCatalogStarted == m_volumeCatalogRequest) {
        m_volumeCatalog = std::move(catalog);
        emit volumeMeshCatalogChanged();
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
    pollVolumeMeshCatalog();
    pollAssetCapabilities();
    if (!m_volumeWork.valid() && !m_volumeCatalogRead.valid() && !m_assetCapabilitiesRead.valid()) {
        m_volumePoll.stop();
    }
    if (!m_volumeWork.valid() ||
        m_volumeWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    auto work = m_volumeWork.get();
    m_volumeCancellation.reset();
    const bool binding = std::exchange(m_volumeBinding, false);
    const bool current = m_meshSelection == m_volumeSelection && !m_volumeDiscard;
    if (m_volumeDiscard && m_meshSelection == m_volumeSelection) {
        m_volumeMeshStatus.clear();
    }
    if (work.completion) {
        const auto snapshot =
            ffi::project_service_finish_operation(*m_service, std::move(*work.completion));
        if (snapshot.error.code.empty()) {
            applySnapshot(snapshot.value);
            refreshPlanSettings();
            emit volumeMeshCommitted();
            emit volumeMeshGenerationFinished(
                mesh_text("Volume mesh generated and assigned for analysis."));
            if (current) {
                loadVolumeMeshPreview();
                return;
            }
        } else {
            const bool cancelled = QString::fromUtf8(snapshot.error.code) ==
                                   QStringLiteral("project.volume_mesh_cancelled");
            const QString error = QString::fromUtf8(snapshot.error.detail);
            const QString message = cancelled ? mesh_text("Volume mesh generation cancelled.")
                                              : mesh_text("Volume mesh generation failed.") +
                                                    QStringLiteral("\n") + error;
            emit volumeMeshGenerationFinished(message);
            if (current) {
                m_volumeMeshStatus = cancelled ? message : mesh_text(error.toUtf8().constData());
            }
        }
    } else if (binding) {
        if (work.error.isEmpty()) {
            emit volumeMeshCommitted();
        }
        if (current) {
            m_volumeMeshStatus = std::move(work.error);
        }
    } else if (current) {
        m_volumeMeshStatus =
            work.preview ? mesh_text("Volume mesh preview") : std::move(work.error);
        if (work.preview) {
            m_volumePreview = std::move(work.preview);
            m_previewedVolumeMesh = std::move(work.asset);
            emit meshChanged();
        }
    }
    emit volumeMeshChanged();
    resumeVolumeMeshPreview();
}

void ProjectViewModel::cancelVolumeMeshTool() {
    if (m_volumeBinding) {
        return;
    }
    m_pendingVolumePreview.reset();
    resetVolumeMeshTool();
    if (volumeGenerating()) {
        m_volumeMeshStatus = mesh_text("Cancelling mesh generation…");
        emit volumeMeshGenerationCancelling();
        emit volumeMeshChanged();
    }
    emit meshChanged();
}

void ProjectViewModel::resetVolumeMeshTool() {
    if (m_volumeCancellation) {
        ffi::volume_mesh_cancel(**m_volumeCancellation);
    }
    m_volumeDiscard = true;
    m_volumePreview.reset();
    m_previewedVolumeMesh.clear();
    m_volumeMeshStatus.clear();
    emit volumeMeshChanged();
}

} // namespace panta::bridge
