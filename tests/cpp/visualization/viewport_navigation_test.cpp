// 视口导航的无窗口行为测试；1e-8 容差覆盖双精度姿态转换的舍入误差。
#include "navigation/viewport_camera.hpp"
#include "navigation/viewport_input.hpp"
#include "navigation/viewport_navigation_overlay.hpp"
#include <QtCore/qtmetamacros.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <array>
#include <cmath>
#include <numbers>
#include <vtkCamera.h>
#include <vtkCommand.h>
#include <vtkNew.h>
#include <vtkRenderWindow.h>
#include <vtkRenderer.h>

class ViewportNavigationTest final : public QObject {
    Q_OBJECT

  private slots:
    void maps_viewport_buttons_to_separate_actions() {
        using Action = panta::visualization::ViewportInputAction;
        using panta::visualization::classify_viewport_input;
        QCOMPARE(classify_viewport_input(vtkCommand::LeftButtonPressEvent, false),
                 Action::PressCube);
        QCOMPARE(classify_viewport_input(vtkCommand::LeftButtonReleaseEvent, false),
                 Action::ReleaseCube);
        QCOMPARE(classify_viewport_input(vtkCommand::RightButtonPressEvent, false),
                 Action::BeginRotation);
        QCOMPARE(classify_viewport_input(vtkCommand::RightButtonReleaseEvent, true),
                 Action::EndRotation);
        QCOMPARE(classify_viewport_input(vtkCommand::MouseMoveEvent, false), Action::Ignore);
        QCOMPARE(classify_viewport_input(vtkCommand::MouseMoveEvent, true), Action::MoveRotation);
        QCOMPARE(classify_viewport_input(vtkCommand::MouseWheelForwardEvent, false),
                 Action::ZoomIn);
        QCOMPARE(classify_viewport_input(vtkCommand::MouseWheelBackwardEvent, false),
                 Action::ZoomOut);
    }

    void zoom_keeps_the_cursor_ray_and_camera_pose_in_both_projections() {
        using panta::visualization::ViewportCamera;
        for (bool parallel : {false, true}) {
            vtkNew<vtkCamera> camera;
            vtkNew<vtkRenderWindow> window;
            vtkNew<vtkRenderer> renderer;
            window->AddRenderer(renderer);
            window->SetSize(800, 600);
            renderer->SetActiveCamera(camera);
            camera->SetPosition(4.0, 6.0, 15.0);
            camera->SetFocalPoint(1.0, 2.0, 3.0);
            camera->SetClippingRange(4.0, 20.0);
            ViewportCamera::set_parallel_projection(camera, parallel);
            constexpr double x = 600.0;
            constexpr double y = 225.0;
            const auto world_at_depth = [&](double depth) {
                renderer->SetDisplayPoint(x, y, depth);
                renderer->DisplayToWorld();
                const auto* world = renderer->GetWorldPoint();
                return std::array{world[0], world[1], world[2], world[3]};
            };
            const auto near_point = world_at_depth(0.2);
            const auto far_point = world_at_depth(0.8);
            const auto zoom = [&](bool zoom_in) {
                ViewportCamera::zoom(camera, zoom_in, 0.5, -0.25);
            };
            const auto stays_under_cursor = [&](const auto& world) {
                renderer->SetWorldPoint(world.data());
                renderer->WorldToDisplay();
                const auto* display = renderer->GetDisplayPoint();
                return std::abs(display[0] - x) < 1e-8 && std::abs(display[1] - y) < 1e-8;
            };
            const auto visible_half_height = [&] {
                return parallel
                           ? camera->GetParallelScale()
                           : 13.0 * std::tan(camera->GetViewAngle() * std::numbers::pi / 360.0);
            };
            const double initial = visible_half_height();
            zoom(true);
            QVERIFY(std::abs(visible_half_height() * 1.15 - initial) < 1e-8);
            QVERIFY(stays_under_cursor(near_point));
            QVERIFY(stays_under_cursor(far_point));
            zoom(false);
            QVERIFY(std::abs(visible_half_height() - initial) < 1e-8);
            QVERIFY(stays_under_cursor(near_point));
            QVERIFY(stays_under_cursor(far_point));
            for (const bool zoom_in : {true, false}) {
                for (int step = 0; step < 1000; ++step) {
                    zoom(zoom_in);
                }
                const double limit = visible_half_height();
                QVERIFY(std::isfinite(limit) && limit > 0.0);
                zoom(zoom_in);
                QVERIFY(std::abs(limit - visible_half_height()) < 1e-8);
                QVERIFY(stays_under_cursor(near_point));
                QVERIFY(stays_under_cursor(far_point));
                const auto* position = camera->GetPosition();
                const auto* focus = camera->GetFocalPoint();
                QCOMPARE((std::array{position[0], position[1], position[2]}),
                         (std::array{4.0, 6.0, 15.0}));
                QCOMPARE((std::array{focus[0], focus[1], focus[2]}), (std::array{1.0, 2.0, 3.0}));
                QCOMPARE(camera->GetClippingRange()[0], 4.0);
                QCOMPARE(camera->GetClippingRange()[1], 20.0);
            }
        }
    }

