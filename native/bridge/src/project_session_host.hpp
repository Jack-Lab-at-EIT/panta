/// ProjectViewModel 向子控制器暴露的窄会话宿主机接口，避免友元直访私有成员。
#pragma once

#include <QString>
#include <QtGlobal>
#include <functional>

namespace panta::ffi {
struct ProjectService;
} // namespace panta::ffi

namespace panta::bridge {

class ProjectSessionHost {
  public:
    virtual ~ProjectSessionHost() = default;

    [[nodiscard]] virtual const panta::ffi::ProjectService& projectService() const = 0;
    [[nodiscard]] virtual QString sessionActiveDocumentId() const = 0;
    [[nodiscard]] virtual quint64 sessionMeshSelection() const = 0;
    [[nodiscard]] virtual QString sessionResultColormapId() const = 0;
    virtual void clearSessionError() = 0;
    virtual void reportSessionError(const QString& code, const QString& category,
                                    const QString& detail) = 0;
    virtual void notifySessionMeshChanged() = 0;
    virtual void enqueueVtuResultWork(std::function<void()> work) = 0;
};

} // namespace panta::bridge
