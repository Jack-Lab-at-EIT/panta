/// Qt 侧投影充填任务、日志和结果，并拥有后台作业句柄。
#pragma once

#include "panta_ffi.h"
#include <QDateTime>
#include <QElapsedTimer>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <cstdint>
#include <functional>
#include <future>
#include <optional>
#include <panta/visualization/mesh_source.hpp>

namespace panta::bridge {

class FillController : public visualization::MeshSource {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(bool meshChangeAllowed READ meshChangeAllowed NOTIFY changed)
    Q_PROPERTY(
        bool meshGenerationBusy READ meshGenerationBusy WRITE setMeshGenerationBusy NOTIFY changed)
    Q_PROPERTY(bool canAnalyze READ canAnalyze NOTIFY changed)
    Q_PROPERTY(bool hasVolumeMesh READ hasVolumeMesh NOTIFY changed)
    Q_PROPERTY(bool canEditGate READ canEditGate NOTIFY changed)
    Q_PROPERTY(bool gateEditing READ gateEditing NOTIFY changed)
    Q_PROPERTY(bool choosingGateCandidate READ choosingGateCandidate NOTIFY changed)
    Q_PROPERTY(int gateCandidateCount READ gateCandidateCount NOTIFY changed)
    Q_PROPERTY(int selectedGateCandidate READ selectedGateCandidate NOTIFY changed)
    Q_PROPERTY(bool gateSaving READ gateSaving NOTIFY changed)
    Q_PROPERTY(bool gateHasPoint READ gateHasPoint NOTIFY changed)
    Q_PROPERTY(bool gateConfirmed READ gateConfirmed NOTIFY changed)
    Q_PROPERTY(double gateDiameter READ gateDiameter NOTIFY changed)
    Q_PROPERTY(double gateArea READ gateArea NOTIFY changed)
    Q_PROPERTY(QString gateError READ gateError NOTIFY changed)
    Q_PROPERTY(QVariantList gateMarkers READ gateMarkers NOTIFY changed)
    Q_PROPERTY(QString reason READ reason NOTIFY changed)
    Q_PROPERTY(QVariantList logRuns READ logRuns NOTIFY logsChanged)
    Q_PROPERTY(bool resultReady READ resultReady NOTIFY changed)
    Q_PROPERTY(bool showingResult READ showingResult NOTIFY changed)
    Q_PROPERTY(int frameCount READ frameCount NOTIFY changed)
    Q_PROPERTY(int frame READ frame NOTIFY changed)
    Q_PROPERTY(QString frameTime READ frameTime NOTIFY changed)
    Q_PROPERTY(QString resultLegend READ resultLegend NOTIFY changed)

  public:
    explicit FillController(QObject* parent = nullptr);
    ~FillController() override;

    Q_INVOKABLE void bindPlan(const QString& project, const QVariantMap& plan,
                              const QString& activeDocument);
    Q_INVOKABLE void refreshMeshBinding();
    Q_INVOKABLE void showGeometry();
    Q_INVOKABLE bool analyze();
    Q_INVOKABLE bool selectResult(const QString& run, const QString& field);
    Q_INVOKABLE void seek(int frame);
    Q_INVOKABLE void play();
    Q_INVOKABLE void pause();
    Q_INVOKABLE void openManualGate();
    Q_INVOKABLE void placeGate(double x, double y, double z);
    Q_INVOKABLE void chooseGateCandidate(int index);
    Q_INVOKABLE void selectCachedGateCandidate(int index);
    Q_INVOKABLE void setGateDiameter(double diameter);
    Q_INVOKABLE void confirmGate();
    Q_INVOKABLE void cancelGate();
    Q_INVOKABLE void recordVolumeMeshStart(const QString& project, const QString& part,
                                           double sizeMm);
    Q_INVOKABLE void recordVolumeMeshCancelling();
    Q_INVOKABLE void recordVolumeMeshFinish(const QString& message);

