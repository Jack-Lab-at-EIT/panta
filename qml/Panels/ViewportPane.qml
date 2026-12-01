// CaeViewport 原生视口与视口文档页签；工程网格由 Rust 服务快照提供。
// 仅进入启用 Bridge 的构建变体，QML 无法覆盖原生视口表面。
import QtQuick
import QtQuick.Layouts
import Panta.Visualization

PanelSurface {
    id: panel

    property var meshSource: null
    property var fillModel: null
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
        onCloseRequested: panel.closeRequested()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        GridLayout {
            id: modelAndGate
            Layout.fillWidth: true
            Layout.fillHeight: true
            columns: panel.gateEditing && width >= Theme.leftPanelMinimumWidth * 3 ? 2 : 1
            rowSpacing: 0
            columnSpacing: Theme.spacingSmall

            CaeViewport {
                objectName: "caeViewport"
                Layout.fillWidth: true
                Layout.fillHeight: true
                meshSource: panel.fillModel?.showingResult ? panel.fillModel : panel.meshSource
                gatePicking: panel.gateEditing && !panel.fillModel.gateSaving
                gateMarkers: panel.fillModel?.gateMarkers ?? []
                onSurfacePicked: (x, y, z) => panel.fillModel?.placeGate(x, y, z)
                onGateMarkerPicked: index => panel.fillModel?.chooseGateCandidate(index)
            }

            PanelSurface {
                id: gateEditor
                objectName: "gateEditor"
                visible: panel.gateEditing
                Layout.fillWidth: modelAndGate.columns === 1
                Layout.preferredWidth: Theme.leftPanelMinimumWidth
                Layout.preferredHeight: gateControls.implicitHeight + 2 * Theme.spacingMedium
                Layout.alignment: Qt.AlignTop
                onVisibleChanged: {
                    if (visible)
                        gateDiameter.text = String(panel.fillModel.gateDiameter);
                }

                ColumnLayout {
                    id: gateControls
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: Theme.spacingMedium
                    spacing: Theme.spacingSmall

                    ThemedLabel {
                        Layout.fillWidth: true
                        text: panel.fillModel?.choosingGateCandidate ? qsTranslate("FillWorkflow", "Gate Location Results") : qsTranslate("FillWorkflow", "Injection Locations")
                    }

                    ThemedLabel {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: {
                            if (panel.fillModel?.gateSaving)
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
                            enabled: !(panel.fillModel?.gateSaving ?? false)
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
                            enabled: !(panel.fillModel?.gateSaving ?? false)
                            onClicked: panel.fillModel.cancelGate()
                        }
                        ThemedButton {
                            objectName: "gateConfirmAction"
                            text: qsTranslate("FillWorkflow", "Confirm")
                            primaryAction: true
                            enabled: (panel.fillModel?.gateHasPoint ?? false) && !(panel.fillModel?.gateSaving ?? false)
                            onClicked: panel.fillModel.confirmGate()
                        }
                    }
                }
            }
        }

        AnalysisLogPanel {
            id: analysisLogs
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(Theme.analysisLogHeight, panel.height * Theme.analysisLogMaximumRatio)
            visible: panel.logsOpen && !panel.gateEditing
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
