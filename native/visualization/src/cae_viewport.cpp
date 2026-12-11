/// CaeViewport 实现：持有后端中立的 RenderScene，经 ViewportBackend
/// 适配层驱动渲染；第三方实现细节全部在 src/vtk/。
#include "mesh_source.hpp"
#include "vtk/viewport/vtk_viewport.hpp"
#include <QColor>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QRectF>
#include <QString>
#include <QVariant>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qtmetamacros.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <memory>
#include <optional>
#include <panta/visualization/cae_viewport.hpp>
#include <panta/visualization/render_scene.hpp>
#include <panta/visualization/viewport_backend.hpp>
#include <vector>

namespace panta::visualization {

struct CaeViewport::Impl {
    RenderScene scene;
    QPointer<MeshSource> mesh_source;
    QMetaObject::Connection mesh_connection;
    QMetaObject::Connection mesh_destroyed_connection;
    QVariantList gate_markers;
    std::unique_ptr<ViewportBackend> backend;
};

CaeViewport::CaeViewport(QQuickItem* parent) : QQuickItem(parent), impl_(std::make_unique<Impl>()) {
    impl_->backend = create_vtk_viewport_backend();
    if (auto* item = impl_->backend->item()) {
        item->setParentItem(this);
        // 宿主条目铺满本条目且位置恒为原点；后续只随几何变化更新尺寸。
        item->setPosition(QPointF(0, 0));
        // 具体适配器类型仅在本 cpp（模块内部）可见，公共头与 QML 面保持
        // 后端中立。
        if (auto* viewport = qobject_cast<VtkViewport*>(item)) {
            QObject::connect(viewport, &VtkViewport::sceneInitialized, this,
                             &CaeViewport::sceneReady);
            QObject::connect(viewport, &VtkViewport::surfacePicked, this,
                             &CaeViewport::surfacePicked);
            QObject::connect(viewport, &VtkViewport::gateMarkerPicked, this,
                             &CaeViewport::gateMarkerPicked);
            QObject::connect(viewport, &VtkViewport::perspectiveProjectionChanged, this,
                             &CaeViewport::perspectiveProjectionChanged);
        }
    }
}

CaeViewport::~CaeViewport() = default;

QColor CaeViewport::backgroundColor() const { return impl_->scene.background; }

bool CaeViewport::hasModel() const { return impl_->scene.mesh != nullptr; }

bool CaeViewport::perspectiveProjection() const { return impl_->backend->perspective_projection(); }

void CaeViewport::setPerspectiveProjection(bool enabled) {
    impl_->backend->set_perspective_projection(enabled);
}

bool CaeViewport::invertRotationX() const { return impl_->scene.invert_rotation_x; }

void CaeViewport::setInvertRotationX(bool inverted) {
    if (impl_->scene.invert_rotation_x != inverted) {
        impl_->scene.invert_rotation_x = inverted;
        submit_scene();
        emit invertRotationXChanged();
    }
}

bool CaeViewport::invertRotationY() const { return impl_->scene.invert_rotation_y; }

void CaeViewport::setInvertRotationY(bool inverted) {
    if (impl_->scene.invert_rotation_y != inverted) {
        impl_->scene.invert_rotation_y = inverted;
        submit_scene();
        emit invertRotationYChanged();
    }
}

void CaeViewport::zoomAll() { impl_->backend->fit_view(false); }

void CaeViewport::resetView() { impl_->backend->fit_view(true); }

QObject* CaeViewport::meshSource() const { return impl_->mesh_source; }

bool CaeViewport::neutralGeometry() const { return impl_->scene.neutral_geometry; }

void CaeViewport::setNeutralGeometry(bool enabled) {
    if (impl_->scene.neutral_geometry != enabled) {
        impl_->scene.neutral_geometry = enabled;
        submit_scene();
        emit neutralGeometryChanged();
    }
}

bool CaeViewport::gatePicking() const { return impl_->scene.gate_picking; }

void CaeViewport::setGatePicking(bool enabled) {
    if (impl_->scene.gate_picking != enabled) {
        impl_->scene.gate_picking = enabled;
        submit_scene();
        emit gatePickingChanged();
    }
}

QVariantList CaeViewport::gateMarkers() const { return impl_->gate_markers; }

void CaeViewport::setGateMarkers(const QVariantList& markers) {
    if (markers == impl_->gate_markers) {
        return;
    }
    impl_->gate_markers = markers;
    auto& scene_markers = impl_->scene.gate_markers;
    scene_markers.clear();
    int index = 0;
    for (const auto& entry : markers) {
        const auto marker = entry.toMap();
        std::array<bool, 3> coordinate_ok{};
        GateMarker gate{.index = index++,
                        .center = {marker.value(QStringLiteral("x")).toDouble(&coordinate_ok[0]),
                                   marker.value(QStringLiteral("y")).toDouble(&coordinate_ok[1]),
                                   marker.value(QStringLiteral("z")).toDouble(&coordinate_ok[2])},
                        .selected = marker.value(QStringLiteral("selected")).toBool(),
                        .selectable = marker.value(QStringLiteral("selectable")).toBool()};
        const auto finite = [](double value) { return std::isfinite(value); };
        if (std::ranges::all_of(coordinate_ok, [](bool valid) { return valid; }) &&
            std::ranges::all_of(gate.center, finite)) {
            scene_markers.push_back(gate);
        }
    }
    submit_scene();
    emit gateMarkersChanged();
}

void CaeViewport::setMeshSource(QObject* source) {
    auto* mesh_source = qobject_cast<MeshSource*>(source);
    if (impl_->mesh_source == mesh_source) {
        return;
    }
    QObject::disconnect(impl_->mesh_connection);
    QObject::disconnect(impl_->mesh_destroyed_connection);
    impl_->mesh_source = mesh_source;
    if (mesh_source != nullptr) {
        impl_->mesh_connection =
            connect(mesh_source, &MeshSource::meshChanged, this, &CaeViewport::refresh_mesh);
        impl_->mesh_destroyed_connection = connect(mesh_source, &QObject::destroyed, this, [this] {
            refresh_mesh();
            emit meshSourceChanged();
        });
    }
    refresh_mesh();
    emit meshSourceChanged();
}

void CaeViewport::refresh_mesh() {
    const bool had_model = hasModel();
    impl_->scene.mesh = impl_->mesh_source ? impl_->mesh_source->mesh_snapshot() : nullptr;
    impl_->scene.mesh_edges_visible =
        impl_->mesh_source && impl_->scene.mesh
            ? std::optional<bool>(impl_->mesh_source->mesh_edges_visible(*impl_->scene.mesh))
            : std::nullopt;
    impl_->scene.hidden_mesh_layers =
        impl_->mesh_source && impl_->scene.mesh
            ? impl_->mesh_source->hidden_mesh_layers(*impl_->scene.mesh)
            : std::vector<std::size_t>{};
    impl_->scene.result_colormap_id =
        impl_->mesh_source ? impl_->mesh_source->result_colormap_id() : QString{};
    // 占位开关只影响无网格场景；导入网格始终显示其 actor。
    impl_->scene.primitive_visible =
        impl_->scene.mesh ? impl_->mesh_source->mesh_visible(*impl_->scene.mesh)
                          : (impl_->mesh_source ? impl_->mesh_source->placeholder_visible() : true);
    submit_scene();
    if (hasModel() != had_model) {
        emit hasModelChanged();
    }
}

void CaeViewport::submit_scene() {
    ++impl_->scene.revision;
    impl_->backend->apply_state(impl_->scene);
}

void CaeViewport::componentComplete() {
    QQuickItem::componentComplete();
    // 初次状态提交后，后端在 GUI 线程创建原生 surface 和 WebGPU 管线；
    // 构建完成经 sceneReady 通知 GUI（渲染错误走 qWarning，不静默）。
    impl_->scene.revision = std::max<SceneRevision>(1, impl_->scene.revision + 1);
    impl_->backend->apply_state(impl_->scene);
}

void CaeViewport::geometryChange(const QRectF& new_geometry, const QRectF& old_geometry) {
    QQuickItem::geometryChange(new_geometry, old_geometry);
    // 后端把逻辑坐标转换为平台 surface 坐标，并按设备像素比更新 VTK
    // render window；宿主条目位置已在构造时固定为原点。
    if (auto* item = impl_->backend->item()) {
        item->setSize(new_geometry.size());
    }
}

} // namespace panta::visualization

// 将 AUTOMOC 生成的 QQuickItem 元对象留在视口中，避免无关消费者链接 Qt Quick。
#include "moc_cae_viewport.cpp"
