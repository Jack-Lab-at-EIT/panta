// CaeViewport 原生视口与视口文档页签；工程网格由 Rust 服务快照提供。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Panta.Visualization

PanelSurface {
    id: panel

    property var meshSource: null
    property var fillModel: null
    property var vtuResultScale: ({})
    property var geometryRepair: ({})
    property bool reducedMotion: false
    property bool logsOpen: false
    property string logContextId: ""
    property alias logRuns: analysisLogs.runs
    property alias camera: viewport
    property alias invertRotationX: viewport.invertRotationX
    property alias invertRotationY: viewport.invertRotationY
    readonly property int logRunCount: analysisLogs.contextRuns.length
    readonly property var selectedLogRun: analysisLogs.currentRun
    readonly property bool gateEditing: fillModel?.gateEditing ?? false
    signal closeRequested
    signal geometryRepairShownRequested(bool shown)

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

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: visible ? repairCard.height + 2 * Theme.spacingSmall : 0
            visible: panel.geometryRepair.candidate === true
            color: viewport.backgroundColor
            Rectangle {
                id: repairCard
                objectName: "geometryRepairViewportOverlay"
                x: Theme.spacingSmall
                y: Theme.spacingSmall
                width: Math.max(0, Math.min(parent.width - 2 * Theme.spacingSmall, Theme.leftPanelMinimumWidth))
                height: overlayColumn.implicitHeight + 2 * Theme.spacingSmall
                color: Theme.colorPanel
                border.color: Theme.colorPanelLine
                radius: Theme.radiusSmall
                Column {
                    id: overlayColumn
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: Theme.spacingSmall
                    spacing: Theme.spacingXSmall
                    ThemedLabel {
                        width: parent.width
                        text: qsTranslate("MeshGeometryRepair", "Repair preview")
                        font.bold: true
                    }
                    ThemedLabel {
                        width: parent.width
                        text: [panel.geometryRepair.sourceName, panel.geometryRepair.displayName].filter(Boolean).join(" · ")
                        textSize: Theme.fontSmall
                        font.bold: true
                        elide: Text.ElideRight
                    }
                    Row {
                        spacing: Theme.spacingXSmall
                        ThemedButton {
                            text: qsTranslate("MeshGeometryRepair", "Original")
                            checkable: true
                            enabled: !panel.geometryRepair.busy
                            checked: panel.geometryRepair.candidateShown !== true
                            onClicked: panel.geometryRepairShownRequested(false)
                        }
                        ThemedButton {
                            text: qsTranslate("MeshGeometryRepair", "Candidate")
                            checkable: true
                            enabled: !panel.geometryRepair.busy
                            checked: panel.geometryRepair.candidateShown === true
                            onClicked: panel.geometryRepairShownRequested(true)
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // 原生 VTK 表面位于 Qt Quick 上方。色标和表面共享视口行，在左侧预留输入区域。
            Rectangle {
                objectName: "fillColorbarBackground"
                Layout.fillHeight: true
                Layout.preferredWidth: Math.max(Theme.controlHeight * 3, scaleTitle.implicitWidth) + 2 * Theme.spacingMedium
                visible: !panel.geometryRepair.candidate && (panel.fillModel?.showingResult === true || panel.vtuResultScale.rawName !== undefined) && !panel.gateEditing
                color: viewport.backgroundColor

                FocusScope {
                    id: colorbar
                    objectName: "fillColorbar"
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: Theme.spacingMedium
                    anchors.verticalCenter: parent.verticalCenter
                    height: Math.max(0, Math.round(Math.min(280, parent.height - 2 * Theme.spacingMedium, parent.height * 0.72)))
                    activeFocusOnTab: true
                    Accessible.role: Accessible.Chart
                    Accessible.name: scaleTitle.text
                    Accessible.description: constant ? labelAt(0) : qsTranslate("FillWorkflow", "%1 to %2").arg(labelAt(0)).arg(labelAt(1))

                    readonly property var values: panel.fillModel?.showingResult === true ? panel.fillModel.resultScale : panel.vtuResultScale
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
                        text: {
                            const name = colorbar.values.rawName ?? (colorbar.values.sourceText ? qsTranslate("AnalysisResult", colorbar.values.sourceText) : "");
                            const fieldTitle = name && colorbar.values.unit ? `${name} (${colorbar.values.unit})` : name;
                            return colorbar.values.meshRevision ? fieldTitle + "\n" + qsTranslate("FillHistory", "Mesh r%1").arg(colorbar.values.meshRevision) : fieldTitle;
                        }
                        font.weight: Font.DemiBold
                        textSize: Theme.fontSmall
                        textColor: colorbar.activeFocus ? Theme.colorFocus : colorbar.foregroundColor
                    }

                    Rectangle {
                        id: ramp
                        objectName: "fillColorbarFrame"
                        anchors.top: scaleTitle.bottom
                        anchors.topMargin: Theme.spacingSmall + Math.ceil(scaleTitle.implicitHeight / 2)
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: Theme.spacingSmall
                        width: Theme.iconSizeSmall
                        color: Qt.darker(viewport.backgroundColor, 1.5)

                        ColormapRamp {
                            objectName: "fillColorbarGradient"
                            anchors.fill: parent
                            anchors.leftMargin: Theme.borderWidth
                            anchors.rightMargin: Theme.borderWidth
                            vertical: true
                            colors: colorbar.constant ? (colorbar.values.colors ?? []).slice(0, 1) : colorbar.values.colors ?? []
                        }

                        Repeater {
                            model: 5
                            delegate: Rectangle {
                                id: mark
                                required property int index
                                readonly property bool endpoint: index === 0 || index === 4
                                readonly property bool labeled: index === 4 || (!colorbar.constant && (index === 0 || colorbar.detailed))
                                objectName: "fillColorbarMark" + index
                                visible: endpoint || labeled
                                // 首末两条横线各用一个矩形贯穿灰框及刻度，使两段覆盖相同的物理像素行。
                                x: endpoint ? 0 : ramp.width
                                y: (ramp.height - height) * index / 4
                                width: (endpoint ? ramp.width : 0) + (labeled ? Theme.spacingTiny : 0)
                                height: Theme.borderWidth
                                color: ramp.color

                                ThemedLabel {
                                    objectName: "fillColorbarValue" + mark.index
                                    visible: mark.labeled
                                    anchors.left: parent.right
                                    anchors.leftMargin: Theme.spacingTiny
                                    y: (mark.height - height) / 2
                                    text: colorbar.labelAt(1 - mark.index / 4)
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
                meshSource: !panel.geometryRepair.candidate && panel.fillModel?.showingResult ? panel.fillModel : panel.meshSource
                neutralGeometry: panel.fillModel?.hasFillResults === true && !panel.gateEditing && panel.vtuResultScale.rawName === undefined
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
