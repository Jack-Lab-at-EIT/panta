/// VtkViewport：VTK WebGPU 后端适配器。
///
/// 该类型只作为 QQuickItem 宿主参与布局；VTK 不进入 Qt Quick scenegraph。
/// 原生 view/layer/surface 的创建和尺寸同步由 vtk_native_surface 平台桥接完成。
#pragma once

#include <QColor>
#include <QPoint>
#include <QQuickItem>
#include <QSize>
#include <array>
#include <memory>
#include <panta/visualization/render_scene.hpp>
#include <panta/visualization/viewport_backend.hpp>

class vtkRenderWindowInteractor;

namespace panta::visualization {

class ViewportInteractionCommand;
class ViewportTestAccess;

class VtkViewport final : public QQuickItem, public ViewportBackend {
    Q_OBJECT

  public:
    explicit VtkViewport(QQuickItem* parent = nullptr);
    ~VtkViewport() override;

    QQuickItem* item() override;
    void apply_state(const RenderScene& state) override;
    [[nodiscard]] bool perspective_projection() const override;
    void set_perspective_projection(bool enabled) override;
    void fit_view(bool reset_orientation) override;

  signals:
    /// 原生 surface 与最小 VTK 场景已建立。
    void sceneInitialized();
    /// 已向 VTK 提交该场景修订的帧；不表示 GPU 队列已完成。
    void frameSubmitted(quint64 sceneRevision);
    void surfacePicked(double x, double y, double z);
    void gateMarkerPicked(int index);
    void perspectiveProjectionChanged();

  protected:
    void geometryChange(const QRectF& new_geometry, const QRectF& old_geometry) override;
    void itemChange(ItemChange change, const ItemChangeData& value) override;
#if defined(Q_OS_LINUX)
    void mousePressEvent(QMouseEvent* event) override;
    void mouseMoveEvent(QMouseEvent* event) override;
    void mouseReleaseEvent(QMouseEvent* event) override;
    void mouseUngrabEvent() override;
    void wheelEvent(QWheelEvent* event) override;
#endif

  private:
    friend class ViewportInteractionCommand;
    friend class ViewportTestAccess;

    void bind_window(QQuickWindow* window);
    void ensure_render_window();
    void schedule_refresh();
    void watch_ancestors();
    bool update_mesh_actor();
    void update_gate_actors();
    void update_gate_actor_sizes();
    void pick_gate_at(int x, int y);
#if defined(Q_OS_LINUX)
    vtkRenderWindowInteractor* pointer_interactor() const;
    bool forward_pointer_event(const QPointF& local_position, Qt::KeyboardModifiers modifiers,
                               unsigned long event_id);
#endif
    void handle_interaction_event(unsigned long event_id, vtkRenderWindowInteractor* interactor);
    void advance_camera_transition();
    void stop_camera_transition();
    /// 排队刷新时同步原生区域，仅状态/像素尺寸改变或恢复显示时提交帧。
    void sync_native_surface();
    void destroy_render_window();
    void clear_pointer_gesture();
    /// 测试只读生命周期状态，不转移 VTK 对象所有权。
    const void* test_actor_identity() const;
    bool test_has_mapper() const;
    bool test_previous_mapper_released() const;
    bool test_interaction_observers_registered() const;
    bool test_previous_window_resources_released() const;
    bool test_camera_transition_active() const;
    bool test_camera_transition_timer_active() const;
    std::array<double, 3> test_camera_position() const;
    QColor test_pixel(const QPoint& pixel) const;
    void test_left_button(const QPoint& pixel, bool pressed);
    void test_rotate(const QPoint& from, const QPoint& to);
    void test_zoom(const QPoint& pixel, bool zoom_in);
    [[nodiscard]] QPointF test_model_center_on_screen() const;
    QSize applied_pixel_size() const;
    /// 当前没有 render window、hardware window、interactor 或已接入的原生 view。
    bool test_render_resources_absent() const;
    /// 下次初始化用 Dawn 不提供的 backend 预检 adapter，走 device 失败清理。
    void test_fail_webgpu_device_initialization();
    /// 在真实 VTK 窗口中启动短时相机过渡，验证资源回收会停止 GUI 定时器。
    void test_start_camera_transition();

    struct Impl;
    std::unique_ptr<Impl> impl_;
#if defined(Q_OS_LINUX)
    int wayland_wheel_remainder_ = 0;
#endif
};

} // namespace panta::visualization
