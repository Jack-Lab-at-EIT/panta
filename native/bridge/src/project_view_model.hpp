/// 工程服务的 Qt 适配层与运行期视口文档状态。
///
/// Rust application service 持有工程清单、导入记录和异步资产激活；
/// 本类型缓存工作区的 Qt 投影与当前活动显示 DTO，不拥有第二份领域选择。
#pragma once

#include "import_interaction_controller.hpp"
#include "project_session_host.hpp"
#include "vtu_result_controller.hpp"
#include <QMap>
#include <QPointer>
#include <QSet>
#include <QStringList>
#include <QTimer>
#include <QUrl>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>
#include <array>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <future>
#include <memory>
#include <optional>
#include <panta/visualization/mesh_source.hpp>
#include <rust/cxx.h>
#include <stop_token>
#include <vector>

namespace panta::ffi {
struct GeometryRepairSource;
struct GeometryRepairCandidate;
struct ImportRequestResult;
struct ProjectDiagnostic;
struct ProjectImport;
struct ProjectOperationCompletion;
struct VolumeMeshMatch;
struct VolumeMeshPreflight;
struct ProjectOperationInput;
struct ProjectService;
struct ProjectSnapshot;
struct ProjectSnapshotResult;
struct VariableDocumentResult;
struct VolumeMeshCancellation;
} // namespace panta::ffi

