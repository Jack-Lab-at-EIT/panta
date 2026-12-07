// 左侧多页签宿主：装配工程任务、工具与 Shared Views。
import QtQuick
import QtQuick.Layouts

PanelSurface {
    id: panel
    property bool meshToolOpen: false
    property alias meshActionsAvailable: toolsPage.meshActionsAvailable
    property alias meshBusy: toolsPage.meshBusy
    property alias meshPreviewAvailable: toolsPage.previewAvailable
    property alias canSelectSolid3d: toolsPage.canSelectSolid3d
    property alias canGenerateVolumeMesh: toolsPage.canGenerateVolumeMesh
    property alias meshSelectionPending: toolsPage.selectionPending
    property alias analysisMeshType: toolsPage.analysisMeshType
    property alias meshSourceDescription: toolsPage.sourceDescription
    signal analysisMeshTypeRequested(string meshType)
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
    signal meshPreviewRequested
    signal meshCancelRequested
    signal volumeMeshPreviewRequested(string part, string asset)
    signal volumeMeshBindingRequested
    implicitWidth: Theme.leftPanelMinimumWidth
    function openMeshTool() {
        if (panel.importedPartIds.length > 0 && panel.importedPartIds.indexOf(panel.activeDocumentId) < 0)
            panel.openImportRequested(panel.importedPartIds[panel.importedPartIds.length - 1]);
        panelTabs.currentIndex = 1;
        panel.meshToolOpen = true;
    }
    function closeMeshTool() {
        panelTabs.currentIndex = 0;
        panel.meshToolOpen = false;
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
            onCurrentIndexChanged: panel.meshToolOpen = false
            onTabActivated: panel.meshToolOpen = false
        }
        StackLayout {
            objectName: "sidebarPages"
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: panelTabs.currentIndex
            ProjectTasksPage {
                id: tasksPage
                onMeshToolRequested: panel.openMeshTool()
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
                onVolumeMeshPreviewRequested: (part, asset) => panel.volumeMeshPreviewRequested(part, asset)
                onVolumeMeshBindingRequested: panel.volumeMeshBindingRequested()
            }
            ToolsPage {
                id: toolsPage
                meshToolOpen: panel.meshToolOpen
                meshTypes: panel.meshTypes
                onAnalysisMeshTypeRequested: meshType => panel.analysisMeshTypeRequested(meshType)
                onGenerateRequested: sizeMm => panel.meshGenerateRequested(sizeMm)
                onPreviewRequested: panel.meshPreviewRequested()
                onCancelRequested: panel.meshCancelRequested()
            }
            SharedViewsPage {}
        }
    }
}
