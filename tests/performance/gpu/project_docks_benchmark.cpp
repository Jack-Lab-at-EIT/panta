// 开发侧硬件渲染基准；默认离屏完成与 GPU 时间戳，可选真实窗口呈现。
#include "../../support/qml/analysis_sequence_helpers.hpp"
#include "../../support/qml/quick_item_helpers.hpp"
#include "../support/benchmark_statistics.hpp"
#include "../support/offscreen_quick_renderer.hpp"
#include <QByteArray>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QGuiApplication>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickGraphicsConfiguration>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSGRendererInterface>
#include <QSize>
#include <QSizeF>
#include <QString>
#include <QTimer>
#include <QUrl>
#include <QtCore/qcontainerfwd.h>
#include <QtCore/qlogging.h>
#include <QtCore/qnamespace.h>
#include <QtCore/qobjectdefs.h>
#include <QtCore/qtmetamacros.h>
#include <QtGui/qtestsupport_gui.h>
#include <QtQml/qqmlextensionplugin.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <icon_provider.hpp>
#include <memory>
#include <qtenvironmentvariables.h>
#include <rhi/qrhi.h>
#include <vector>

Q_IMPORT_QML_PLUGIN(Panta_ShellPlugin)

namespace {

constexpr int kFrameCountPerSample = 60;
constexpr int kSampleCount = 3;
constexpr int kWarmupFrameCount = 30;
constexpr std::array kItemCounts = {0, 1, 100, 1000};
// 1000px 窗口中前 3 个页签始终可见；切换必须触发实际可见内容更新。
constexpr int kVisibleDocumentSwitchCount = 3;

enum class Panels : std::uint8_t {
    Empty,
    Tasks,
    Layers,
    Both,
    ApplicationBackstage,
    DocTabs,
    Controls,
    MeshTool,
    ViewRibbon,
    AnalysisSequence
};
enum class TabWorkload : std::uint8_t { Static, Switch, CloseReopen };

struct Scenario {
    const char* name;
    Panels panels;
    int item_count;
    TabWorkload tab_workload = TabWorkload::Static;
};

QStringList make_names(int count) {
    QStringList names;
    names.reserve(count);
    for (int index = 0; index < count; ++index) {
        names.append(QStringLiteral("part_%1.stl").arg(index));
    }
    return names;
}

const char* graphics_api_name(QSGRendererInterface::GraphicsApi api) {
    switch (api) {
    case QSGRendererInterface::Unknown:
        return "Unknown";
    case QSGRendererInterface::Software:
        return "Software";
    case QSGRendererInterface::OpenGL:
        return "OpenGL";
    case QSGRendererInterface::Direct3D11:
        return "Direct3D11";
    case QSGRendererInterface::Vulkan:
        return "Vulkan";
    case QSGRendererInterface::Metal:
        return "Metal";
    case QSGRendererInterface::Null:
        return "Null";
    case QSGRendererInterface::OpenVG:
        return "OpenVG";
    case QSGRendererInterface::Direct3D12:
        return "Direct3D12";
    }
    return "Other";
}

} // namespace

class ProjectDocksGpuBenchmark final : public QObject {
    Q_OBJECT