namespace panta::bridge {

class FillController;

class ProjectViewModel : public panta::visualization::MeshSource, private ProjectSessionHost {
    Q_OBJECT
    QML_ELEMENT
    Q_MOC_INCLUDE("fill_controller.hpp")
    Q_PROPERTY(QString defaultLocation READ defaultLocation CONSTANT)
    Q_PROPERTY(QUrl defaultLocationUrl READ defaultLocationUrl CONSTANT)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(QString errorCode READ errorCode NOTIFY errorChanged)
    Q_PROPERTY(QString errorCategory READ errorCategory NOTIFY errorChanged)
    Q_PROPERTY(QString errorDetail READ errorDetail NOTIFY errorChanged)
    Q_PROPERTY(QString currentPath READ currentPath NOTIFY projectChanged)
    Q_PROPERTY(QString currentName READ currentName NOTIFY projectChanged)
    Q_PROPERTY(bool dirty READ dirty NOTIFY projectChanged)
    Q_PROPERTY(bool projectOperationPending READ projectOperationPending NOTIFY
                   projectOperationPendingChanged)
    Q_PROPERTY(bool importPreviewLargeMeshWarning READ importPreviewLargeMeshWarning NOTIFY
                   importPreviewChanged)
    Q_PROPERTY(quint64 importPreviewExpandedBytes READ importPreviewExpandedBytes NOTIFY
                   importPreviewChanged)
    Q_PROPERTY(QString lastCreatedPath READ lastCreatedPath NOTIFY projectCreated)
    Q_PROPERTY(QStringList importedPartNames READ importedPartNames NOTIFY importsChanged)
    Q_PROPERTY(QStringList importedPartIds READ importedPartIds NOTIFY importsChanged)
    Q_PROPERTY(QVariantList meshTypes READ meshTypes CONSTANT)
    Q_PROPERTY(QVariantMap defaultMaterial READ defaultMaterial CONSTANT)
    Q_PROPERTY(bool materialConfirmationPending READ materialConfirmationPending NOTIFY
                   materialConfirmationPendingChanged)
    Q_PROPERTY(QVariantList analysisSequences READ analysisSequences CONSTANT)
    Q_PROPERTY(bool fillSettingsConfirmationPending READ fillSettingsConfirmationPending NOTIFY
                   fillSettingsConfirmationPendingChanged)
    Q_PROPERTY(
        bool gateLocationSettingsConfirmationPending READ gateLocationSettingsConfirmationPending
            NOTIFY gateLocationSettingsConfirmationPendingChanged)
    Q_PROPERTY(QVariantMap planSettings READ planSettings NOTIFY planSettingsChanged)
    Q_PROPERTY(bool importPreviewPending READ importPreviewPending NOTIFY importPreviewChanged)
    Q_PROPERTY(bool importPreviewReady READ importPreviewReady NOTIFY importPreviewChanged)
    Q_PROPERTY(
        bool importPreviewIsGeometry READ importPreviewIsGeometry NOTIFY importPreviewChanged)
    Q_PROPERTY(
        bool importPreviewIsIndexedGrid READ importPreviewIsIndexedGrid NOTIFY importPreviewChanged)
    Q_PROPERTY(double importPreviewCoordinateScale READ importPreviewCoordinateScale NOTIFY
                   importPreviewChanged)
    Q_PROPERTY(
        quint64 importPreviewTetrahedra READ importPreviewTetrahedra NOTIFY importPreviewChanged)
    Q_PROPERTY(
        QVariantList importPreviewFields READ importPreviewFields NOTIFY importPreviewChanged)
    Q_PROPERTY(QStringList importPreviewSkippedFields READ importPreviewSkippedFields NOTIFY
                   importPreviewChanged)
    Q_PROPERTY(bool importPreviewHasBrep READ importPreviewHasBrep NOTIFY importPreviewChanged)
    Q_PROPERTY(bool importPreviewHasEmbeddedMesh READ importPreviewHasEmbeddedMesh NOTIFY
                   importPreviewChanged)
    Q_PROPERTY(
        QString importPreviewSourceUnits READ importPreviewSourceUnits NOTIFY importPreviewChanged)
    Q_PROPERTY(QString importPreviewName READ importPreviewName NOTIFY importPreviewChanged)
    Q_PROPERTY(
        QString importPreviewDimensions READ importPreviewDimensions NOTIFY importPreviewChanged)
    Q_PROPERTY(quint64 importPreviewTriangleCount READ importPreviewTriangleCount NOTIFY
                   importPreviewChanged)
    Q_PROPERTY(bool importPending READ importPending NOTIFY importPendingChanged)
    Q_PROPERTY(quint64 importRequestId READ importRequestId NOTIFY importPendingChanged)
    Q_PROPERTY(QString importFileFilterSource READ importFileFilterSource CONSTANT)
    Q_PROPERTY(QString importFileGlobs READ importFileGlobs CONSTANT)
    Q_PROPERTY(QString importFilePlaceholderSource READ importFilePlaceholderSource CONSTANT)
    Q_PROPERTY(QString importInvalidFileSource READ importInvalidFileSource CONSTANT)
    Q_PROPERTY(
        quint64 importPreviewRequestId READ importPreviewRequestId NOTIFY importPreviewChanged)
    Q_PROPERTY(panta::bridge::ImportInteractionController* importInteraction READ importInteraction
                   CONSTANT)
    Q_PROPERTY(QVariantList openDocuments READ openDocuments NOTIFY documentsChanged)
    Q_PROPERTY(QString activeDocumentId READ activeDocumentId NOTIFY activeDocumentChanged)
    Q_PROPERTY(QString activeDocumentTitle READ activeDocumentTitle NOTIFY activeDocumentChanged)
    Q_PROPERTY(bool volumeMeshBusy READ volumeMeshBusy NOTIFY volumeMeshChanged)
    Q_PROPERTY(bool volumeGenerating READ volumeGenerating NOTIFY volumeMeshChanged)
    Q_PROPERTY(bool volumeWriting READ volumeWriting NOTIFY volumeMeshChanged)
    Q_PROPERTY(QString volumeMeshStatus READ volumeMeshStatus NOTIFY volumeMeshChanged)
    Q_PROPERTY(QString previewedVolumeMesh READ previewedVolumeMesh NOTIFY volumeMeshChanged)
    Q_PROPERTY(QVariantMap geometryRepair READ geometryRepair NOTIFY geometryRepairChanged)
    Q_PROPERTY(QVariantMap geometryRepairCatalog READ geometryRepairCatalog NOTIFY
                   geometryRepairCatalogChanged)
    Q_PROPERTY(QVariantMap volumeMeshCatalog READ volumeMeshCatalog NOTIFY volumeMeshCatalogChanged)
    Q_PROPERTY(QVariantMap assetCapabilities READ assetCapabilities NOTIFY assetCapabilitiesChanged)
    Q_PROPERTY(
        QString assetCapabilitiesError READ assetCapabilitiesError NOTIFY assetCapabilitiesChanged)
    Q_PROPERTY(panta::bridge::VtuResultController* vtuResult READ vtuResult CONSTANT)
    Q_PROPERTY(QString volumeMeshCatalogError READ volumeMeshCatalogError NOTIFY
                   volumeMeshCatalogErrorChanged)
    Q_PROPERTY(panta::bridge::FillController* fillResultController READ fillController WRITE
                   setFillController NOTIFY fillControllerChanged)
    Q_PROPERTY(
        QVariantMap viewportResultScale READ viewportResultScale NOTIFY viewportResultChanged)
    Q_PROPERTY(int resultFrameCount READ resultFrameCount NOTIFY viewportResultChanged)
    Q_PROPERTY(int resultFrame READ resultFrame NOTIFY viewportResultChanged)
    Q_PROPERTY(QString resultFrameTime READ resultFrameTime NOTIFY viewportResultChanged)
    Q_PROPERTY(QVariantList viewportLayers READ viewportLayers NOTIFY viewportLayersChanged)
    Q_PROPERTY(QString viewportLogMeshKey READ viewportLogMeshKey NOTIFY viewportLayersChanged)
    Q_PROPERTY(QString viewportAssetKey READ viewportAssetKey NOTIFY viewportLayersChanged)
    Q_PROPERTY(QVariantList meshLogGroups READ meshLogGroups NOTIFY meshLogGroupsChanged)
    Q_PROPERTY(QString variableSource READ variableSource NOTIFY variableDocumentChanged)
    Q_PROPERTY(QVariantList variableValues READ variableValues NOTIFY variableDocumentChanged)
    Q_PROPERTY(
        QVariantList variableDiagnostics READ variableDiagnostics NOTIFY variableDocumentChanged)
    Q_PROPERTY(quint64 variableGeneration READ variableGeneration NOTIFY variableDocumentChanged)
    Q_PROPERTY(quint64 variableRevision READ variableRevision NOTIFY variableDocumentChanged)

  public:
    explicit ProjectViewModel(QObject* parent = nullptr);
    ~ProjectViewModel() override;

