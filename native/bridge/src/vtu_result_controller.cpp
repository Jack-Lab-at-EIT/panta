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
#include <algorithm>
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
    m_playback.setInterval(600);
    connect(&m_playback, &QTimer::timeout, this, &VtuResultController::advance_frame);
    connect(&m_poll, &QTimer::timeout, this, &VtuResultController::finish_work);
}

VtuResultController::~VtuResultController() { cancelPending(); }

VtuResultController::FieldIdentity::FieldIdentity(const QVariantMap& field)
    : name(field.value(QStringLiteral("name")).toString()),
      pointData(field.value(QStringLiteral("pointData")).toBool()) {}

bool VtuResultController::FieldIdentity::matches(const QVariantMap& field) const {
    return name == field.value(QStringLiteral("name")).toString() &&
           pointData == field.value(QStringLiteral("pointData")).toBool();
}

QVariantList VtuResultController::fields_at(int frame) const {
    return vtu_field_catalog(ffi::project_service_vtu_fields(
        m_host->projectService(), m_host->sessionActiveDocumentId().toStdString(),
        static_cast<std::size_t>(frame)));
}

void VtuResultController::selectFrame(int frame) {
    if (frame >= 0 && frame < m_times.size() && frame != m_requestedFrame)
        request_frame(frame);
}

void VtuResultController::togglePlayback() {
    if (playing()) {
        m_playback.stop();
    } else {
        if (m_times.size() < 2)
            return;
        m_playback.start();
        const auto start = m_requestedFrame == m_times.size() - 1 ? 0 : m_requestedFrame;
        if (!m_preferredField && !m_displayed.fields.isEmpty())
            m_preferredField.emplace(m_displayed.fields.front().toMap());
        request_frame(start);
    }
    emit changed();
}

void VtuResultController::advance_frame() {
    // 读帧较慢时先等当前画面完成，再推进时间轴。
    if (m_work.valid())
        return;
    if (frame() + 1 < m_times.size()) {
        selectFrame(frame() + 1);
    } else {
        m_playback.stop();
        emit changed();
    }
}

void VtuResultController::show(int field) {
    if (field < 0 || field >= m_displayed.fields.size())
        return;
    m_preferredField.emplace(m_displayed.fields[field].toMap());
    request_frame(m_requestedFrame);
}

void VtuResultController::request_frame(int index) {
    invalidate_requests();
    m_requestedFrame = index;
    Frame requested{.fields = index == frame() ? m_displayed.fields : fields_at(index),
                    .index = index};
    if (m_preferredField) {
        const auto found = std::ranges::find_if(requested.fields, [this](const auto& field) {
            return m_preferredField->matches(field.toMap());
        });
        if (found != requested.fields.end())
            requested.field = static_cast<int>(found - requested.fields.begin());
    }

    const auto part = m_host->sessionActiveDocumentId().toStdString();
    const auto selection = m_host->sessionMeshSelection();
    const auto sequence = m_sequence;
    m_host->clearSessionError();
    if (m_host->sessionMeshSelection() != selection || m_sequence != sequence)
        return;

    if (requested.field < 0) {
        auto mesh = m_mesh;
        if (mesh && mesh->has_scalars()) {
            auto neutral = std::make_shared<visualization::SurfaceMeshSnapshot>();
            neutral->geometry = mesh->geometry;
            neutral->project_revision = mesh->project_revision;
            neutral->mesh_edges_available = mesh->mesh_edges_available;
            mesh = std::move(neutral);
        }
        present_frame(std::move(requested), std::move(mesh));
        return;
    }
    if (index == frame() && requested.field == selectedField())
        return;

    try {
        auto input = ffi::project_service_vtu_display_input(
            m_host->projectService(), part, static_cast<std::size_t>(index),
            static_cast<std::size_t>(requested.field));
        Request request{std::move(input), std::move(requested), selection};
        if (m_work.valid()) {
            // 连续选择只保留一个最新请求，等待当前 worker 退出后再启动。
            m_pending.emplace(std::move(request));
            return;
        }
        start_work(std::move(request));
    } catch (const std::exception& error) {
        fail_display(QString::fromUtf8(error.what()));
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
                    mesh->mesh_edges_available = true;
                    mesh->geometry =
                        previousGeometry && previousRevision == info.revision
                            ? std::move(previousGeometry)
                            : indexed_mesh_geometry(ffi::vtu_display_coordinates(*display),
                                                    ffi::vtu_display_triangles(*display));
                    auto& scalars = info.cell_data ? mesh->cell_scalars : mesh->point_scalars;
                    scalars.assign(values.begin(), values.end());
                    result.mesh = std::move(mesh);
                    result.frame = std::move(request.frame);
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
        fail_display(QString::fromUtf8(error.what()));
    }
}

void VtuResultController::invalidate_requests() {
    ++m_sequence;
    m_pending.reset();
    if (m_cancelled)
        m_cancelled->store(true);
}

void VtuResultController::clear() {
    const bool hadMesh = static_cast<bool>(m_mesh);
    const bool notify = hadMesh || playing() || !m_unavailableField.isEmpty();
    invalidate_requests();
    m_playback.stop();
    m_mesh.reset();
    m_scale.clear();
    m_unavailableField.clear();
    m_preferredField.reset();
    m_requestedFrame = frame();
    m_displayed.field = -1;
    if (notify)
        emit changed();
    if (hadMesh)
        m_host->notifySessionMeshChanged();
}

void VtuResultController::notifyFieldsChanged() {
    m_requestedFrame = 0;
    m_displayed = Frame{.fields = fields_at(0)};
    m_times.clear();
    const auto times = ffi::project_service_vtu_times(
        m_host->projectService(), m_host->sessionActiveDocumentId().toStdString());
    for (const auto time : times)
        m_times.append(time);
    emit timesChanged();
    emit changed();
}

void VtuResultController::cancelPending() {
    invalidate_requests();
    m_playback.stop();
    m_poll.stop();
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
        fail_display(result.error);
        return;
    }
    present_frame(std::move(result.frame), std::move(result.mesh));
}

void VtuResultController::present_frame(
    Frame frame, std::shared_ptr<const visualization::SurfaceMeshSnapshot> mesh) {
    const bool meshChanged = m_mesh != mesh;
    m_displayed = std::move(frame);
    m_mesh = std::move(mesh);
    m_scale.clear();
    m_unavailableField.clear();
    if (m_displayed.field >= 0) {
        const auto field = m_displayed.fields[m_displayed.field].toMap();
        QVariantList colors;
        for (const auto color : visualization::result_colormap(m_host->sessionResultColormapId()))
            colors.push_back(QColor::fromRgb(color));
        m_scale = {{QStringLiteral("rawName"), field.value(QStringLiteral("name"))},
                   {QStringLiteral("unit"), field.value(QStringLiteral("units"))},
                   {QStringLiteral("minimum"), m_mesh->scalar_range[0]},
                   {QStringLiteral("maximum"), m_mesh->scalar_range[1]},
                   {QStringLiteral("colors"), colors}};
    } else if (m_preferredField) {
        m_unavailableField = m_preferredField->name;
    }
    emit changed();
    if (meshChanged)
        m_host->notifySessionMeshChanged();
}

void VtuResultController::fail_display(const QString& detail) {
    m_requestedFrame = frame();
    if (playing()) {
        m_playback.stop();
        emit changed();
    }
    m_host->reportSessionError(QStringLiteral("project.import_parse_failed"),
                               QStringLiteral("validation"), detail);
}

} // namespace panta::bridge
