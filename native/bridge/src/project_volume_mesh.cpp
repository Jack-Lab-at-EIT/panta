/// Mesh Tool 的后台生成、工程发布和视口快照投影。
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include <QCoreApplication>
#include <QMap>
#include <QString>
#include <QVariant>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qglobal.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <exception>
#include <future>
#include <ios>
#include <memory>
#include <optional>
#include <panta/geometry/step_import.hpp>
#include <panta/mesh/mesh_ir.hpp>
#include <panta/mesh/netgen_mesher.hpp>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace panta::bridge {
namespace {

QString mesh_text(const char* message) { return QCoreApplication::translate("MeshTool", message); }

std::vector<std::array<double, 3>> mesh_points(const rust::Vec<double>& coordinates) {
    std::vector<std::array<double, 3>> points;
    points.reserve(coordinates.size() / 3);
    for (std::size_t index = 0; index < coordinates.size(); index += 3) {
        points.push_back({coordinates[index], coordinates[index + 1], coordinates[index + 2]});
    }
    return points;
}

mesh::TetMeshGenerationResult generate_volume(const ffi::VolumeMeshRequest& request, double size) {
    const auto brep = ffi::volume_mesh_brep(request);
    if (brep.empty())
        return mesh::generate_tet_mesh(mesh_points(ffi::volume_mesh_source(request)), {size});

    std::istringstream source(std::string(reinterpret_cast<const char*>(brep.data()), brep.size()),
                              std::ios::binary);
    const auto restored = geometry::restore_brep(source);
    if (restored.status != geometry::StepImportStatus::kNone)
        throw std::runtime_error(restored.detail);
    const struct ShapeGuard {
        geometry::ShapeRef shape;
        ~ShapeGuard() { geometry::release_shape(shape); }
    } guard{restored.shape};
    return mesh::generate_tet_mesh(guard.shape, {size});
}

} // namespace

ProjectViewModel::~ProjectViewModel() {
    if (m_vtuResultCancelled)
        m_vtuResultCancelled->store(true);
    if (m_nativePreviewCancellation)
        ffi::native_import_cancel(**m_nativePreviewCancellation);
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
        startBackgroundWaiter([input, result, sizeMm] {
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
        startBackgroundWaiter([project = m_currentPath, part = m_activeDocumentId, asset, result] {
            VolumeMeshWork work;
            try {
                const auto source = ffi::volume_mesh_preview(
                    project.toStdString(), part.toStdString(), asset.toStdString());
                auto preview = std::make_shared<visualization::SurfaceMeshSnapshot>();
                preview->project_revision = source.surface.revision;
                preview->vertices = mesh_points(source.surface.coordinates);
                preview->draw_edges = true;
                work.preview = std::move(preview);
                work.asset = QString::fromUtf8(source.asset);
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
        startBackgroundWaiter([project = m_currentPath, part = m_activeDocumentId,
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
    if (m_volumeCatalogPath != m_currentPath) {
        m_volumeCatalogPath = m_currentPath;
        m_volumeCatalog = {};
        emit volumeMeshCatalogChanged();
    }
    if (!m_volumeCatalogRead.valid() && !m_volumeCatalogPath.isEmpty()) {
        startVolumeMeshCatalogRead();
    }
}

void ProjectViewModel::startVolumeMeshCatalogRead() {
    auto result = std::make_shared<std::promise<VolumeMeshCatalog>>();
    m_volumeCatalogStarted = m_volumeCatalogRequest;
    try {
        startBackgroundWaiter([path = m_volumeCatalogPath, result] {
            VolumeMeshCatalog catalog;
            try {
                for (const auto& part : ffi::volume_mesh_catalog(path.toStdString())) {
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
    if (m_volumeCatalogStarted == m_volumeCatalogRequest) {
        m_volumeCatalog = std::move(catalog);
        emit volumeMeshCatalogChanged();
    } else if (!m_volumeCatalogPath.isEmpty()) {
        startVolumeMeshCatalogRead();
    }
}

void ProjectViewModel::pollVolumeMesh() {
    pollVolumeMeshCatalog();
    if (!m_volumeWork.valid() && !m_volumeCatalogRead.valid()) {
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