    /// Qt 引擎销毁后等待已受理的工程任务、文件预检和结果读取收尾。
    static void finishBackgroundWork();
    [[nodiscard]] bool projectOperationPending() const { return m_projectOperationPending; }
    [[nodiscard]] bool importPreviewLargeMeshWarning() const {
        return m_importPreviewLargeMeshWarning;
    }
    [[nodiscard]] quint64 importPreviewExpandedBytes() const {
        return m_importPreviewExpandedBytes;
    }
    [[nodiscard]] std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot>
    mesh_snapshot() const override;
    [[nodiscard]] QString result_colormap_id() const override;
    [[nodiscard]] VtuResultController* vtuResult() const { return m_vtuResult; }

    [[nodiscard]] FillController* fillController() const;
    void setFillController(FillController* controller);
    [[nodiscard]] QVariantMap viewportResultScale() const;
    [[nodiscard]] int resultFrameCount() const;
    [[nodiscard]] int resultFrame() const;
    [[nodiscard]] QString resultFrameTime() const;
    [[nodiscard]] QVariantList viewportLayers() const;
    [[nodiscard]] QString viewportLogMeshKey() const;
    [[nodiscard]] QString viewportAssetKey() const;
    [[nodiscard]] bool mesh_visible(const visualization::SurfaceMeshSnapshot& mesh) const override;
    [[nodiscard]] std::vector<std::size_t>
    hidden_mesh_layers(const visualization::SurfaceMeshSnapshot& mesh) const override;
    [[nodiscard]] bool
    mesh_edges_visible(const visualization::SurfaceMeshSnapshot& mesh) const override;
    [[nodiscard]] const QVariantList& meshLogGroups() const { return m_meshLogGroups; }
    Q_INVOKABLE void setViewportLayerVisible(int layer, bool visible);
    Q_INVOKABLE void setViewportLayerMeshVisible(int layer, bool visible);
    Q_INVOKABLE void selectImportedResult(int field);
    Q_INVOKABLE bool selectFillResult(const QString& runId, const QString& field);
    Q_INVOKABLE void seekResult(int frame);
    Q_INVOKABLE void playResult();
    Q_INVOKABLE void pauseResult();

    /// 默认工程目录为平台 Documents 目录下的 panta 子目录；不会在构造时写盘。
    [[nodiscard]] const QString& defaultLocation() const;
    [[nodiscard]] QUrl defaultLocationUrl() const;

    /// 最近一次创建成功的工程目录；失败时保留上一成功路径。
    [[nodiscard]] const QString& lastCreatedPath() const;

    /// 最近一次可恢复失败的用户可读摘要；空串表示无错误。
    [[nodiscard]] const QString& error() const;
    [[nodiscard]] const QString& errorCode() const;
    /// 稳定诊断类别与原始上下文；detail 供诊断，不参与业务判断。
    [[nodiscard]] const QString& errorCategory() const;
    [[nodiscard]] const QString& errorDetail() const;
    /// 导入对话框的英文过滤标签、glob、占位符和不支持格式文案，由 ImportFormat 投影。
    [[nodiscard]] QString importFileFilterSource() const;
    [[nodiscard]] QString importFileGlobs() const;
    [[nodiscard]] QString importFilePlaceholderSource() const;
    [[nodiscard]] QString importInvalidFileSource() const;

    [[nodiscard]] const QString& currentPath() const;
    [[nodiscard]] const QString& currentName() const;
    [[nodiscard]] bool dirty() const;
    /// 名称按 Rust 工程导入记录顺序排列；QML 只负责呈现，不派生领域状态。
    [[nodiscard]] const QStringList& importedPartNames() const;
    [[nodiscard]] QStringList importedPartIds() const;
    [[nodiscard]] bool importPreviewPending() const;
    [[nodiscard]] bool importPreviewReady() const;
    [[nodiscard]] bool importPreviewIsGeometry() const { return m_importPreviewIsGeometry; }
    [[nodiscard]] bool importPreviewIsIndexedGrid() const { return m_importPreviewIsIndexedGrid; }
    [[nodiscard]] double importPreviewCoordinateScale() const {
        return m_importPreviewCoordinateScale;
    }
    [[nodiscard]] quint64 importPreviewTetrahedra() const { return m_importPreviewTetrahedra; }
    [[nodiscard]] QVariantList importPreviewFields() const { return m_importPreviewFields; }
    [[nodiscard]] QStringList importPreviewSkippedFields() const {
        return m_importPreviewSkippedFields;
    }
    Q_INVOKABLE QString vtuPreviewDimensions(double scale) const;
    [[nodiscard]] bool importPreviewHasBrep() const { return m_importPreviewHasBrep; }
    [[nodiscard]] bool importPreviewHasEmbeddedMesh() const {
        return m_importPreviewHasEmbeddedMesh;
    }
    [[nodiscard]] QString importPreviewSourceUnits() const { return m_importPreviewSourceUnits; }
    [[nodiscard]] const QString& importPreviewName() const;
    [[nodiscard]] const QString& importPreviewDimensions() const;
    [[nodiscard]] quint64 importPreviewTriangleCount() const;
    [[nodiscard]] bool importPending() const;
    [[nodiscard]] quint64 importRequestId() const;
    [[nodiscard]] quint64 importPreviewRequestId() const { return m_previewRequest; }
    [[nodiscard]] ImportInteractionController* importInteraction() const {
        return m_importInteraction;
    }

