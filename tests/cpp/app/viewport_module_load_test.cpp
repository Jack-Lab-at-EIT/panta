#include "../../support/qt/frame_submission_capture.hpp"
/// Panta.Visualization 运行时加载测试（任务 007）：验证静态模块注册与
/// CaeViewport 类型可创建。
///
/// 默认验证无头模块加载，并在 offscreen 平台确认缺少原生 surface 时只告警一次。
/// PANTA_TEST_NATIVE_VIEWPORT=1 时在真实桌面验证帧合并、隐藏恢复、跨窗口重建、析构，
/// 以及 WebGPU adapter 不可用时的失败清理。生命周期用例不能使用 offscreen 平台。

#include "panta/visualization/mesh_source.hpp"
#include <QColor>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QLoggingCategory>
#include <QObject>
#include <QPoint>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QWheelEvent>
#include <QtCore/qnamespace.h>
#include <QtCore/qtmetamacros.h>
#include <QtLogging>
#include <QtQml/qqmlextensionplugin.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <QtTest/qtestmouse.h>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <limits>
#include <memory>
#include <panta/visualization/cae_viewport.hpp>
#include <panta/visualization/render_scene.hpp>
#include <qtenvironmentvariables.h>
#include <qtestsupport_core.h>
#include <utility>
#include <vector>
#include <viewport/vtk_viewport.hpp>

Q_IMPORT_QML_PLUGIN(Panta_VisualizationPlugin)

class TestMeshSource final : public panta::visualization::MeshSource {
  public:
    using MeshSource::MeshSource;

    std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> snapshot;
    QString colormap;
    [[nodiscard]] QString result_colormap_id() const override { return colormap; }

    [[nodiscard]] auto mesh_snapshot() const
        -> std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> override {
        return snapshot;
    }
};

namespace panta::visualization {
class ViewportTestAccess final {
  public:
    static const void* actor_identity(const VtkViewport& viewport) {
        return viewport.test_actor_identity();
    }
    static bool has_mapper(const VtkViewport& viewport) { return viewport.test_has_mapper(); }
    static bool previous_mapper_released(const VtkViewport& viewport) {
        return viewport.test_previous_mapper_released();
    }
    static bool interaction_observers_registered(const VtkViewport& viewport) {
        return viewport.test_interaction_observers_registered();
    }
    static bool previous_window_resources_released(const VtkViewport& viewport) {
        return viewport.test_previous_window_resources_released();
    }
    static bool camera_transition_active(const VtkViewport& viewport) {
        return viewport.test_camera_transition_active();
    }
    static bool camera_transition_timer_active(const VtkViewport& viewport) {
        return viewport.test_camera_transition_timer_active();
    }
    static auto camera_position(const VtkViewport& viewport) {
        return viewport.test_camera_position();
    }
    static QSize applied_pixel_size(const VtkViewport& viewport) {
        return viewport.applied_pixel_size();
    }
    static QColor sample_pixel(const VtkViewport& viewport, double x) {
        const QSize size = viewport.applied_pixel_size();
        return viewport.test_pixel({qRound(size.width() * x), size.height() / 2});
    }
    static QColor sample_pixel(const VtkViewport& viewport, const QPoint& pixel) {
        return viewport.test_pixel(pixel);
    }
    static void left_button(VtkViewport& viewport, const QPoint& pixel, bool pressed) {
        viewport.test_left_button(pixel, pressed);
    }
    static void click(VtkViewport& viewport, const QPoint& pixel) {
        left_button(viewport, pixel, true);
        left_button(viewport, pixel, false);
    }
    static void zoom(VtkViewport& viewport, const QPoint& pixel, bool zoom_in) {
        viewport.test_zoom(pixel, zoom_in);
    }
    static void rotate(VtkViewport& viewport, const QPoint& from, const QPoint& to) {
        viewport.test_rotate(from, to);
    }
    static QPointF model_center_on_screen(const VtkViewport& viewport) {
        return viewport.test_model_center_on_screen();
    }
    static void sync_surface(VtkViewport& viewport) { viewport.sync_native_surface(); }
    static void start_camera_transition(VtkViewport& viewport) {
        viewport.test_start_camera_transition();
    }
    static bool render_resources_absent(const VtkViewport& viewport) {
        return viewport.test_render_resources_absent();
    }
    static void fail_webgpu_device_initialization(VtkViewport& viewport) {
        viewport.test_fail_webgpu_device_initialization();
    }
};
} // namespace panta::visualization

class WarningCapture final {
  public:
    WarningCapture() {
        previous_active_ = active_;
        active_ = this;
        if (previous_active_ == nullptr) {
            previous_handler_ = qInstallMessageHandler(&WarningCapture::handle);
        }
    }
    ~WarningCapture() {
        active_ = previous_active_;
        if (active_ == nullptr) {
            qInstallMessageHandler(previous_handler_);
        }
    }
    WarningCapture(const WarningCapture&) = delete;
    WarningCapture& operator=(const WarningCapture&) = delete;

    int count_containing(const QString& fragment) const {
        int count = 0;
        for (const QString& message : messages_) {
            if (message.contains(fragment)) {
                ++count;
            }
        }
        return count;
    }

  private:
    static void handle(QtMsgType type, const QMessageLogContext& context, const QString& message) {
        if (type == QtWarningMsg && active_ != nullptr) {
            active_->messages_.append(message);
        }
        if (previous_handler_ != nullptr) {
            previous_handler_(type, context, message);
        }
    }

    static WarningCapture* active_;
    static QtMessageHandler previous_handler_;
    WarningCapture* previous_active_ = nullptr;
    QStringList messages_;
};