    void projection_toggle_preserves_the_focal_plane_magnification() {
        using panta::visualization::ViewportCamera;
        vtkNew<vtkCamera> camera;
        camera->SetPosition(0.0, 0.0, 75.0);
        camera->SetViewAngle(42.0);
        ViewportCamera::set_parallel_projection(camera, true);
        QVERIFY(camera->GetParallelProjection());
        QVERIFY(std::abs(camera->GetParallelScale() -
                         75.0 * std::tan(21.0 * std::numbers::pi / 180.0)) < 1e-8);
        ViewportCamera::set_parallel_projection(camera, false);
        QVERIFY(!camera->GetParallelProjection());
        QVERIFY(std::abs(camera->GetViewAngle() - 42.0) < 1e-8);
        QCOMPARE(camera->GetPosition()[2], 75.0);
    }

    void floating_controls_follow_framebuffer_coordinates() {
        using panta::visualization::NavigationButton;
        vtkNew<vtkRenderWindow> window;
        panta::visualization::ViewportNavigationOverlay overlay;
        overlay.attach(window);
        overlay.update({1200, 800}, 2.0, true, true);
        QVERIFY(overlay.button_at(1150, 472) == NavigationButton::ResetView);
        QVERIFY(overlay.button_at(1150, 396) == NavigationButton::Perspective);
        QVERIFY(overlay.button_at(1150, 328) == NavigationButton::Orthographic);
        QVERIFY(!overlay.button_at(1150, 434));
        QVERIFY(!overlay.button_at(1190, 396));
        overlay.update({1200, 800}, 2.0, false, true);
        QVERIFY(!overlay.button_at(1150, 396));
        overlay.detach(window);
    }