    [[nodiscard]] QVariantList meshTypes() const;
    [[nodiscard]] QVariantMap defaultMaterial() const;
    [[nodiscard]] bool materialConfirmationPending() const;
    [[nodiscard]] bool fillSettingsConfirmationPending() const;
    [[nodiscard]] bool gateLocationSettingsConfirmationPending() const;
    [[nodiscard]] QVariantList analysisSequences() const; // Rust 目录：ID 与英文源文案。
    [[nodiscard]] QVariantMap planSettings() const;       // Rust 当前方案快照。

    [[nodiscard]] QVariantList openDocuments() const; // Rust 工作区快照的 Qt 投影。
    [[nodiscard]] QString activeDocumentId() const;
    [[nodiscard]] QString activeDocumentTitle() const;
    [[nodiscard]] const QString& variableSource() const;
    [[nodiscard]] QVariantList variableValues() const;
    [[nodiscard]] QVariantList variableDiagnostics() const;
    [[nodiscard]] quint64 variableGeneration() const;
    [[nodiscard]] quint64 variableRevision() const;
    [[nodiscard]] bool placeholder_visible() const override;

    /// 通过 Rust 工程服务创建目录和初始清单；工程资产由后续命令负责。
    ///
    /// 返回请求准入结果；projectCreated 仅在后台成功提交后发出。
    /// 文件系统和清单处理不占用 GUI，失败保留当前工程和对话框输入。
    Q_INVOKABLE bool createProject(const QString& name, const QString& location);

    /// 清除当前错误，供对话框每次打开时重置显示状态。
    Q_INVOKABLE void clearError();
    /// 语言目录切换后重算缓存的工程错误文案并通知 QML。
    Q_INVOKABLE void retranslateError();

    /// 后台打开工程；返回准入结果，成功由 projectOpened 通知。
    Q_INVOKABLE bool openProject(const QString& path);

    /// 将 Qt 文件 URL 转成本地路径并打开；QML 不自行解析 URL 字符串。
    Q_INVOKABLE bool openProjectUrl(const QUrl& url);

    /// FolderDialog/FileDialog 共用的 URL 适配；非本地 URL 返回空串。
    Q_INVOKABLE QString localPath(const QUrl& url) const;

    /// 后台保存当前工程；返回准入结果，完成由 projectOperationFinished 通知。
    Q_INVOKABLE bool saveProject();

    /// 发起 Rust 后台加载；返回准入结果，完成由 variableDocumentFinished 通知。
    Q_INVOKABLE bool beginLoadVariableDocument(quint64 expectedGeneration,
                                               quint64 expectedRevision);
    /// 发起后台规范化和原子保存；失败保留当前值与旧文件，GUI 不等待磁盘。
    Q_INVOKABLE bool beginSaveVariableDocument(const QString& source, quint64 expectedGeneration,
                                               quint64 expectedRevision);

    /// 示例模型命令：修改显示名称并将工程标记为 dirty。
    Q_INVOKABLE bool renameProject(const QString& name);

    /// 启动 Rust 后台确认导入；完成由 projectImportFinished 通知。
    bool beginImportPart(const QString& path, const QString& units, bool showImportLog,
                         double scale = 0.0);
    /// 请求取消导入；manifest 替换阶段开始后返回 false，完成回执仍由 ViewModel 消费。
    Q_INVOKABLE bool cancelImport();

    /// 发起 Rust 后台预检；返回请求是否被接受，完成由 importPreviewFinished 通知。
    /// 新选择替换旧请求，关闭弹窗需调用 cancelImportPreview，不等待解析线程。
    bool inspectPart(const QString& path);
    /// 废弃进行中的请求及已完成的预检快照，清空表单投影。
    Q_INVOKABLE void cancelImportPreview();

    /// 确认打开弹窗时的方案选择；Rust 校验工程身份与修订并事务保存。
    /// 失败保留已确认值，错误由 error/errorCode 提供。
    Q_INVOKABLE bool setAnalysisMeshType(const QString& projectPath, quint64 revision,
                                         const QString& importId, const QString& meshType);

    Q_INVOKABLE bool setAnalysisSequence(const QString& projectPath, quint64 revision,
                                         const QString& importId, const QString& sequenceId);

    /// 启动 Rust 后台材料确认；返回值表示请求被接受，不表示已保存。
    /// 完成由 materialConfirmationFinished 通知；失败保留旧配置。
    Q_INVOKABLE bool setMaterial(const QString& projectPath, quint64 revision,
                                 const QString& importId, const QString& materialId);

    /// 启动 Rust 后台工艺确认；返回请求是否被接受，完成由信号通知。
    /// 校验或写入失败保留旧设置，目标为弹窗打开时的工程修订和导入记录。
    Q_INVOKABLE bool setFillSettings(const QString& projectPath, quint64 revision,
                                     const QString& importId, const QVariantMap& settings);

    /// 使用 Rust 领域约束同步验证当前 Fill 草稿，返回 valid 与稳定字段错误键。
    Q_INVOKABLE QVariantMap validateFillSettingsDraft(const QVariantMap& settings) const;

    /// 使用 Rust 领域约束同步验证保压曲线草稿。
    Q_INVOKABLE QVariantMap validateHoldingProfileDraft(const QVariantList& points) const;

