// 左栏 Layers Dock；展示活动模型和网格的可见性选项。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

PanelSurface {
    id: panel

    property bool dockOpen: true
    property var importedPartNames: []
    property string partName: ""
    property var layers: []
    property bool modelExpanded: true
    readonly property var layerTools: [
        {
            icon: "new",
            preserveIconColors: true,
            label: qsTranslate("LayerAction", "New layer"),
            action: "new"
        },
        {
            icon: "open",
            preserveIconColors: true,
            label: qsTranslate("LayerAction", "Open layer"),
            action: "open"
        },
        {
            icon: "check",
            label: qsTranslate("LayerAction", "Validate layer"),
            action: "validate"
        },
        {
            icon: "wizard",
            label: qsTranslate("LayerAction", "Edit layer"),
            action: "edit"
        },
        {
            icon: "delete",
            label: qsTranslate("LayerAction", "Remove layer"),
            action: "remove"
        },
        {
            icon: "copy",
            label: qsTranslate("LayerAction", "Layer options"),
            action: "options"
        },
        {
            icon: "export",
            label: qsTranslate("LayerAction", "Move layer"),
            action: "move"
        },
        {
            icon: "close",
            label: qsTranslate("LayerAction", "Close layer tools"),
            action: "close-tools"
        }
    ]

    signal closeRequested
    signal toolRequested(string action)
    signal layerVisibilityToggled(int layerId, bool visible)
    signal layerMeshToggled(int layerId, bool visible)

    component LayerCheckBox: ThemedCheckBox {
        id: choice
        Layout.preferredWidth: Theme.layersTabWidth
        Layout.alignment: Qt.AlignHCenter
        leftPadding: (Theme.layersTabWidth - indicator.width) / 2
        text: ""
        nextCheckState: () => choice.checkState
    }

    implicitWidth: Theme.leftPanelMinimumWidth
    visible: dockOpen

    PaneCloseButton {
        onCloseRequested: panel.closeRequested()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            objectName: "layersToolbar"
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.panelToolbarHeight
            color: Theme.colorChrome

            Row {
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: Theme.spacingXSmall
                anchors.rightMargin: Theme.paneCloseSize + Theme.spacingMedium
                spacing: Theme.spacingTiny

                Repeater {
                    model: panel.layerTools

                    delegate: ThemedToolButton {
                        required property var modelData

                        width: Theme.toolbarButtonWidth
                        controlHeight: Theme.toolbarButtonHeight
                        contentPadding: 0
                        iconSize: Theme.iconSizeSmall
                        iconName: modelData.icon
                        preserveIconColors: modelData.preserveIconColors === true
                        accessibleName: modelData.label
                        onClicked: panel.toolRequested(modelData.action)
                    }
                }
            }
        }

        Rectangle {
            objectName: "layersTabDivider"
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.borderWidth
            color: Theme.colorPanelLine
        }

        Rectangle {
            objectName: "layersTabRow"
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.panelToolbarHeight - 2 * Theme.spacingTiny
            color: Theme.colorChrome
            visible: panel.importedPartNames.length > 0

            ThemedToolButton {
                anchors.left: parent.left
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                width: Theme.layersTabWidth
                text: qsTranslate("LayerPanelTitle", "Layers")
                iconName: "layers"
                highlighted: true
                contentAlignLeft: true
                contentPadding: Theme.spacingSmall
                controlHeight: parent.height
                iconSize: Theme.iconSizeSmall
                contentColor: Theme.colorText
                accessibleName: qsTranslate("LayerPanelTitle", "Layers")
            }
        }

        Item {
            objectName: "layersContent"
            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.topMargin: Theme.spacingSmall
                visible: panel.partName.length > 0
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.spacingSmall

                    ThemedIcon {
                        name: "caret"
                        iconSize: Theme.iconSizeCompact
                        rotation: panel.modelExpanded ? 0 : -90
                    }
                    ThemedToolButton {
                        objectName: "layersModelToggle"
                        Layout.fillWidth: true
                        text: panel.partName
                        iconName: "project-folder"
                        preserveIconColors: true
                        iconSize: Theme.iconSizeSmall
                        contentAlignLeft: true
                        contentColor: Theme.colorText
                        onClicked: panel.modelExpanded = !panel.modelExpanded
                    }
                }

                ColumnLayout {
                    objectName: "layersBranch"
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.spacingMedium
                    Layout.fillHeight: true
                    visible: panel.modelExpanded && panel.layers.length > 0
                    spacing: 0

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.spacingMedium
                        Layout.rightMargin: Theme.spacingSmall
                        spacing: Theme.spacingSmall
                        ThemedLabel {
                            Layout.fillWidth: true
                            text: qsTranslate("LayerPanelTitle", "Layer")
                            textSize: Theme.fontSmall
                            textColor: Theme.colorTextMuted
                        }
                        ThemedLabel {
                            Layout.preferredWidth: Theme.layersTabWidth
                            text: qsTranslate("LayerPanelTitle", "Visible")
                            textSize: Theme.fontSmall
                            textColor: Theme.colorTextMuted
                            horizontalAlignment: Text.AlignHCenter
                        }
                        ThemedLabel {
                            Layout.preferredWidth: Theme.layersTabWidth
                            text: qsTranslate("LayerPanelTitle", "Mesh")
                            textSize: Theme.fontSmall
                            textColor: Theme.colorTextMuted
                            horizontalAlignment: Text.AlignHCenter
                        }
                    }

                    ScrollView {
                        id: layersScroll
                        objectName: "layersScroll"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        ScrollBar.vertical.policy: ScrollBar.AsNeeded

                        ColumnLayout {
                            width: layersScroll.availableWidth
                            spacing: 0

                            Repeater {
                                model: panel.layers.length

                                delegate: RowLayout {
                                    id: layerRow
                                    required property int index
                                    readonly property var layerData: panel.layers[index]
                                    Layout.fillWidth: true
                                    Layout.leftMargin: Theme.spacingMedium
                                    Layout.rightMargin: Theme.spacingSmall
                                    spacing: Theme.spacingSmall

                                    ThemedLabel {
                                        Layout.fillWidth: true
                                        text: layerRow.layerData.name
                                        textFormat: Text.PlainText
                                        textSize: Theme.fontBody
                                        elide: Text.ElideRight
                                    }

                                    LayerCheckBox {
                                        objectName: "layersShowLayer_" + layerRow.layerData.id
                                        Accessible.name: qsTranslate("LayerPanelTitle", "Show %1").arg(layerRow.layerData.name)
                                        checked: layerRow.layerData.visible
                                        onClicked: panel.layerVisibilityToggled(layerRow.layerData.id, !layerRow.layerData.visible)
                                    }

                                    Item {
                                        Layout.preferredWidth: Theme.layersTabWidth
                                        implicitHeight: Theme.controlHeight
                                        visible: !layerRow.layerData.hasMesh

                                        ThemedLabel {
                                            anchors.centerIn: parent
                                            text: "—"
                                            textColor: Theme.colorTextMuted
                                        }
                                    }

                                    LayerCheckBox {
                                        objectName: layerRow.layerData.id === -1 ? "layersShowMeshEdges" : "layersShowMesh_" + layerRow.layerData.id
                                        visible: layerRow.layerData.hasMesh
                                        Accessible.name: qsTranslate("LayerPanelTitle", "Show mesh edges for %1").arg(layerRow.layerData.name)
                                        checked: layerRow.layerData.meshVisible
                                        onClicked: panel.layerMeshToggled(layerRow.layerData.id, !layerRow.layerData.meshVisible)
                                    }
                                }
                            }
                        }
                    }
                }

                Item {
                    Layout.fillHeight: true
                }
            }
        }
    }
}
