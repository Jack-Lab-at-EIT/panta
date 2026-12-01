// CaeViewport 原生视口与视口文档页签；工程网格由 Rust 服务快照提供。
// 浇口编辑用独立非模态窗口，以免覆盖控件被原生 VTK 表面遮挡。
import QtQuick
import QtQuick.Layouts
import Panta.Visualization

PanelSurface {
    id: panel

    property var meshSource: null
    property var fillModel: null
    property Window ownerWindow
    property bool reducedMotion: false
    property bool logsOpen: false
    property string logContextId: ""
    property alias logRuns: analysisLogs.runs
    readonly property int logRunCount: analysisLogs.contextRuns.length
    readonly property var selectedLogRun: analysisLogs.currentRun
    readonly property bool gateEditing: fillModel?.gateEditing ?? false
    signal closeRequested

    function selectLatestLogRun() {
        analysisLogs.selectLatestRun();
    }

    PaneCloseButton {
        visible: !panel.gateEditing
        onCloseRequested: panel.closeRequested()
    }

    Shortcut {
        sequence: "Escape"
        enabled: panel.gateEditing && !gateEditor.saving
        onActivated: panel.fillModel.cancelGate()
    }

    DialogWindow {
        id: gateEditor
        objectName: "gateEditor"
        ownerWindow: panel.ownerWindow
        modality: Qt.NonModal
        flags: Qt.Tool | Qt.FramelessWindowHint
        visible: panel.visible && panel.gateEditing
        readonly property bool saving: panel.fillModel?.gateSaving ?? false
        escapeEnabled: !saving
        width: Theme.leftPanelMinimumWidth
        height: Theme.titlebarHeight + Theme.spacingSmall + gateControls.implicitHeight + 2 * Theme.spacingMedium
        title: panel.fillModel?.choosingGateCandidate ? qsTranslate("FillWorkflow", "Gate Location Results") : qsTranslate("FillWorkflow", "Injection Locations")

        onVisibleChanged: {
            if (visible) {
                const corner = panel.mapToGlobal(Math.max(Theme.spacingMedium, panel.width - width - Theme.spacingMedium), Theme.spacingMedium);
                x = Math.round(corner.x);
                y = Math.round(corner.y);
                gateDiameter.text = String(panel.fillModel.gateDiameter);
            }
        }

        onClosing: event => {
            event.accepted = false;
            if (!saving)
                panel.fillModel.cancelGate();
        }

        DialogFrame {
            window: gateEditor
            closeEnabled: !gateEditor.saving

            ColumnLayout {
                id: gateControls
                Layout.fillWidth: true
                Layout.margins: Theme.spacingMedium
                spacing: Theme.spacingSmall

                ThemedLabel {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textColor: panel.fillModel?.gateError.length > 0 ? Theme.colorError : Theme.colorTextMuted
                    text: {
                        if (gateEditor.saving)
                            return qsTranslate("FillWorkflow", "Checking the gate against the current mesh…");
                        if (panel.fillModel?.gateError.length > 0)
                            return panel.fillModel.gateError;
                        if (panel.fillModel?.gateArea > 0)
                            return qsTranslate("FillWorkflow", "Inlet area %1 mm²").arg(panel.fillModel.gateArea.toFixed(2));
                        if (panel.fillModel?.gateHasPoint)
                            return qsTranslate("FillWorkflow", "Confirm to apply this gate.");
                        if (panel.fillModel?.choosingGateCandidate)
                            return qsTranslate("FillWorkflow", "Select a candidate on the model.");
                        return qsTranslate("FillWorkflow", "Click the cavity surface to place the gate.");
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    ThemedLabel {
                        Layout.fillWidth: true
                        text: qsTranslate("FillWorkflow", "Gate diameter")
                    }
                    ThemedTextField {
                        id: gateDiameter
                        objectName: "gateDiameterField"
                        Layout.preferredWidth: Theme.controlHeight * 3
                        enabled: !gateEditor.saving
                        Accessible.name: qsTranslate("FillWorkflow", "Gate diameter")
                        validator: DoubleValidator {
                            bottom: 0
                            locale: "C"
                            notation: DoubleValidator.StandardNotation
                        }
                        onTextEdited: panel.fillModel?.setGateDiameter(Number(text))
                    }
                    ThemedLabel {
                        text: "mm"
                    }
                }

                RowLayout {
                    Layout.alignment: Qt.AlignRight
                    ThemedButton {
                        objectName: "gateCancelAction"
                        text: qsTranslate("DialogAction", "Cancel")
                        enabled: !gateEditor.saving
                        onClicked: panel.fillModel.cancelGate()
                    }
                    ThemedButton {
                        objectName: "gateConfirmAction"
                        text: qsTranslate("FillWorkflow", "Confirm")
                        primaryAction: true
                        enabled: (panel.fillModel?.gateHasPoint ?? false) && !gateEditor.saving
                        onClicked: panel.fillModel.confirmGate()
                    }
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        CaeViewport {
            objectName: "caeViewport"
            Layout.fillWidth: true
            Layout.fillHeight: true
            meshSource: panel.fillModel?.showingResult ? panel.fillModel : panel.meshSource
            gatePicking: panel.gateEditing && !gateEditor.saving
            gateMarkers: panel.fillModel?.gateMarkers ?? []
            onSurfacePicked: (x, y, z) => panel.fillModel?.placeGate(x, y, z)
            onGateMarkerPicked: index => panel.fillModel?.chooseGateCandidate(index)
        }

        AnalysisLogPanel {
            id: analysisLogs
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(Theme.analysisLogHeight, panel.height * Theme.analysisLogMaximumRatio)
            visible: panel.logsOpen
            contextId: panel.logContextId
            onCloseRequested: panel.logsOpen = false
        }

        DocumentTabBar {
            objectName: "documentTabBar"
            Layout.fillWidth: true
            documents: panel.meshSource ? panel.meshSource.openDocuments : []
            activeDocumentId: panel.meshSource ? panel.meshSource.activeDocumentId : ""
            reducedMotion: panel.reducedMotion
            onActivateDocument: documentId => panel.meshSource.activateDocument(documentId)
            onCloseDocument: documentId => panel.meshSource.closeDocument(documentId)
            onMoveDocument: (fromIndex, toIndex) => panel.meshSource.moveDocument(fromIndex, toIndex)
        }
    }
}