  private:
    QQmlEngine m_engine;
    QVariantList m_analysisSequences;
    const bool m_presentation = qgetenv("PANTA_BENCHMARK_PRESENTATION") == "1";
    // 渲染线程回调访问这些状态；窗口先析构并停线程，状态随后释放。
    panta::test::FrameAnimationDriver m_animationDriver;
    std::atomic<double> m_presentedGpuMs{0};
    std::atomic_bool m_deviceChecked{false};
    std::atomic_bool m_hardwareDevice{false};
    std::unique_ptr<panta::test::OffscreenQuickRenderer> m_offscreen{
        m_presentation ? nullptr : std::make_unique<panta::test::OffscreenQuickRenderer>()};
    std::unique_ptr<QQuickWindow> m_visibleWindow{m_presentation ? std::make_unique<QQuickWindow>()
                                                                 : nullptr};
    QQuickWindow& m_window = m_offscreen ? m_offscreen->window() : *m_visibleWindow;
    std::vector<double> m_gpuTimes;
    QQmlComponent m_emptyComponent{&m_engine};
    QQmlComponent m_controlsComponent{
        &m_engine, QUrl(QStringLiteral("qrc:/panta-benchmark/ControlGallery.qml"))};
    QQmlComponent m_tasksComponent{
        &m_engine, QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/SidebarPanel.qml"))};
    QQmlComponent m_layersComponent{
        &m_engine, QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/LayersPanel.qml"))};
    QQmlComponent m_analysisSequenceComponent{
        &m_engine,
        QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/AnalysisSequencePanel.qml"))};
    QQmlComponent m_meshToolComponent{
        &m_engine, QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/MeshToolPanel.qml"))};
    QQmlComponent m_viewRibbonComponent{
        &m_engine, QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Panels/Ribbon/ViewRibbon.qml"))};
    QQmlComponent m_documentTabBarComponent{
        &m_engine,
        QUrl(QStringLiteral("qrc:/qt/qml/Panta/Shell/Components/Composites/DocumentTabBar.qml"))};
    QQmlComponent m_backstageComponent{&m_engine};

    QObject* create(QQmlComponent& component, const QVariantMap& properties, QObject& owner,
                    const QPoint& position, const QSize& size) {
        QObject* object = component.createWithInitialProperties(properties);
        if (object == nullptr) {
            QTest::qFail(qPrintable(component.errorString()), __FILE__, __LINE__);
            return nullptr;
        }
        object->setParent(&owner);
        if (auto* item = qobject_cast<QQuickItem*>(object)) {
            item->setPosition(QPointF(position));
            item->setWidth(size.width());
            item->setHeight(size.height());
            item->setParentItem(m_window.contentItem());
        }
        return object;
    }

    std::vector<double> measure_frames(int frame_count,
                                       const std::function<void()>& before_update = {},
                                       bool warmup = false) {
        QElapsedTimer clock;
        if (m_offscreen) {
            std::vector<double> completion_times;
            completion_times.reserve(frame_count);
            for (int frame = 0; frame < frame_count; ++frame) {
                QCoreApplication::processEvents();
                const auto timing = m_offscreen->render([&] {
                    if (before_update) {
                        before_update();
                    }
                    m_animationDriver.advance();
                });
                completion_times.push_back(timing.completionMs);
                if (m_offscreen->deviceLost()) {
                    QTest::qFail("Graphics device lost during offscreen rendering", __FILE__,
                                 __LINE__);
                    return {};
                }
                // 初始化帧可能尚无时间戳；正式样本必须取得有效 GPU 完成时间。
                if (!warmup && (!std::isfinite(timing.gpuMs) || timing.gpuMs <= 0)) {
                    QTest::qFail("A completed GPU timestamp was not available", __FILE__, __LINE__);
                    return {};
                }
                m_gpuTimes.push_back(timing.gpuMs);
            }
            return completion_times;
        }
        clock.start();
        qint64 previous_frame = -1;
        std::vector<double> intervals;
        intervals.reserve(frame_count);
        QEventLoop loop;
        const auto connection = connect(
            &m_window, &QQuickWindow::frameSwapped, &loop,
            [&] {
                const qint64 now = clock.nsecsElapsed();
                if (previous_frame >= 0) {
                    intervals.push_back(static_cast<double>(now - previous_frame) / 1.0e6);
                    const double gpu_ms = m_presentedGpuMs.load();
                    // swapchain 流水线的时间戳可能尚未就绪，只统计已完成观测。
                    if (std::isfinite(gpu_ms) && gpu_ms > 0) {
                        m_gpuTimes.push_back(gpu_ms);
                    }
                }
                previous_frame = now;
                if (static_cast<int>(intervals.size()) >= frame_count) {
                    loop.quit();
                } else {
                    if (before_update) {
                        before_update();
                    }
                    m_window.update();
                }
            },
            Qt::QueuedConnection);
        QTimer::singleShot(15000, &loop, &QEventLoop::quit);
        m_window.update();
        loop.exec();
        disconnect(connection);
        if (static_cast<int>(intervals.size()) != frame_count) {
            QTest::qFail("Timed out waiting for the requested number of presented frames", __FILE__,
                         __LINE__);
            return {};
        }
        return intervals;
    }

    void run_scenario(const Scenario& scenario, const char* api_name) {
        if (m_presentation) {
            m_window.raise();
            m_window.requestActivate();
            QVERIFY2(QTest::qWaitForWindowActive(&m_window),
                     "Presentation benchmark requires an active visible window");
        }
        QObject owner;
        const QStringList names = make_names(scenario.item_count);
        const QVariantMap names_property{{QStringLiteral("importedPartNames"), names}};
        QQuickItem* tasks_item = nullptr;
        QQuickItem* layers_item = nullptr;
        QQuickItem* document_bar = nullptr;
        QVariantList documents;
        if (scenario.panels == Panels::DocTabs) {
            for (int index = 0; index < scenario.item_count; ++index) {
                documents.append(
                    QVariantMap{{QStringLiteral("id"), QStringLiteral("doc-%1").arg(index)},
                                {QStringLiteral("kind"), QStringLiteral("import")},
                                {QStringLiteral("state"), QStringLiteral("ready")},
                                {QStringLiteral("title"), QStringLiteral("part_%1.stl").arg(index)},
                                {QStringLiteral("message"), QString{}}});
            }
            document_bar = qobject_cast<QQuickItem*>(
                create(m_documentTabBarComponent,
                       QVariantMap{{QStringLiteral("documents"), documents},
                                   {QStringLiteral("activeDocumentId"), QStringLiteral("doc-0")}},
                       owner, QPoint(0, 0), QSize(1000, 39)));
        } else if (scenario.panels == Panels::Empty) {
            create(m_emptyComponent, {}, owner, QPoint(0, 0), QSize(440, 700));
        } else if (scenario.panels == Panels::AnalysisSequence) {
            create(m_analysisSequenceComponent,
                   QVariantMap{{QStringLiteral("sequences"), m_analysisSequences}}, owner,
                   QPoint(0, 0), QSize(440, 320));
        } else if (scenario.panels == Panels::Controls) {
            create(m_controlsComponent,
                   QVariantMap{{QStringLiteral("itemCount"), scenario.item_count}}, owner,
                   QPoint(0, 0), QSize(1000, 700));
        } else if (scenario.panels == Panels::MeshTool) {
            create(m_meshToolComponent, {}, owner, QPoint(0, 0), QSize(440, 700));
        } else if (scenario.panels == Panels::ViewRibbon) {
            const bool has_model = scenario.item_count > 0;
            auto* ribbon = qobject_cast<QQuickItem*>(create(
                m_viewRibbonComponent, {{QStringLiteral("cameraNavigationAvailable"), has_model}},
                owner, QPoint(0, 0), QSize(1000, 95)));
            QVERIFY(ribbon != nullptr);
            auto* reset = visual_item(ribbon, QStringLiteral("ribbon-reset-view"));
            QVERIFY(reset != nullptr);
            QCOMPARE(reset->isEnabled(), has_model);
        } else if (scenario.panels == Panels::ApplicationBackstage) {
            QObject* root =
                create(m_backstageComponent, QVariantMap{{QStringLiteral("recentProjects"), names}},
                       owner, QPoint(0, 0), QSize(1000, 700));
            QVERIFY(root != nullptr);
            QObject* popup = root->findChild<QObject*>(QStringLiteral("applicationBackstage"));
            QVERIFY(popup != nullptr);
            QVERIFY(QMetaObject::invokeMethod(popup, "open"));
            QCoreApplication::processEvents(QEventLoop::AllEvents, 50);
            QVERIFY(popup->property("visible").toBool());
        } else {
            if (scenario.panels == Panels::Tasks || scenario.panels == Panels::Both) {
                QVariantMap properties = names_property;
                properties.insert(QStringLiteral("projectOpen"), true);
                properties.insert(QStringLiteral("projectName"), QStringLiteral("benchmark"));
                tasks_item = qobject_cast<QQuickItem*>(
                    create(m_tasksComponent, properties, owner, QPoint(0, 0),
                           QSize(440, scenario.panels == Panels::Both ? 420 : 700)));
            }
            if (scenario.panels == Panels::Layers || scenario.panels == Panels::Both) {
                layers_item = qobject_cast<QQuickItem*>(
                    create(m_layersComponent, names_property, owner,
                           QPoint(0, scenario.panels == Panels::Both ? 420 : 0),
                           QSize(440, scenario.panels == Panels::Both ? 280 : 700)));
            }
        }
        QCoreApplication::processEvents(QEventLoop::AllEvents, 50);
        if (scenario.panels == Panels::DocTabs) {
            QVERIFY(document_bar != nullptr);
            QCOMPARE(static_cast<int>(
                         visual_items(document_bar, QStringLiteral("documentTabClose")).size()),
                     scenario.item_count);
            if (measure_frames(kWarmupFrameCount, {}, true).size() != kWarmupFrameCount) {
                QTest::qFail("Incomplete warmup frame batch", __FILE__, __LINE__);
                return;
            }
            m_gpuTimes.clear();
            const QVariantList reduced_documents = documents.mid(1);
            int update_index = 0;
            const auto update_tabs = [&] {
                if (scenario.tab_workload == TabWorkload::Switch) {
                    document_bar->setProperty(
                        "activeDocumentId",
                        QStringLiteral("doc-%1").arg(update_index % kVisibleDocumentSwitchCount));
                } else if (scenario.tab_workload == TabWorkload::CloseReopen) {
                    const bool close_first = update_index % 2 == 0;
                    document_bar->setProperty("documents",
                                              close_first ? reduced_documents : documents);
                    document_bar->setProperty("activeDocumentId", close_first
                                                                      ? QStringLiteral("doc-1")
                                                                      : QStringLiteral("doc-0"));
                }
                ++update_index;
            };
            std::vector<double> intervals;
            intervals.reserve(static_cast<std::size_t>(kFrameCountPerSample) * kSampleCount);
            for (int sample = 0; sample < kSampleCount; ++sample) {
                const auto sample_intervals = measure_frames(
                    kFrameCountPerSample, scenario.tab_workload == TabWorkload::Static
                                              ? std::function<void()>{}
                                              : std::function<void()>{update_tabs});
                if (sample_intervals.size() != kFrameCountPerSample) {
                    QTest::qFail("Incomplete frame timing sample batch", __FILE__, __LINE__);
                    return;
                }
                intervals.insert(intervals.end(), sample_intervals.begin(), sample_intervals.end());
            }
            if (scenario.tab_workload != TabWorkload::Static) {
                QCOMPARE(update_index, kFrameCountPerSample * kSampleCount);
            }
            if (scenario.tab_workload == TabWorkload::CloseReopen) {
                QCOMPARE(document_bar->property("documents").toList().size(), scenario.item_count);
                QCOMPARE(document_bar->property("activeDocumentId").toString(),
                         QStringLiteral("doc-0"));
            }
            const auto summary = panta::test::summarize_timings(intervals);
            if (!summary) {
                QTest::qFail("Invalid frame timing samples", __FILE__, __LINE__);
                return;
            }
            if (!report_gpu_times(scenario, api_name)) {
                return;
            }
            qInfo().nospace() << "QML "
                              << (m_presentation ? "frame presentation" : "offscreen completion")
                              << " (" << api_name << ", " << scenario.name << ", "
                              << scenario.item_count << " document tabs, " << kSampleCount << " x "
                              << kFrameCountPerSample
                              << " frames; p50/p95 ms per frame): " << summary->p50 << "/"
                              << summary->p95;
            return;
        }
        QCOMPARE(static_cast<int>(owner.children().size()),
                 scenario.panels == Panels::Both ? 2 : 1);
        QQuickItem* tree = tasks_item == nullptr
                               ? nullptr
                               : visual_item(tasks_item, QStringLiteral("projectTreeSection"));
        QCOMPARE(tree == nullptr ? 0 : tree->property("count").toInt(),
                 scenario.panels == Panels::Tasks || scenario.panels == Panels::Both
                     ? scenario.item_count
                     : 0);
        QQuickItem* tab_row = layers_item == nullptr
                                  ? nullptr
                                  : visual_item(layers_item, QStringLiteral("layersTabRow"));
        QCOMPARE(tab_row != nullptr && tab_row->property("visible").toBool(),
                 (scenario.panels == Panels::Layers || scenario.panels == Panels::Both) &&
                     scenario.item_count > 0);

        if (measure_frames(kWarmupFrameCount, {}, true).size() != kWarmupFrameCount) {
            QTest::qFail("Incomplete warmup frame batch", __FILE__, __LINE__);
            return;
        }
        // 虚拟列表在 polish/预热后才补齐可视行；以正式采样时的负载报告和断言。
        const int realized_rows =
            scenario.panels == Panels::ApplicationBackstage
                ? static_cast<int>(
                      visual_items(m_window.contentItem(), QStringLiteral("recentProjectDelegate"))
                          .size())
            : tasks_item == nullptr
                ? 0
                : static_cast<int>(
                      visual_items(tasks_item, QStringLiteral("importedPartEntry")).size());
        QVERIFY(realized_rows <= scenario.item_count);
        if ((scenario.panels == Panels::Tasks || scenario.panels == Panels::Both ||
             scenario.panels == Panels::ApplicationBackstage) &&
            scenario.item_count > 0) {
            QVERIFY(realized_rows > 0);
        }
        if (tree != nullptr && scenario.item_count > 0) {
            const auto rows = visual_items(tasks_item, QStringLiteral("importedPartEntry"));
            QVERIFY(tree->width() > 0 && tree->height() > 0);
            QVERIFY(!rows.isEmpty() && rows.front()->height() > 0);
            auto* header = tree->property("headerItem").value<QQuickItem*>();
            const double visible_height =
                tree->height() - (header == nullptr ? 0 : header->height());
            const int visible_rows = std::clamp(
                static_cast<int>(visible_height / rows.front()->height()), 1, scenario.item_count);
            QVERIFY2(realized_rows >= visible_rows,
                     "Virtual list did not realize its visible workload");
        }
        m_gpuTimes.clear();
        std::vector<double> intervals;
        intervals.reserve(static_cast<std::size_t>(kFrameCountPerSample) * kSampleCount);
        for (int sample = 0; sample < kSampleCount; ++sample) {
            const auto sample_intervals = measure_frames(kFrameCountPerSample);
            if (sample_intervals.size() != kFrameCountPerSample) {
                QTest::qFail("Incomplete frame timing sample batch", __FILE__, __LINE__);
                return;
            }
            intervals.insert(intervals.end(), sample_intervals.begin(), sample_intervals.end());
        }
        const auto summary = panta::test::summarize_timings(intervals);
        if (!summary) {
            QTest::qFail("Invalid frame timing samples", __FILE__, __LINE__);
            return;
        }
        if (!report_gpu_times(scenario, api_name)) {
            return;
        }
        qInfo().nospace() << "QML "
                          << (m_presentation ? "frame presentation" : "offscreen completion")
                          << " (" << api_name << ", " << scenario.name << ", "
                          << scenario.item_count << " imported items, " << kSampleCount << " x "
                          << kFrameCountPerSample << " frames; realized task rows " << realized_rows
                          << "; p50/p95 ms per frame): " << summary->p50 << "/" << summary->p95;
    }

    bool report_gpu_times(const Scenario& scenario, const char* api_name) {
        if (m_gpuTimes.empty()) {
            QTest::qFail("No completed GPU timestamp observations were available", __FILE__,
                         __LINE__);
            return false;
        }
        const auto summary = panta::test::summarize_timings(m_gpuTimes);
        if (!summary) {
            QTest::qFail("Invalid frame timing samples", __FILE__, __LINE__);
            return false;
        }
        qInfo().nospace() << "QML GPU timestamp (" << api_name << ", " << scenario.name << ", "
                          << scenario.item_count << " items; completed observations "
                          << m_gpuTimes.size() << "/" << kSampleCount * kFrameCountPerSample
                          << "; p50/p95 ms): " << summary->p50 << "/" << summary->p95;
        return true;
    }

  private slots:
    void initTestCase() {
        if (m_offscreen) {
            m_animationDriver.install();
        }
        panta::install_icon_provider(m_engine);
        m_analysisSequences = analysis_sequence_catalog();
        m_emptyComponent.setData(QByteArrayLiteral("import QtQuick\nItem {}"),
                                 QUrl(QStringLiteral("qrc:/benchmark/Empty.qml")));
        QVERIFY(m_emptyComponent.isReady());
        QVERIFY2(m_controlsComponent.isReady(), qPrintable(m_controlsComponent.errorString()));
        QVERIFY2(m_tasksComponent.isReady(), qPrintable(m_tasksComponent.errorString()));
        QVERIFY2(m_layersComponent.isReady(), qPrintable(m_layersComponent.errorString()));
        QVERIFY2(m_meshToolComponent.isReady(), qPrintable(m_meshToolComponent.errorString()));
        m_backstageComponent.setData(
            QByteArrayLiteral(
                "import QtQuick\n"
                "import QtQuick.Controls\n"
                "import Panta.Shell\n"
                "Item {\n"
                "  id: host; property var recentProjects: []\n"
                "  ApplicationBackstage { id: backstage; objectName: 'applicationBackstage'; "
                "recentProjects: host.recentProjects }\n"
                "}\n"),
            QUrl(QStringLiteral("qrc:/benchmark/ApplicationBackstageScene.qml")));
        QVERIFY2(m_backstageComponent.isReady(), qPrintable(m_backstageComponent.errorString()));

        m_window.resize(1000, 700);
        qInfo() << "Render size:" << m_window.size() << "DPR:" << m_window.devicePixelRatio();
        if (m_offscreen) {
            const QString error =
                m_offscreen->initialize(m_window.size(), m_window.devicePixelRatio());
            QVERIFY2(error.isEmpty(), qPrintable(error));
            QCOMPARE(m_window.contentItem()->size(), QSizeF(m_window.size()));
            qInfo() << "Offscreen GPU device:" << m_offscreen->deviceName();
            return;
        }
        if (QGuiApplication::platformName() == QStringLiteral("offscreen") ||
            QGuiApplication::platformName() == QStringLiteral("minimal")) {
            QFAIL("GPU frame benchmark requires a visible native graphics session");
        }
        QQuickGraphicsConfiguration config;
        config.setTimestamps(true);
        m_window.setGraphicsConfiguration(config);
        // swapchain 时间戳在渲染线程读取，原子值供 GUI 线程统计已完成帧。
        connect(
            &m_window, &QQuickWindow::afterFrameEnd, &m_window,
            [this] {
                auto* rhi = static_cast<QRhi*>(m_window.rendererInterface()->getResource(
                    &m_window, QSGRendererInterface::RhiResource));
                if (rhi != nullptr) {
                    const auto type = rhi->driverInfo().deviceType;
                    m_hardwareDevice.store(type == QRhiDriverInfo::IntegratedDevice ||
                                           type == QRhiDriverInfo::DiscreteDevice ||
                                           type == QRhiDriverInfo::ExternalDevice);
                    m_deviceChecked.store(true);
                }
                auto* swapchain =
                    static_cast<QRhiSwapChain*>(m_window.rendererInterface()->getResource(
                        &m_window, QSGRendererInterface::RhiSwapchainResource));
                if (swapchain != nullptr) {
                    m_presentedGpuMs.store(
                        swapchain->currentFrameCommandBuffer()->lastCompletedGpuTime() * 1000.0);
                }
            },
            Qt::DirectConnection);
        m_window.show();
        QVERIFY2(QTest::qWaitForWindowExposed(&m_window),
                 "Native benchmark window was not exposed");
        const auto api = m_window.rendererInterface()->graphicsApi();
        if (api == QSGRendererInterface::Unknown || api == QSGRendererInterface::Software ||
            api == QSGRendererInterface::Null) {
            QFAIL("A hardware-backed Qt Quick renderer is not available");
        }
        QTRY_VERIFY_WITH_TIMEOUT(m_deviceChecked.load(), 10000);
        QVERIFY2(m_hardwareDevice.load(), "An identifiable hardware GPU is required");
    }

    void measures_frame_rendering_ablation() {
        std::vector<Scenario> cases{
            {"empty", Panels::Empty, 0},
            {"document tabs static", Panels::DocTabs, 1},
            {"document tabs static", Panels::DocTabs, 8},
            {"document tabs static", Panels::DocTabs, 24},
            {"document tabs switch", Panels::DocTabs, 8, TabWorkload::Switch},
            {"document tabs switch", Panels::DocTabs, 24, TabWorkload::Switch},
            {"document tabs close/reopen", Panels::DocTabs, 8, TabWorkload::CloseReopen},
            {"document tabs close/reopen", Panels::DocTabs, 24, TabWorkload::CloseReopen}};
        if (!qEnvironmentVariableIsSet("PANTA_BENCHMARK_DOCUMENT_TABS_ONLY")) {
            for (const int item_count : {0, 8, 100}) {
                cases.push_back(
                    {"application backstage", Panels::ApplicationBackstage, item_count});
            }
            for (const int item_count : kItemCounts) {
                cases.push_back({"tasks", Panels::Tasks, item_count});
                cases.push_back({"layers", Panels::Layers, item_count});
                cases.push_back({"both", Panels::Both, item_count});
            }
        }
        const char* api = graphics_api_name(m_window.rendererInterface()->graphicsApi());
        qInfo().nospace()
            << "Qt Quick renderer: " << api
            << (m_presentation
                    ? "; visible frame intervals include compositor/vsync"
                    : "; offscreen completion includes CPU and GPU; timestamps measure GPU work");
        for (const Scenario& scenario : cases) {
            run_scenario(scenario, api);
            if (QTest::currentTestFailed()) {
                return;
            }
        }
    }

    void measures_analysis_sequence_rendering() {
#if !defined(PANTA_TEST_WITH_BRIDGE)
        QFAIL("Analysis sequence catalog requires the enabled Bridge module");
#endif
        QVERIFY(!m_analysisSequences.isEmpty());
        const char* api = graphics_api_name(m_window.rendererInterface()->graphicsApi());
        run_scenario({"empty", Panels::Empty, 0}, api);
        run_scenario({"analysis sequence", Panels::AnalysisSequence, 0}, api);
    }

    void measures_controls_rendering() {
        const char* api = graphics_api_name(m_window.rendererInterface()->graphicsApi());
        run_scenario({"empty", Panels::Empty, 0}, api);
        run_scenario({"mesh tool", Panels::MeshTool, 0}, api);
        for (const int count : {1, 8, 24}) {
            run_scenario({"controls", Panels::Controls, count}, api);
        }
    }

    void measures_view_ribbon_rendering() {
        QVERIFY2(m_viewRibbonComponent.isReady(), qPrintable(m_viewRibbonComponent.errorString()));
        const char* api = graphics_api_name(m_window.rendererInterface()->graphicsApi());
        run_scenario({"view ribbon empty", Panels::ViewRibbon, 0}, api);
        run_scenario({"view ribbon with model", Panels::ViewRibbon, 1}, api);
    }

    void measures_application_backstage_rendering() {
        const char* api = graphics_api_name(m_window.rendererInterface()->graphicsApi());
        for (const int item_count : {0, 8, 100}) {
            run_scenario({"application backstage", Panels::ApplicationBackstage, item_count}, api);
            if (QTest::currentTestFailed()) {
                return;
            }
        }
    }
};

QTEST_MAIN(ProjectDocksGpuBenchmark)
#include "project_docks_benchmark.moc"
