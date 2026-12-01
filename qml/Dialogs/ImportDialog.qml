// 导入窗口只提交意图；预检由 Rust 后台完成，工程提交由服务持有。
import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import Panta.Bridge

DialogWindow {
    id: dialog
    objectName: "importDialog"

    required property ProjectViewModel projectModel
    escapeEnabled: projectModel.importInteraction.canEdit

    width: Theme.importDialogWidth
    height: Theme.importDialogHeight
    minimumWidth: Theme.importDialogMinimumWidth
    minimumHeight: Theme.importDialogMinimumHeight
    title: qsTranslate("UiCommon", "Import")

    readonly property var meshTypes: projectModel.meshTypes
    readonly property bool meshTypeSupported: projectModel.importInteraction.meshType === projectModel.defaultMeshType
    readonly property var unitValues: ["millimeters", "centimeters", "inches"]

    onClosing: event => {
        projectModel.importInteraction.close();
        fileDialog.close();
    }

    Component.onDestruction: {
        projectModel.importInteraction.detachWindow();
    }

    function open() {
        helpText.visible = false;
        if (!projectModel.importInteraction.open())
            return;
        centerOnOwner();
        visible = true;
        requestActivate();
    }

    function chooseFile() {
        fileDialog.selectionId = projectModel.importInteraction.beginFileSelection();
        if (fileDialog.selectionId === 0)
            return;
        fileDialog.open();
    }

    function submit() {
        if (!meshTypeSupported)
            return;
        projectModel.importInteraction.submit();
    }

    function errorMessage() {
        if (!meshTypeSupported)
            return qsTranslate("FillWorkflow", "This mesh type is not supported for Fill. Select Solid 3D.");
        if (projectModel.importInteraction.stateName === "projection-refresh-failed") {
            const message = qsTranslate("ImportDialogErrors", "The STL was imported, but the project view could not be refreshed. Reopen the project to reload its contents.");
            return projectModel.errorDetail.length > 0 ? message + "\n" + projectModel.errorDetail : message;
        }
        if (projectModel.errorCode === "project.import_file_missing")
            return qsTranslate("ImportDialogErrors", "The selected STL file does not exist.");
        if (projectModel.errorCode === "project.import_invalid_file")
            return qsTranslate("ImportDialogErrors", "Choose an STL file to import.");
        if (projectModel.errorCode === "project.import_parse_failed")
            return qsTranslate("ImportDialogErrors", "The selected STL file could not be read.");
        if (projectModel.errorCode === "project.import_asset_write_failed")
            return qsTranslate("ImportDialogErrors", "The mesh asset could not be saved into the project.");
        return qsTranslate("ImportDialogErrors", "The import operation could not be completed.");
    }

    DialogFrame {
        window: dialog
        closeEnabled: true

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: Theme.spacingLarge
            Layout.rightMargin: Theme.spacingLarge
            Layout.topMargin: Theme.spacingMedium
            Layout.bottomMargin: Theme.spacingMedium
            spacing: Theme.spacingMedium

            ThemedLabel {
                Layout.fillWidth: true
                text: qsTranslate("ImportDialogForm", "Select a mesh type and units before importing the STL file.")
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
                wrapMode: Text.Wrap
            }

            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: Theme.spacingMedium
                rowSpacing: Theme.spacingMedium

                ThemedLabel {
                    text: qsTranslate("UiCommon", "File")
                    textSize: Theme.fontBody
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.spacingSmall

                    ThemedTextField {
                        id: sourceField
                        Layout.fillWidth: true
                        Layout.preferredHeight: Theme.controlHeight
                        text: dialog.projectModel.importInteraction.sourcePath
                        readOnly: true
                        placeholderText: qsTranslate("ImportDialogForm", "Choose an STL file")
                        Accessible.name: qsTranslate("ImportDialogForm", "STL file")
                    }
                    ThemedButton {
                        text: qsTranslate("UiCommonNavigation", "Browse")
                        enabled: dialog.projectModel.importInteraction.canEdit
                        iconName: "open"
                        preserveIconColors: true
                        contentPadding: Theme.spacingSmall
                        hoverColor: Theme.colorHover
                        borderColor: Theme.colorPanelLine
                        onClicked: dialog.chooseFile()
                    }
                }

                ThemedLabel {
                    text: qsTranslate("ImportDialogForm", "Mesh type")
                    textSize: Theme.fontBody
                }
                ThemedComboBox {
                    id: meshTypeCombo
                    Layout.fillWidth: true
                    enabled: dialog.projectModel.importInteraction.canEdit
                    model: dialog.meshTypes.map(entry => qsTranslate("MeshType", entry.sourceText))
                    currentIndex: Math.max(0, dialog.meshTypes.findIndex(entry => entry.id === dialog.projectModel.importInteraction.meshType))
                    Accessible.name: qsTranslate("ImportDialogForm", "Mesh type")
                    onActivated: index => dialog.projectModel.importInteraction.meshType = dialog.meshTypes[index].id
                }

                ThemedLabel {
                    text: qsTranslate("ImportDialogForm", "Units")
                    textSize: Theme.fontBody
                }
                ThemedComboBox {
                    id: unitsCombo
                    Layout.fillWidth: true
                    enabled: dialog.projectModel.importInteraction.canEdit
                    model: [qsTranslate("UiCommonUnitMillimeters", "Millimeters"), qsTranslate("UiCommonUnitCentimeters", "Centimeters"), qsTranslate("UiCommonUnitInches", "Inches")]
                    currentIndex: Math.max(0, dialog.unitValues.indexOf(dialog.projectModel.importInteraction.units))
                    Accessible.name: qsTranslate("ImportDialogForm", "Units")
                    onActivated: index => dialog.projectModel.importInteraction.units = dialog.unitValues[index]
                }

                ThemedLabel {
                    text: qsTranslate("ImportDialogForm", "Approximate dimensions")
                    textSize: Theme.fontBody
                }
                ThemedLabel {
                    Layout.fillWidth: true
                    text: dialog.projectModel.importPreviewReady && dialog.projectModel.importInteraction.sourcePath.length > 0 ? dialog.projectModel.importPreviewDimensions + " " + unitsCombo.currentText.toLowerCase() : qsTranslate("ImportDialogStatus", "Select an STL file")
                    textSize: Theme.fontBody
                    textColor: Theme.colorTextMuted
                }
            }

            ThemedLabel {
                Layout.fillWidth: true
                visible: dialog.projectModel.importPreviewLargeMeshWarning
                text: qsTranslate("ImportDialogStatus", "The expanded mesh data is estimated to exceed 2 GiB. Import is allowed, but it may take a long time and require substantial memory and disk space. Make sure your computer and project drive have enough resources before continuing.")
                textSize: Theme.fontSmall
                textColor: Theme.colorError
                wrapMode: Text.Wrap
            }

            ThemedCheckBox {
                id: showImportLogCheckBox

                text: qsTranslate("ImportDialogForm", "Show import log")
                Layout.fillWidth: true
                enabled: dialog.projectModel.importInteraction.canEdit
                checked: dialog.projectModel.importInteraction.showImportLog
                onToggled: dialog.projectModel.importInteraction.showImportLog = checked
            }

            ThemedLabel {
                id: helpText
                Layout.fillWidth: true
                visible: false
                text: qsTranslate("ImportDialogHelp", "A mesh asset is saved into the project. The original STL can be moved or deleted after import.")
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
                wrapMode: Text.Wrap
            }

            ThemedLabel {
                Layout.fillWidth: true
                visible: dialog.projectModel.importInteraction.stateName === "submitting" || dialog.projectModel.importPending
                text: qsTranslate("ImportDialogStatus", "Adding the STL file to the project…")
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
            }

            ThemedLabel {
                Layout.fillWidth: true
                visible: !dialog.meshTypeSupported || dialog.projectModel.error.length > 0 || dialog.projectModel.importInteraction.stateName === "projection-refresh-failed"
                text: dialog.errorMessage()
                textSize: Theme.fontSmall
                textColor: Theme.colorError
                wrapMode: Text.Wrap
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.spacingSmall

                ThemedButton {
                    text: qsTranslate("UiCommonHelp", "Help")
                    enabled: dialog.projectModel.importInteraction.canEdit
                    contentColor: Theme.colorText
                    hoverColor: Theme.colorHover
                    borderColor: Theme.colorPanelLine
                    onClicked: helpText.visible = !helpText.visible
                }

                Item {
                    Layout.fillWidth: true
                }

                ThemedButton {
                    text: dialog.projectModel.importPending ? qsTranslate("ImportDialogStatus", "Importing…") : qsTranslate("DialogAction", "OK")
                    objectName: "importAccept"
                    primaryAction: true
                    enabled: dialog.projectModel.importInteraction.canSubmit && dialog.meshTypeSupported
                    contentColor: Theme.colorText
                    hoverColor: Theme.colorHover
                    onClicked: dialog.submit()
                }
                ThemedButton {
                    text: qsTranslate("DialogAction", "Cancel")
                    contentColor: Theme.colorText
                    hoverColor: Theme.colorHover
                    borderColor: Theme.colorPanelLine
                    onClicked: dialog.close()
                }
            }
        }
    }

    FileDialog {
        id: fileDialog
        objectName: "importFileDialog"
        title: qsTranslate("ImportDialogFile", "Choose STL File")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTranslate("ImportDialogFile", "STL files") + " (*.stl)"]
        onAccepted: {
            if (!dialog.visible)
                return;
            const selectedPath = dialog.projectModel.localPath(selectedFile);
            if (!selectedPath) {
                dialog.projectModel.importInteraction.cancelFileSelection(selectionId);
                return;
            }
            dialog.projectModel.importInteraction.previewFileForSelection(selectedPath, selectionId);
        }
        onRejected: dialog.projectModel.importInteraction.cancelFileSelection(selectionId)
        property var selectionId: 0
    }

    Connections {
        target: dialog.projectModel.importInteraction
        function onClosed() {
            if (dialog.visible)
                dialog.close();
        }
    }
}
