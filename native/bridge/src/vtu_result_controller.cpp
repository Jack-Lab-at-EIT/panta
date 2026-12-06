#include "vtu_result_controller.hpp"

#include "mesh_points.hpp"
#include "panta/visualization/mesh_source.hpp"
#include "panta/visualization/result_colormap.hpp"
#include "panta_ffi.h"
#include "project_session_host.hpp"
#include "project_view_model_pools.hpp"
#include <QColor>
#include <QObject>
#include <QString>
#include <QTimer>
#include <QVariantMap>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <atomic>
#include <chrono>
#include <cstddef>
#include <exception>
#include <future>
#include <memory>
#include <optional>
#include <utility>

namespace panta::bridge {

using detail::vtu_field_catalog;

VtuResultController::VtuResultController(ProjectSessionHost* host, QObject* parent)
    : QObject(parent), m_host(host) {
    m_poll.setInterval(16);
    connect(&m_poll, &QTimer::timeout, this, &VtuResultController::finish_work);
}

VtuResultController::~VtuResultController() { cancelPending(); }

QVariantList VtuResultController::fields() const {
    return vtu_field_catalog(ffi::project_service_vtu_fields(
        m_host->projectService(), m_host->sessionActiveDocumentId().toStdString()));
}

void VtuResultController::show(int field) {
    if (field < 0)
        return;
    const auto index = static_cast<std::size_t>(field);
    const auto part = m_host->sessionActiveDocumentId().toStdString();
    const auto catalog = ffi::project_service_vtu_fields(m_host->projectService(), part);
    if (index >= catalog.size())
        return;
    const auto selection = m_host->sessionMeshSelection();
    const auto sequence = ++m_sequence;
    m_host->clearSessionError();
    if (m_host->sessionMeshSelection() != selection || m_sequence != sequence)
        return;
    try {
        Request request{
            ffi::project_service_vtu_display_input(m_host->projectService(), part, index),
            QString::fromUtf8(catalog[index].name), QString::fromUtf8(catalog[index].units),
            selection, field};
        if (m_work.valid()) {
            // 快速切场只替换一个待处理请求。已在工作池中的任务完成后再提交最新选择。
            m_cancelled->store(true);
            m_pending.emplace(std::move(request));
            return;
        }
        start_work(std::move(request));
    } catch (const std::exception& error) {
        m_host->reportSessionError(QStringLiteral("project.import_parse_failed"),
                                   QStringLiteral("validation"), QString::fromUtf8(error.what()));
    }
}

void VtuResultController::start_work(Request request) {
    if (request.selection != m_host->sessionMeshSelection())
        return;
    try {
        auto cancelled = std::make_shared<std::atomic_bool>(false);
        const auto previousRevision = m_mesh ? m_mesh->project_revision : 0;
        auto previousGeometry = m_mesh ? m_mesh->geometry : nullptr;
        auto work = std::make_shared<std::packaged_task<WorkResult()>>(
            [cancelled, request = std::move(request), previousRevision,
             previousGeometry = std::move(previousGeometry)]() mutable -> WorkResult {
                if (cancelled->load())
                    return {};
                WorkResult result;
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
        m_host->enqueueVtuResultWork([work] { (*work)(); });
        m_work = std::move(completed);
        m_cancelled = std::move(cancelled);
        m_poll.start();
    } catch (const std::exception& error) {
        m_host->reportSessionError(QStringLiteral("project.import_parse_failed"),
                                   QStringLiteral("validation"), QString::fromUtf8(error.what()));
    }
}

void VtuResultController::clear() {
    ++m_sequence;
    m_pending.reset();
    if (m_cancelled)
        m_cancelled->store(true);
    if (m_mesh) {
        m_mesh.reset();
        m_scale.clear();
        m_selectedField = -1;
        emit changed();
        m_host->notifySessionMeshChanged();
    }
}

void VtuResultController::notifyFieldsChanged() { emit changed(); }

void VtuResultController::cancelPending() {
    m_pending.reset();
    m_poll.stop();
    if (m_cancelled)
        m_cancelled->store(true);
}

void VtuResultController::finish_work() {
    if (!m_work.valid() || m_work.wait_for(std::chrono::seconds(0)) != std::future_status::ready) {
        return;
    }
    m_poll.stop();
    auto result = m_work.get();
    const bool cancelled = m_cancelled->load();
    m_cancelled.reset();
    if (auto pending = std::exchange(m_pending, std::nullopt)) {
        start_work(std::move(*pending));
        return;
    }
    if (cancelled || result.selection != m_host->sessionMeshSelection())
        return;
    if (!result.mesh) {
        m_host->reportSessionError(QStringLiteral("project.import_parse_failed"),
                                   QStringLiteral("validation"), result.error);
        return;
    }
    m_mesh = std::move(result.mesh);
    m_selectedField = result.field;
    QVariantList colors;
    for (const auto color : visualization::result_colormap(m_host->sessionResultColormapId()))
        colors.push_back(QColor::fromRgb(color));
    m_scale = {{QStringLiteral("rawName"), result.name},
               {QStringLiteral("unit"), result.units},
               {QStringLiteral("minimum"), m_mesh->scalar_range[0]},
               {QStringLiteral("maximum"), m_mesh->scalar_range[1]},
               {QStringLiteral("colors"), colors}};
    emit changed();
    m_host->notifySessionMeshChanged();
}

} // namespace panta::bridge
