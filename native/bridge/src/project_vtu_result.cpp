#include "mesh_points.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta/visualization/result_surface.hpp"
#include "panta_ffi.h"
#include "project_view_model.hpp"
#include "project_view_model_pools.hpp"
#include <QColor>
#include <QCoreApplication>
#include <QString>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <atomic>
#include <chrono>
#include <cstddef>
#include <exception>
#include <functional>
#include <future>
#include <memory>
#include <optional>
#include <utility>

namespace panta::bridge {

using detail::native_preview_pool;
using detail::vtu_field_catalog;

QVariantList ProjectViewModel::vtuResultFields() const {
    return vtu_field_catalog(
        ffi::project_service_vtu_fields(*m_service, m_activeDocumentId.toStdString()));
}

void ProjectViewModel::startVtuResultWork(std::function<void()> work) {
    native_preview_pool().start(std::move(work));
}

void ProjectViewModel::showVtuResult(int field) {
    if (field < 0)
        return;
    const auto index = static_cast<std::size_t>(field);
    const auto part = m_activeDocumentId.toStdString();
    const auto fields = ffi::project_service_vtu_fields(*m_service, part);
    if (index >= fields.size())
        return;
    const auto selection = m_meshSelection;
    const auto sequence = ++m_vtuResultSequence;
    clearError();
    if (m_meshSelection != selection || m_vtuResultSequence != sequence)
        return;
    try {
        VtuResultRequest request{ffi::project_service_vtu_display_input(*m_service, part, index),
                                 QString::fromUtf8(fields[index].name),
                                 QString::fromUtf8(fields[index].units), selection, field};
        if (m_vtuResultWork.valid()) {
            // 快速切场只替换一个待处理请求。已在工作池中的任务完成后再提交最新选择。
            m_vtuResultCancelled->store(true);
            m_pendingVtuResult.emplace(std::move(request));
            return;
        }
        start_vtu_result(std::move(request));
    } catch (const std::exception& error) {
        fail(QStringLiteral("project.import_parse_failed"), QStringLiteral("validation"),
             QString::fromUtf8(error.what()));
    }
}

void ProjectViewModel::start_vtu_result(VtuResultRequest request) {
    if (request.selection != m_meshSelection)
        return;
    try {
        auto cancelled = std::make_shared<std::atomic_bool>(false);
        const auto previousRevision = m_vtuResultMesh ? m_vtuResultMesh->project_revision : 0;
        auto previousGeometry = m_vtuResultMesh ? m_vtuResultMesh->geometry : nullptr;
        auto work = std::make_shared<std::packaged_task<VtuResultWork()>>(
            [cancelled, request = std::move(request), previousRevision,
             previousGeometry = std::move(previousGeometry)]() mutable -> VtuResultWork {
                if (cancelled->load())
                    return {};
                VtuResultWork result;
                result.selection = request.selection;
                try {
                    const auto display = ffi::prepare_vtu_display(std::move(request.input));
                    if (cancelled->load())
                        return {};
                    auto mesh = std::make_shared<visualization::SurfaceMeshSnapshot>();
                    const auto info = ffi::vtu_display_info(*display);
                    const auto values = ffi::vtu_display_values(*display);
                    mesh->project_revision = info.revision;
                    mesh->scalar_range = info.range;
                    mesh->geometry =
                        previousGeometry && previousRevision == info.revision
                            ? std::move(previousGeometry)
                            : indexed_mesh_geometry(ffi::vtu_display_coordinates(*display),
                                                    ffi::vtu_display_triangles(*display));
                    auto& scalars = info.cell_data ? mesh->cell_scalars : mesh->point_scalars;
                    scalars.assign(values.begin(), values.end());
                    result.mesh = std::move(mesh);
                    result.name = std::move(request.name);
                    result.units = std::move(request.units);
                    result.field = request.field;
                } catch (const std::exception& error) {
                    result.error = QString::fromUtf8(error.what());
                }
                return result;
            });
        auto completed = work->get_future();
        startVtuResultWork([work] { (*work)(); });
        m_vtuResultWork = std::move(completed);
        m_vtuResultCancelled = std::move(cancelled);
        m_vtuResultPoll.start();
    } catch (const std::exception& error) {
        fail(QStringLiteral("project.import_parse_failed"), QStringLiteral("validation"),
             QString::fromUtf8(error.what()));
    }
}

void ProjectViewModel::clearVtuResult() {
    ++m_vtuResultSequence;
    m_pendingVtuResult.reset();
    if (m_vtuResultCancelled)
        m_vtuResultCancelled->store(true);
    if (m_vtuResultMesh) {
        m_vtuResultMesh.reset();
        m_vtuResultScale.clear();
        m_selectedVtuField = -1;
        emit vtuResultChanged();
        emit meshChanged();
    }
}

void ProjectViewModel::finish_vtu_result() {
    if (!m_vtuResultWork.valid() ||
        m_vtuResultWork.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    m_vtuResultPoll.stop();
    auto result = m_vtuResultWork.get();
    const bool cancelled = m_vtuResultCancelled->load();
    m_vtuResultCancelled.reset();
    if (auto pending = std::exchange(m_pendingVtuResult, std::nullopt)) {
        start_vtu_result(std::move(*pending));
        return;
    }
    if (cancelled || result.selection != m_meshSelection)
        return;
    if (!result.mesh) {
        fail(QStringLiteral("project.import_parse_failed"), QStringLiteral("validation"),
             result.error);
        return;
    }
    m_vtuResultMesh = std::move(result.mesh);
    m_selectedVtuField = result.field;
    QVariantList colors;
    for (const auto color : visualization::result_colormap(result_colormap_id()))
        colors.push_back(QColor::fromRgb(color));
    m_vtuResultScale = {{QStringLiteral("rawName"), result.name},
                        {QStringLiteral("unit"), result.units},
                        {QStringLiteral("minimum"), m_vtuResultMesh->scalar_range[0]},
                        {QStringLiteral("maximum"), m_vtuResultMesh->scalar_range[1]},
                        {QStringLiteral("colors"), colors}};
    emit vtuResultChanged();
    emit meshChanged();
}

} // namespace panta::bridge
