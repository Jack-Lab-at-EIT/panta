// 通用偏好展示色图、视口旋转和 CPU 线程草稿，保存由共享设置窗口统一处理。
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
    required property int meshVolumeThreads
    required property int meshVolumeThreadLimit
    required property int automaticMeshVolumeThreads
    required property int occtPreviewThreads
    required property int occtPreviewThreadLimit
    required property int automaticOcctPreviewThreads
    required property int tetQualityThreads
    required property int tetQualityThreadLimit
    required property int automaticTetQualityThreads
    required property string errorText
    signal colormapSelected(string field, string colormap)
    signal rotationXSelected(bool inverted)
    signal rotationYSelected(bool inverted)
    signal meshThreadsSelected(int threads)
    signal meshVolumeThreadsSelected(int threads)
    signal occtPreviewThreadsSelected(int threads)
    signal tetQualityThreadsSelected(int threads)

    component ThreadPreference: ColumnLayout {
        id: option

        required property string title
        required property string help
        required property string pickerName
        required property int selected
        required property int limit
        required property int automaticCount
        readonly property string limitHint: selected > limit ? qsTranslate("SettingsDialog", "%1 saved, limited to %2 here").arg(selected).arg(limit) : ""

        signal selectedThreads(int threads)

        spacing: Theme.spacingLarge

        function threadOptions(): var {
            const automatic = automaticCount > 0 ? automaticCount : limit;
            const choices = [
                {
                    value: 0,
                    label: qsTranslate("SettingsDialog", "Auto (up to %1)").arg(automatic)
                },
                {
                    value: 1,
                    label: qsTranslate("SettingsDialog", "Single thread")
                }
            ];
            for (let value = 2; value <= limit; value++)
                choices.push({
                    value: value,
                    label: String(value)
                });
            if (selected > limit)
                choices.push({
                    value: selected,
                    label: String(selected)
                });
            return choices;
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacingMedium

            ThemedLabel {
                objectName: option.pickerName + "Label"
                Layout.minimumWidth: 0
                Layout.fillWidth: true
                text: option.title
                wrapMode: Text.Wrap
            }
            ThemedComboBox {
                id: picker

                objectName: option.pickerName
                Layout.minimumWidth: 0
                Layout.preferredWidth: Math.max(0, Math.min(Theme.fontBody * 18, (preferencesScroll.availableWidth - 2 * Theme.spacingLarge) / 2))
                model: option.threadOptions()
                textRole: "label"
                currentIndex: Math.min(option.selected, option.limit + 1)
                Accessible.name: option.title
                Accessible.description: option.limitHint

                delegate: ItemDelegate {
                    required property int index
                    required property var modelData
                    width: picker.width
                    text: modelData.label
                    highlighted: picker.highlightedIndex === index
                }
                onActivated: index => option.selectedThreads(picker.model[index].value)
            }
        }
        ThemedLabel {
            objectName: option.pickerName + "Help"
            Layout.fillWidth: true
            text: option.limitHint ? option.help + "\n" + option.limitHint : option.help
            textColor: Theme.colorTextMuted
            textSize: Theme.fontSmall
            wrapMode: Text.WordWrap
        }
    }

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
                    text: qsTranslate("SettingsDialog", "CPU threads")
                    textColor: Theme.colorTextMuted
                }
                ThemedLabel {
                    Layout.fillWidth: true
                    visible: !!page.settingsService
                    text: qsTranslate("SettingsDialog", "Automatic defaults are based on benchmark results.")
                    textColor: Theme.colorTextMuted
                    textSize: Theme.fontSmall
                    wrapMode: Text.WordWrap
                }
                ThreadPreference {
                    visible: !!page.settingsService
                    Layout.fillWidth: true
                    title: qsTranslate("SettingsDialog", "Gmsh boundary threads")
                    help: qsTranslate("SettingsDialog", "Applies to edges and surfaces of new meshes.")
                    pickerName: "settingsMeshThreads"
                    selected: page.meshThreads
                    limit: page.meshThreadLimit
                    automaticCount: page.automaticMeshThreads
                    onSelectedThreads: threads => page.meshThreadsSelected(threads)
                }
                ThreadPreference {
                    visible: !!page.settingsService
                    Layout.fillWidth: true
                    title: qsTranslate("SettingsDialog", "Gmsh volume threads")
                    help: qsTranslate("SettingsDialog", "Applies to 3D volume meshing. Auto uses one thread by default because traditional Delaunay meshing gets little speedup from more threads.")
                    pickerName: "settingsMeshVolumeThreads"
                    selected: page.meshVolumeThreads
                    limit: page.meshVolumeThreadLimit
                    automaticCount: page.automaticMeshVolumeThreads
                    onSelectedThreads: threads => page.meshVolumeThreadsSelected(threads)
                }
                ThreadPreference {
                    visible: !!page.settingsService
                    Layout.fillWidth: true
                    title: qsTranslate("SettingsDialog", "OCCT preview threads")
                    help: qsTranslate("SettingsDialog", "Applies to new STEP and IGES previews.")
                    pickerName: "settingsOcctPreviewThreads"
                    selected: page.occtPreviewThreads
                    limit: page.occtPreviewThreadLimit
                    automaticCount: page.automaticOcctPreviewThreads
                    onSelectedThreads: threads => page.occtPreviewThreadsSelected(threads)
                }
                ThreadPreference {
                    visible: !!page.settingsService
                    Layout.fillWidth: true
                    title: qsTranslate("SettingsDialog", "Tet4 quality threads")
                    help: qsTranslate("SettingsDialog", "Used by the panta mesh quality command.")
                    pickerName: "settingsTetQualityThreads"
                    selected: page.tetQualityThreads
                    limit: page.tetQualityThreadLimit
                    automaticCount: page.automaticTetQualityThreads
                    onSelectedThreads: threads => page.tetQualityThreadsSelected(threads)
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
