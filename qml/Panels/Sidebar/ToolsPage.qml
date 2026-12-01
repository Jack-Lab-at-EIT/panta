// 工具页装配当前网格工具与使用说明。
import QtQuick

Item {
    id: page
    property bool meshToolOpen: false
    property alias meshActionsAvailable: meshTool.meshActionsAvailable
    property alias meshBusy: meshTool.meshBusy
    signal generateRequested(real sizeMm)
    signal previewRequested
    signal cancelRequested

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
        onGenerateRequested: sizeMm => page.generateRequested(sizeMm)
        onPreviewRequested: page.previewRequested()
        onCancelRequested: page.cancelRequested()
    }
}
