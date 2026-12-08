#include <QObject>
#include <QtCore/qtmetamacros.h>
#include <QtTest/qtest.h>
#include <QtTest/qtestcase.h>
#include <panta/qt_adapter/window_chrome.hpp>

class WindowChromeTest final : public QObject {
    Q_OBJECT

  private slots:
    void missingWindowHasNoInsetsOrAction() {
        QVERIFY(panta::qt_adapter::leading_system_controls_inset(nullptr) == 0);
        QVERIFY(panta::qt_adapter::trailing_system_controls_inset(nullptr) == 0);
        panta::qt_adapter::perform_titlebar_double_click_action(nullptr);
    }
};

QTEST_GUILESS_MAIN(WindowChromeTest)

#include "window_chrome_test.moc"
