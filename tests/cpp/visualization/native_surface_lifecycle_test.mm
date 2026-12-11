// Cocoa 原生子视图的几何同步和延迟事件回归。
#include "platform/vtk_native_surface.hpp"
#include <QGuiApplication>
#include <QObject>
#include <QPointF>
#include <QQuickItem>
#include <QQuickWindow>
#include <QScopeGuard>
#include <QSizeF>
#include <QString>
#include <QtCore/qtenvironmentvariables.h>
#include <QtCore/qtmetamacros.h>
#include <QtGlobal>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <vtkCocoaHardwareView.h>
#include <vtkCocoaHardwareWindow.h>
#include <vtkHardwareWindow.h>

class NativeSurfaceLifecycleTest final : public QObject {
    Q_OBJECT
  private slots:
    void native_view_matches_qt_viewport_in_backing_pixels() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native Cocoa geometry requires PANTA_TEST_NATIVE_VIEWPORT=1");
        }
        QVERIFY(QGuiApplication::platformName() == QStringLiteral("cocoa"));
        QQuickWindow host;
        host.resize(420, 360);
        QQuickItem item(host.contentItem());
        item.setPosition(QPointF(44, 32));
        item.setSize(QSizeF(240, 160));
        host.show();
        QVERIFY(QTest::qWaitForWindowExposed(&host));

        auto hardware = panta::visualization::create_native_hardware_window(&host);
        hardware->SetShowWindow(false);
        hardware->Create();
        panta::visualization::NativeSurface surface;
        QVERIFY(panta::visualization::attach_native_surface(&host, &item, hardware.get(), surface));
        const auto cleanup = qScopeGuard([&] {
            panta::visualization::detach_native_surface(surface);
            hardware->Destroy();
        });
        const auto* native_host = static_cast<NSView*>(surface.host);
        const auto* native_view = static_cast<NSView*>(surface.view);
        const qreal scale = host.devicePixelRatio();
        const CGFloat backing_scale = [[native_host window] backingScaleFactor];
        for (const auto size : {QSizeF(240, 160), QSizeF(212, 148)}) {
            item.setSize(size);
            panta::visualization::sync_native_surface(&host, &item, hardware.get(), surface);
            // Window base 坐标的原点在左下，独立于各 NSView 的翻转状态。
            const NSRect frame = [native_view convertRect:[native_view bounds] toView:nil];
            const NSRect bounds = [native_host convertRect:[native_host bounds] toView:nil];
            QCOMPARE(qRound((NSMinX(frame) - NSMinX(bounds)) * backing_scale),
                     qRound(item.x() * scale));
            QCOMPARE(qRound((NSMaxY(bounds) - NSMaxY(frame)) * backing_scale),
                     qRound(item.y() * scale));
            QCOMPARE(qRound(NSWidth(frame) * backing_scale), qRound(size.width() * scale));
            QCOMPARE(qRound(NSHeight(frame) * backing_scale), qRound(size.height() * scale));
            QCOMPARE(hardware->GetSize()[0], qRound(size.width() * scale));
            QCOMPARE(hardware->GetSize()[1], qRound(size.height() * scale));
        }
    }

    void detached_view_ignores_late_mouse_events() {
        if (!qEnvironmentVariableIsSet("PANTA_TEST_NATIVE_VIEWPORT")) {
            QSKIP("Native Cocoa lifecycle requires PANTA_TEST_NATIVE_VIEWPORT=1");
        }
        QVERIFY(QGuiApplication::platformName() == QStringLiteral("cocoa"));
        QQuickWindow host;
        auto hardware = panta::visualization::create_native_hardware_window(&host);
        hardware->SetShowWindow(false);
        hardware->Create();
        auto* cocoa = vtkCocoaHardwareWindow::SafeDownCast(hardware.get());
        QVERIFY(cocoa != nullptr);
        auto* view = static_cast<vtkCocoaHardwareView*>(cocoa->GetViewId());
        QVERIFY(view != nullptr);
        // 强引用模拟排队的 AppKit 事件；不要求 surface 显示或提交 GPU 帧。
        [view retain];
        panta::visualization::NativeSurface surface{nullptr, view};
        panta::visualization::detach_native_surface(surface);
        const bool detached = [view getHardwareWindow] == nullptr;
        hardware->Destroy();
        hardware.reset();
        const bool no_interactor = [view getInteractor] == nullptr;
        for (const auto type : {NSEventTypeMouseEntered, NSEventTypeMouseExited}) {
            NSEvent* event = [NSEvent enterExitEventWithType:type
                                                    location:NSZeroPoint
                                               modifierFlags:0
                                                   timestamp:0
                                                windowNumber:0
                                                     context:nil
                                                 eventNumber:0
                                              trackingNumber:0
                                                    userData:nullptr];
            QVERIFY(event != nil);
            if (type == NSEventTypeMouseEntered) {
                [view mouseEntered:event];
            } else {
                [view mouseExited:event];
            }
        }
        [view release];
        QVERIFY(detached);
        QVERIFY(no_interactor);
        QVERIFY(surface.view == nullptr);
    }
};
QTEST_MAIN(NativeSurfaceLifecycleTest)
#include "native_surface_lifecycle_test.moc"
