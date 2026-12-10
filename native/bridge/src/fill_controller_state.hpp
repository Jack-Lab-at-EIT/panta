/// 充填控制器与浇口实现共用的私有 CXX 状态，公开 Qt 头只声明其所有权。
#pragma once

#include "fill_controller.hpp"
#include "panta_fill_ffi.h"
#include <QDateTime>
#include <QElapsedTimer>
#include <QList>
#include <QString>
#include <cstdint>
#include <future>
#include <list>
#include <optional>
#include <rust/cxx.h>
#include <stop_token>

namespace panta::bridge {

struct FillController::Run {
    struct Frame {
        QString path;
        double time = 0;
    };

    QString id;
    QString context;
    QString status;
    QString directory;
    QString log;
    QString historyError;
    QString meshAsset;
    quint64 meshRevision = 0;
    bool meshReusesSource = false;
    QList<Frame> frames;
    QString gateAsset;
    QList<ffi::FillGatePoint> candidates;
    bool volumeMesh = false;
    bool archived = false;
    QDateTime startedAt;
    QDateTime finishedAt;
    QElapsedTimer clock;
    qint64 durationMs = 0;
};

struct FillController::FfiState {
    struct MeshPlan {
        QString asset;
        quint64 meshRevision = 0;
        bool meshReusesSource = false;
        bool meshAvailable = false;
        bool hasGate = false;
        bool gateReady = false;
        bool runtimeAvailable = false;
        ffi::FillGatePoint gate{};
    };

    struct MeshPlanRead {
        MeshPlan plan;
        QString error;
    };

    struct GateResult {
        QString error;
        QList<ffi::FillGatePoint> candidates;
    };

    MeshPlan plan;
    // 在途作业引用各自的日志。刷新或重排磁盘记录时，这些引用保持有效。
    std::list<Run> history;
    std::optional<rust::Box<ffi::FillRun>> run;
    ffi::FillOverrides process{};
    std::future<MeshPlanRead> planRead;
    std::future<std::optional<QList<Run>>> historyRead;
    std::stop_source historyStop{std::nostopstate};
    QList<ffi::FillGatePoint> candidates;
    std::future<GateResult> gateWork;
};

} // namespace panta::bridge
