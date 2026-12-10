// 单个网格修订的 Logs 子树。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: tree
    objectName: "meshLogsNode_" + tree.nodeId

    required property var logGroup
    required property string nodeId
    property bool expanded: true
    readonly property alias actionButton: logActionButton
    property bool resultSelectionBlocked: false
    property bool volumeMeshBusy: false
    property string unavailableVtuField: ""
    property var vtuResultFields: []
    property int selectedVtuField: -1
    property var fillModel: null

    signal toggleRequested
    signal resultSelected(string runId, string resultId)
    signal vtuResultSelected(int field)
    signal logRunSelected(string runId)

    function fillJobLabel(run) {
        const kind = run.meshLog ? qsTranslate("AnalysisLogCategory", "Mesh Log") : qsTranslate("FillHistory", "Fill job");
        return [kind, run.startedAt || run.id].filter(value => value && value.length > 0).join(" · ");
    }

    function logRunLabel(run) {
        const status = run.historyError ? qsTranslate("FillHistory", "Unavailable (%1)").arg(run.status) : run.status;
        const kind = run.meshLog ? qsTranslate("AnalysisLogCategory", "Mesh Log") : qsTranslate("FillHistory", "Fill job");
        return [kind, run.startedAt, status].filter(value => value && value.length > 0).join(" · ");
    }

    function importedFieldLabel(field): string {
        const label = qsTranslate("ImportedResults", "Imported Results") + " · " + field.name;
        if (!vtuResultFields.some(other => other.name === field.name && other.pointData !== field.pointData))
            return label;
        const association = field.pointData ? qsTranslate("ImportDialogVtu", "Point data") : qsTranslate("ImportDialogVtu", "Cell data");
        return label + " (" + association + ")";
    }

    Layout.fillWidth: true
    Layout.leftMargin: Theme.spacingLarge * 3
    spacing: 0

    ThemedToolButton {
        id: logActionButton
        objectName: "meshLogsNodeAction_" + tree.nodeId
        Layout.fillWidth: true
        text: (tree.expanded ? "▾ " : "▸ ") + qsTranslate("ImportTask", "Logs")
        iconName: "ribbon-logs"
        preserveIconColors: true
        iconSize: Theme.iconSizeSmall
        contentAlignLeft: true
        contentColor: Theme.colorText
        contentPadding: Theme.spacingSmall
        onClicked: tree.toggleRequested()
    }

    ColumnLayout {
        objectName: "meshLogsContents_" + tree.nodeId
        Layout.fillWidth: true
        Layout.leftMargin: Theme.spacingLarge
        visible: tree.expanded
        spacing: Theme.spacingTiny

        ColumnLayout {
            objectName: "importedVtuResults_" + tree.nodeId
            Layout.fillWidth: true
            visible: tree.logGroup?.imported === true && (tree.vtuResultFields.length > 0 || tree.unavailableVtuField.length > 0)
            enabled: !(tree.fillModel?.gateEditing ?? false) && !(tree.fillModel?.gateSaving ?? false)
            spacing: Theme.spacingTiny

            ThemedCheckBox {
                id: importedMesh
                objectName: "importedVtuMesh_" + tree.nodeId
                Layout.fillWidth: true
                text: tree.unavailableVtuField.length > 0 ? qsTranslate("ImportedResults", "Mesh · %1 unavailable").arg(tree.unavailableVtuField) : qsTranslate("ImportDialogVtu", "Mesh")
                enabled: !tree.resultSelectionBlocked && !tree.volumeMeshBusy
                checked: tree.selectedVtuField < 0
                nextCheckState: () => importedMesh.checkState
                onClicked: tree.vtuResultSelected(-1)
            }
            Repeater {
                model: tree.vtuResultFields
                delegate: ThemedCheckBox {
                    id: importedField
                    required property int index
                    required property var modelData
                    objectName: "importedVtuField_" + tree.nodeId + "_" + index
                    Layout.fillWidth: true
                    text: tree.importedFieldLabel(modelData)
                    enabled: !tree.resultSelectionBlocked
                    checked: tree.selectedVtuField === index
                    nextCheckState: () => importedField.checkState
                    onClicked: tree.vtuResultSelected(index)
                }
            }
        }

        Repeater {
            model: tree.logGroup?.runs ?? []
            delegate: ColumnLayout {
                id: fillLogRun
                required property var modelData
                objectName: "fillLogRun_" + fillLogRun.modelData.id
                Layout.fillWidth: true
                spacing: Theme.spacingTiny

                ThemedLabel {
                    Layout.fillWidth: true
                    visible: fillLogRun.modelData.resultGroups?.length > 0 && (fillLogRun.modelData.historyError?.length ?? 0) > 0
                    text: fillLogRun.modelData.historyError ?? ""
                    textSize: Theme.fontSmall
                    textColor: Theme.colorTextMuted
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: (fillLogRun.modelData.resultGroups?.length ?? 0) > 0
                    spacing: 0
                    AnalysisResultsTree {
                        Layout.fillWidth: true
                        run: fillLogRun.modelData
                        enabled: !tree.resultSelectionBlocked
                        showHeadings: false
                        resultLabelPrefix: tree.fillJobLabel(fillLogRun.modelData)
                        useCommittedSelection: true
                        committedResultId: tree.fillModel?.displayedRunId === fillLogRun.modelData.id ? tree.fillModel.displayedField : ""
                        onResultSelected: resultId => tree.resultSelected(fillLogRun.modelData.id, resultId)
                    }
                    ThemedToolButton {
                        objectName: "fillLogDetailsAction_" + fillLogRun.modelData.id
                        iconName: "ribbon-logs"
                        preserveIconColors: true
                        accessibleName: tree.logRunLabel(fillLogRun.modelData)
                        onClicked: tree.logRunSelected(fillLogRun.modelData.id)
                    }
                }
                ThemedToolButton {
                    Layout.fillWidth: true
                    visible: (fillLogRun.modelData.resultGroups?.length ?? 0) === 0
                    text: tree.logRunLabel(fillLogRun.modelData)
                    iconName: "ribbon-logs"
                    preserveIconColors: true
                    iconSize: Theme.iconSizeSmall
                    contentAlignLeft: true
                    contentColor: Theme.colorText
                    contentPadding: Theme.spacingSmall
                    onClicked: tree.logRunSelected(fillLogRun.modelData.id)
                }
            }
        }
    }
}
