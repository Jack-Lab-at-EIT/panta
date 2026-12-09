// 左侧多页签宿主：装配工程任务、工具与 Shared Views。
import QtQuick
import QtQuick.Layouts

PanelSurface {
    id: panel
    property bool meshToolOpen: false
    property string meshToolMode: "generate"
    property alias meshActionsAvailable: toolsPage.meshActionsAvailable
    property alias meshBusy: toolsPage.meshBusy
    property alias meshPlan: toolsPage.meshPlan
    property alias meshTypeSelectionAvailable: toolsPage.meshTypeSelectionAvailable
    property alias canGenerateVolumeMesh: toolsPage.canGenerateVolumeMesh
    property alias meshSourceDescription: toolsPage.sourceDescription
    property alias geometryRepair: toolsPage.geometryRepair
    property alias meshStatisticsCatalog: toolsPage.volumeMeshes
    property alias meshStatisticsPreviewedAsset: toolsPage.previewedMeshAsset
    property alias geometryRepairCatalog: tasksPage.geometryRepairCatalog
    property alias selectedGeometryOrdinal: tasksPage.selectedGeometryOrdinal
    property alias geometrySelectionBusy: tasksPage.geometrySelectionBusy
    property alias projectOpen: tasksPage.projectOpen
    property alias projectName: tasksPage.projectName
    property alias importedPartNames: tasksPage.importedPartNames
    property alias importedPartIds: tasksPage.importedPartIds
    property alias activeDocumentId: tasksPage.activeDocumentId
    property alias activeDocumentTitle: tasksPage.activeDocumentTitle
    property alias importedPartAvailable: tasksPage.importedPartAvailable
    property alias analysisSequenceText: tasksPage.analysisSequenceText
    property alias analysisSequenceId: tasksPage.analysisSequenceId
    property alias materialText: tasksPage.materialText
    property alias materialId: tasksPage.materialId
    property alias fillSettingsConfirmed: tasksPage.fillSettingsConfirmed
    property alias gateLocationSettingsConfirmed: tasksPage.gateLocationSettingsConfirmed
    property alias meshType: tasksPage.meshType
    property alias meshTypes: tasksPage.meshTypes
    property alias logsOpen: tasksPage.logsOpen
    property alias logRunCount: tasksPage.logRunCount
    property alias resultHistoryContext: tasksPage.resultHistoryContext
    property alias gateResultRun: tasksPage.gateResultRun
    property alias vtuResultFields: tasksPage.vtuResultFields
    property alias selectedVtuField: tasksPage.selectedVtuField
    property alias unavailableVtuField: tasksPage.unavailableVtuField
    property alias vtuResultTimes: tasksPage.vtuResultTimes
    property alias vtuResultFrame: tasksPage.vtuResultFrame
    property alias vtuResultPlaying: tasksPage.vtuResultPlaying
    property alias fillModel: tasksPage.fillModel
    property alias volumeMeshCatalog: tasksPage.volumeMeshCatalog
    property alias previewedVolumeMesh: tasksPage.previewedVolumeMesh
    property alias volumeMeshBusy: tasksPage.volumeMeshBusy
    readonly property string activePartTitle: tasksPage.activePartTitle
    signal closeRequested
    signal openProjectRequested
    signal analysisSequenceRequested
    signal processSettingsRequested
    signal logsRequested
    signal resultHistoryChanged
    signal resultSelected(string runId, string resultId)
    signal vtuResultSelected(int field)
    signal vtuFrameSelected(int frame)
    signal vtuPlaybackRequested
    signal analyzeRequested
    signal injectionLocationsRequested
    signal materialRequested
    signal newProjectRequested
    signal openImportRequested(string recordId)
    signal meshGenerateRequested(real sizeMm)
    signal analysisMeshTypeRequested(string projectPath, real revision, string importId, string meshType)
    signal meshCancelRequested
    signal geometrySourceRequested(string part, int ordinal)
    signal repairRequested(real toleranceMm)
    signal repairSavedRequested
    signal repairDiscardedRequested
    signal matchingMeshRequested
    signal matchingMeshCancelled
    signal volumeMeshPreviewRequested(string part, string asset)
    signal volumeMeshBindingRequested
    implicitWidth: Theme.leftPanelMinimumWidth
    function openMeshTool(requestedMode: string) {
        panel.visible = true;
        if (panel.importedPartIds.length > 0 && panel.importedPartIds.indexOf(panel.activeDocumentId) < 0)
            panel.openImportRequested(panel.importedPartIds[panel.importedPartIds.length - 1]);
        if (panel.meshToolOpen && panel.meshToolMode !== requestedMode)
            panel.leaveMeshTool();
        panelTabs.currentIndex = 1;
        panel.meshToolMode = requestedMode;
        panel.meshToolOpen = true;
        toolsPage.focusMeshTool(requestedMode);
    }
    function revealCurrentAsset(geometryOnly: bool) {
        panel.visible = true;
        panelTabs.currentIndex = 0;
        tasksPage.focusCurrentAsset(geometryOnly);
    }
    function closeMeshTool() {
        panel.meshToolOpen = false;
    }
    function leaveMeshTool() {
        if (!panel.meshToolOpen)
            return;
        panel.closeMeshTool();
        panel.repairDiscardedRequested();
    }
    PaneCloseButton {
        onCloseRequested: panel.closeRequested()
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        PanelTabBar {
            id: panelTabs
            Layout.fillWidth: true
            rightPadding: Theme.paneCloseSize + 2 * Theme.spacingXSmall
            tabs: [qsTranslate("TaskPanelTitle", "Tasks"), qsTranslate("UiCommonNavigation", "Tools"), qsTranslate("UiCommonNavigation", "Shared Views")]
            onCurrentIndexChanged: panel.leaveMeshTool()
            onTabActivated: panel.leaveMeshTool()
        }
        StackLayout {
            objectName: "sidebarPages"
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: panelTabs.currentIndex
            ProjectTasksPage {
                id: tasksPage
                onMeshToolRequested: panel.openMeshTool("generate")
                onAnalyzeRequested: panel.analyzeRequested()
                onInjectionLocationsRequested: panel.injectionLocationsRequested()
                onOpenProjectRequested: panel.openProjectRequested()
                onAnalysisSequenceRequested: panel.analysisSequenceRequested()
                onProcessSettingsRequested: panel.processSettingsRequested()
                onLogsRequested: panel.logsRequested()
                onResultHistoryChanged: panel.resultHistoryChanged()
                onResultSelected: (runId, resultId) => panel.resultSelected(runId, resultId)
                onVtuResultSelected: field => panel.vtuResultSelected(field)
                onVtuFrameSelected: frame => panel.vtuFrameSelected(frame)
                onVtuPlaybackRequested: panel.vtuPlaybackRequested()
                onMaterialRequested: panel.materialRequested()
                onNewProjectRequested: panel.newProjectRequested()
                onOpenImportRequested: recordId => panel.openImportRequested(recordId)
                onGeometrySourceRequested: (part, ordinal) => panel.geometrySourceRequested(part, ordinal)
                onVolumeMeshPreviewRequested: (part, asset) => panel.volumeMeshPreviewRequested(part, asset)
                onVolumeMeshBindingRequested: panel.volumeMeshBindingRequested()
            }
            ToolsPage {
                id: toolsPage
                meshToolOpen: panel.meshToolOpen
                toolMode: panel.meshToolMode
                meshTypes: panel.meshTypes
                onAnalysisMeshTypeRequested: (projectPath, revision, importId, meshType) => panel.analysisMeshTypeRequested(projectPath, revision, importId, meshType)
                onGenerateRequested: sizeMm => panel.meshGenerateRequested(sizeMm)
                onCancelRequested: panel.meshCancelRequested()
                onRepairRequested: toleranceMm => panel.repairRequested(toleranceMm)
                onRepairSavedRequested: panel.repairSavedRequested()
                onRepairDiscardedRequested: panel.repairDiscardedRequested()
                onMatchingMeshRequested: panel.matchingMeshRequested()
                onMatchingMeshCancelled: panel.matchingMeshCancelled()
            }
            SharedViewsPage {}
        }
    }
}
