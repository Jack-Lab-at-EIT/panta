/// Qt 侧投影充填任务、日志和结果，并拥有后台作业句柄。
#pragma once

#include <QHash>
#include <QObject>
#include <QSet>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <cstdint>
#include <functional>
#include <future>
#include <memory>
#include <optional>
#include <panta/visualization/mesh_source.hpp>
#include <type_traits>
#include <utility>

namespace panta::ffi {
enum class FillStage : std::uint8_t;
struct FillGatePoint;
} // namespace panta::ffi

namespace panta::bridge {

class FillController : public QObject {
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
    Q_PROPERTY(bool reviewingGateCandidates READ reviewingGateCandidates NOTIFY changed)
    Q_PROPERTY(int gateCandidateCount READ gateCandidateCount NOTIFY changed)
    Q_PROPERTY(int selectedGateCandidate READ selectedGateCandidate NOTIFY changed)
    Q_PROPERTY(bool gateSaving READ gateSaving NOTIFY changed)
    Q_PROPERTY(bool gateConfirmed READ gateConfirmed NOTIFY changed)
    Q_PROPERTY(QString gateError READ gateError NOTIFY changed)
    Q_PROPERTY(QVariantList gateMarkers READ gateMarkers NOTIFY changed)
    Q_PROPERTY(QString reason READ reason NOTIFY changed)
    Q_PROPERTY(QVariantList logRuns READ logRuns NOTIFY logsChanged)
    Q_PROPERTY(bool resultReady READ resultReady NOTIFY changed)
    Q_PROPERTY(bool hasFillResults READ hasFillResults NOTIFY changed)
    Q_PROPERTY(bool showingResult READ showingResult NOTIFY changed)
    Q_PROPERTY(QString displayedRunId READ displayedRunId NOTIFY meshChanged)
    Q_PROPERTY(QString displayedField READ displayedField NOTIFY meshChanged)
    Q_PROPERTY(int frameCount READ frameCount NOTIFY changed)
    Q_PROPERTY(int frame READ frame NOTIFY changed)
    Q_PROPERTY(QString frameTime READ frameTime NOTIFY changed)
    Q_PROPERTY(QVariantMap resultScale READ resultScale NOTIFY changed)
    Q_PROPERTY(QVariantMap resultColormaps READ resultColormaps WRITE setResultColormaps NOTIFY
                   resultColormapsChanged REQUIRED)
    Q_PROPERTY(QString resultError READ resultError NOTIFY changed)

  public:
    explicit FillController(QObject* parent = nullptr);
    ~FillController() override;

    /// QML 引擎退出后等待后台工作和求解器进程回收，此时 Qt 应用仍存活。
    static void finishBackgroundWork();

    Q_INVOKABLE void bindPlan(const QString& project, const QVariantMap& plan,
                              const QString& activeDocument);
    /// 工程成功创建或重开后重新校验磁盘作业，保留在途及仅存在于本窗口的日志。
    Q_INVOKABLE void beginProjectSession();
    Q_INVOKABLE void refreshMeshBinding();
    Q_INVOKABLE void showGeometry();
    Q_INVOKABLE bool analyze();
    Q_INVOKABLE bool selectResult(const QString& run, const QString& field);
    Q_INVOKABLE void seek(int frame);
    Q_INVOKABLE void play();
    Q_INVOKABLE void pause();
    Q_INVOKABLE void openManualGate();
    /// 拾取模式下异步提交当前模型上的毫米坐标。保存失败时保留上一次确认的入口。
    Q_INVOKABLE void placeGate(double x, double y, double z);
    /// 异步应用当前候选列表中从 0 开始的位置。越界或保存失败时保留原入口。
    Q_INVOKABLE void chooseGateCandidate(int index);
    Q_INVOKABLE void selectCachedGateCandidate(int index);
    Q_INVOKABLE void cancelGate();
    Q_INVOKABLE void recordVolumeMeshStart(const QString& project, const QString& part,
                                           double sizeMm);
    Q_INVOKABLE void recordVolumeMeshCancelling();
    Q_INVOKABLE void recordVolumeMeshFinish(const QString& message, const QString& asset = {},
                                            quint64 revision = 0);

