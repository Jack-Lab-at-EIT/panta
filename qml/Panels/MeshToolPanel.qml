// 按当前工具模式呈现只读来源信息和对应的网格操作。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ScrollView {
    id: meshTool
    objectName: "meshToolPanel"
    // 宿主切换模式只改变面板内容，不触发领域操作。
    property string toolMode: "generate"
    // canGenerateVolumeMesh 描述当前来源可否划分；meshActionsAvailable 描述动作当前能否开始。
    property bool meshActionsAvailable: false
    property bool meshBusy: false
    property bool canGenerateVolumeMesh: false
    property bool meshTypeSelectionAvailable: false
    property var meshPlan: ({})
    property var meshTypes: []
    property string sourceDescription: ""
    property var geometryRepair: ({})
    property var volumeMeshes: []
    property string previewedMeshAsset: ""
    // 下列请求交由宿主按当前工程转发。
    signal analysisMeshTypeRequested(string projectPath, real revision, string importId, string meshType)
    signal generateRequested(real sizeMm)
    signal cancelRequested
    signal repairRequested(real toleranceMm)
    signal repairSavedRequested
    signal repairDiscardedRequested
    signal matchingMeshRequested
    signal matchingMeshCancelled

    readonly property bool repairCandidate: geometryRepair.candidate === true
    readonly property string repairSourceName: {
        const source = geometryRepair.sourceName ?? "";
        const name = geometryRepair.displayName ?? "";
        return source.length > 0 && name.length > 0 && source !== name ? source + " · " + name : source || name;
    }
    readonly property bool repairToleranceValid: repairTolerance.acceptableInput && Number(repairTolerance.text) >= 0.001 && Number(repairTolerance.text) <= 0.10
    readonly property var selectedMesh: volumeMeshes.find(mesh => mesh.asset === previewedMeshAsset) ?? volumeMeshes.find(mesh => mesh.available) ?? null

    function requestedSize() {
        try {
            return Number.fromLocaleString(Qt.locale(), globalEdgeLength.text.trim());
        } catch (error) {
            return NaN;
        }
    }
    function focusTarget(target: string) {
        if (target === "repair" || target === "diagnosis") {
            const viewport = contentItem as Flickable;
            if (viewport)
                viewport.contentY = viewport.originY;
        }
        if (target === "repair")
            (geometryRepairAction.visible && geometryRepairAction.enabled ? geometryRepairAction : geometryDiagnosis).forceActiveFocus();
        else if (target === "settings" || target === "generate") {
            if (meshTypeSelect.enabled && meshTypeSelect.committedIndex < 0)
                meshTypeSelect.forceActiveFocus();
            else if (globalEdgeLength.enabled)
                globalEdgeLength.forceActiveFocus();
            else
                meshCancel.forceActiveFocus();
        } else if (target === "diagnosis")
            geometryDiagnosis.forceActiveFocus();
        else if (target === "statistics")
            meshStatistics.forceActiveFocus();
    }

    clip: true
    contentWidth: availableWidth
    ScrollBar.vertical.policy: ScrollBar.AsNeeded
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
            text: {
                if (meshTool.toolMode === "diagnosis")
                    return qsTranslate("MeshGeometryRepair", "Geometry Check");
                if (meshTool.toolMode === "repair")
                    return qsTranslate("MeshGeometryRepair", "Repair Geometry");
                if (meshTool.toolMode === "statistics")
                    return qsTranslate("MeshGeometryRepair", "Mesh Statistics");
                return qsTranslate("MeshGeometryRepair", "Generate Mesh");
            }
            textSize: Theme.fontBody
            font.bold: true
        }

        ColumnLayout {
            objectName: "meshDiagnosisSection"
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            visible: meshTool.toolMode === "diagnosis" || meshTool.toolMode === "repair"
            spacing: Theme.spacingSmall

            ThemedLabel {
                objectName: "geometrySourceName"
                Layout.fillWidth: true
                visible: text.length > 0
                text: meshTool.repairSourceName
                textSize: Theme.fontSmall
                elide: Text.ElideRight
            }
            ThemedLabel {
                id: geometryDiagnosis
                objectName: "geometryDiagnosis"
                Layout.fillWidth: true
                text: meshTool.geometryRepair.diagnosis || (meshTool.geometryRepair.busy ? qsTranslate("MeshGeometryRepair", "Checking geometry…") : qsTranslate("MeshGeometryRepair", "No geometry diagnosis is available for this source."))
                wrapMode: Text.Wrap
                textSize: Theme.fontSmall
            }
            ThemedLabel {
                objectName: "geometryDiagnosisReport"
                Layout.fillWidth: true
                visible: (meshTool.toolMode === "repair" || (meshTool.toolMode === "diagnosis" && !meshTool.repairCandidate)) && (meshTool.geometryRepair.report ?? "").length > 0
                text: meshTool.geometryRepair.report ?? ""
                wrapMode: Text.Wrap
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
            }
            RowLayout {
                Layout.fillWidth: true
                visible: meshTool.toolMode === "repair" && meshTool.geometryRepair.canRepair === true && !meshTool.geometryRepair.faceted && !meshTool.repairCandidate
                ThemedLabel {
                    Layout.fillWidth: true
                    text: qsTranslate("MeshGeometryRepair", "Sewing tolerance")
                    textSize: Theme.fontSmall
                }
                ThemedNumberField {
                    id: repairTolerance
                    objectName: "geometryRepairToleranceField"
                    Layout.preferredWidth: Theme.controlHeight * 3
                    text: "0.02"
                    enabled: !meshTool.geometryRepair.busy && !meshTool.meshBusy
                    invalid: text.length > 0 && (!acceptableInput || Number(text) < 0.001 || Number(text) > 0.10)
                    Accessible.name: qsTranslate("MeshGeometryRepair", "Repair tolerance in millimeters")
                }
                ThemedLabel {
                    text: "mm"
                    textSize: Theme.fontSmall
                }
            }
            ThemedLabel {
                objectName: "geometryRepairToleranceError"
                Layout.fillWidth: true
                visible: meshTool.toolMode === "repair" && meshTool.geometryRepair.canRepair === true && !meshTool.geometryRepair.faceted && repairTolerance.text.length > 0 && !meshTool.repairToleranceValid
                text: qsTranslate("MeshGeometryRepair", "Enter a sewing tolerance between 0.001 and 0.10 mm.")
                textSize: Theme.fontSmall
                textColor: Theme.colorError
                wrapMode: Text.Wrap
            }
            RowLayout {
                Layout.fillWidth: true
                visible: meshTool.toolMode === "repair"
                ThemedButton {
                    id: geometryRepairAction
                    objectName: "geometryRepairAction"
                    Layout.fillWidth: true
                    visible: meshTool.geometryRepair.canRepair === true && !meshTool.repairCandidate
                    text: meshTool.geometryRepair.faceted ? qsTranslate("MeshGeometryRepair", "Build Faceted Candidate") : qsTranslate("MeshGeometryRepair", "Preview Repair")
                    enabled: !meshTool.geometryRepair.busy && !meshTool.meshBusy && (meshTool.geometryRepair.faceted || meshTool.repairToleranceValid)
                    onClicked: meshTool.repairRequested(Number(repairTolerance.text))
                }
                ThemedButton {
                    objectName: "geometryRepairSaveAction"
                    Layout.fillWidth: true
                    visible: meshTool.repairCandidate
                    text: qsTranslate("MeshGeometryRepair", "Confirm")
                    enabled: meshTool.repairCandidate && !meshTool.geometryRepair.busy
                    onClicked: meshTool.repairSavedRequested()
                }
                ThemedButton {
                    objectName: "geometryRepairDiscardAction"
                    Layout.fillWidth: true
                    visible: meshTool.repairCandidate
                    text: qsTranslate("DialogAction", "Cancel")
                    enabled: meshTool.repairCandidate && !meshTool.geometryRepair.busy
                    onClicked: meshTool.repairDiscardedRequested()
                }
            }
        }

        ColumnLayout {
            objectName: "meshGenerationSection"
            Layout.fillWidth: true
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            Layout.bottomMargin: Theme.spacingMedium
            spacing: Theme.spacingMedium
            visible: meshTool.toolMode === "generate"

            ThemedLabel {
                objectName: "meshSourceName"
                Layout.fillWidth: true
                visible: text.length > 0
                text: meshTool.repairSourceName
                textSize: Theme.fontSmall
                elide: Text.ElideRight
            }
            ThemedLabel {
                Layout.fillWidth: true
                text: qsTranslate("MeshTool", "Mesh Type")
                textSize: Theme.fontBody
                font.bold: true
            }
            ThemedComboBox {
                id: meshTypeSelect
                objectName: "analysisMeshTypeSelect"
                Layout.fillWidth: true
                enabled: meshTool.meshTypeSelectionAvailable && !meshTool.meshBusy
                model: meshTool.meshTypes.map(entry => {
                    const label = qsTranslate("MeshType", entry.sourceText);
                    return entry.id === "solid-3d" ? label : qsTranslate("MeshTool", "%1 (Unavailable)").arg(label);
                })
                readonly property int committedIndex: meshTool.meshTypes.findIndex(entry => entry.id === meshTool.meshPlan.meshType)
                property var popupPlan: null
                currentIndex: committedIndex
                displayText: committedIndex < 0 ? qsTranslate("MeshTool", "Choose a mesh type") : textAt(committedIndex)
                Accessible.name: qsTranslate("MeshTool", "Mesh Type")
                delegate: ItemDelegate {
                    required property int index
                    required property string modelData
                    width: meshTypeSelect.width
                    text: modelData
                    enabled: meshTool.meshTypes[index]?.id === "solid-3d"
                    highlighted: meshTypeSelect.highlightedIndex === index
                }
                onCommittedIndexChanged: currentIndex = committedIndex
                onEnabledChanged: {
                    if (!enabled)
                        popup.close();
                }
                onActivated: index => {
                    currentIndex = committedIndex;
                    const choice = meshTool.meshTypes[index]?.id;
                    const plan = popupPlan ?? meshTool.meshPlan;
                    if (enabled && choice === "solid-3d")
                        meshTool.analysisMeshTypeRequested(plan.projectPath, plan.revision, plan.importId, choice);
                }
                Connections {
                    target: meshTypeSelect.popup
                    function onAboutToShow() {
                        // 菜单跨越文档切换时，宿主可按打开时的工程、零件和修订拒绝请求。
                        meshTypeSelect.popupPlan = meshTool.meshPlan;
                    }
                    function onClosed() {
                        Qt.callLater(() => {
                            if (!meshTypeSelect.popup.visible)
                                meshTypeSelect.popupPlan = null;
                        });
                    }
                }
                Connections {
                    target: meshTool
                    function onMeshPlanChanged() {
                        meshTypeSelect.popup.close();
                    }
                }
            }
            ThemedLabel {
                objectName: "meshSourceDescription"
                Layout.fillWidth: true
                visible: text.length > 0
                text: meshTool.sourceDescription
                textSize: Theme.fontSmall
                textColor: Theme.colorTextMuted
                wrapMode: Text.Wrap
            }
            RowLayout {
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
                    enabled: meshTool.canGenerateVolumeMesh && !meshTool.meshBusy
                    horizontalAlignment: TextInput.AlignRight
                    Accessible.name: qsTranslate("MeshTool", "Global edge length:")
                }
                ThemedLabel {
                    text: "mm"
                    textSize: Theme.fontBody
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.spacingSmall
                uniformCellSizes: true
                visible: (meshTool.geometryRepair.matchingMesh ?? "").length === 0
                ThemedButton {
                    objectName: "meshAction"
                    Layout.fillWidth: true
                    text: qsTranslate("UiCommonModeling", "Mesh")
                    primaryAction: true
                    enabled: meshTool.meshActionsAvailable && meshTool.canGenerateVolumeMesh && !meshTool.meshBusy
                    onClicked: meshTool.generateRequested(meshTool.requestedSize())
                }
                ThemedButton {
                    id: meshCancel
                    objectName: "meshCancelAction"
                    Layout.fillWidth: true
                    text: qsTranslate("DialogAction", "Cancel")
                    onClicked: meshTool.cancelRequested()
                }
            }
            RowLayout {
                objectName: "matchingMeshActions"
                Layout.fillWidth: true
                visible: (meshTool.geometryRepair.matchingMesh ?? "").length > 0
                ThemedLabel {
                    Layout.fillWidth: true
                    text: meshTool.geometryRepair.matchingMesh ?? ""
                    wrapMode: Text.Wrap
                }
                ThemedButton {
                    objectName: "matchingMeshJumpAction"
                    text: qsTranslate("MeshGeometryRepair", "Go to Mesh")
                    enabled: !meshTool.meshBusy
                    onClicked: meshTool.matchingMeshRequested()
                }
                ThemedButton {
                    objectName: "matchingMeshCancelAction"
                    text: qsTranslate("DialogAction", "Cancel")
                    enabled: !meshTool.meshBusy
                    onClicked: meshTool.matchingMeshCancelled()
                }
            }
        }

        ColumnLayout {
            objectName: "meshStatisticsSection"
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.leftMargin: Theme.spacingMedium
            Layout.rightMargin: Theme.spacingMedium
            Layout.bottomMargin: Theme.spacingMedium
            visible: meshTool.toolMode === "statistics" && meshTool.selectedMesh !== null
            spacing: Theme.spacingSmall

            ThemedLabel {
                id: meshStatistics
                objectName: "meshStatistics"
                Layout.fillWidth: true
                text: {
                    const selected = meshTool.selectedMesh;
                    if (!selected)
                        return "";
                    const name = selected.name ?? qsTranslate("VolumeMeshRevision", "Solid 3D mesh");
                    const count = Number(selected.tetrahedra);
                    const hasCount = selected.tetrahedra !== undefined && selected.tetrahedra !== null && Number.isFinite(count) && count >= 0;
                    return hasCount ? name + "\n" + qsTranslate("MeshGeometryRepair", "%1 tetrahedra").arg(count.toLocaleString(Qt.locale(), 'f', 0)) : name;
                }
                textSize: Theme.fontSmall
                wrapMode: Text.Wrap
            }
        }
    }
}
