// 导出对话框选择已提交的零件、资产和可用帧。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import Panta.Bridge

DialogWindow {
    id: dialog
    objectName: "fileExportDialog"
    property url initialFolder
    property bool results: false
    property string preferredPart: ""
    property bool waitingForCatalog: false
    property string filenameError: ""
    readonly property var catalog: {
        const parts = [];
        const rowsByPart = new Map();
        const choices = exporter.choices;
        for (let index = 0; index < choices.length; ++index) {
            const choice = choices[index];
            let rows = rowsByPart.get(choice.part);
            if (rows === undefined) {
                rows = [];
                rowsByPart.set(choice.part, rows);
                parts.push(choice);
            }
            rows.push({
                choice,
                index
            });
        }
        return {
            parts,
            rowsByPart
        };
    }
    readonly property var rows: catalog.rowsByPart.get(partChoice.currentValue) ?? []
    readonly property var selectedRow: rows[assetChoice.currentIndex]
    readonly property var selected: selectedRow?.choice
    readonly property var suffixes: selected?.extensions ?? []
    readonly property string suffix: suffixes[formatChoice.currentIndex] ?? suffixes[0] ?? ""
    signal exported(string file)

    width: Theme.fileExchangeDialogWidth
    height: Theme.fileExchangeDialogHeight
    minimumWidth: Theme.fileExchangeDialogMinimumWidth
    minimumHeight: Theme.fileExchangeDialogMinimumHeight
    title: results ? qsTranslate("FileExport", "Export Results") : qsTranslate("FileExport", "Export")
    escapeEnabled: !exporter.writing
    onClosing: event => {
        exporter.cancel();
        if (exporter.writing)
            event.accepted = false;
    }

    function open(project, part, forResults) {
        if (exporter.busy)
            return;
        filenameError = "";
        results = forResults;
        preferredPart = part;
        waitingForCatalog = exporter.load(project, forResults);
        present();
    }

    function chooseOutput() {
        if (!selectedRow || exporter.busy)
            return;
        filenameError = "";
        const folder = savePicker.currentFolder.toString().replace(/\/$/, "");
        const name = selected.partName.replace(/[<>:"/\\|?*]/g, "_") + "." + suffix;
        if (folder.length > 0)
            savePicker.selectedFile = folder + "/" + encodeURIComponent(name);
        savePicker.open();
    }

    FileExportController {
        id: exporter
        onChanged: {
            if (dialog.waitingForCatalog && !busy) {
                dialog.waitingForCatalog = false;
                const preferred = dialog.catalog.parts.findIndex(row => row.part === dialog.preferredPart);
                partChoice.currentIndex = preferred >= 0 ? preferred : Math.min(0, partChoice.count - 1);
            }
        }
        onExported: file => {
            dialog.exported(file);
            dialog.close();
        }
    }

    FileDialog {
        id: savePicker
        objectName: "fileExportSavePicker"
        title: dialog.title
        fileMode: FileDialog.SaveFile
        currentFolder: dialog.initialFolder
        defaultSuffix: dialog.suffix
        nameFilters: [dialog.suffix.toUpperCase() + " (*." + dialog.suffix + ")"]
        onAccepted: {
            const outputIsPvd = selectedFile.toString().toLowerCase().endsWith(".pvd");
            if (outputIsPvd !== (dialog.suffix === "pvd")) {
                dialog.filenameError = qsTranslate("FileExport", "The export filename must end in .%1.").arg(dialog.suffix);
                return;
            }
            const row = dialog.selectedRow;
            if (row)
                exporter.save(row.index, Math.max(0, frameChoice.currentIndex), selectedFile);
        }
    }

    DialogFrame {
        window: dialog
        closeEnabled: !exporter.writing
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
                visible: exporter.busy || exporter.error.length > 0 || dialog.filenameError.length > 0 || dialog.catalog.parts.length === 0
                text: dialog.filenameError || exporter.error || (exporter.writing ? qsTranslate("FileExport", "Exporting…") : exporter.busy ? qsTranslate("FileExport", "Loading assets…") : qsTranslate("FileExport", "There are no assets of this kind to export."))
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
            }
            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: Theme.spacingMedium
                rowSpacing: Theme.spacingMedium
                visible: dialog.catalog.parts.length > 0
                enabled: !exporter.busy

                ThemedLabel {
                    text: qsTranslate("FileExport", "Part")
                }
                ThemedComboBox {
                    id: partChoice
                    objectName: "fileExportPart"
                    Layout.fillWidth: true
                    model: dialog.catalog.parts
                    textRole: "partName"
                    valueRole: "part"
                    Accessible.name: qsTranslate("FileExport", "Part")
                }
                ThemedLabel {
                    text: qsTranslate("FileExport", "Asset")
                }
                ThemedComboBox {
                    id: assetChoice
                    objectName: "fileExportAsset"
                    Layout.fillWidth: true
                    model: dialog.rows.map(row => row.choice.label)
                    Accessible.name: qsTranslate("FileExport", "Asset")
                    onModelChanged: currentIndex = count > 0 ? 0 : -1
                }
                ThemedLabel {
                    visible: frameChoice.visible
                    text: qsTranslate("FileExport", "Frame")
                }
                ResultFrameComboBox {
                    id: frameChoice
                    objectName: "fileExportFrame"
                    Layout.fillWidth: true
                    visible: count > 0 && dialog.suffix !== "pvd"
                    times: dialog.selected?.times ?? []
                    onModelChanged: currentIndex = count - 1
                }
                ThemedLabel {
                    text: qsTranslate("FileExport", "Format")
                }
                ThemedComboBox {
                    id: formatChoice
                    objectName: "fileExportFormat"
                    Layout.fillWidth: true
                    model: dialog.suffixes.map(extension => extension.toUpperCase())
                    Accessible.name: qsTranslate("FileExport", "Format")
                    onModelChanged: currentIndex = 0
                    onActivated: dialog.filenameError = ""
                }
            }
            ThemedLabel {
                Layout.fillWidth: true
                visible: dialog.selected !== undefined
                text: {
                    if (dialog.selected?.surface)
                        return qsTranslate("FileExport", "Binary STL writes triangles in millimetres at float32 precision. STL carries no units or result fields.");
                    if (dialog.selected?.geometry)
                        return qsTranslate("FileExport", "STEP writes the stored B-rep geometry in millimetres.");
                    if (dialog.suffix === "pvd")
                        return qsTranslate("FileExport", "PVD writes every frame of the selected job. Keep the index and its frame folder together.");
                    if (dialog.suffix === "vtk")
                        return dialog.results ? qsTranslate("FileExport", "Binary VTK 4.2 writes the source grid and its point and cell fields.") : qsTranslate("FileExport", "Binary VTK 4.2 writes the selected grid in millimetres and preserves available mesh labels.");
                    if (!dialog.results)
                        return qsTranslate("FileExport", "VTU writes the selected grid, its units and available mesh attributes.");
                    return frameChoice.visible ? qsTranslate("FileExport", "VTU includes the grid paired with these fields and this frame.") : qsTranslate("FileExport", "VTU writes the source grid and its point and cell fields.");
                }
                wrapMode: Text.Wrap
                textColor: Theme.colorTextMuted
            }
            Item {
                Layout.fillHeight: true
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: Theme.spacingSmall

                ThemedButton {
                    objectName: "fileExportAccept"
                    primaryAction: true
                    text: qsTranslate("DialogAction", "OK")
                    enabled: !exporter.busy && dialog.selectedRow !== undefined
                    hoverColor: Theme.colorHover
                    onClicked: dialog.chooseOutput()
                }
                ThemedButton {
                    objectName: "fileExportCancel"
                    text: qsTranslate("DialogAction", "Cancel")
                    hoverColor: Theme.colorHover
                    onClicked: exporter.writing ? exporter.cancel() : dialog.close()
                }
            }
        }
    }
}