    /// 启动 Rust 后台浇口定位确认；失败保留旧配置，完成由信号通知。
    Q_INVOKABLE bool setGateLocationSettings(const QString& projectPath, quint64 revision,
                                             const QString& importId, const QVariantMap& settings);

    /// 使用 Rust 领域约束同步验证当前 Gate Location 草稿。
    Q_INVOKABLE QVariantMap validateGateLocationSettingsDraft(const QVariantMap& settings) const;

    /// 提交工作区选择意图；驻留 Mesh 的显示缓冲也在后台准备，完成后通知视口。
    /// Welcome 仅切换显示状态，未驻留资产由 Rust 异步激活。
    Q_INVOKABLE void activateDocument(const QString& documentId);

    /// 关闭文档：仅结束本次运行期视图，不删 ImportRecord / 资产、不设
    /// dirty。关闭 Loading 文档会先请求取消对应 attempt。
    Q_INVOKABLE void closeDocument(const QString& documentId);

    /// 工程树点击入口：已就绪记录直接激活；未打开记录创建 Loading 页签并
    /// 经 073 只读激活异步加载，成功后自动激活；失败保留 Failed 页签。
    Q_INVOKABLE void openImportRecord(const QString& recordId);

    /// 拖拽重排的提交入口；from/to 为 openDocuments 下标。
    Q_INVOKABLE void moveDocument(int fromIndex, int toIndex);
    Q_INVOKABLE void generateVolumeMesh(double sizeMm);
    Q_INVOKABLE void toggleVolumeMeshPreview();
    /// 当前活动零件拥有生成任务时请求取消并返回 true；否则仅返回 false。
    /// 仅请求取消当前零件发起的划分。返回是否发出了取消请求。
    Q_INVOKABLE bool cancelVolumeMeshTool();
    Q_INVOKABLE void previewVolumeMesh(const QString& part, const QString& asset);
    Q_INVOKABLE void showSourceGeometry();
    Q_INVOKABLE void bindPreviewedVolumeMesh();
    Q_INVOKABLE void selectGeometrySource(int ordinal);
    Q_INVOKABLE void selectPartGeometry(const QString& part, int ordinal);
    Q_INVOKABLE void previewGeometryRepair(double toleranceMm);
    Q_INVOKABLE void showGeometryRepairCandidate(bool shown);
    Q_INVOKABLE void saveGeometryRepair();
    Q_INVOKABLE void discardGeometryRepair();
    Q_INVOKABLE void showMatchingVolumeMesh();
    Q_INVOKABLE void cancelMatchingVolumeMesh();
    Q_INVOKABLE void retranslateGeometryLabels();
    Q_INVOKABLE void refreshVolumeMeshCatalog();
    /// 按需读取活动零件能力，切换零件后由面板重新请求。
    Q_INVOKABLE void requestAssetCapabilities();
    /// 归档变化时刷新已有订阅，未请求能力的零件保持空快照。
    Q_INVOKABLE void refreshRequestedAssetCapabilities();
    [[nodiscard]] bool volumeMeshBusy() const {
        return m_volumeWork.valid() || m_preparedPartAsset.has_value();
    }
    [[nodiscard]] bool volumeGenerating() const {
        return m_volumeGeneration && m_volumeGeneration->started;
    }
    [[nodiscard]] bool volumeWriting() const {
        return m_volumeGeneration.has_value() || m_volumeBinding;
    }
    [[nodiscard]] QString volumeMeshStatus() const { return m_volumeMeshStatus; }
    [[nodiscard]] QString previewedVolumeMesh() const { return m_volumePreview.asset; }
    [[nodiscard]] QVariantMap geometryRepair() const;
    [[nodiscard]] QVariantMap geometryRepairCatalog() const { return m_geometryRepairCatalog; }
    [[nodiscard]] const QVariantMap& volumeMeshCatalog() const { return m_volumeCatalog.versions; }
    /// 活动零件的已提交资产快照，后台查询期间或活动文档没有零件时为空。
    [[nodiscard]] const QVariantMap& assetCapabilities() const { return m_assetCapabilities.data; }
    [[nodiscard]] const QString& assetCapabilitiesError() const {
        return m_assetCapabilities.error;
    }
    [[nodiscard]] QString volumeMeshCatalogError() const;