    void interpolates_camera_pose_and_retargets_without_a_jump() {
        vtkNew<vtkCamera> camera;
        camera->SetPosition(0.0, 0.0, 10.0);
        camera->SetFocalPoint(0.0, 0.0, 0.0);
        camera->SetViewUp(0.0, 1.0, 0.0);

        const panta::visualization::CameraFrame right_frame{{1.0, 0.0, 0.0}, {0.0, 0.0, 1.0}};
        const std::array<double, 3> target_focal = {2.0, 0.0, 0.0};
        panta::visualization::ViewportCameraTransition transition;
        QVERIFY(transition.start(camera, right_frame, target_focal));
        const auto original = panta::visualization::ViewportCamera::capture(camera);

        panta::visualization::ViewportCamera::apply(camera, transition.pose_at(0.0, 260.0));
        double position[3];
        camera->GetPosition(position);
        QVERIFY(std::abs(position[0]) < 1e-8);
        QVERIFY(std::abs(position[1]) < 1e-8);
        QVERIFY(std::abs(position[2] - 10.0) < 1e-8);

        const auto middle = transition.pose_at(130.0, 260.0);
        QCOMPARE(middle.focal_point[0], 1.0);
        QCOMPARE(middle.focal_point[1], 0.0);
        QCOMPARE(middle.focal_point[2], 0.0);
        QCOMPARE(middle.distance, original.distance);
        panta::visualization::ViewportCamera::apply(camera, middle);
        camera->GetPosition(position);
        QVERIFY(std::abs(camera->GetDistance() - original.distance) < 1e-8);
        QVERIFY(position[0] > middle.focal_point[0]);
        QVERIFY(position[2] > middle.focal_point[2]);

        const auto first_endpoint = transition.pose_at(260.0, 260.0);
        vtkNew<vtkCamera> endpoint_camera;
        panta::visualization::ViewportCamera::apply(endpoint_camera, first_endpoint);
        double focal_point[3];
        endpoint_camera->GetFocalPoint(focal_point);
        QCOMPARE(focal_point[0], 2.0);
        QCOMPARE(focal_point[1], 0.0);
        QCOMPARE(focal_point[2], 0.0);
        endpoint_camera->GetPosition(position);
        QVERIFY(std::abs(position[0] - (2.0 + original.distance)) < 1e-8);
        QVERIFY(std::abs(position[1]) < 1e-8);
        QVERIFY(std::abs(position[2]) < 1e-8);

        // 新目标在旧过渡中途到来时，零时刻必须与屏幕上当前相机姿态重合。
        const panta::visualization::CameraFrame back_frame{{0.0, 0.0, -1.0}, {0.0, 0.0, 1.0}};
        const std::array<double, 3> new_focal = {0.0, 3.0, 0.0};
        QVERIFY(transition.start(camera, back_frame, new_focal));
        const auto retarget_start = panta::visualization::ViewportCamera::capture(camera);
        panta::visualization::ViewportCamera::apply(camera, transition.pose_at(0.0, 260.0));
        camera->GetPosition(position);
        vtkNew<vtkCamera> expected_camera;
        panta::visualization::ViewportCamera::apply(expected_camera, retarget_start);
        double expected_position[3];
        expected_camera->GetPosition(expected_position);
        for (int axis = 0; axis < 3; ++axis) {
            QVERIFY(std::abs(position[axis] - expected_position[axis]) < 1e-8);
        }
        camera->GetFocalPoint(focal_point);
        for (int axis = 0; axis < 3; ++axis) {
            QCOMPARE(focal_point[axis], retarget_start.focal_point[axis]);
        }
        QVERIFY(transition.active());
        transition.cancel();
        QVERIFY(!transition.active());
    }

    void reaches_all_six_directions_without_crossing_the_focus() {
        using panta::visualization::CameraFrame;
        using panta::visualization::ViewportCamera;
        const std::array frames = {
            CameraFrame{{1, 0, 0}, {0, 0, 1}}, CameraFrame{{-1, 0, 0}, {0, 0, 1}},
            CameraFrame{{0, 1, 0}, {0, 0, 1}}, CameraFrame{{0, -1, 0}, {0, 0, 1}},
            CameraFrame{{0, 0, 1}, {0, 1, 0}}, CameraFrame{{0, 0, -1}, {0, 1, 0}}};
        for (const auto& frame : frames) {
            vtkNew<vtkCamera> camera;
            camera->SetPosition(0, 0, 10);
            const auto start = ViewportCamera::capture(camera);
            const auto target = ViewportCamera::make_target(frame, {0, 0, 0}, 10);
            for (int step = 0; step <= 20; ++step) {
                ViewportCamera::apply(camera,
                                      ViewportCamera::interpolate(start, target, step / 20.0));
                QVERIFY(std::abs(camera->GetDistance() - 10) < 1e-8);
            }
            for (int axis = 0; axis < 3; ++axis) {
                QVERIFY(std::abs(camera->GetPosition()[axis] - frame.backward[axis] * 10) < 1e-8);
                QVERIFY(std::abs(camera->GetViewUp()[axis] - frame.view_up[axis]) < 1e-8);
            }
            panta::visualization::ViewportCameraTransition transition;
            QVERIFY(!transition.start(camera, frame, {0, 0, 0}));
            QVERIFY(!transition.active());
        }
    }
};

QTEST_APPLESS_MAIN(ViewportNavigationTest)
#include "viewport_navigation_test.moc"
