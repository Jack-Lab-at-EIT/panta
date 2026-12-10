/// Qt 侧只调度原生检查与 Rust 发布，并持有临时视口快照。
#include "mesh_points.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include "project_view_model_pools.hpp"
#include "vtu_result_controller.hpp"
#include <QCoreApplication>
#include <QLocale>
#include <QMap>
#include <QString>
#include <QStringView>
#include <QVariant>
#include <QVariantList>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qglobal.h>
#include <QtCore/qtmetamacros.h>
#include <array>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <future>
#include <memory>
#include <optional>
#include <panta/geometry/geometry_import.hpp>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>
#include <string_view>
#include <utility>
#include <vector>

namespace panta::bridge {
namespace {

QString text(const char* message) {
    return QCoreApplication::translate("MeshGeometryRepair", message);
}

QString mesh_revision_name(const QString& name, std::uint64_t revision) {
    return text("%1 · Revision %2").arg(name, QString::number(revision));
}

QString repair_name(int number) {
    constexpr std::array digits{std::pair{1000, u"M"}, std::pair{900, u"CM"}, std::pair{500, u"D"},
                                std::pair{400, u"CD"}, std::pair{100, u"C"},  std::pair{90, u"XC"},
                                std::pair{50, u"L"},   std::pair{40, u"XL"},  std::pair{10, u"X"},
                                std::pair{9, u"IX"},   std::pair{5, u"V"},    std::pair{4, u"IV"},
                                std::pair{1, u"I"}};
    QString numeral;
    for (const auto& [value, glyph] : digits) {
        while (number >= value) {
            numeral.append(QStringView(glyph));
            number -= value;
        }
    }
    return text("Repair %1").arg(numeral);
}

QString source_name(int ordinal) {
    return ordinal == 0 ? text("Original geometry") : repair_name(ordinal);
}

QVariantList source_rows(const rust::Vec<std::uint32_t>& ordinals) {
    QVariantList sources;
    for (const auto ordinal : ordinals) {
        sources.append(
            QVariantMap{{QStringLiteral("ordinal"), static_cast<int>(ordinal)},
                        {QStringLiteral("name"), source_name(static_cast<int>(ordinal))}});
    }
    return sources;
}

QString diagnosis(const geometry::GeometryRepairReport& report) {
    using enum geometry::GeometryRepairKind;
    switch (report.kind) {
    case kReady:
        return text("Closed solid · Ready to mesh");
    case kClosedShell:
        return text("Closed shell · Create a solid to enable meshing");
    case kOpenShell:
        return text(
                   "Open shell · %1 free edges across the source. Preview sewing to check closure.")
            .arg(report.free_edges);
    case kMultipleBodies:
        return text("Multiple bodies · Choose a single solid");
    case kInvalidSolid:
        return text("Invalid solid");
    case kUnsupported:
        return text("Geometry cannot be sewn into one solid");
    case kFailed:
        return text("Geometry check failed");
    }
    return {};
}

std::string_view bytes_view(const rust::Vec<std::uint8_t>& bytes) {
    return {reinterpret_cast<const char*>(bytes.data()), bytes.size()};
}

std::shared_ptr<const visualization::SurfaceMeshSnapshot>
display_triangles(const rust::Vec<double>& coordinates) {
    auto display = std::make_shared<visualization::SurfaceMeshSnapshot>();
    display->vertices = mesh_points(coordinates);
    return display;
}

geometry::GeometryRepairCandidate repair_candidate(const ffi::GeometryRepairSource& source,
                                                   double tolerance) {
    if (ffi::geometry_repair_format(source) != "stl")
        return geometry::sew_brep(bytes_view(ffi::geometry_repair_brep(source)), tolerance);
    const auto coordinates = ffi::geometry_repair_triangles(source);
    std::vector<geometry::SurfaceTriangle> triangles;
    triangles.reserve(coordinates.size() / 9);
    for (std::size_t index = 0; index + 8 < coordinates.size(); index += 9) {
        triangles.push_back(
            {{{coordinates[index], coordinates[index + 1], coordinates[index + 2]},
              {coordinates[index + 3], coordinates[index + 4], coordinates[index + 5]},
              {coordinates[index + 6], coordinates[index + 7], coordinates[index + 8]}}});
    }
    return geometry::build_faceted_solid(triangles);
}

rust::Vec<double> candidate_coordinates(const geometry::GeometryProjectAsset& asset) {
    rust::Vec<double> coordinates;
    coordinates.reserve(asset.triangles.size() * 9);
    for (const auto& triangle : asset.triangles)
        for (const auto& vertex : triangle)
            for (const auto value : vertex)
                coordinates.push_back(value);
    return coordinates;
}

} // namespace

QVariantMap ProjectViewModel::geometryRepair() const {
    QString matchingName;
    if (m_matchingVolume) {
        const auto info = ffi::volume_mesh_match_info(**m_matchingVolume);
        if (m_volumeCatalog.projectRevision == info.project_revision) {
            matchingName = analysisSceneMeshRow(QString::fromUtf8(info.asset))
                               .value(QStringLiteral("name"))
                               .toString();
        }
        if (matchingName.isEmpty()) {
            const auto name =
                generatedMeshName({static_cast<std::uint32_t>(m_geometryOrdinal), info.size_mm});
            matchingName = mesh_revision_name(name, info.revision);
        }
    }
    return {{QStringLiteral("sourceName"), m_geometrySourceName},
            {QStringLiteral("displayName"), source_name(m_geometryOrdinal)},
            {QStringLiteral("sources"), m_geometrySources},
            {QStringLiteral("selectedOrdinal"), m_geometryOrdinal},
            {QStringLiteral("canRepair"), m_geometryCanRepair},
            {QStringLiteral("canGenerate"), m_geometryOrdinal > 0 && bool(m_repairSourceMesh)},
            {QStringLiteral("faceted"), m_geometryFormat == QStringLiteral("stl")},
            {QStringLiteral("busy"), m_geometryRepairWork.valid()},
            {QStringLiteral("saving"), m_geometryRepairSaving},
            {QStringLiteral("candidate"), bool(m_repairCandidateMesh)},
            {QStringLiteral("candidateShown"), m_geometryCandidateShown},
            {QStringLiteral("diagnosis"), m_geometryDiagnosis},
            {QStringLiteral("report"), m_geometryRepairReport.isEmpty() ? m_geometryInspectionReport
                                                                        : m_geometryRepairReport},
            {QStringLiteral("matchingMesh"), matchingName}};
}

void ProjectViewModel::refreshGeometryRepairCatalog() {
    QVariantMap catalog;
    for (const auto& entry : ffi::geometry_repair_catalog(*m_service))
        catalog.insert(QString::fromUtf8(entry.part), source_rows(entry.ordinals));
    if (catalog == m_geometryRepairCatalog)
        return;
    m_geometryRepairCatalog = std::move(catalog);
    emit geometryRepairCatalogChanged();
}

void ProjectViewModel::resetGeometryRepair(bool inspect) {
    ++m_geometryRepairEpoch;
    m_geometryOrdinal = 0;
    m_geometrySources.clear();
    m_geometrySourceName.clear();
    m_geometryFormat.clear();
    m_geometryDiagnosis.clear();
    m_geometryInspectionReport.clear();
    m_geometryRepairReport.clear();
    m_geometryCanRepair = false;
    m_geometryCandidateShown = false;
    m_repairSourceMesh.reset();
    m_repairCandidateMesh.reset();
    m_repairCandidate.reset();
    m_matchingVolume.reset();
    m_geometryRefreshQueued = inspect && m_importedPartIds.contains(m_activeDocumentId);
    if (m_geometryRefreshQueued && !m_geometryRepairWork.valid()) {
        m_geometryRefreshQueued = false;
        startGeometryRepairRead(0, {});
    }
    if (inspect)
        emit geometryRepairChanged();
}

void ProjectViewModel::selectGeometrySource(int ordinal) {
    if (ordinal < 0 || m_geometryRepairWork.valid() || volumeMeshBusy() || m_repairCandidate) {
        return;
    }
    selectPartGeometry(m_activeDocumentId, ordinal);
}

void ProjectViewModel::selectPartGeometry(const QString& part, int ordinal) {
    if (!m_importedPartIds.contains(part) || ordinal < 0 || volumeMeshBusy() || m_repairCandidate)
        return;
    m_pendingVolumePreview.reset();
    if (part != m_activeDocumentId && ordinal > 0) {
        ++m_geometrySelectionRequest;
        m_pendingGeometrySelection.reset();
        if (m_geometrySelectionPending || m_geometryPreviewPending)
            ++m_geometryRepairEpoch;
        loadPartAsset(part, static_cast<std::uint32_t>(ordinal));
        return;
    }
    if (part != m_activeDocumentId || m_geometryRepairWork.valid()) {
        m_pendingGeometrySelection = PendingGeometrySelection{
            part, ordinal, ++m_geometrySelectionRequest, m_geometryRepairEpoch};
        if (part != m_activeDocumentId)
            openImportRecord(part);
        return;
    }
    ++m_geometrySelectionRequest;
    m_pendingGeometrySelection.reset();
    ++m_geometryRepairEpoch;
    startGeometryRepairRead(ordinal, {}, true);
}

void ProjectViewModel::previewGeometryRepair(double toleranceMm) {
    if (!m_geometryCanRepair || m_geometryRepairWork.valid() || volumeMeshBusy() ||
        m_repairCandidate || m_projectOperationPending) {
        return;
    }
    if (m_geometryFormat != QStringLiteral("stl") &&
        (!std::isfinite(toleranceMm) || toleranceMm < 0.001 || toleranceMm > 0.10)) {
        m_geometryRepairReport = text("Enter a sewing tolerance between 0.001 and 0.10 mm.");
        emit geometryRepairChanged();
        return;
    }
    cancelMatchingVolumeMesh();
    startGeometryRepairRead(m_geometryOrdinal, toleranceMm);
}

void ProjectViewModel::startGeometryRepairRead(int ordinal, std::optional<double> tolerance,
                                               bool explicitSelection) {
    auto output = std::make_shared<std::promise<GeometryRepairWork>>();
    try {
        const auto part = m_activeDocumentId.toStdString();
        auto source =
            ffi::geometry_repair_begin(*m_service, part, static_cast<std::uint32_t>(ordinal));
        const auto name = ffi::geometry_repair_name(*source);
        const auto format = ffi::geometry_repair_format(*source);
        m_geometrySourceName = QString::fromUtf8(name.data(), static_cast<qsizetype>(name.size()));
        m_geometryFormat = QString::fromUtf8(format.data(), static_cast<qsizetype>(format.size()));
        m_geometrySources = source_rows(ffi::geometry_repair_ordinals(*m_service, part));
        m_geometryRepairReport.clear();
        const auto input =
            std::make_shared<rust::Box<ffi::GeometryRepairSource>>(std::move(source));
        detail::geometry_repair_worker_pool().start([input, output, epoch = m_geometryRepairEpoch,
                                                     ordinal, tolerance, explicitSelection] {
            GeometryRepairWork work;
            work.epoch = epoch;
            work.ordinal = ordinal;
            work.explicitSelection = explicitSelection;
            work.action = tolerance ? GeometryRepairAction::Preview : GeometryRepairAction::Inspect;
            try {
                if (tolerance) {
                    const bool faceted = ffi::geometry_repair_format(**input) == "stl";
                    auto result = repair_candidate(**input, *tolerance);
                    if (result.asset.status == geometry::GeometryImportStatus::kNone &&
                        result.asset.can_mesh_solid && !result.asset.brep.empty() &&
                        !result.asset.triangles.empty()) {
                        const auto coordinates = candidate_coordinates(result.asset);
                        rust::Vec<std::uint8_t> brep;
                        brep.reserve(result.asset.brep.size());
                        for (const auto byte : result.asset.brep)
                            brep.push_back(static_cast<std::uint8_t>(byte));
                        work.candidate.emplace(ffi::geometry_repair_candidate(
                            std::move(*input), std::move(brep),
                            rust::Slice<const double>(coordinates.data(), coordinates.size()),
                            *tolerance));
                        work.mesh = display_triangles(coordinates);
                        work.report =
                            faceted
                                ? text("Valid faceted solid · Original triangle positions retained")
                                : text("Tolerance %1 mm · Free edges %2 → %3 · Valid closed solid")
                                      .arg(QLocale().toString(*tolerance))
                                      .arg(result.before.free_edges)
                                      .arg(result.after.free_edges);
                    } else {
                        work.report =
                            result.asset.status == geometry::GeometryImportStatus::kPreviewFailed
                                ? text("The repaired geometry is valid, but its display preview "
                                       "could not be generated.")
                                : diagnosis(result.after);
                        const auto& detail =
                            result.asset.detail.empty() ? result.after.detail : result.asset.detail;
                        if (!detail.empty())
                            work.report += QStringLiteral("\n") + QString::fromStdString(detail);
                    }
                } else {
                    work = ProjectViewModel::inspectGeometrySource(**input, ordinal);
                    work.epoch = epoch;
                    work.explicitSelection = explicitSelection;
                }
            } catch (const std::exception& error) {
                work.report = QString::fromUtf8(error.what());
            }
            output->set_value(std::move(work));
        });
        m_geometryRepairWork = output->get_future();
        m_geometryPreviewPending = tolerance.has_value();
        m_geometrySelectionPending = explicitSelection;
        m_geometryRepairPoll.start();
    } catch (const std::exception& error) {
        m_geometryRepairReport = QString::fromUtf8(error.what());
    }
    emit geometryRepairChanged();
}

ProjectViewModel::GeometryRepairWork
ProjectViewModel::inspectGeometrySource(const ffi::GeometryRepairSource& source, int ordinal) {
    GeometryRepairWork work;
    work.action = GeometryRepairAction::Inspect;
    work.ordinal = ordinal;
    try {
        if (ordinal > 0) {
            const auto brep = ffi::geometry_repair_brep(source);
            if (brep.empty()) {
                work.report = text("Saved repair has no solid geometry");
            } else {
                work.mesh = display_triangles(ffi::geometry_repair_triangles(source));
                work.diagnosis = text("Saved repair · Ready to mesh");
            }
        } else if (ffi::geometry_repair_format(source) == "stl") {
            const auto count = ffi::geometry_repair_triangle_count(source);
            work.canRepair = count <= geometry::kMaxFacetedRepairTriangles;
            work.diagnosis =
                work.canRepair
                    ? text("Triangle surface · Check closure by previewing a faceted solid")
                    : text("Faceted repair supports up to %1 triangles. This source has %2.")
                          .arg(QLocale().toString(
                                   static_cast<qulonglong>(geometry::kMaxFacetedRepairTriangles)),
                               QLocale().toString(static_cast<qulonglong>(count)));
        } else if (ffi::geometry_repair_format(source) == "step") {
            const auto brep = ffi::geometry_repair_brep(source);
            if (brep.empty()) {
                work.diagnosis = text("Tessellated STEP · No solid geometry");
            } else {
                const auto report = geometry::inspect_brep(bytes_view(brep));
                work.diagnosis = diagnosis(report);
                work.canRepair = report.kind == geometry::GeometryRepairKind::kOpenShell ||
                                 report.kind == geometry::GeometryRepairKind::kClosedShell;
                if (!work.canRepair && report.kind != geometry::GeometryRepairKind::kReady)
                    work.report = QString::fromStdString(report.detail);
            }
        } else {
            work.diagnosis = text("Repair is unavailable for this source format.");
        }
    } catch (const std::exception& error) {
        work.diagnosis.clear();
        work.report = QString::fromUtf8(error.what());
    }
    return work;
}

void ProjectViewModel::showGeometryRepairCandidate(bool shown) {
    if (!m_repairCandidate || shown == m_geometryCandidateShown)
        return;
    m_geometryCandidateShown = shown;
    emit geometryRepairChanged();
    emit meshChanged();
}

void ProjectViewModel::discardGeometryRepair() {
    if (m_geometryRepairSaving)
        return;
    const bool hadPreview = m_repairCandidate.has_value();
    if (hadPreview || m_geometryPreviewPending)
        ++m_geometryRepairEpoch;
    m_repairCandidate.reset();
    m_repairCandidateMesh.reset();
    m_geometryCandidateShown = false;
    m_geometryRepairReport.clear();
    emit geometryRepairChanged();
    if (hadPreview)
        emit meshChanged();
}

void ProjectViewModel::saveGeometryRepair() {
    if (!m_repairCandidate || m_geometryRepairWork.valid() || m_projectOperationPending ||
        m_volumeWork.valid())
        return;
    using Request = rust::Box<ffi::GeometryRepairCommit>;
    auto input = std::make_shared<std::promise<std::optional<Request>>>();
    auto ready = std::make_shared<std::future<std::optional<Request>>>(input->get_future());
    auto output = std::make_shared<std::promise<GeometryRepairWork>>();
    auto candidate = std::move(*m_repairCandidate);
    m_repairCandidate.reset();
    bool queued = false;
    try {
        const auto ordinal =
            m_geometrySources.constLast().toMap().value(QStringLiteral("ordinal")).toInt();
        startBackgroundWork([ready, output, epoch = m_geometryRepairEpoch, ordinal] {
            auto request = ready->get();
            GeometryRepairWork work;
            work.action = GeometryRepairAction::Save;
            work.epoch = epoch;
            work.ordinal = ordinal + 1;
            if (request)
                work.completion.emplace(ffi::geometry_repair_commit_finish(std::move(*request)));
            output->set_value(std::move(work));
        });
        queued = true;
        input->set_value(ffi::geometry_repair_commit_begin(*m_service, std::move(candidate)));
        m_geometryRepairWork = output->get_future();
        m_geometryRepairSaving = true;
        m_geometryRepairPoll.start();
    } catch (const std::exception& error) {
        input->set_value(std::nullopt);
        if (!queued) {
            m_repairCandidate.emplace(std::move(candidate));
        } else {
            m_repairCandidateMesh.reset();
            m_geometryCandidateShown = false;
        }
        m_geometryRepairReport = QString::fromUtf8(error.what());
        emit meshChanged();
    }
    emit geometryRepairChanged();
}

void ProjectViewModel::pollGeometryRepair() {
    if (!m_geometryRepairWork.valid() ||
        m_geometryRepairWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready)
        return;
    const auto previousMesh = mesh_snapshot();
    auto work = m_geometryRepairWork.get();
    m_geometryPreviewPending = false;
    m_geometrySelectionPending = false;
    m_geometryRepairPoll.stop();
    const auto current = [this, epoch = work.epoch] { return epoch == m_geometryRepairEpoch; };
    bool resetPreviews = false;
    bool saved = false;
    const bool inspectedSuccessfully =
        work.action == GeometryRepairAction::Inspect && !work.diagnosis.isEmpty();
    if (work.completion) {
        const auto snapshot =
            ffi::project_service_finish_operation(*m_service, std::move(*work.completion));
        m_geometryRepairSaving = false;
        if (snapshot.error.code.empty()) {
            applySnapshot(snapshot.value);
            refreshPlanSettings();
            refreshGeometryRepairCatalog();
            if (current()) {
                m_repairSourceMesh = std::move(m_repairCandidateMesh);
                m_geometryOrdinal = work.ordinal;
                m_geometrySources = source_rows(
                    ffi::geometry_repair_ordinals(*m_service, m_activeDocumentId.toStdString()));
                m_geometryDiagnosis = text("Saved repair · Ready to mesh");
                m_geometryCanRepair = false;
                m_geometryInspectionReport.clear();
                m_geometryRepairReport.clear();
                resetPreviews = true;
                saved = true;
            }
        } else if (current()) {
            m_geometryRepairReport = QString::fromUtf8(snapshot.error.detail);
        }
        if (current()) {
            m_repairCandidateMesh.reset();
            m_geometryCandidateShown = false;
        }
    } else if (current()) {
        if (inspectedSuccessfully) {
            resetPreviews = work.explicitSelection;
            if (work.ordinal != m_geometryOrdinal)
                m_matchingVolume.reset();
            m_geometryOrdinal = work.ordinal;
            m_geometryDiagnosis = std::move(work.diagnosis);
            m_geometryInspectionReport = std::move(work.report);
            m_geometryRepairReport.clear();
            m_geometryCanRepair = work.canRepair;
            m_repairSourceMesh = std::move(work.mesh);
        } else {
            if (work.candidate) {
                m_repairCandidate = std::move(work.candidate);
                m_repairCandidateMesh = std::move(work.mesh);
                m_geometryCandidateShown = true;
            }
            m_geometryRepairReport = std::move(work.report);
        }
    }
    if (resetPreviews && current()) {
        m_vtuResult->clear();
        if (current())
            resetVolumeMeshTool();
    }
    if (m_geometryRefreshQueued && !m_geometryRepairWork.valid()) {
        m_geometryRefreshQueued = false;
        startGeometryRepairRead(0, {});
    }
    emit geometryRepairChanged();
    if (mesh_snapshot() != previousMesh)
        emit meshChanged();
    if (current() && saved)
        emit geometryRepairSaved(m_activeDocumentId, work.ordinal);
    else if (current() && inspectedSuccessfully && work.explicitSelection)
        emit geometrySourceSelected(m_activeDocumentId, work.ordinal);
    if (m_pendingGeometrySelection && m_pendingGeometrySelection->part == m_activeDocumentId &&
        !m_geometryRepairWork.valid()) {
        const auto pending = *m_pendingGeometrySelection;
        if (pending.request == m_geometrySelectionRequest &&
            pending.epoch == m_geometryRepairEpoch) {
            m_pendingGeometrySelection.reset();
            selectPartGeometry(pending.part, pending.ordinal);
        }
    }
    resumeVolumeMeshPreview();
}

QString ProjectViewModel::generatedMeshName(GeneratedMeshLabel mesh) {
    const QString size = std::round(mesh.sizeMm * 100.0) / 100.0 == mesh.sizeMm
                             ? QLocale().toString(mesh.sizeMm, 'f', 2)
                             : QLocale().toString(mesh.sizeMm, 'g', QLocale::FloatingPointShortest);
    const auto name = text("Mesh · %1 mm").arg(size);
    return mesh.geometryOrdinal == 0
               ? name
               : name + QStringLiteral(" · ") + repair_name(static_cast<int>(mesh.geometryOrdinal));
}

QString ProjectViewModel::selectedGeometryVolumeMesh() const {
    const auto versions = m_volumeCatalog.versions.value(m_activeDocumentId).toList();
    QString first;
    for (const auto& entry : versions) {
        const auto mesh = entry.toMap();
        if (mesh.value(QStringLiteral("available")).toBool() &&
            mesh.value(QStringLiteral("geometryOrdinal")).toInt() == m_geometryOrdinal) {
            const auto asset = mesh.value(QStringLiteral("asset")).toString();
            if (mesh.value(QStringLiteral("analysis")).toBool())
                return asset;
            if (first.isEmpty())
                first = asset;
        }
    }
    return first;
}

void ProjectViewModel::showMatchingVolumeMesh() {
    if (!m_matchingVolume || m_volumeWork.valid() || m_geometrySelectionPending)
        return;
    const auto selection = m_meshSelection;
    const auto part = m_activeDocumentId;
    const auto ordinal = static_cast<std::uint32_t>(m_geometryOrdinal);
    const auto matched = m_matchingVolume;
    const auto info = ffi::volume_mesh_match_info(**matched);
    cancelMatchingVolumeMesh();
    if (m_meshSelection == selection && !m_volumeWork.valid() && !m_geometrySelectionPending &&
        static_cast<std::uint32_t>(m_geometryOrdinal) == ordinal)
        loadPartAsset(part, ordinal, QString::fromUtf8(info.asset), matched);
}

void ProjectViewModel::cancelMatchingVolumeMesh() {
    if (m_volumeGeneration && !m_volumeGeneration->started)
        cancelVolumeMeshTool();
    if (!m_matchingVolume)
        return;
    m_matchingVolume.reset();
    emit geometryRepairChanged();
}

void ProjectViewModel::retranslateGeometryLabels() {
    refreshGeometryRepairCatalog();
    for (auto& item : m_geometrySources) {
        auto source = item.toMap();
        source.insert(QStringLiteral("name"),
                      source_name(source.value(QStringLiteral("ordinal")).toInt()));
        item = std::move(source);
    }
    for (auto& part : m_volumeCatalog.versions) {
        auto meshes = part.toList();
        QMap<QString, int> nameCounts;
        for (auto& item : meshes) {
            auto mesh = item.toMap();
            const auto size = mesh.value(QStringLiteral("sizeMm")).toDouble();
            if (size > 0.0) {
                const auto ordinal = mesh.value(QStringLiteral("geometryOrdinal")).toUInt();
                const auto name = generatedMeshName({ordinal, size});
                ++nameCounts[name];
                mesh.insert(QStringLiteral("name"), name);
                item = std::move(mesh);
            }
        }
        for (auto& item : meshes) {
            auto mesh = item.toMap();
            const auto name = mesh.value(QStringLiteral("name")).toString();
            if (nameCounts.value(name) > 1) {
                mesh.insert(
                    QStringLiteral("name"),
                    mesh_revision_name(name, mesh.value(QStringLiteral("revision")).toULongLong()));
                item = std::move(mesh);
            }
        }
        part = std::move(meshes);
    }
    emit geometryRepairChanged();
    emit volumeMeshCatalogChanged();
}

} // namespace panta::bridge