WarningCapture* WarningCapture::active_ = nullptr;
QtMessageHandler WarningCapture::previous_handler_ = nullptr;

class ViewportModuleLoadTest final : public QObject {
    Q_OBJECT

  private slots:
    void creates_cae_viewport() {
        QQmlEngine engine;
        QQmlComponent component(&engine);
        component.setData("import Panta.Visualization\nCaeViewport {}\n",
                          QUrl(QStringLiteral("qrc:///qt/qml/panta-tests/viewport-load/main.qml")));
        QVERIFY2(component.isReady(), component.errorString().toUtf8().constData());
        std::unique_ptr<QObject> object(component.create());
        QVERIFY2(object != nullptr, "CaeViewport 创建失败");
    }

    void mesh_source_destruction_clears_scene_and_notifies() {
        panta::visualization::CaeViewport viewport;
        QSignalSpy source_changed(&viewport, &panta::visualization::CaeViewport::meshSourceChanged);
        QVERIFY(source_changed.isValid());

        auto snapshot = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        const std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> snapshot_lifetime =
            snapshot;
        auto source = std::make_unique<TestMeshSource>();
        source->snapshot = std::move(snapshot);
        viewport.setMeshSource(source.get());
        QCOMPARE(source_changed.count(), 1);
        QVERIFY(!snapshot_lifetime.expired());

        source.reset();
        QVERIFY(viewport.meshSource() == nullptr);
        QCOMPARE(source_changed.count(), 2);
        QTRY_VERIFY_WITH_TIMEOUT(snapshot_lifetime.expired(), 1000);

        auto replaced_source = std::make_unique<TestMeshSource>();
        auto current_source = std::make_unique<TestMeshSource>();
        viewport.setMeshSource(replaced_source.get());
        viewport.setMeshSource(current_source.get());
        const qsizetype notification_count = source_changed.count();
        replaced_source.reset();
        QCoreApplication::processEvents();
        QCOMPARE(viewport.meshSource(), static_cast<QObject*>(current_source.get()));
        QCOMPARE(source_changed.count(), notification_count);

        current_source.reset();
        QVERIFY(viewport.meshSource() == nullptr);
        QCOMPARE(source_changed.count(), notification_count + 1);
    }