    [[nodiscard]] bool busy() const;
    [[nodiscard]] bool meshChangeAllowed() const;
    [[nodiscard]] bool meshGenerationBusy() const { return m_meshGenerationBusy; }
    void setMeshGenerationBusy(bool busy);
    [[nodiscard]] bool canAnalyze() const;
    [[nodiscard]] bool hasVolumeMesh() const;
    [[nodiscard]] bool canEditGate() const;
    [[nodiscard]] bool gateEditing() const { return m_gateEditing; }
    [[nodiscard]] bool reviewingGateCandidates() const;
    [[nodiscard]] int gateCandidateCount() const;
    [[nodiscard]] int selectedGateCandidate() const;
    [[nodiscard]] bool gateSaving() const;
    [[nodiscard]] bool gateConfirmed() const;
    [[nodiscard]] QString gateError() const { return m_gateError; }
    [[nodiscard]] QVariantList gateMarkers() const;
    [[nodiscard]] QString reason() const;
    [[nodiscard]] QVariantList logRuns() const;
    [[nodiscard]] QVariantList meshLogRuns() const;
    [[nodiscard]] bool resultReady() const;
    [[nodiscard]] bool hasFillResults() const;
    [[nodiscard]] bool showingResult() const { return m_resultMesh != nullptr; }
    [[nodiscard]] int frameCount() const;
    [[nodiscard]] int frame() const;
    [[nodiscard]] int displayedFrame() const { return m_displayedFrame; }
    [[nodiscard]] QString displayedFrameTime() const;
    [[nodiscard]] QString displayedRunId() const {
        return showingResult() ? m_resultId : QString{};
    }
    [[nodiscard]] QString displayedField() const { return m_displayedField; }
    [[nodiscard]] QString frameTime() const;
    /// 返回实际显示场量的名称、单位、范围和低到高的颜色。结果帧加载前为空。
    [[nodiscard]] QVariantMap resultScale() const;
    [[nodiscard]] QVariantMap resultColormaps() const { return m_resultColormaps; }
    void setResultColormaps(const QVariantMap& colors);
    [[nodiscard]] QString result_colormap_id() const;
    [[nodiscard]] bool matchesDocument(const QString& project, const QString& part) const;
    [[nodiscard]] QString displayedMeshAsset() const { return m_displayedMeshAsset; }
    [[nodiscard]] quint64 displayedMeshRevision() const { return m_displayedMeshRevision; }
    [[nodiscard]] bool displayedMeshReusesSource() const { return m_displayedMeshReusesSource; }
    [[nodiscard]] QString resultError() const { return m_resultError; }
    [[nodiscard]] std::shared_ptr<const visualization::SurfaceMeshSnapshot> mesh_snapshot() const;

  signals:
    void meshChanged();
    void changed();
    void logsChanged();
    /// 当前工程和零件的作业终态已归档，可重新读取其资产关联。
    void archiveChanged();
    void resultColormapsChanged();

  protected:
    /// 将只持有输入快照的工作交给后台；控制器销毁不会等待完成。
    virtual void startBackgroundWork(std::function<void()> work);

  private:
    struct Run;
    struct FfiState;
    [[nodiscard]] static QVariantMap log_summary(const Run& run);
    struct FrameRead {
        std::shared_ptr<const visualization::SurfaceMeshSnapshot> mesh;
        QString field;
        QString error;
        bool invalidFrame = false;
    };
    enum class GateOperation : std::uint8_t { Generate, Save };

    [[nodiscard]] static QString profilePath();
    [[nodiscard]] static QString statusText(ffi::FillStage stage);
    [[nodiscard]] const Run* findRun(const QString& id) const;
    [[nodiscard]] const Run* latestGateCandidateRun() const;
    Run& appendRun(Run run);
    void finishRun(Run& run);
    void requestMeshPlan();
    void startMeshPlanRead();
    void pollMeshPlan();
    void startHistoryRead();
    void pollHistory();
    void poll();
    void pollRun();
    void retireRun();
    void startFrameRead();
    void resetResult();
    bool generateGates();
    void openCandidates(const Run& run);
    void submitGate(ffi::FillGatePoint point);
    void resetGateSelection();
    void pollGateWork();

    template <typename Work> auto startBackgroundTask(Work work) {
        auto task =
            std::make_shared<std::packaged_task<std::invoke_result_t<Work>()>>(std::move(work));
        auto completion = task->get_future();
        startBackgroundWork([task] { (*task)(); });
        return completion;
    }

    std::unique_ptr<FfiState> m_ffi;
    QTimer m_poll;
    QTimer m_playback;
    QTimer m_logClock;
    QSet<QString> m_loadedHistories;
    QHash<QString, QString> m_localRunIds;
    std::uint64_t m_nextRunId = 1;
    Run* m_analysisRun = nullptr;
    Run* m_volumeMeshRun = nullptr;
    std::optional<std::future<QString>> m_resultValidation;
    bool m_canStop = false;
    QString m_context;
    QString m_project;
    QString m_part;
    QString m_meshType;
    QString m_sequence;
    QString m_meshError;
    std::uint64_t m_planRequest = 0;
    std::uint64_t m_startedPlanRequest = 0;
    QString m_gateError;
    QString m_gateContext;
    GateOperation m_gateOperation = GateOperation::Generate;
    int m_gateCount = 1;
    bool m_gateEditing = false;
    bool m_meshGenerationBusy = false;
    QString m_resultId;
    QString m_displayedField;
    QString m_displayedMeshAsset;
    quint64 m_displayedMeshRevision = 0;
    bool m_displayedMeshReusesSource = false;
    QVariantMap m_resultColormaps;
    QString m_field;
    QString m_resultError;
    int m_frame = 0;
    int m_displayedFrame = 0;
    std::uint64_t m_frameRequest = 0;
    std::uint64_t m_startedFrameRequest = 0;
    std::future<FrameRead> m_frameRead;
    std::shared_ptr<const visualization::SurfaceMeshSnapshot> m_resultMesh;
};

} // namespace panta::bridge
