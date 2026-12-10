// 播放工具绑定当前项目结果；其它结果工具保留各自的能力状态。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls

Row {
    id: ribbon
    property var resultPlayback: null
    property bool projectOpen: false
    signal exportRequested
    component CompactAction: ThemedToolButton {
        controlHeight: Theme.ribbonCompactHeight
        contentPadding: Theme.spacingTiny
        iconSize: Theme.ribbonCompactIconSize
        preserveIconColors: true
        contentColor: Theme.colorText
        font.pixelSize: Theme.fontRibbon
        enabled: false
    }

    component ActionStack: Column {
        id: actionStack
        required property var actions
        spacing: Theme.borderWidth
        Repeater {
            model: actionStack.actions
            delegate: CompactAction {
                required property var modelData
                text: modelData.label
                iconName: modelData.icon
                contentAlignLeft: true
            }
        }
    }

    component ActionGrid: Grid {
        id: actionGrid
        required property var actions
        property bool animate: false
        spacing: Theme.borderWidth
        Repeater {
            model: actionGrid.actions
            delegate: CompactAction {
                required property var modelData
                width: Theme.ribbonCompactWidth
                iconName: modelData.icon
                accessibleName: modelData.label
                objectName: "resultsRibbon-" + modelData.icon
                enabled: actionGrid.animate && (ribbon.resultPlayback?.resultFrameCount ?? 0) > 1 && modelData.icon !== "results-loop" && modelData.icon !== "results-ping-pong"
                onClicked: {
                    const playback = ribbon.resultPlayback;
                    switch (modelData.icon) {
                    case "results-first":
                    case "results-stop":
                        playback.pauseResult();
                        playback.seekResult(0);
                        break;
                    case "results-last":
                        playback.pauseResult();
                        playback.seekResult(playback.resultFrameCount - 1);
                        break;
                    case "results-play":
                        playback.playResult();
                        break;
                    case "results-pause":
                        playback.pauseResult();
                        break;
                    }
                }
            }
        }
    }

    component ResultSlider: Slider {
        id: slider
        enabled: false
        height: Theme.ribbonCompactHeight
        leftPadding: Theme.spacingTiny
        rightPadding: Theme.spacingTiny
        opacity: slider.enabled ? 1 : Theme.disabledOpacity
        background: Rectangle {
            x: slider.leftPadding
            y: (slider.height - height) / 2
            width: slider.availableWidth
            height: Theme.spacingXSmall
            radius: Theme.radiusSmall
            color: Theme.colorPanelLine
        }
        handle: Rectangle {
            x: slider.leftPadding + slider.visualPosition * (slider.availableWidth - width)
            y: (slider.height - height) / 2
            width: Theme.iconSizeCompact
            height: width
            radius: width / 2
            color: Theme.colorTextMuted
        }
    }

    RibbonGroup {
        title: qsTr("Plots")
        RibbonTile {
            iconName: "results-new-plot"
            text: qsTr("New Plot")
            enabled: false
            showCaret: true
        }
        ActionStack {
            actions: [
                {
                    icon: "results-notes",
                    label: qsTr("Notes")
                },
                {
                    icon: "results-xy-curve",
                    label: qsTr("Add XY Curve")
                }
            ]
        }
    }
    RibbonGroup {
        title: qsTr("Properties")
        RibbonTile {
            iconName: "results-plot-properties"
            text: qsTr("Plot\nProperties")
            enabled: false
        }
        RibbonTile {
            iconName: "results-save-defaults"
            text: qsTr("Save\nDefaults")
            enabled: false
            showCaret: true
        }
    }
    RibbonGroup {
        title: qsTr("Animation")
        Column {
            width: Theme.ribbonResultsControlWidth
            ActionGrid {
                animate: true
                anchors.horizontalCenter: parent.horizontalCenter
                columns: 7
                actions: [
                    {
                        icon: "results-first",
                        label: qsTr("First frame")
                    },
                    {
                        icon: "results-last",
                        label: qsTr("Last frame")
                    },
                    {
                        icon: "results-play",
                        label: qsTr("Play")
                    },
                    {
                        icon: "results-pause",
                        label: qsTr("Pause")
                    },
                    {
                        icon: "results-stop",
                        label: qsTr("Stop")
                    },
                    {
                        icon: "results-loop",
                        label: qsTr("Loop")
                    },
                    {
                        icon: "results-ping-pong",
                        label: qsTr("Ping-pong")
                    }
                ]
            }
            Row {
                spacing: Theme.spacingXSmall
                ResultSlider {
                    objectName: "resultsRibbon-playback-slider"
                    width: Theme.ribbonResultsControlWidth - timeLabel.width - parent.spacing
                    Accessible.name: qsTr("Animation time")
                    enabled: (ribbon.resultPlayback?.resultFrameCount ?? 0) > 1
                    from: 0
                    to: Math.max(0, (ribbon.resultPlayback?.resultFrameCount ?? 0) - 1)
                    value: ribbon.resultPlayback?.resultFrame ?? 0
                    stepSize: 1
                    onMoved: {
                        ribbon.resultPlayback.pauseResult();
                        ribbon.resultPlayback.seekResult(Math.round(value));
                    }
                }
                ThemedLabel {
                    id: timeLabel
                    width: Theme.ribbonTimeDisplayWidth
                    text: (ribbon.resultPlayback?.resultFrameCount ?? 0) > 0 ? ribbon.resultPlayback.resultFrameTime : ""
                    textSize: Theme.fontRibbon
                    textColor: Theme.colorTextMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
        }
    }
    RibbonGroup {
        title: qsTr("Examine")
        RibbonTile {
            iconName: "results-examine"
            text: qsTr("Examine")
            enabled: false
        }
        RibbonTile {
            iconName: "results-min-max"
            text: qsTr("Show\nMin/Max")
            enabled: false
        }
    }
    RibbonGroup {
        title: qsTr("Histogram")
        RibbonTile {
            iconName: "results-histogram"
            text: qsTr("Histogram")
            enabled: false
        }
    }
    RibbonGroup {
        title: qsTr("Scaling")
        Column {
            width: Theme.ribbonResultsControlWidth
            Row {
                spacing: Theme.spacingXSmall
                ThemedLabel {
                    id: scaleMinimum
                    width: Theme.ribbonScaleValueWidth
                    text: ""
                    textSize: Theme.fontRibbon
                    anchors.verticalCenter: parent.verticalCenter
                }
                ThemedIcon {
                    name: "results-scale-range"
                    preserveSourceColors: true
                    width: Theme.ribbonResultsControlWidth - scaleMinimum.width - scaleMaximum.width - 2 * parent.spacing
                    height: Theme.ribbonCompactHeight
                    sourceSize: Qt.size(width, height)
                    opacity: Theme.disabledOpacity
                }
                ThemedLabel {
                    id: scaleMaximum
                    width: Theme.ribbonScaleValueWidth
                    text: ""
                    textSize: Theme.fontRibbon
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
            Row {
                spacing: Theme.spacingXSmall
                CompactAction {
                    width: (Theme.ribbonResultsControlWidth - parent.spacing) / 2
                    iconName: "results-scale"
                    text: qsTr("Set Scale")
                }
                CompactAction {
                    width: (Theme.ribbonResultsControlWidth - parent.spacing) / 2
                    iconName: "results-reset-scale"
                    text: qsTr("Reset Scale")
                }
            }
        }
    }
    RibbonGroup {
        title: qsTr("Warpage")
        ActionStack {
            actions: [
                {
                    icon: "results-warpage",
                    label: qsTr("Visualize")
                },
                {
                    icon: "results-warpage",
                    label: qsTr("Restore")
                }
            ]
        }
    }
    RibbonGroup {
        title: qsTr("Export and Publish")
        RibbonTile {
            iconName: "results-defect"
            text: qsTr("Defect\nVisualization")
            enabled: false
        }
        RibbonTile {
            objectName: "ribbon-export-results"
            iconName: "results-export"
            text: qsTr("Export\nResults")
            enabled: ribbon.projectOpen
            onClicked: ribbon.exportRequested()
        }
        ActionStack {
            actions: [
                {
                    icon: "results-mark",
                    label: qsTr("Mark")
                },
                {
                    icon: "results-unmark",
                    label: qsTr("Unmark")
                },
                {
                    icon: "results-xy-curve",
                    label: qsTr("XY Plot")
                }
            ]
        }
    }
    RibbonGroup {
        title: qsTr("Cutting Plane")
        ActionStack {
            actions: [
                {
                    icon: "results-cutting-plane",
                    label: qsTr("Edit")
                },
                {
                    icon: "results-cutting-plane",
                    label: qsTr("Move")
                }
            ]
        }
    }
    RibbonGroup {
        title: qsTr("Windows")
        ActionGrid {
            columns: 2
            actions: [
                {
                    icon: "results-tile-horizontal",
                    label: qsTr("Tile horizontally")
                },
                {
                    icon: "results-window-grid",
                    label: qsTr("Arrange windows")
                },
                {
                    icon: "results-tile-vertical",
                    label: qsTr("Tile vertically")
                },
                {
                    icon: "results-window-horizontal",
                    label: qsTr("Split horizontally")
                },
                {
                    icon: "results-window-sync",
                    label: qsTr("Synchronize windows")
                },
                {
                    icon: "results-window-vertical",
                    label: qsTr("Split vertically")
                }
            ]
        }
    }
    RibbonGroup {
        title: qsTr("Locking")
        ActionGrid {
            columns: 3
            actions: [
                {
                    icon: "results-lock-window",
                    label: qsTr("Lock window")
                },
                {
                    icon: "results-lock-legend",
                    label: qsTr("Lock legend")
                },
                {
                    icon: "results-lock-mesh",
                    label: qsTr("Lock mesh")
                },
                {
                    icon: "results-sync-lock-window",
                    label: qsTr("Synchronize lock window")
                },
                {
                    icon: "results-sync-lock-legend",
                    label: qsTr("Synchronize lock legend")
                },
                {
                    icon: "results-sync-lock-mesh",
                    label: qsTr("Synchronize lock mesh")
                },
                {
                    icon: "results-release-lock-window",
                    label: qsTr("Release lock window")
                },
                {
                    icon: "results-release-lock-legend",
                    label: qsTr("Release lock legend")
                },
                {
                    icon: "results-release-lock-mesh",
                    label: qsTr("Release lock mesh")
                }
            ]
        }
    }
    Item {
        width: Theme.ribbonTrailingWidth
        height: Theme.ribbonHeight - Theme.borderWidth
    }
}
