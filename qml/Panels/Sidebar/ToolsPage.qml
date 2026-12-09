// 工具页在帮助信息和当前网格上下文工具间切换。
import QtQuick

Item {
    id: page
    property bool meshToolOpen: false
    // 模式由 Sidebar 宿主持有，并作为绑定输入传入本页。
    property alias toolMode: meshTool.toolMode
    property alias meshActionsAvailable: meshTool.meshActionsAvailable
    property alias meshBusy: meshTool.meshBusy
    property alias meshPlan: meshTool.meshPlan
    property alias meshTypes: meshTool.meshTypes
    property alias meshTypeSelectionAvailable: meshTool.meshTypeSelectionAvailable
    property alias canGenerateVolumeMesh: meshTool.canGenerateVolumeMesh
    property alias sourceDescription: meshTool.sourceDescription
    property alias geometryRepair: meshTool.geometryRepair
    property alias volumeMeshes: meshTool.volumeMeshes
    property alias previewedMeshAsset: meshTool.previewedMeshAsset
    signal generateRequested(real sizeMm)
    signal analysisMeshTypeRequested(string projectPath, real revision, string importId, string meshType)
    signal cancelRequested
    signal repairRequested(real toleranceMm)
    signal repairSavedRequested
    signal repairDiscardedRequested
    signal matchingMeshRequested
    signal matchingMeshCancelled

    objectName: "toolsPage"

    InformationPanel {
        objectName: "toolsInformation"
        anchors.fill: parent
        visible: !page.meshToolOpen
        titleText: qsTranslate("TaskPanelInformation", "Information")
        messages: [qsTranslate("TaskPanelToolsHelp", "Use the tools above to access each tool."), qsTranslate("TaskPanelToolsHelp", "Open a tool's help to learn how to use it."), qsTranslate("TaskPanelToolsHelp", "Hold Ctrl while clicking to select multiple entities.")]
    }

    MeshToolPanel {
        id: meshTool
        anchors.fill: parent
        visible: page.meshToolOpen
        onAnalysisMeshTypeRequested: (projectPath, revision, importId, meshType) => page.analysisMeshTypeRequested(projectPath, revision, importId, meshType)
        onGenerateRequested: sizeMm => page.generateRequested(sizeMm)
        onCancelRequested: page.cancelRequested()
        onRepairRequested: toleranceMm => page.repairRequested(toleranceMm)
        onRepairSavedRequested: page.repairSavedRequested()
        onRepairDiscardedRequested: page.repairDiscardedRequested()
        onMatchingMeshRequested: page.matchingMeshRequested()
        onMatchingMeshCancelled: page.matchingMeshCancelled()
    }
    function focusMeshTool(modeOrTarget) {
        const targets = {
            generate: "settings",
            diagnosis: "diagnosis",
            repair: "repair",
            statistics: "statistics",
            settings: "settings"
        };
        const target = targets[modeOrTarget];
        Qt.callLater(() => {
            if (page.visible && page.meshToolOpen && target)
                meshTool.focusTarget(target);
        });
    }
}
