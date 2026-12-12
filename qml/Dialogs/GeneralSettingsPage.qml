// 通用偏好展示色图、视口旋转和网格线程草稿，保存由共享设置窗口统一处理。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: page

    objectName: "generalSettingsPage"
    required property var settingsService
    required property var selectedColormaps
    required property bool invertRotationX
    required property bool invertRotationY
    required property int meshThreads
    required property int meshThreadLimit
    required property int automaticMeshThreads
    required property string errorText
    readonly property var meshThreadOptions: {
        const automatic = page.automaticMeshThreads > 0 ? page.automaticMeshThreads : page.meshThreadLimit;
        const options = [
            {
                value: 0,
                label: qsTranslate("SettingsDialog", "Auto (up to %1)").arg(automatic)
            }
        ];
        for (let value = 1; value <= page.meshThreadLimit; value++)
            options.push({
                value: value,
                label: String(value)
            });
        return options;
    }
    readonly property int meshThreadIndex: Math.max(0, page.meshThreads)
    signal colormapSelected(string field, string colormap)
    signal rotationXSelected(bool inverted)
    signal rotationYSelected(bool inverted)
    signal meshThreadsSelected(int threads)

    ScrollView {
        id: preferencesScroll
        anchors.fill: parent
        contentWidth: availableWidth
        clip: true

        Pane {
            width: preferencesScroll.availableWidth
            padding: Theme.spacingLarge
            background: PanelSurface {
                border.color: Theme.colorPanelLine
                border.width: Theme.borderWidth
                radius: Theme.radiusSmall
            }

            contentItem: ColumnLayout {
                id: preferences
                spacing: Theme.spacingLarge

                ThemedLabel {
                    text: qsTranslate("SettingsDialog", "Preferences")
                    font.weight: Font.DemiBold
                }
                ThemedLabel {
                    text: qsTranslate("SettingsDialog", "Result colormaps")
                    textColor: Theme.colorTextMuted
                }
                Repeater {
                    model: page.settingsService ? [
                        {
                            field: "pressure",
                            label: qsTranslate("AnalysisResult", "Pressure")
                        },
                        {
                            field: "temperature",
                            label: qsTranslate("AnalysisResult", "Temperature")
                        },
                        {
                            field: "fraction",
                            label: qsTranslate("AnalysisResult", "Fill fraction")
                        }
                    ] : []
                    delegate: RowLayout {
                        id: row
                        required property var modelData
                        readonly property string field: modelData.field
                        readonly property var choices: page.settingsService.colormapOptions[field]
                        readonly property string selection: page.selectedColormaps[field] ?? ""
                        Layout.fillWidth: true
                        spacing: Theme.spacingMedium

                        ThemedLabel {
                            Layout.preferredWidth: preferences.width / 5
                            text: row.modelData.label
                        }
                        ThemedComboBox {
                            id: picker
                            objectName: "settingsColormap_" + row.field
                            Layout.fillWidth: true
                            Layout.preferredWidth: 0
                            model: row.choices
                            currentIndex: row.choices.indexOf(row.selection)
                            displayText: picker.optionText(currentIndex, currentText)
                            Accessible.name: row.modelData.label

                            function optionText(index: int, value: string): string {
                                return index === 0 ? qsTranslate("SettingsDialog", "%1 (default)").arg(value) : value;
                            }
                            delegate: ItemDelegate {
                                required property int index
                                required property var modelData
                                width: picker.width
                                text: picker.optionText(index, modelData)
                                highlighted: picker.highlightedIndex === index
                            }
                            onActivated: index => page.colormapSelected(row.field, row.choices[index])
                        }
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredWidth: 0
                            Layout.preferredHeight: Theme.fontBody + 2 * Theme.borderWidth
                            color: Theme.colorPanelLine
                            radius: Theme.borderWidth
                            ColormapRamp {
                                objectName: "settingsColormapPreview_" + row.field
                                anchors.fill: parent
                                anchors.margins: Theme.borderWidth
                                colors: row.selection ? page.settingsService.colormapColors(row.selection) : []
                            }
                        }
                    }
                }
                ThemedLabel {
                    Layout.fillWidth: true
                    visible: !page.settingsService
                    text: qsTranslate("SettingsDialog", "Result colormap settings are unavailable in this build.")
                    textColor: Theme.colorTextMuted
                    wrapMode: Text.WordWrap
                }

                ThemedLabel {
                    visible: !!page.settingsService
                    text: qsTranslate("SettingsDialog", "Viewport rotation")
                    textColor: Theme.colorTextMuted
                }
                RowLayout {
                    visible: !!page.settingsService
                    spacing: Theme.spacingLarge

                    ThemedCheckBox {
                        objectName: "settingsInvertRotationX"
                        text: qsTranslate("SettingsDialog", "Invert X axis")
                        checked: page.invertRotationX
                        onToggled: page.rotationXSelected(checked)
                    }
                    ThemedCheckBox {
                        objectName: "settingsInvertRotationY"
                        text: qsTranslate("SettingsDialog", "Invert Y axis")
                        checked: page.invertRotationY
                        onToggled: page.rotationYSelected(checked)
                    }
                }

                ThemedLabel {
                    visible: !!page.settingsService
                    text: qsTranslate("SettingsDialog", "Meshing")
                    textColor: Theme.colorTextMuted
                }
                RowLayout {
                    visible: !!page.settingsService
                    Layout.fillWidth: true
                    spacing: Theme.spacingMedium

                    ThemedLabel {
                        Layout.preferredWidth: preferences.width / 5
                        text: qsTranslate("SettingsDialog", "Mesh threads")
                    }
                    ThemedComboBox {
                        id: meshThreadsPicker
                        objectName: "settingsMeshThreads"
                        Layout.fillWidth: true
                        model: page.meshThreadOptions
                        textRole: "label"
                        currentIndex: page.meshThreadIndex
                        Accessible.name: qsTranslate("SettingsDialog", "Mesh threads")

                        delegate: ItemDelegate {
                            required property int index
                            required property var modelData
                            width: meshThreadsPicker.width
                            text: modelData.label
                            highlighted: meshThreadsPicker.highlightedIndex === index
                        }
                        onActivated: index => page.meshThreadsSelected(meshThreadsPicker.model[index].value)
                    }
                }
                ThemedLabel {
                    Layout.fillWidth: true
                    visible: !!page.settingsService
                    text: qsTranslate("SettingsDialog", "Applies to new mesh generation jobs.")
                    textColor: Theme.colorTextMuted
                    textSize: Theme.fontSmall
                    wrapMode: Text.WordWrap
                }
                ThemedLabel {
                    objectName: "settingsPreferencesError"
                    Layout.fillWidth: true
                    visible: page.errorText.length > 0
                    text: page.errorText
                    textColor: Theme.colorError
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