    void native_recolors_visible_result_pixels() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native pixel readback requires PANTA_TEST_NATIVE_VIEWPORT=1 and a real desktop");
        }
        QQuickWindow window;
        window.resize(320, 240);
        panta::visualization::CaeViewport viewport(window.contentItem());
        viewport.setSize(QSizeF(320, 240));
        auto* backend =
            qobject_cast<panta::visualization::VtkViewport*>(viewport.childItems().value(0));
        QVERIFY(backend);
        QSignalSpy submitted(backend, &panta::visualization::VtkViewport::frameSubmitted);
        auto geometry = std::make_shared<panta::visualization::SurfaceMeshGeometry>();
        geometry->points = {{{-1, -1, 0}}, {{1, -1, 0}}, {{1, 1, 0}}, {{-1, 1, 0}}};
        geometry->triangles = {{{0, 1, 2}}, {{0, 2, 3}}};
        auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->geometry = geometry;
        mesh->point_scalars = {0, 1, 1, 0};
        mesh->scalar_range = {0, 1};
        TestMeshSource source;
        source.snapshot = std::move(mesh);
        source.colormap = QStringLiteral("viridis");
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        submitted.clear();
        viewport.setMeshSource(&source);
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto samples = [&] {
            return std::array{
                panta::visualization::ViewportTestAccess::sample_pixel(*backend, 0.37),
                panta::visualization::ViewportTestAccess::sample_pixel(*backend, 0.63)};
        };
        // 先提交一次同几何的绘制，在已缓存纹理绑定的场景上验证首个换色帧。
        submitted.clear();
        viewport.setNeutralGeometry(true);
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto initial = samples();
        QVERIFY2(initial[1].green() > initial[1].red() + 20, qPrintable(initial[1].name()));
        submitted.clear();
        source.colormap = QStringLiteral("coolwarm");
        emit source.meshChanged();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto changed = samples();
        qInfo() << "WebGPU spatial result pixels:" << initial[0].name() << initial[1].name() << "->"
                << changed[0].name() << changed[1].name();
        QVERIFY2(changed[1].red() > changed[1].green() + 20, qPrintable(changed[1].name()));
        QVERIFY2(changed[0].blue() > changed[0].red() + 20, qPrintable(changed[0].name()));
        QVERIFY(changed[0] != initial[0] && changed[1] != initial[1]);

        constexpr double nan = std::numeric_limits<double>::quiet_NaN();
        auto cells = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        cells->geometry = geometry;
        cells->cell_scalars = {1, nan};
        cells->scalar_range = {0, 1};
        source.snapshot = std::move(cells);
        submitted.clear();
        emit source.meshChanged();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto cell_colors = samples();
        QVERIFY2(std::abs(cell_colors[0].red() - cell_colors[0].blue()) < 12,
                 qPrintable(cell_colors[0].name()));
        QVERIFY2(cell_colors[1].red() > cell_colors[1].blue() + 20,
                 qPrintable(cell_colors[1].name()));

        auto next_frame =
            std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*source.snapshot);
        next_frame->cell_scalars = {0, nan};
        source.snapshot = std::move(next_frame);
        submitted.clear();
        emit source.meshChanged();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto updated_cells = samples();
        QCOMPARE(updated_cells[0], cell_colors[0]);
        QVERIFY2(updated_cells[1].blue() > updated_cells[1].red() + 20,
                 qPrintable(updated_cells[1].name()));

        QSignalSpy picked(&viewport, &panta::visualization::CaeViewport::surfacePicked);
        viewport.setGatePicking(true);
        const auto pixels = panta::visualization::ViewportTestAccess::applied_pixel_size(*backend);
        const QPoint on_surface(qRound(pixels.width() * 0.63), pixels.height() / 2);
        panta::visualization::ViewportTestAccess::click(*backend, on_surface);
        QCOMPARE(picked.count(), 1);
        const auto hit = picked.takeFirst();
        QVERIFY(hit[0].toDouble() > 0.0 && hit[0].toDouble() < 1.0);
        QVERIFY(std::abs(hit[1].toDouble()) < 0.03);
        QCOMPARE(hit[2].toDouble(), 0.0);
    }

    void native_floating_navigation_draws_and_routes_clicks() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP(
                "Native overlay readback requires PANTA_TEST_NATIVE_VIEWPORT=1 and a real desktop");
        }
        using panta::visualization::ViewportTestAccess;
        using panta::visualization::VtkViewport;
        QQuickWindow window;
        window.resize(400, 300);
        panta::visualization::CaeViewport viewport(window.contentItem());
        viewport.setSize(QSizeF(400, 300));
        auto* backend = qobject_cast<VtkViewport*>(viewport.childItems().value(0));
        QVERIFY(backend);
        QSignalSpy submitted(backend, &VtkViewport::frameSubmitted);
        QSignalSpy changed(&viewport,
                           &panta::visualization::CaeViewport::perspectiveProjectionChanged);
        auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{-1, -1, 1}},   {{1, -1, 1}},   {{0, 1, 1}},
                          {{-1, -1, -10}}, {{1, -1, -10}}, {{0, 1, -10}}};
        TestMeshSource source;
        source.snapshot = std::move(mesh);
        viewport.setMeshSource(&source);
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QVERIFY(viewport.perspectiveProjection());

        const QSize pixels = ViewportTestAccess::applied_pixel_size(*backend);
        const double dpr = window.devicePixelRatio();
        const int center_x = pixels.width() - qRound(27 * dpr);
        const int center_y = pixels.height() / 2;
        const QPoint middle_face(pixels.width() - qRound(36 * dpr), center_y);
        const QPoint bottom_face(middle_face.x(), center_y - qRound(36 * dpr));
        const QPoint scene_sample(pixels.width() - qRound(50 * dpr), center_y);
        const auto selected_color = ViewportTestAccess::sample_pixel(*backend, middle_face);
        const auto unselected_color = ViewportTestAccess::sample_pixel(*backend, bottom_face);
        QVERIFY(selected_color.isValid() && unselected_color.isValid());
        QVERIFY(selected_color != unselected_color);
        const auto initial_position = ViewportTestAccess::camera_position(*backend);
        const auto initial_adjacent = ViewportTestAccess::sample_pixel(*backend, scene_sample);
        submitted.clear();
        for (int i = 0; i < 16; ++i) {
            ViewportTestAccess::zoom(*backend, {pixels.width() / 2, center_y}, true);
        }
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        // 放大后的近表面占满右侧。悬浮层须出现在它前方，且按钮之间仍能看到模型。
        QVERIFY(ViewportTestAccess::sample_pixel(*backend, scene_sample) != initial_adjacent);
        QCOMPARE(ViewportTestAccess::sample_pixel(*backend, middle_face), selected_color);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), initial_position);
        submitted.clear();
        ViewportTestAccess::click(*backend, {center_x, center_y - qRound(36 * dpr)});
        QVERIFY(!viewport.perspectiveProjection());
        QCOMPARE(changed.count(), 1);
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto deselected_perspective = ViewportTestAccess::sample_pixel(*backend, middle_face);
        QVERIFY(deselected_perspective.isValid());
        QVERIFY(deselected_perspective != selected_color);
        QCOMPARE(ViewportTestAccess::sample_pixel(*backend, bottom_face), selected_color);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), initial_position);

        ViewportTestAccess::start_camera_transition(*backend);
        QTRY_VERIFY(!ViewportTestAccess::camera_transition_active(*backend));
        submitted.clear();
        viewport.zoomAll();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto fitted_position = ViewportTestAccess::camera_position(*backend);
        QVERIFY(fitted_position[0] > 0.0 && std::abs(fitted_position[2] + 4.5) < 1e-8);

        submitted.clear();
        ViewportTestAccess::click(*backend, {center_x, center_y + qRound(36 * dpr)});
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), initial_position);
        QVERIFY(!viewport.perspectiveProjection());
        QCOMPARE(ViewportTestAccess::sample_pixel(*backend, bottom_face), selected_color);
        QCOMPARE(ViewportTestAccess::sample_pixel(*backend, middle_face), unselected_color);

        submitted.clear();
        ViewportTestAccess::click(*backend, {center_x, center_y});
        QVERIFY(viewport.perspectiveProjection());
        QCOMPARE(changed.count(), 2);
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::sample_pixel(*backend, middle_face), selected_color);
        QCOMPARE(ViewportTestAccess::sample_pixel(*backend, bottom_face), unselected_color);
    }

    void native_interpolates_cad_normals_on_the_same_geometry() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native CAD shading requires PANTA_TEST_NATIVE_VIEWPORT=1");
        }
        using panta::visualization::ViewportTestAccess;
        using panta::visualization::VtkViewport;
        QQuickWindow window;
        window.resize(400, 300);
        panta::visualization::CaeViewport viewport(window.contentItem());
        viewport.setSize(QSizeF(400, 300));
        auto* backend = qobject_cast<VtkViewport*>(viewport.childItems().value(0));
        QVERIFY(backend);
        QSignalSpy submitted(backend, &VtkViewport::frameSubmitted);
        auto flat = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        flat->vertices = {{{-1, -1, 0}}, {{1, -1, 0}}, {{1, 1, 0}},
                          {{-1, -1, 0}}, {{1, 1, 0}},  {{-1, 1, 0}}};
        TestMeshSource source;
        source.snapshot = flat;
        viewport.setMeshSource(&source);
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);

        const auto camera = ViewportTestAccess::camera_position(*backend);
        const auto sample = [&backend](double x) {
            return ViewportTestAccess::sample_pixel(*backend, x);
        };
        const auto flat_left = sample(0.33);
        const auto flat_right = sample(0.67);
        QVERIFY(flat_left.isValid() && flat_right.isValid());
        QVERIFY(std::abs(flat_left.redF() - flat_right.redF()) < 0.08);

        // 模拟曲面沿显示面片转向，在共享的对角线上保持相同角点法线。
        auto curved = std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*flat);
        curved->corner_normals = {{{0, 0, 1}}, {{1, 0, 0}}, {{1, 0, 0}},
                                  {{0, 0, 1}}, {{1, 0, 0}}, {{0, 0, 1}}};
        submitted.clear();
        source.snapshot = std::move(curved);
        emit source.meshChanged();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), camera);
        const auto curved_left = sample(0.33);
        const auto curved_right = sample(0.67);
        QVERIFY(curved_left.isValid() && curved_right.isValid());
        QVERIFY(curved_left.redF() - curved_right.redF() > 0.10);
    }

    void native_zoom_uses_current_cursor_and_fit_recenters() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native cursor zoom requires PANTA_TEST_NATIVE_VIEWPORT=1");
        }
        using panta::visualization::ViewportTestAccess;
        using panta::visualization::VtkViewport;
        QQuickWindow window;
        window.resize(400, 300);
        panta::visualization::CaeViewport viewport(window.contentItem());
        viewport.setSize(QSizeF(400, 300));
        auto* backend = qobject_cast<VtkViewport*>(viewport.childItems().value(0));
        QVERIFY(backend);
        QSignalSpy submitted(backend, &VtkViewport::frameSubmitted);
        auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{-1, -1, 0}}, {{1, -1, 0}}, {{0, 1, 0}}};
        TestMeshSource source;
        source.snapshot = std::move(mesh);
        viewport.setMeshSource(&source);
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);

        const QSize pixels = ViewportTestAccess::applied_pixel_size(*backend);
        const QPointF center(pixels.width() * 0.5, pixels.height() * 0.5);
        const QPoint zoom_in_at(pixels.width() * 3 / 4, pixels.height() / 4);
        const QPoint zoom_out_at(pixels.width() / 4, pixels.height() * 3 / 4);
        const auto model_center = [&] {
            return ViewportTestAccess::model_center_on_screen(*backend);
        };
        // CPU 投影到 framebuffer 的误差允许千分之一像素。
        const auto near_pixel = [](const QPointF& actual, const QPointF& expected) {
            return (actual - expected).manhattanLength() < 0.001;
        };
        for (bool perspective : {true, false}) {
            if (viewport.perspectiveProjection() != perspective) {
                submitted.clear();
                viewport.setPerspectiveProjection(perspective);
                QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            }
            QVERIFY(near_pixel(model_center(), center));
            const QPointF zoomed_in = zoom_in_at + (center - zoom_in_at) * 1.15;
            // 该像素在原三角形上方，缩放后由移到鼠标对侧的三角形尖端覆盖。
            const QPoint sample(qRound(zoomed_in.x()), qRound(pixels.height() * 0.96));
            const auto background = ViewportTestAccess::sample_pixel(*backend, sample);
            QVERIFY(background.isValid());
            submitted.clear();
            ViewportTestAccess::zoom(*backend, zoom_in_at, true);
            QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            QVERIFY(near_pixel(model_center(), zoomed_in));
            const auto zoomed_pixel = ViewportTestAccess::sample_pixel(*backend, sample);
            QVERIFY2(zoomed_pixel.isValid(), "Could not read the zoomed frame pixel");
            QVERIFY(zoomed_pixel != background);

            submitted.clear();
            ViewportTestAccess::zoom(*backend, zoom_out_at, false);
            QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            QVERIFY(near_pixel(model_center(), zoom_out_at + (zoomed_in - zoom_out_at) / 1.15));

            submitted.clear();
            viewport.zoomAll();
            QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            QVERIFY(near_pixel(model_center(), center));
            QCOMPARE(ViewportTestAccess::sample_pixel(*backend, sample), background);

            submitted.clear();
            ViewportTestAccess::zoom(*backend, zoom_in_at, true);
            QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            submitted.clear();
            viewport.resetView();
            QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            QVERIFY(near_pixel(model_center(), center));
            QCOMPARE(viewport.perspectiveProjection(), perspective);
        }
    }

    void native_right_drag_respects_each_rotation_inversion() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native rotation preferences require PANTA_TEST_NATIVE_VIEWPORT=1");
        }
        using panta::visualization::ViewportTestAccess;
        using panta::visualization::VtkViewport;
        QQuickWindow window;
        window.resize(400, 300);
        panta::visualization::CaeViewport viewport(window.contentItem());
        viewport.setSize(QSizeF(400, 300));
        auto* backend = qobject_cast<VtkViewport*>(viewport.childItems().value(0));
        QVERIFY(backend);
        QSignalSpy submitted(backend, &VtkViewport::frameSubmitted);
        auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{-1, -1, 0}}, {{1, -1, 0}}, {{0, 1, 0}}};
        TestMeshSource source;
        source.snapshot = std::move(mesh);
        viewport.setMeshSource(&source);
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);

        const QSize pixels = ViewportTestAccess::applied_pixel_size(*backend);
        const QPoint start(pixels.width() / 2, pixels.height() / 2);
        const QPoint end = start + QPoint(24, 16);
        const auto position = [&] { return ViewportTestAccess::camera_position(*backend); };
        ViewportTestAccess::rotate(*backend, start, end);
        const auto default_drag = position();
        QVERIFY(std::abs(default_drag[0]) > 0.1);
        QVERIFY(std::abs(default_drag[1]) > 0.1);
        for (const auto [invert_x, invert_y] :
             {std::array{true, false}, std::array{false, true}, std::array{true, true}}) {
            submitted.clear();
            viewport.resetView();
            QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
            viewport.setInvertRotationX(invert_x);
            viewport.setInvertRotationY(invert_y);
            // 同一拖动在默认焦点平面上按所选轴镜像，保留另外两轴的双精度位置。
            ViewportTestAccess::rotate(*backend, start, end);
            const auto inverted_drag = position();
            QVERIFY(std::abs(inverted_drag[0] - (invert_x ? -default_drag[0] : default_drag[0])) <
                    1e-8);
            QVERIFY(std::abs(inverted_drag[1] - (invert_y ? -default_drag[1] : default_drag[1])) <
                    1e-8);
            QVERIFY(std::abs(inverted_drag[2] - default_drag[2]) < 1e-8);
        }
    }

    void wayland_routes_window_pointer_events_to_vtk() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT") ||
            !QGuiApplication::platformName().startsWith(QStringLiteral("wayland"))) {
            QSKIP("Wayland window input requires PANTA_TEST_NATIVE_VIEWPORT=1 on Wayland");
        }
        using panta::visualization::ViewportTestAccess;
        using panta::visualization::VtkViewport;
        QQuickWindow window;
        window.resize(420, 320);
        VtkViewport viewport(window.contentItem());
        viewport.setPosition(QPointF(10, 10));
        viewport.setSize(QSizeF(400, 300));
        const QPoint center(210, 160);
        QSignalSpy submitted(&viewport, &VtkViewport::frameSubmitted);
        QSignalSpy picked(&viewport, &VtkViewport::surfacePicked);
        auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->vertices = {{{-1, -1, 0}}, {{1, -1, 0}}, {{0, 1, 0}}};
        panta::visualization::RenderScene scene;
        scene.mesh = std::move(mesh);
        scene.gate_picking = true;
        viewport.apply_state(scene);
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);

        QTest::mouseClick(&window, Qt::LeftButton, Qt::NoModifier, center);
        QCOMPARE(picked.count(), 1);
        QCOMPARE(picked.first().at(2).toDouble(), 0.0);

        const auto original = ViewportTestAccess::camera_position(viewport);
        submitted.clear();
        const QPoint end = center + QPoint(28, 18);
        QTest::mousePress(&window, Qt::RightButton, Qt::NoModifier, center);
        QTest::mouseMove(&window, end);
        QTest::mouseRelease(&window, Qt::RightButton, Qt::NoModifier, end);
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto rotated = ViewportTestAccess::camera_position(viewport);
        QVERIFY(rotated != original);

        submitted.clear();
        QTest::mouseMove(&window, center);
        QCOMPARE(ViewportTestAccess::camera_position(viewport), rotated);
        const auto projected_center = ViewportTestAccess::model_center_on_screen(viewport);
        const auto send_wheel = [&](int delta) {
            const QPoint cursor = center + QPoint(50, 30);
            QWheelEvent wheel(QPointF(cursor), QPointF(window.mapToGlobal(cursor)), QPoint(),
                              QPoint(0, delta), Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase,
                              false);
            QCoreApplication::sendEvent(&window, &wheel);
            QVERIFY(wheel.isAccepted());
        };
        // 两段高精度增量合并为一个滚轮步长。
        send_wheel(60);
        QCOMPARE(ViewportTestAccess::model_center_on_screen(viewport), projected_center);
        send_wheel(60);
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QVERIFY(ViewportTestAccess::model_center_on_screen(viewport) != projected_center);
    }

    void native_preserves_camera_commands_across_result_frames() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Result frame navigation requires PANTA_TEST_NATIVE_VIEWPORT=1");
        }
        using panta::visualization::ViewportTestAccess;
        using panta::visualization::VtkViewport;
        QQuickWindow window;
        window.resize(400, 300);
        panta::visualization::CaeViewport viewport(window.contentItem());
        viewport.setSize(QSizeF(400, 300));
        auto* backend = qobject_cast<VtkViewport*>(viewport.childItems().value(0));
        QVERIFY(backend);
        QSignalSpy submitted(backend, &VtkViewport::frameSubmitted);
        auto geometry = std::make_shared<panta::visualization::SurfaceMeshGeometry>();
        geometry->points = {{{-3, -1, 0}}, {{3, -1, 0}}, {{0, 1, 0}}};
        geometry->triangles = {{{0, 1, 2}}};
        auto mesh = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        mesh->geometry = geometry;
        mesh->point_scalars = {0.25, 0.5, 0.75};
        mesh->scalar_range = {0.0, 1.0};
        TestMeshSource source;
        source.snapshot = std::move(mesh);
        viewport.setMeshSource(&source);
        window.show();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto front = ViewportTestAccess::camera_position(*backend);

        // 同一几何的下一帧仅用新标量替换显示快照。
        const auto next_result_frame = [&source] {
            auto next =
                std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*source.snapshot);
            next->point_scalars.front() = 1.0 - next->point_scalars.front();
            source.snapshot = std::move(next);
            emit source.meshChanged();
        };

        ViewportTestAccess::start_camera_transition(*backend);
        QTRY_VERIFY(!ViewportTestAccess::camera_transition_active(*backend));
        const auto side = ViewportTestAccess::camera_position(*backend);
        submitted.clear();
        viewport.zoomAll();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        const auto fitted_side = ViewportTestAccess::camera_position(*backend);
        QVERIFY(fitted_side != front && fitted_side != side);

        submitted.clear();
        viewport.resetView();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), front);
        ViewportTestAccess::start_camera_transition(*backend);
        QTRY_VERIFY(!ViewportTestAccess::camera_transition_active(*backend));
        QCOMPARE(ViewportTestAccess::camera_position(*backend), side);

        // Ribbon 请求和结果帧在同一次原生刷新前到达。
        submitted.clear();
        viewport.zoomAll();
        next_result_frame();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), fitted_side);

        const QSize pixels = ViewportTestAccess::applied_pixel_size(*backend);
        const double dpr = window.devicePixelRatio();
        const QPoint reset_button(pixels.width() - qRound(27 * dpr),
                                  pixels.height() / 2 + qRound(36 * dpr));
        submitted.clear();
        ViewportTestAccess::left_button(*backend, reset_button, true);
        next_result_frame();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), fitted_side);
        submitted.clear();
        ViewportTestAccess::left_button(*backend, reset_button, false);
        next_result_frame();
        QTRY_VERIFY_WITH_TIMEOUT(!submitted.empty(), 10000);
        QCOMPARE(ViewportTestAccess::camera_position(*backend), front);

        // 即使包围盒未变，换了几何也要在刷新前取消按住的按钮。
        const QPoint orthographic_button(reset_button.x(), pixels.height() / 2 - qRound(36 * dpr));
        ViewportTestAccess::left_button(*backend, orthographic_button, true);
        auto replacement =
            std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*source.snapshot);
        auto changed_geometry =
            std::make_shared<panta::visualization::SurfaceMeshGeometry>(*replacement->geometry);
        changed_geometry->points.back()[0] = 0.25;
        replacement->geometry = std::move(changed_geometry);
        source.snapshot = std::move(replacement);
        emit source.meshChanged();
        ViewportTestAccess::left_button(*backend, orthographic_button, false);
        QVERIFY(viewport.perspectiveProjection());
    }

    void native_refresh_and_mesh_snapshot_lifecycle() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native GPU lifecycle requires PANTA_TEST_NATIVE_VIEWPORT=1 and a real desktop");
        }
        panta::test::FrameSubmissionCapture capture;
        QQuickWindow first;
        first.resize(480, 360);
        QQuickItem parent(first.contentItem());
        panta::visualization::VtkViewport viewport(&parent);
        viewport.setSize(QSizeF(400, 300));
        QSignalSpy submitted(&viewport, &panta::visualization::VtkViewport::frameSubmitted);
        QSignalSpy initialized(&viewport, &panta::visualization::VtkViewport::sceneInitialized);
        // 先消费尚未显示时的刷新，验证构造时已有窗口归属仍能监听后续 show。
        QCoreApplication::processEvents();
        first.show();
        QTRY_COMPARE_WITH_TIMEOUT(initialized.count(), 1, 10000);
        const qreal dpr = first.devicePixelRatio();
        qInfo() << "Native viewport test DPR:" << dpr;
        const QByteArray expected_dpr = qgetenv("PANTA_TEST_EXPECTED_DPR");
        if (!expected_dpr.isEmpty()) {
            QCOMPARE(dpr, expected_dpr.toDouble());
        }
        QCOMPARE(panta::visualization::ViewportTestAccess::applied_pixel_size(viewport),
                 QSize(qRound(viewport.width() * dpr), qRound(viewport.height() * dpr)));
        QTest::qWait(100);
        capture.reset();
        submitted.clear();
        panta::visualization::RenderScene scene;
        for (int i = 0; i < 100; ++i) {
            scene.revision = i + 1;
            scene.background = QColor(i, 80, 160);
            viewport.apply_state(scene);
            viewport.setWidth(400 + i);
        }
        QTest::qWait(100);
        QCOMPARE(capture.count(), 1);
        QCOMPARE(submitted.count(), 1);
        QCOMPARE(submitted.at(0).at(0).toULongLong(), qulonglong{100});

        auto snapshot = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        snapshot->vertices = {{{0.0, 0.0, 0.0}, {1.0, 0.0, 0.0}, {0.0, 1.0, 0.0}}};
        const std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> snapshot_lifetime =
            snapshot;
        scene.mesh = snapshot;
        snapshot.reset();
        ++scene.revision;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
        QVERIFY(!snapshot_lifetime.expired());
        const void* actor_identity =
            panta::visualization::ViewportTestAccess::actor_identity(viewport);
        QVERIFY(actor_identity != nullptr);
        QVERIFY(panta::visualization::ViewportTestAccess::has_mapper(viewport));
        QVERIFY(
            panta::visualization::ViewportTestAccess::interaction_observers_registered(viewport));

        // 完成 Fill 后只改变预览材质。相同网格也要独立提交一帧。
        scene.neutral_geometry = true;
        ++scene.revision;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
        QCOMPARE(panta::visualization::ViewportTestAccess::actor_identity(viewport),
                 actor_identity);

        std::vector<std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot>> old_snapshots;
        old_snapshots.push_back(snapshot_lifetime);
        for (int cycle = 0; cycle < 12; ++cycle) {
            auto next = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
            const double x = static_cast<double>(cycle + 1);
            next->vertices = {{{x, 0.0, 0.0}, {x + 1.0, 0.0, 0.0}, {x, 1.0, 0.0}}};
            old_snapshots.emplace_back(next);
            scene.mesh = std::move(next);
            ++scene.revision;
            capture.reset();
            viewport.apply_state(scene);
            QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
            QCOMPARE(panta::visualization::ViewportTestAccess::actor_identity(viewport),
                     actor_identity);
            QVERIFY(panta::visualization::ViewportTestAccess::previous_mapper_released(viewport));
            QVERIFY(panta::visualization::ViewportTestAccess::has_mapper(viewport));
            QVERIFY(panta::visualization::ViewportTestAccess::interaction_observers_registered(
                viewport));
            for (std::size_t index = 0; index + 1 < old_snapshots.size(); ++index) {
                QVERIFY(old_snapshots[index].expired());
            }
        }

        auto result = std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*scene.mesh);
        result->point_scalars = {0.0, 10.0, 20.0};
        result->scalar_range = {0.0, 100.0};
        scene.mesh = std::move(result);
        scene.result_colormap_id = QStringLiteral("Blues");
        ++scene.revision;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
        const auto front = panta::visualization::ViewportTestAccess::camera_position(viewport);
        panta::visualization::ViewportTestAccess::start_camera_transition(viewport);
        QTRY_VERIFY(!panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
        const auto rotated = panta::visualization::ViewportTestAccess::camera_position(viewport);
        QVERIFY(rotated != front);

        scene.result_colormap_id = QStringLiteral("cividis");
        ++scene.revision;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
        QCOMPARE(panta::visualization::ViewportTestAccess::camera_position(viewport), rotated);

        // 播放更新有自己的网格快照，但同一模型的旋转、缩放和位置应保留。
        auto next_frame = std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*scene.mesh);
        next_frame->point_scalars = {40.0, 50.0, 60.0};
        scene.mesh = std::move(next_frame);
        ++scene.revision;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
        QCOMPARE(panta::visualization::ViewportTestAccess::camera_position(viewport), rotated);

        auto widened = std::make_shared<panta::visualization::SurfaceMeshSnapshot>(*scene.mesh);
        widened->vertices[1][0] += 1.0;
        scene.mesh = std::move(widened);
        ++scene.revision;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);
        QVERIFY(panta::visualization::ViewportTestAccess::camera_position(viewport) != rotated);
    }

    void native_visibility_minimize_and_window_reparent_lifecycle() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native GPU lifecycle requires PANTA_TEST_NATIVE_VIEWPORT=1 and a real desktop");
        }
        panta::test::FrameSubmissionCapture capture;
        QQuickWindow first;
        QQuickWindow second;
        first.resize(480, 360);
        second.resize(480, 360);
        QQuickItem parent(first.contentItem());
        panta::visualization::VtkViewport viewport(&parent);
        viewport.setSize(QSizeF(400, 300));
        QSignalSpy initialized(&viewport, &panta::visualization::VtkViewport::sceneInitialized);
        QCoreApplication::processEvents();
        first.show();
        QTRY_COMPARE_WITH_TIMEOUT(initialized.count(), 1, 10000);

        panta::visualization::RenderScene scene;
        auto snapshot = std::make_shared<panta::visualization::SurfaceMeshSnapshot>();
        snapshot->vertices = {{{0.0, 0.0, 0.0}, {2.0, 0.0, 0.0}, {0.0, 1.0, 0.0}}};
        const std::weak_ptr<const panta::visualization::SurfaceMeshSnapshot> frame_lifetime =
            snapshot;
        scene.mesh = std::move(snapshot);
        scene.revision = 1;
        capture.reset();
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);

        panta::visualization::ViewportTestAccess::start_camera_transition(viewport);
        QVERIFY(panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
        QVERIFY(panta::visualization::ViewportTestAccess::camera_transition_timer_active(viewport));
        viewport.setVisible(false);
        QVERIFY(!panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
        QVERIFY(
            !panta::visualization::ViewportTestAccess::camera_transition_timer_active(viewport));
        scene.mesh.reset();
        ++scene.revision;
        viewport.apply_state(scene);
        QTRY_VERIFY_WITH_TIMEOUT(frame_lifetime.expired(), 5000);
        QVERIFY(panta::visualization::ViewportTestAccess::previous_mapper_released(viewport));
        capture.reset();
        viewport.setVisible(true);
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);

        capture.reset();
        panta::visualization::ViewportTestAccess::start_camera_transition(viewport);
        first.showMinimized();
        QTRY_VERIFY_WITH_TIMEOUT(first.visibility() == QWindow::Minimized, 10000);
        QVERIFY(!panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
        QVERIFY(
            !panta::visualization::ViewportTestAccess::camera_transition_timer_active(viewport));
        const QColor previous_background = scene.background;
        const bool wayland = QGuiApplication::platformName().startsWith(QStringLiteral("wayland"));
        if (wayland) {
            // Wayland 可在下一次事件分发恢复 Windowed，先检查 Qt 报告 Minimized 时的刷新。
            capture.reset();
            scene.background = QColor(QStringLiteral("#374151"));
            ++scene.revision;
            viewport.apply_state(scene);
            panta::visualization::ViewportTestAccess::sync_surface(viewport);
        } else {
            QTest::qWait(100);
        }
        QCOMPARE(capture.count(), 0);
        capture.reset();
        first.showNormal();
        if (wayland) {
            scene.background = previous_background;
            ++scene.revision;
            viewport.apply_state(scene);
        }
        QTRY_VERIFY_WITH_TIMEOUT(capture.count() > 0, 10000);

        capture.reset();
        viewport.apply_state(scene);
        ++scene.revision;
        viewport.apply_state(scene);
        parent.setPosition(QPointF(20, 10));
        QTest::qWait(100);
        QCOMPARE(capture.count(), 0);
        QCOMPARE(capture.surface_sync_count(), 1);

        viewport.setVisible(false);
        scene.primitive_visible = false;
        ++scene.revision;
        viewport.apply_state(scene);
        QTest::qWait(100);
        QCOMPARE(capture.count(), 0);
        QVERIFY(!panta::visualization::ViewportTestAccess::has_mapper(viewport));
        QVERIFY(panta::visualization::ViewportTestAccess::previous_mapper_released(viewport));
        viewport.setVisible(true);
        QTest::qWait(100);
        QCOMPARE(capture.count(), 1);
        QVERIFY(!panta::visualization::ViewportTestAccess::has_mapper(viewport));

        capture.reset();
        const qreal width = viewport.width();
        viewport.setWidth(0);
        QTest::qWait(100);
        QCOMPARE(capture.count(), 0);
        viewport.setWidth(width);
        QTest::qWait(100);
        QCOMPARE(capture.count(), 1);

        capture.reset();
        scene.primitive_visible = true;
        ++scene.revision;
        viewport.apply_state(scene);
        QTRY_COMPARE_WITH_TIMEOUT(capture.count(), 1, 10000);
        QVERIFY(panta::visualization::ViewportTestAccess::has_mapper(viewport));

        panta::visualization::ViewportTestAccess::start_camera_transition(viewport);
        QVERIFY(panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
        QVERIFY(panta::visualization::ViewportTestAccess::camera_transition_timer_active(viewport));
        second.show();
        parent.setParentItem(second.contentItem());
        QVERIFY(!panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
        QVERIFY(
            !panta::visualization::ViewportTestAccess::camera_transition_timer_active(viewport));
        QTRY_COMPARE_WITH_TIMEOUT(initialized.count(), 2, 10000);
        QVERIFY(
            panta::visualization::ViewportTestAccess::previous_window_resources_released(viewport));
        // 原窗口关闭后新宿主仍可更新；排队刷新在条目析构后不会再执行。
        first.close();
        viewport.setWidth(420);
    }

    void reports_missing_native_surface_once() {
        if (QGuiApplication::platformName() != QStringLiteral("offscreen")) {
            QSKIP("Missing native surface is reported on the offscreen platform");
        }
        WarningCapture warnings;
        QQuickWindow window;
        window.resize(320, 240);
        QQuickItem parent(window.contentItem());
        panta::visualization::VtkViewport viewport(&parent);
        viewport.setSize(QSizeF(200, 150));
        QSignalSpy initialized(&viewport, &panta::visualization::VtkViewport::sceneInitialized);
        window.show();
        QVERIFY(window.isVisible());
        viewport.apply_state({});
        QCoreApplication::processEvents();
        viewport.apply_state({});
        QCoreApplication::processEvents();
        QCOMPARE(initialized.count(), 0);
        QCOMPARE(warnings.count_containing(
                     QStringLiteral("offscreen 平台没有原生 surface，跳过 WebGPU 视口初始化")),
                 1);
        QVERIFY(panta::visualization::ViewportTestAccess::render_resources_absent(viewport));
    }

    void reports_webgpu_device_initialization_failure() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("WebGPU device failure requires PANTA_TEST_NATIVE_VIEWPORT=1 and a real desktop");
        }
        if (QGuiApplication::platformName() == QStringLiteral("offscreen")) {
            QSKIP("WebGPU device failure requires a native surface platform");
        }
        WarningCapture warnings;
        QQuickWindow window;
        window.resize(320, 240);
        QQuickItem parent(window.contentItem());
        panta::visualization::VtkViewport viewport(&parent);
        panta::visualization::ViewportTestAccess::fail_webgpu_device_initialization(viewport);
        viewport.setSize(QSizeF(200, 150));
        QSignalSpy initialized(&viewport, &panta::visualization::VtkViewport::sceneInitialized);
        window.show();
        QVERIFY(window.isVisible());
        QTRY_COMPARE_WITH_TIMEOUT(
            warnings.count_containing(QStringLiteral("VTK WebGPU device 初始化失败")), 1, 10000);
        viewport.apply_state({});
        QCoreApplication::processEvents();
        QCOMPARE(initialized.count(), 0);
        QCOMPARE(warnings.count_containing(QStringLiteral("VTK WebGPU device 初始化失败")), 1);
        QVERIFY(panta::visualization::ViewportTestAccess::render_resources_absent(viewport));
        QVERIFY(
            panta::visualization::ViewportTestAccess::previous_window_resources_released(viewport));
    }

    void destroys_attached_viewport_with_pending_refresh() {
        QQuickWindow window;
        window.resize(320, 240);
        {
            panta::visualization::VtkViewport viewport(window.contentItem());
            viewport.setSize(QSizeF(200, 100));
            viewport.apply_state({});
            if (qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
                QSignalSpy initialized(&viewport,
                                       &panta::visualization::VtkViewport::sceneInitialized);
                window.show();
                QTRY_COMPARE_WITH_TIMEOUT(initialized.count(), 1, 10000);
                panta::visualization::ViewportTestAccess::start_camera_transition(viewport);
                QVERIFY(
                    panta::visualization::ViewportTestAccess::camera_transition_active(viewport));
                QVERIFY(panta::visualization::ViewportTestAccess::camera_transition_timer_active(
                    viewport));
            }
            panta::visualization::RenderScene changed_scene;
            changed_scene.revision = 1;
            viewport.apply_state(changed_scene);
        }
        // 基类析构的 windowChanged 与待执行的刷新都不得访问已释放的 Impl。
        QTest::qWait(50);
    }
};

QTEST_MAIN(ViewportModuleLoadTest)
#include "viewport_module_load_test.moc"
