/// Bridge 原生测试共享夹具辅助函数，避免在多份测试文件间重复定义。
#pragma once

#include "project_operation_helpers.hpp"
#include "project_view_model.hpp"
#include <QByteArray>
#include <QFile>
#include <QIODevice>
#include <QString>
#include <QVariantMap>
#include <functional>
#include <thread>
#include <utility>
#include <vector>

namespace panta::test::bridge {

inline bool write_fixture_file(const QString& path, const QByteArray& contents) {
    QFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(contents) == contents.size() &&
           file.flush();
}

inline bool select_solid_mesh(panta::bridge::ProjectViewModel& model) {
    const auto plan = model.planSettings();
    return panta::test::finish_project_operation(
        model, model.setAnalysisMeshType(
                   model.currentPath(), plan.value(QStringLiteral("revision")).toULongLong(),
                   plan.value(QStringLiteral("importId")).toString(), QStringLiteral("solid-3d")));
}

class HeldBackgroundViewModel : public panta::bridge::ProjectViewModel {
  public:
    bool holdWork = false;
    bool holdVtuWork = false;
    std::vector<std::function<void()>> held;

    void releaseFirst() {
        auto work = std::move(held.front());
        held.erase(held.begin());
        std::thread(std::move(work)).join();
    }

  protected:
    void startBackgroundWork(std::function<void()> work) override {
        if (holdWork) {
            held.push_back(std::move(work));
        } else {
            ProjectViewModel::startBackgroundWork(std::move(work));
        }
    }

    void startVtuResultWork(std::function<void()> work) override {
        if (holdVtuWork) {
            held.push_back(std::move(work));
        } else {
            ProjectViewModel::startVtuResultWork(std::move(work));
        }
    }
};

} // namespace panta::test::bridge