    [[nodiscard]] bool busy() const;
    [[nodiscard]] bool meshChangeAllowed() const {
        return !m_run && !m_gateWork.valid() && !m_gateEditing;
    }
    [[nodiscard]] bool meshGenerationBusy() const { return m_meshGenerationBusy; }
    void setMeshGenerationBusy(bool busy);
    [[nodiscard]] bool canAnalyze() const;
    [[nodiscard]] bool hasVolumeMesh() const { return m_plan.meshAvailable; }
    [[nodiscard]] bool canEditGate() const;
    [[nodiscard]] bool gateEditing() const { return m_gateEditing; }
    [[nodiscard]] bool choosingGateCandidate() const { return !m_candidates.isEmpty(); }
    [[nodiscard]] int gateCandidateCount() const;
    [[nodiscard]] int selectedGateCandidate() const;
    [[nodiscard]] bool gateSaving() const;
    [[nodiscard]] bool gateHasPoint() const;
    [[nodiscard]] bool gateConfirmed() const { return m_plan.gateReady; }
    [[nodiscard]] double gateDiameter() const { return m_gateDiameter; }
    [[nodiscard]] double gateArea() const;
    [[nodiscard]] QString gateError() const { return m_gateError; }
    [[nodiscard]] QVariantList gateMarkers() const;
    [[nodiscard]] QString reason() const;
    [[nodiscard]] QVariantList logRuns() const;
    [[nodiscard]] bool resultReady() const;
    [[nodiscard]] bool showingResult() const { return m_resultMesh != nullptr; }
    [[nodiscard]] int frameCount() const;
    [[nodiscard]] int frame() const;
    [[nodiscard]] QString frameTime() const;
    [[nodiscard]] QString resultLegend() const;
    [[nodiscard]] std::shared_ptr<const visualization::SurfaceMeshSnapshot>
    mesh_snapshot() const override;
    [[nodiscard]] bool placeholder_visible() const override { return false; }

  signals:
    void changed();
    void logsChanged();

  protected:
    /// 在独立线程执行只读查询。回调只持有输入快照，控制器销毁不会等待文件读取。
    virtual void startMeshPlanWaiter(std::function<void()> work);

  private:
    struct MeshPlan {
        QString asset;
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
    struct Frame {
        QString path;
        double time = 0;
    };
    struct Run {
        QString id;
        QString context;
        QString status;
        QString directory;
        QString log;
        QList<Frame> frames;
        QString gateAsset;
        QList<ffi::FillGatePoint> candidates;
        bool volumeMesh = false;
        QDateTime startedAt;
        QDateTime finishedAt;
        QElapsedTimer clock;
        qint64 durationMs = 0;
    };
    struct FrameRead {
        std::shared_ptr<const visualization::SurfaceMeshSnapshot> mesh;
        QString error;
    };
    struct ResultValidation {
        QString status;
        QString error;
        QList<Frame> frames;
    };
    enum class GateOperation : std::uint8_t { Generate, Save };
    struct GateResult {
        QString error;
        QList<ffi::FillGatePoint> candidates;
    };

    [[nodiscard]] static QString profilePath();
    [[nodiscard]] static QString statusText(ffi::FillStage stage);
    [[nodiscard]] const Run* findRun(const QString& id) const;
    [[nodiscard]] const Run* latestGateCandidateRun() const;
    Run& appendRun(Run run);
    void finishRun(Run& run);
    void requestMeshPlan();
    void startMeshPlanRead();
    void pollMeshPlan();
    void poll();
    void pollRun();
    void startFrameRead();
    void resetResult();
    bool generateGates();
    void openCandidates(const Run& run, int index = 0);
    void resetGateDraft();
    void pollGateWork();

    QTimer m_poll;
    QTimer m_playback;
    QTimer m_logClock;
    MeshPlan m_plan;
    QList<Run> m_history;
    qsizetype m_analysisRunIndex = 0;
    qsizetype m_volumeMeshRunIndex = -1;
    std::optional<rust::Box<ffi::FillRun>> m_run;
    std::future<ResultValidation> m_resultValidation;
    bool m_cancelValidation = false;
    QString m_context;
    QString m_project;
    QString m_part;
    QString m_meshType;
    QString m_sequence;
    ffi::FillOverrides m_process{};
    QString m_meshError;
    std::uint64_t m_planRequest = 0;
    std::uint64_t m_startedPlanRequest = 0;
    std::future<MeshPlanRead> m_planRead;
    std::optional<ffi::FillGatePoint> m_gateDraft;
    QList<ffi::FillGatePoint> m_candidates;
    QString m_gateError;
    QString m_gateContext;
    GateOperation m_gateOperation = GateOperation::Generate;
    std::future<GateResult> m_gateWork;
    int m_selectedCandidate = -1;
    int m_gateCount = 1;
    double m_gateDiameter = 4.0;
    bool m_gateEditing = false;
    bool m_meshGenerationBusy = false;
    QString m_resultId;
    QString m_field;
    QString m_resultError;
    int m_frame = 0;
    std::uint64_t m_frameRequest = 0;
    std::uint64_t m_startedFrameRequest = 0;
    std::future<FrameRead> m_frameRead;
    std::shared_ptr<const visualization::SurfaceMeshSnapshot> m_resultMesh;
};

} // namespace panta::bridge