  signals:
    void fillControllerChanged();
    void viewportResultChanged();
    void viewportLayersChanged();
    void meshLogGroupsChanged();
    void volumeMeshChanged();
    void geometryRepairChanged();
    void geometryRepairCatalogChanged();
    void geometrySourceSelected(const QString& part, int ordinal);
    void geometryRepairSaved(const QString& part, int ordinal);
    void volumeMeshPreviewReady(const QString& part, const QString& asset);
    void volumeMeshCommitted(const QString& part);
    void volumeMeshCatalogChanged();
    void assetCapabilitiesChanged();
    void volumeMeshCatalogErrorChanged();
    /// 网格生成启动时携带原始工程、零件和毫米边长，完成时报告发布结果。
    void volumeMeshGenerationStarted(const QString& project, const QString& part, double sizeMm);
    void volumeMeshGenerationCancelling();
    void volumeMeshGenerationFinished(const QString& message, const QString& asset,
                                      quint64 revision);
    void errorChanged();
    void projectOperationPendingChanged();
    /// operation 为
    /// create/open/save/analysis-sequence/analysis-mesh-type；成功表示已提交并发布快照。
    void projectOperationFinished(const QString& operation, bool succeeded);
    void projectChanged();
    void projectCreated(const QString& path);
    void projectOpened(const QString& path);
    void projectSaved(const QString& path);
    void variableDocumentChanged();
    /// 捕获的工程代次对应请求完成；旧工程结果不改变当前投影。
    void variableDocumentFinished(quint64 generation, bool succeeded);
    void importsChanged();
    void planSettingsChanged();
    void materialConfirmationPendingChanged();
    void materialConfirmationFinished(bool succeeded);
    void fillSettingsConfirmationPendingChanged();
    void fillSettingsConfirmationFinished(bool succeeded);
    void gateLocationSettingsConfirmationPendingChanged();
    void gateLocationSettingsConfirmationFinished(bool succeeded);
    void projectImported();
    void importPendingChanged();
    void projectImportFinished(quint64 requestId, bool operationSucceeded, bool projectionUpdated);
    /// 导入请求的发布结果待工程重新打开确认，尚未交付成功或失败终态。
    void importPublicationNeedsRecovery(quint64 requestId);
    void importPreviewChanged();
    /// 当前请求完成且发布快照后触发；取消或在通知中被替换的请求不触发。
    void importPreviewFinished(quint64 requestId, bool succeeded);
    void documentsChanged();
    void activeDocumentChanged();

  protected:
    /// 将只拥有工作输入的任务交给后台。提交失败时抛出异常，任务不会执行。
    virtual void startBackgroundWork(std::function<void()> work);
    /// 工程体网格目录查询只持有路径和修订。
    virtual void startVolumeMeshCatalogWork(std::function<void()> work);
    /// 完整零件能力查询只持有路径、修订和活动零件身份。
    virtual void startAssetCapabilitiesWork(std::function<void()> work);
    /// 将字段读取加入原生预检工作池。任务持有 Rust 请求的所有权。
    virtual void startVtuResultWork(std::function<void()> work);
    /// 工程导入已提交后同步展示投影。调用方在失败时可用同一记录重试。
    virtual bool refresh_committed_import_projection();

  private:
    [[nodiscard]] const panta::ffi::ProjectService& projectService() const override {
        return *m_service;
    }
    [[nodiscard]] QString sessionActiveDocumentId() const override { return m_activeDocumentId; }
    [[nodiscard]] quint64 sessionMeshSelection() const override { return m_meshSelection; }
    [[nodiscard]] QString sessionResultColormapId() const override {
        return QStringLiteral("viridis");
    }
    void clearSessionError() override { clearError(); }
    void reportSessionError(const QString& code, const QString& category,
                            const QString& detail) override {
        fail(code, category, detail);
    }
    void notifySessionMeshChanged() override { emit meshChanged(); }
    void enqueueVtuResultWork(std::function<void()> work) override {
        startVtuResultWork(std::move(work));
    }
    enum class SceneKind : std::uint8_t { Model, AnalysisMesh, ImportedResult, FillResult };
    struct DisplayScene {
        std::shared_ptr<const visualization::SurfaceMeshSnapshot> mesh;
        SceneKind kind = SceneKind::Model;
        QString meshAsset{};
        quint64 meshRevision = 0;
        bool meshReusesSource = false;

        [[nodiscard]] QString analysisMeshKey() const;
    };
    struct LayerSettings {
        bool visible = true;
        bool edgesVisible = true;
        QSet<std::size_t> hiddenLayers;

        bool operator==(const LayerSettings&) const = default;
    };
    struct ViewportLayerInputs {
        QString project;
        QString document;
        QString assetKey;
        QString settingsKey;
        bool hasEdges = false;
        std::vector<QString> bodyNames{};
        LayerSettings settings{};

        bool operator==(const ViewportLayerInputs&) const = default;
    };
    struct ViewportResultInputs {
        SceneKind kind = SceneKind::Model;
        int frameCount = 0;
        int frame = 0;
        QString time;
        QString colormap;
        std::weak_ptr<const visualization::SurfaceMeshSnapshot> mesh;
    };

    [[nodiscard]] DisplayScene display_scene() const;
    [[nodiscard]] static QString meshVersionKey(const QString& asset, quint64 revision);
    [[nodiscard]] QString viewportAssetKey(const DisplayScene& scene) const;
    [[nodiscard]] QString viewportMeshLabel(const DisplayScene& scene) const;
    [[nodiscard]] QVariantMap analysisSceneMeshRow(const QString& asset) const;
    [[nodiscard]] QString layerSettingsKey(const DisplayScene& scene) const;
    [[nodiscard]] const LayerSettings* layerSettings(const DisplayScene& scene) const;
    [[nodiscard]] bool fillMatchesDocument() const;
    [[nodiscard]] bool fillControlsPlayback() const;
    [[nodiscard]] QVariantList volumeMeshRows() const;
    void refreshViewportLayers();
    void refreshViewportResult();
    void refreshMeshLogGroups();
    void invalidatePartDisplaySelection();

    struct VolumeMeshDisplay {
        std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> mesh;
        QString asset;
        bool reusesSource = false;

