// 网格工具保留现有布局，通过语义信号交付当前零件的网格操作。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: meshTool
    objectName: "meshToolPanel"
    property bool meshActionsAvailable: false
    property bool meshBusy: false
    property bool previewAvailable: false
    property bool canSelectSolid3d: false
    property bool canGenerateVolumeMesh: false
    property bool selectionPending: false
    property string analysisMeshType: ""
    property var meshTypes: []
    property string sourceDescription: ""
    signal analysisMeshTypeRequested(string meshType)
    signal generateRequested(real sizeMm)
    signal previewRequested
    signal cancelRequested

    function requestedSize() {
        try {
            return Number.fromLocaleString(Qt.locale(), globalEdgeLength.text.trim());
        } catch (error) {
            return NaN;
        }
    }

    clip: true
    contentWidth: availableWidth
    ScrollBar.vertical.policy: ScrollBar.AlwaysOff
    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

    ColumnLayout {
        width: meshTool.availableWidth
        spacing: Theme.spacingMedium

        ThemedLabel {
            objectName: "meshToolTitle"
            Layout.fillWidth: true
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            Layout.topMargin: Theme.spacingMedium
            text: meshTool.canGenerateVolumeMesh ? qsTranslate("MeshTool", "Generate Mesh") : qsTranslate("MeshTool", "Mesh Tool")
            textSize: Theme.fontBody
            font.bold: true
        }

        GridLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            columns: 2
            columnSpacing: Theme.spacingMedium
            rowSpacing: Theme.spacingSmall

            ThemedButton {
                contentPadding: Theme.spacingLarge
                implicitWidth: Math.max(Theme.dialogActionWidth, contentItem.implicitWidth + leftPadding + rightPadding)
                objectName: "meshAction"
                Layout.fillWidth: true
                text: qsTranslate("MeshTool", "Mesh Now")
                primaryAction: true
                enabled: meshTool.meshActionsAvailable && !meshTool.meshBusy
                onClicked: meshTool.generateRequested(meshTool.requestedSize())
            }
            ThemedButton {
                contentPadding: Theme.spacingLarge
                implicitWidth: Math.max(Theme.dialogActionWidth, contentItem.implicitWidth + leftPadding + rightPadding)
                objectName: "meshHelpAction"
                Layout.fillWidth: true
                text: qsTranslate("MeshTool", "Help")
                checkable: true
                onClicked: helpText.visible = checked
            }
            ThemedButton {
                contentPadding: Theme.spacingLarge
                implicitWidth: Math.max(Theme.dialogActionWidth, contentItem.implicitWidth + leftPadding + rightPadding)
                objectName: "meshPreviewAction"
                Layout.fillWidth: true
                text: qsTranslate("MeshTool", "Preview")
                enabled: meshTool.previewAvailable && !meshTool.meshBusy
                onClicked: meshTool.previewRequested()
            }
            ThemedButton {
                contentPadding: Theme.spacingLarge
                implicitWidth: Math.max(Theme.dialogActionWidth, contentItem.implicitWidth + leftPadding + rightPadding)
                objectName: "meshCancelAction"
                Layout.fillWidth: true
                text: qsTranslate("DialogAction", "Cancel")
                onClicked: meshTool.cancelRequested()
            }
        }

        ThemedLabel {
            id: helpText
            objectName: "meshToolHelpText"
            Layout.fillWidth: true
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            visible: false
            text: qsTranslate("MeshTool", "Select an analysis mesh type. Mesh Now generates a volume mesh from supported geometry using the global edge length. Preview shows an existing volume mesh. Cancel stops generation or closes this tool.")
            textSize: Theme.fontSmall
            textColor: Theme.colorTextMuted
            wrapMode: Text.Wrap
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            Layout.bottomMargin: Theme.spacingMedium
            spacing: Theme.spacingMedium

            ThemedLabel {
                Layout.fillWidth: true
                text: qsTranslate("MeshTool", "Analysis mesh type")
                textSize: Theme.fontBody
            }
            ThemedComboBox {
                id: analysisMeshTypeSelect
                objectName: "analysisMeshTypeSelect"
                Layout.fillWidth: true
                enabled: meshTool.canSelectSolid3d && !meshTool.meshBusy && !meshTool.selectionPending
                model: meshTool.meshTypes.map(entry => {
                    const label = qsTranslate("MeshType", entry.sourceText);
                    return entry.id === "solid-3d" ? label : qsTranslate("MeshTool", "%1 (Unavailable)").arg(label);
                })
                currentIndex: meshTool.meshTypes.findIndex(entry => entry.id === meshTool.analysisMeshType)
                displayText: currentIndex < 0 ? qsTranslate("MeshTool", "Choose a mesh type") : currentText
                Accessible.name: qsTranslate("MeshTool", "Analysis mesh type")
                delegate: ItemDelegate {
                    required property int index
                    required property string modelData
                    width: analysisMeshTypeSelect.width
                    text: modelData
                    enabled: meshTool.meshTypes[index]?.id === "solid-3d"
                    highlighted: analysisMeshTypeSelect.highlightedIndex === index
                }
                onActivated: index => {
                    currentIndex = meshTool.meshTypes.findIndex(entry => entry.id === meshTool.analysisMeshType);
                    const choice = meshTool.meshTypes[index]?.id;
                    if (choice === "solid-3d")
                        meshTool.analysisMeshTypeRequested(choice);
                }
                Connections {
                    target: meshTool
                    function onAnalysisMeshTypeChanged() {
                        analysisMeshTypeSelect.currentIndex = meshTool.meshTypes.findIndex(entry => entry.id === meshTool.analysisMeshType);
                    }
                }
            }
            ThemedLabel {
                Layout.fillWidth: true
                visible: text.length > 0
                text: meshTool.sourceDescription
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
                wrapMode: Text.Wrap
            }

            RowLayout {
                visible: meshTool.canGenerateVolumeMesh
                Layout.fillWidth: true
                spacing: Theme.spacingSmall

                ThemedLabel {
                    Layout.fillWidth: true
                    text: qsTranslate("MeshTool", "Global edge length:")
                    textSize: Theme.fontBody
                }
                ThemedTextField {
                    id: globalEdgeLength
                    objectName: "globalEdgeLengthField"
                    Layout.preferredWidth: Theme.controlHeight * 3
                    Layout.preferredHeight: Theme.controlHeight
                    text: Number(1.5).toLocaleString(Qt.locale(), 'f', 2)
                    enabled: !meshTool.meshBusy
                    horizontalAlignment: TextInput.AlignRight
                    Accessible.name: qsTranslate("MeshTool", "Global edge length:")
                }
                ThemedLabel {
                    text: "mm"
                    textSize: Theme.fontBody
                }
            }
        }
    }
}
