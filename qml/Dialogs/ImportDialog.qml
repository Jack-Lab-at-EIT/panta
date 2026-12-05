// 导入窗口展示后台预览，工程提交由 Rust 服务持有。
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
    readonly property bool stepSelected: projectModel.importPreviewIsStep
    readonly property bool vtuSelected: projectModel.importPreviewIsVtu
    readonly property bool meshTypeSupported: stepSelected || vtuSelected || projectModel.importInteraction.meshType === projectModel.defaultMeshType
    readonly property var unitValues: ["millimeters", "centimeters", "inches"]
    readonly property var coordinateScales: [0, 1, 1000, 25.4]
    readonly property real vtuScale: projectModel.importPreviewCoordinateScale || projectModel.importInteraction.coordinateScale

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
            const message = qsTranslate("ImportDialogErrors", "The file was imported, but the project view could not be refreshed. Reopen the project to reload its contents.");
            return projectModel.errorDetail.length > 0 ? message + "\n" + projectModel.errorDetail : message;
        }
        if (projectModel.errorCode === "project.import_file_missing")
            return qsTranslate("ImportDialogErrors", "The selected file does not exist.");
        if (projectModel.errorCode === "project.import_invalid_file")
            return qsTranslate("ImportDialogErrors", "Choose a STEP, STP, STL, or VTU file.");
        if (projectModel.errorCode === "project.import_parse_failed") {
            const message = qsTranslate("ImportDialogErrors", "The selected file could not be read.");
            return vtuSelected && projectModel.errorDetail.length > 0 ? message + "\n" + projectModel.errorDetail : message;
        }
        if (projectModel.errorCode === "project.import_source_changed")
            return qsTranslate("ImportDialogErrors", "The file changed after preview. Select it again.");
        if (projectModel.errorCode === "project.import_asset_write_failed")
            return qsTranslate("ImportDialogErrors", "The asset could not be saved into the project.");
        return qsTranslate("ImportDialogErrors", "The import operation could not be completed.");
    }

    function stepAssetText() {
        if (!projectModel.importPreviewReady)
            return "—";
        if (!projectModel.importPreviewHasBrep)
            return qsTranslate("ImportDialogForm", "Surface mesh");
        if (projectModel.importPreviewHasEmbeddedMesh)
            return qsTranslate("ImportDialogForm", "CAD geometry and surface mesh");
        return qsTranslate("ImportDialogForm", "CAD geometry");
    }

    function vtuFieldsText() {
        if (!projectModel.importPreviewReady)
            return "—";
        const fields = projectModel.importPreviewFields;
        return fields.length ? fields.map(field => field.name + " (" + (field.pointData ? qsTranslate("ImportDialogVtu", "Point data") : qsTranslate("ImportDialogVtu", "Cell data")) + ")").join(", ") : qsTranslate("ImportDialogVtu", "None");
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
                text: qsTranslate("ImportDialogForm", "Import geometry, a mesh, or a result into the project.")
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
                        placeholderText: qsTranslate("ImportDialogForm", "Choose a STEP, STP, STL, or VTU file")
                        Accessible.name: qsTranslate("UiCommon", "File")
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
                    visible: !dialog.stepSelected && !dialog.vtuSelected
                    text: qsTranslate("ImportDialogForm", "Mesh type")
                    textSize: Theme.fontBody
                }
                ThemedComboBox {
                    id: meshTypeCombo
                    visible: !dialog.stepSelected && !dialog.vtuSelected
                    Layout.fillWidth: true
                    enabled: dialog.projectModel.importInteraction.canEdit
                    model: dialog.meshTypes.map(entry => qsTranslate("MeshType", entry.sourceText))
                    currentIndex: Math.max(0, dialog.meshTypes.findIndex(entry => entry.id === dialog.projectModel.importInteraction.meshType))
                    Accessible.name: qsTranslate("ImportDialogForm", "Mesh type")
                    onActivated: index => dialog.projectModel.importInteraction.meshType = dialog.meshTypes[index].id
                }

                ThemedLabel {
                    visible: !dialog.stepSelected && !dialog.vtuSelected
                    text: qsTranslate("ImportDialogForm", "Units")
                    textSize: Theme.fontBody
                }
                ThemedComboBox {
                    id: unitsCombo
                    visible: !dialog.stepSelected && !dialog.vtuSelected
                    Layout.fillWidth: true
                    enabled: dialog.projectModel.importInteraction.canEdit
                    model: [qsTranslate("UiCommonUnitMillimeters", "Millimeters"), qsTranslate("UiCommonUnitCentimeters", "Centimeters"), qsTranslate("UiCommonUnitInches", "Inches")]
                    currentIndex: Math.max(0, dialog.unitValues.indexOf(dialog.projectModel.importInteraction.units))
                    Accessible.name: qsTranslate("ImportDialogForm", "Units")
                    onActivated: index => dialog.projectModel.importInteraction.units = dialog.unitValues[index]
                }

                ThemedLabel {
                    visible: dialog.stepSelected
                    text: qsTranslate("ImportDialogForm", "Asset")
                    textSize: Theme.fontBody
                }
                ThemedLabel {
                    visible: dialog.stepSelected
                    Layout.fillWidth: true
                    text: dialog.stepAssetText()
                    textColor: Theme.colorTextMuted
                    wrapMode: Text.Wrap
                }
                ThemedLabel {
                    visible: dialog.stepSelected
                    text: qsTranslate("ImportDialogForm", "Source units")
                    textSize: Theme.fontBody
                }
                ThemedLabel {
                    visible: dialog.stepSelected
                    Layout.fillWidth: true
                    text: dialog.projectModel.importPreviewSourceUnits || "—"
                    textColor: Theme.colorTextMuted
                }

                ThemedLabel {
                    visible: dialog.vtuSelected
                    text: qsTranslate("ImportDialogVtu", "Mesh")
                }
                ThemedLabel {
                    visible: dialog.vtuSelected
                    Layout.fillWidth: true
                    textColor: Theme.colorTextMuted
                    text: !dialog.projectModel.importPreviewReady ? "—" : (dialog.projectModel.importPreviewTetrahedra > 0 ? qsTranslate("ImportDialogVtu", "%1 tetrahedra").arg(dialog.projectModel.importPreviewTetrahedra) : qsTranslate("ImportDialogVtu", "%1 triangles").arg(dialog.projectModel.importPreviewTriangleCount))
                }
                ThemedLabel {
                    visible: dialog.vtuSelected
                    text: qsTranslate("ImportDialogVtu", "Result fields")
                }
                ThemedLabel {
                    visible: dialog.vtuSelected
                    Layout.fillWidth: true
                    text: dialog.vtuFieldsText()
                    textColor: Theme.colorTextMuted
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                }
                ThemedLabel {
                    visible: dialog.vtuSelected
                    text: qsTranslate("ImportDialogVtu", "Coordinate units")
                }
                RowLayout {
                    visible: dialog.vtuSelected
                    Layout.fillWidth: true
                    ThemedComboBox {
                        objectName: "vtuCoordinateUnits"
                        visible: dialog.projectModel.importPreviewCoordinateScale === 0
                        Layout.fillWidth: true
                        enabled: dialog.projectModel.importInteraction.canEdit
                        model: [qsTranslate("ImportDialogVtu", "Choose units for this file"), qsTranslate("UiCommonUnitMillimeters", "Millimeters"), qsTranslate("ImportDialogVtu", "Metres"), qsTranslate("UiCommonUnitInches", "Inches")]
                        currentIndex: dialog.coordinateScales.indexOf(dialog.projectModel.importInteraction.coordinateScale)
                        onActivated: index => dialog.projectModel.importInteraction.coordinateScale = dialog.coordinateScales[index]
                    }
                    ThemedLabel {
                        visible: dialog.projectModel.importPreviewCoordinateScale > 0
                        Layout.fillWidth: true
                        text: qsTranslate("ImportDialogVtu", "%1 mm per unit (from file)").arg(dialog.projectModel.importPreviewCoordinateScale)
                        textColor: Theme.colorTextMuted
                    }
                }
                ThemedLabel {
                    text: qsTranslate("ImportDialogForm", "Approximate dimensions")
                    textSize: Theme.fontBody
                }
                ThemedLabel {
                    Layout.fillWidth: true
                    text: {
                        if (dialog.vtuSelected)
                            return dialog.projectModel.importPreviewReady && dialog.vtuScale > 0 ? dialog.projectModel.vtuPreviewDimensions(dialog.vtuScale) : "—";
                        return dialog.projectModel.importPreviewReady ? dialog.projectModel.importPreviewDimensions + " " + (dialog.stepSelected ? "mm" : unitsCombo.currentText.toLowerCase()) : qsTranslate("ImportDialogStatus", "Select a file");
                    }
                    textSize: Theme.fontBody
                    textColor: Theme.colorTextMuted
                }
            }

            ThemedLabel {
                Layout.fillWidth: true
                visible: dialog.vtuSelected && dialog.projectModel.importPreviewSkippedFields.length > 0
                text: qsTranslate("ImportDialogVtu", "Unsupported arrays: %1").arg(dialog.projectModel.importPreviewSkippedFields.join(", "))
                textSize: Theme.fontSmall
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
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
                text: dialog.vtuSelected ? qsTranslate("ImportDialogVtu", "The project saves the imported mesh and its fields. Open Imported Results to inspect the fields.") : qsTranslate("ImportDialogHelp", "The project keeps a copy of the imported geometry or surface mesh. Use Mesh Tool to generate a volume mesh for a supported part.")
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
                wrapMode: Text.Wrap
            }

            ThemedLabel {
                Layout.fillWidth: true
                visible: dialog.projectModel.importInteraction.stateName === "submitting" || dialog.projectModel.importPending
                text: qsTranslate("ImportDialogStatus", "Adding the file to the project…")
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
        title: qsTranslate("ImportDialogFile", "Choose Import File")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTranslate("ImportDialogFile", "STEP, STL, and VTU files") + " (*.step *.stp *.stl *.vtu *.STEP *.STP *.STL *.VTU)"]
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