        [[nodiscard]] explicit operator bool() const { return mesh != nullptr; }
    };
    using VolumeMeshMatchHandle = std::shared_ptr<const rust::Box<panta::ffi::VolumeMeshMatch>>;
    struct VolumeMeshWork {
        std::optional<rust::Box<panta::ffi::VolumeMeshPreflight>> preflight;
        std::optional<rust::Box<panta::ffi::ProjectOperationCompletion>> completion;
        VolumeMeshMatchHandle matched;
        VolumeMeshDisplay preview;
        std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> geometry;
        std::optional<std::uint32_t> geometryOrdinal;
        std::optional<quint64> workspaceSelectionRequest;
        quint64 projectRevision = 0;
        QString part;
        QString geometrySourceName;
        QString geometryFormat;
        QString geometryDiagnosis;
        QString geometryReport;
        bool geometryCanRepair = false;
        QString error;
    };
    struct VolumeMeshGeneration {
        rust::Box<panta::ffi::VolumeMeshCancellation> cancellation;
        QString project;
        QString part;
        std::uint32_t ordinal;
        double sizeMm;
        bool started = false;
    };
    struct PendingVolumePreview {
        QString part;
        QString asset;
    };
    struct PendingGeometrySelection {
        QString part;
        int ordinal = 0;
        quint64 request = 0;
        std::uint64_t epoch = 0;
    };
    struct VolumeMeshCatalog {
        std::optional<quint64> projectRevision;
        QVariantMap versions;
        QMap<QString, QString> partErrors;
        QString error;
    };
    struct AssetCapabilitiesRead {
        QVariantMap data;
        QString error;
    };
    [[nodiscard]] bool hasActiveSolidPart() const;
    void loadVolumeMeshPreview(const QString& asset);
    void loadPartAsset(const QString& part, std::uint32_t geometryOrdinal,
                       const QString& meshAsset = {}, VolumeMeshMatchHandle matched = {});
    void applyPartAsset(VolumeMeshWork& work);
    void cancelPartAssetActivation();
    [[nodiscard]] std::optional<rust::Box<panta::ffi::ProjectOperationCompletion>>
    startVolumeMeshGeneration(rust::Box<panta::ffi::VolumeMeshPreflight> preflight,
                              VolumeMeshGeneration& generation, const QString& warning);
    void resumeVolumeMeshPreview();
    void pollVolumeMesh();
    void resetVolumeMeshTool(bool notify = true);
    enum class GeometryRepairAction : std::uint8_t { Inspect, Preview, Save };
    struct GeometryRepairWork {
        GeometryRepairAction action = GeometryRepairAction::Inspect;
        std::uint64_t epoch = 0;
        int ordinal = 0;
        bool explicitSelection = false;
        QString diagnosis;
        QString report;
        bool canRepair = false;
        std::optional<rust::Box<panta::ffi::GeometryRepairCandidate>> candidate;
        std::optional<rust::Box<panta::ffi::ProjectOperationCompletion>> completion;
        std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> mesh;
    };
    void startGeometryRepairRead(int ordinal, std::optional<double> tolerance,
                                 bool explicitSelection = false);
    static GeometryRepairWork inspectGeometrySource(const panta::ffi::GeometryRepairSource& source,
                                                    int ordinal);
    void refreshGeometryRepairCatalog();
    void resetGeometryRepair(bool inspect = true);
    void pollGeometryRepair();
    [[nodiscard]] QString selectedGeometryVolumeMesh() const;
    struct GeneratedMeshLabel {
        std::uint32_t geometryOrdinal;
        double sizeMm;
    };
    static QString generatedMeshName(GeneratedMeshLabel mesh);
    void startVolumeMeshCatalogRead();
    void pollVolumeMeshCatalog();
    void clearAssetCapabilities();
    void resetAssetCapabilities();
    void startAssetCapabilitiesRead();
    void pollAssetCapabilities();
    bool beginProjectOperation(panta::ffi::ProjectOperationInput input);
    void prepareActiveMesh();
    bool fail(const panta::ffi::ProjectDiagnostic& diagnostic);
    bool fail(const QString& code, const QString& category = QStringLiteral("validation"),
              const QString& detail = {});
    bool applySnapshot(const panta::ffi::ProjectSnapshotResult& result);
    bool applySnapshot(const panta::ffi::ProjectSnapshot& snapshot);
    bool applyVariableDocument(const panta::ffi::VariableDocumentResult& result);
    void resetVariableDocument();
    bool beginVariableDocument(const std::string& source, bool save, quint64 expectedGeneration,
                               quint64 expectedRevision);
    void applyImports(const rust::Vec<panta::ffi::ProjectImport>& imports);
    bool refreshImports();
    void refreshPlanSettings();
    enum class ConfirmationKind : std::uint8_t {
        None,
        Material,
        FillSettings,
        GateLocationSettings
    };
    void finish_metadata_confirmation();
    void set_pending_confirmation(ConfirmationKind kind);
    static bool toBoundaryText(const QString& text, std::string* out, QString* error);

    void refresh_workspace(bool forceActiveNotification = false);
    void drain_activations();
    void sync_activation_poll();
    void finish_import_preview();
    bool accept_import_request(const panta::ffi::ImportRequestResult& result);
    void finish_import();
    void clear_import_preview_state();

