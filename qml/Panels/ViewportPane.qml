// CaeViewport 原生视口与视口文档页签；工程网格由 Rust 服务快照提供。
pragma ComponentBehavior: Bound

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
        visible: !panel.gateEditing
        onCloseRequested: panel.closeRequested()
    }

    Shortcut {
        sequence: "Escape"
        enabled: panel.gateEditing && !panel.fillModel.gateSaving
        onActivated: panel.fillModel.cancelGate()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // 原生 VTK 表面位于 Qt Quick 上方。色标和表面共享视口行，在左侧预留输入区域。
            Rectangle {
                objectName: "fillColorbarBackground"
                Layout.fillHeight: true
                Layout.preferredWidth: Math.max(Theme.controlHeight * 3, scaleTitle.implicitWidth) + 2 * Theme.spacingMedium
                visible: panel.fillModel?.showingResult === true && !panel.gateEditing
                color: viewport.backgroundColor

                FocusScope {
                    id: colorbar
                    objectName: "fillColorbar"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: Theme.spacingMedium
                    anchors.verticalCenter: parent.verticalCenter
                    height: Math.max(0, Math.min(280, parent.height - 2 * Theme.spacingMedium, parent.height * 0.72))
                    activeFocusOnTab: true
                    Accessible.role: Accessible.Chart
                    Accessible.name: scaleTitle.text
                    Accessible.description: constant ? labelAt(0) : qsTranslate("FillWorkflow", "%1 to %2").arg(labelAt(0)).arg(labelAt(1))

                    readonly property var values: panel.fillModel?.resultScale ?? ({})
                    readonly property bool constant: values.minimum === values.maximum
                    readonly property bool detailed: scaleHover.hovered || activeFocus
                    readonly property color foregroundColor: Qt.darker(viewport.backgroundColor, 6)

                    function labelAt(position: real): string {
                        const minimum = values.minimum ?? 0;
                        const maximum = values.maximum ?? 0;
                        return (minimum * (1 - position) + maximum * position).toLocaleString(Qt.locale(), "g", 7);
                    }

                    HoverHandler {
                        id: scaleHover
                    }

                    ThemedLabel {
                        id: scaleTitle
                        objectName: "fillColorbarTitle"
                        text: colorbar.values.sourceText ? `${qsTranslate("AnalysisResult", colorbar.values.sourceText)} (${colorbar.values.unit})` : ""
                        font.weight: Font.DemiBold
                        textSize: Theme.fontSmall
                        textColor: colorbar.foregroundColor
                    }

                    Rectangle {
                        id: ramp
                        anchors.top: scaleTitle.bottom
                        anchors.topMargin: Theme.spacingSmall
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: Theme.spacingSmall
                        width: Theme.iconSizeSmall
                        border.width: colorbar.activeFocus ? Theme.focusBorderWidth : Theme.borderWidth
                        border.color: colorbar.activeFocus ? Theme.colorFocus : Qt.darker(viewport.backgroundColor, 1.25)
                        gradient: Gradient {
                            GradientStop {
                                position: 0
                                color: colorbar.values.colors?.[colorbar.constant ? 0 : 2] ?? "transparent"
                            }
                            GradientStop {
                                position: 0.5
                                color: colorbar.values.colors?.[colorbar.constant ? 0 : 1] ?? "transparent"
                            }
                            GradientStop {
                                position: 1
                                color: colorbar.values.colors?.[0] ?? "transparent"
                            }
                        }

                        Repeater {
                            model: 5
                            delegate: Row {
                                id: tick
                                required property int index
                                objectName: "fillColorbarTick" + index
                                visible: index === 4 || (!colorbar.constant && (index === 0 || colorbar.detailed))
                                x: ramp.width
                                y: ramp.height * index / 4 - height / 2
                                spacing: Theme.spacingTiny

                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: Theme.spacingTiny
                                    height: Theme.borderWidth
                                    color: colorbar.foregroundColor
                                }
                                ThemedLabel {
                                    objectName: "fillColorbarValue" + tick.index
                                    text: colorbar.labelAt(1 - tick.index / 4)
                                    textSize: Theme.fontSmall
                                    textColor: colorbar.foregroundColor
                                }
                            }
                        }
                    }
                }
            }

            CaeViewport {
                id: viewport
                objectName: "caeViewport"
                Layout.fillWidth: true
                Layout.fillHeight: true
                meshSource: panel.fillModel?.showingResult ? panel.fillModel : panel.meshSource
                neutralGeometry: panel.fillModel?.hasFillResults === true && !panel.gateEditing
                gatePicking: (panel.gateEditing || panel.fillModel?.reviewingGateCandidates === true) && panel.fillModel?.canEditGate === true && !panel.fillModel.showingResult
                gateMarkers: panel.fillModel?.gateMarkers ?? []
                onSurfacePicked: (x, y, z) => panel.fillModel?.placeGate(x, y, z)
                onGateMarkerPicked: index => panel.fillModel?.chooseGateCandidate(index)
            }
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
