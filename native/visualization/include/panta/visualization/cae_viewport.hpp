/// CaeViewport：QML 中的 CAE 3D 视口（任务 007）。
///
/// 应用/QML 面：不含任何第三方渲染类型（standards/vtk.md——VTK 不是公共
/// API，后端可替换）。渲染经 ViewportBackend 适配层（V1 = VTK，实现见
/// src/vtk/），RenderScene 承载后端中立的 CPU 状态与场景修订。
/// 头文件保持自包含：QML 类型注册只解析本头，不依赖第三方头。
#pragma once

#include <QColor>
#include <QPointer>
#include <QQuickItem>
#include <QVariantList>
#include <memory>
#include <panta/visualization/mesh_source.hpp>

namespace panta::visualization {

class CaeViewport : public QQuickItem {
    Q_OBJECT
    QML_NAMED_ELEMENT(CaeViewport)
    Q_PROPERTY(QColor backgroundColor READ backgroundColor CONSTANT)
    Q_PROPERTY(QObject* meshSource READ meshSource WRITE setMeshSource NOTIFY meshSourceChanged)
    Q_PROPERTY(bool neutralGeometry READ neutralGeometry WRITE setNeutralGeometry NOTIFY
                   neutralGeometryChanged)
    Q_PROPERTY(bool gatePicking READ gatePicking WRITE setGatePicking NOTIFY gatePickingChanged)
    Q_PROPERTY(
        QVariantList gateMarkers READ gateMarkers WRITE setGateMarkers NOTIFY gateMarkersChanged)
    Q_PROPERTY(bool hasModel READ hasModel NOTIFY hasModelChanged)
    Q_PROPERTY(bool perspectiveProjection READ perspectiveProjection WRITE setPerspectiveProjection
                   NOTIFY perspectiveProjectionChanged)
    Q_PROPERTY(bool invertRotationX READ invertRotationX WRITE setInvertRotationX NOTIFY
                   invertRotationXChanged)
    Q_PROPERTY(bool invertRotationY READ invertRotationY WRITE setInvertRotationY NOTIFY
                   invertRotationYChanged)

  public:
    explicit CaeViewport(QQuickItem* parent = nullptr);
    ~CaeViewport() override;

    [[nodiscard]] QColor backgroundColor() const;
    [[nodiscard]] QObject* meshSource() const;
    void setMeshSource(QObject* source);
    [[nodiscard]] bool neutralGeometry() const;
    /// 设置普通预览网格的中性材质。结果颜色仍由网格标量决定。
    void setNeutralGeometry(bool enabled);
    [[nodiscard]] bool gatePicking() const;
    void setGatePicking(bool enabled);
    [[nodiscard]] QVariantList gateMarkers() const;
    void setGateMarkers(const QVariantList& markers);
    [[nodiscard]] bool hasModel() const;
    [[nodiscard]] bool perspectiveProjection() const;
    /// 切换临时投影模式。所有相机操作都在 GUI 线程执行。
    void setPerspectiveProjection(bool enabled);
    [[nodiscard]] bool invertRotationX() const;
    void setInvertRotationX(bool inverted);
    [[nodiscard]] bool invertRotationY() const;
    void setInvertRotationY(bool inverted);
    /// 保留观察方向，将模型适配到当前窗口。
    Q_INVOKABLE void zoomAll();
    /// 恢复默认观察方向并适配模型，保留已选投影。
    Q_INVOKABLE void resetView();

  signals:
    /// 后端完成场景构建后通知 GUI；渲染错误经 qWarning 上报，不静默。
    void sceneReady();
    void meshSourceChanged();
    void neutralGeometryChanged();
    void gatePickingChanged();
    void gateMarkersChanged();
    void hasModelChanged();
    void perspectiveProjectionChanged();
    void invertRotationXChanged();
    void invertRotationYChanged();
    void surfacePicked(double x, double y, double z);
    void gateMarkerPicked(int index);

  protected:
    void componentComplete() override;
    void geometryChange(const QRectF& new_geometry, const QRectF& old_geometry) override;

  private:
    void refresh_mesh();
    void submit_scene();
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace panta::visualization