    QString m_defaultLocation;
    const QVariantList m_analysisSequences;
    const QVariantList m_meshTypes;
    QVariantMap m_defaultMaterial;
    QString m_error;
    QString m_errorCode;
    QString m_errorCategory;
    QString m_errorDetail;
    QString m_currentPath;
    QString m_currentName;
    QString m_variableSource;
    QVariantList m_variableValues;
    QVariantList m_variableDiagnostics;
    quint64 m_variableGeneration = 0;
    quint64 m_variableRevision = 0;
    QString m_lastCreatedPath;
    bool m_dirty = false;
    bool m_projectOperationPending = false;
    bool m_meshPreparationPending = false;
    quint64 m_meshSelection = 0;
    bool m_importPreviewLargeMeshWarning = false;
    quint64 m_importPreviewExpandedBytes = 0;
    QStringList m_importedPartNames;
    QStringList m_importedPartIds;
    bool m_importPreviewReady = false;
    QString m_importPreviewName;
    QString m_importPreviewDimensions;
    quint64 m_importPreviewTriangleCount = 0;
    quint64 m_importRequest = 0;
    bool m_importPending = false;
    ImportInteractionController* m_importInteraction = nullptr;
    QVariantList m_openDocuments;
    QString m_activeDocumentId;
    /// Rust 当前方案快照的 Qt 投影，不拥有独立领域选择。
    QVariantMap m_planSettings;
    /// 当前活动文档的 C++ 显示 DTO；Rust ProjectService 拥有所有驻留 Mesh 与缓存策略。
    std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> m_activeMesh;
    VolumeMeshDisplay m_volumePreview;
    std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> m_repairSourceMesh;
    std::shared_ptr<const panta::visualization::SurfaceMeshSnapshot> m_repairCandidateMesh;
    std::optional<rust::Box<panta::ffi::GeometryRepairCandidate>> m_repairCandidate;
    QVariantList m_geometrySources;
    QVariantMap m_geometryRepairCatalog;
    QString m_geometrySourceName;
    QString m_geometryFormat;
    QString m_geometryDiagnosis;
    QString m_geometryInspectionReport;
    QString m_geometryRepairReport;
    VolumeMeshMatchHandle m_matchingVolume;
    std::future<GeometryRepairWork> m_geometryRepairWork;
    QTimer m_geometryRepairPoll;
    std::uint64_t m_geometryRepairEpoch = 0;
    int m_geometryOrdinal = 0;
    bool m_geometryCanRepair = false;
    bool m_geometryCandidateShown = false;
    bool m_geometryRefreshQueued = false;
    bool m_geometryPreviewPending = false;
    bool m_geometrySelectionPending = false;
    bool m_geometryRepairSaving = false;
    QPointer<FillController> m_fillController;
    QMap<QString, QMap<QString, LayerSettings>> m_documentLayerSettings;
    /// 用于合并属性通知，不持有网格，也不参与当前场景选择。
    ViewportLayerInputs m_viewportLayerInputs;
    ViewportResultInputs m_viewportResultInputs;
    QVariantList m_meshLogGroups;
    VtuResultController* m_vtuResult = nullptr;
    std::optional<VolumeMeshGeneration> m_volumeGeneration;
    std::future<VolumeMeshWork> m_volumeWork;
    QTimer m_volumePoll;
    quint64 m_volumeSelection = 0;
    bool m_volumeGenerationTransition = false;
    bool m_volumeDiscard = false;
    bool m_volumeBinding = false;
    QString m_volumeMeshStatus;
    std::optional<PendingVolumePreview> m_pendingVolumePreview;
    std::optional<VolumeMeshWork> m_preparedPartAsset;
    std::optional<PendingGeometrySelection> m_pendingGeometrySelection;
    quint64 m_geometrySelectionRequest = 0;
    QString m_volumeCatalogPath;
    VolumeMeshCatalog m_volumeCatalog;
    std::future<VolumeMeshCatalog> m_volumeCatalogRead;
    quint64 m_volumeCatalogRequest = 0;
    quint64 m_volumeCatalogStarted = 0;
    AssetCapabilitiesRead m_assetCapabilities;
    std::future<AssetCapabilitiesRead> m_assetCapabilitiesRead;
    std::stop_source m_assetCapabilitiesStop;
    quint64 m_assetCapabilitiesRevision = 0;
    bool m_assetCapabilitiesRequested = false;
    QTimer m_importPreviewPoll;
    QTimer m_importPoll;
    quint64 m_previewRequest = 0;
    bool m_importPreviewPending = false;
    bool m_importPreviewIsGeometry = false;
    bool m_importPreviewIsIndexedGrid = false;
    double m_importPreviewCoordinateScale = 0.0;
    quint64 m_importPreviewTetrahedra = 0;
    QVariantList m_importPreviewFields;
    QStringList m_importPreviewSkippedFields;
    std::array<double, 3> m_unscaledImportDimensions{};
    bool m_importPreviewHasBrep = false;
    bool m_importPreviewHasEmbeddedMesh = false;
    QString m_importPreviewSourceUnits;
    QTimer m_activationPoll;
    QTimer m_metadataConfirmationPoll;
    ConfirmationKind m_pendingConfirmation = ConfirmationKind::None;
    rust::Box<panta::ffi::ProjectService> m_service;
};

} // namespace panta::bridge
