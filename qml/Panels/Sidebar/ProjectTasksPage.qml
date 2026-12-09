// 工程目录与当前方案任务；数据由侧栏宿主显式传入。
pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: panel
    objectName: "projectTasksPage"
    property bool projectOpen: false
    property string projectName: ""
    property var importedPartNames: []
    // 稳定导入记录 ID，与 importedPartNames 按下标对应；行点击即请求
    // 打开或激活对应的视口文档。
    property var importedPartIds: []
    property string activeDocumentId: ""
    property string activeDocumentTitle: ""
    property bool importedPartAvailable: importedPartNames.length > 0
    property string analysisSequenceText: ""
    property string analysisSequenceId: ""
    property string materialText: ""
    property string materialId: ""
    property bool fillSettingsConfirmed: false
    property bool gateLocationSettingsConfirmed: false
    readonly property bool processSettingsConfirmed: analysisSequenceId === "fill" ? fillSettingsConfirmed : analysisSequenceId === "gate-location" && gateLocationSettingsConfirmed
    readonly property bool processSettingsAvailable: analysisSequenceId === "fill" || analysisSequenceId === "gate-location"
    property string meshType: ""
    property var meshTypes: []
    property bool logsOpen: false
    property int logRunCount: 0
    property string resultHistoryContext: ""
    property var gateResultRun: null
    property string selectedHistoryId: ""
    readonly property var historyRuns: (fillModel?.logRuns ?? []).filter(run => run.contextId === resultHistoryContext && run.fillHistory)
    readonly property int historyIndex: {
        const chosen = historyRuns.findIndex(run => run.id === selectedHistoryId);
        if (chosen >= 0)
            return chosen;
        for (let index = historyRuns.length - 1; index >= 0; --index) {
            if (!historyRuns[index].historyError)
                return index;
        }
        return historyRuns.length - 1;
    }
    readonly property var historyRun: historyIndex >= 0 ? historyRuns[historyIndex] : null
    property var vtuResultFields: []
    property int selectedVtuField: -1
    property string unavailableVtuField: ""
    property var vtuResultTimes: []
    property int vtuResultFrame: 0
    property bool vtuResultPlaying: false
    property var fillModel: null
    property var volumeMeshCatalog: ({})
    // 零件 ID -> 已发布几何修订；ordinal 0 表示原始几何，不单独显示。
    property var geometryRepairCatalog: ({})
    property int selectedGeometryOrdinal: 0
    property bool geometrySelectionBusy: false
    property string previewedVolumeMesh: ""
    property bool volumeMeshBusy: false
    property string pendingRevealMesh: ""
    readonly property var activeVolumeMeshes: volumeMeshCatalog[activeDocumentId] ?? []
    readonly property var activeGeometrySources: geometryRepairCatalog[activeDocumentId] ?? []
    readonly property real projectTreeRatio: activeVolumeMeshes.length + activeGeometrySources.length > 3 ? Math.max(Theme.projectTreeHeightRatio, 0.58) : Theme.projectTreeHeightRatio
    readonly property var analysisVolumeMesh: activeVolumeMeshes.find(mesh => mesh.analysis)
    readonly property var previewedVersion: activeVolumeMeshes.find(mesh => mesh.asset === previewedVolumeMesh)

    onResultHistoryContextChanged: selectedHistoryId = ""
    onActiveDocumentIdChanged: {
        selectedHistoryId = "";
        pendingRevealMesh = "";
    }
    onPreviewedVolumeMeshChanged: {
        if (pendingRevealMesh !== previewedVolumeMesh)
            pendingRevealMesh = "";
    }
    onVolumeMeshCatalogChanged: {
        if (pendingRevealMesh.length > 0 && activeVolumeMeshes.some(mesh => mesh.asset === pendingRevealMesh))
            focusCurrentAsset(false);
    }

    function historyLabel(run) {
        const mesh = run.meshRevision ? qsTranslate("FillHistory", "Mesh r%1").arg(run.meshRevision) : qsTranslate("FillHistory", "Unknown mesh");
        const status = run.historyError ? qsTranslate("FillHistory", "Unavailable (%1)").arg(run.status) : run.status;
        return [run.startedAt, mesh, status].join(" · ");
    }

    signal geometrySourceRequested(string part, int ordinal)

    // Sidebar 在匹配、生成或保存资产后调用。仅滚动工程树，不转移键盘焦点。
    function focusCurrentAsset(geometryOnly: bool) {
        if (!panel.visible || panel.activeDocumentId.length === 0)
            return;
        const index = panel.importedPartIds.indexOf(panel.activeDocumentId);
        if (index < 0)
            return;
        const requestedPart = panel.activeDocumentId;
        const asset = geometryOnly ? "" : panel.previewedVolumeMesh;
        const ordinal = panel.selectedGeometryOrdinal;
        pendingRevealMesh = asset.length > 0 && !activeVolumeMeshes.some(mesh => mesh.asset === asset) ? asset : "";
        projectTree.positionViewAtIndex(index, ListView.Contain);
        Qt.callLater(() => {
            if (!panel.visible || panel.activeDocumentId !== requestedPart || panel.selectedGeometryOrdinal !== ordinal || (!geometryOnly && panel.previewedVolumeMesh !== asset))
                return;
            const row = projectTree.itemAtIndex(index);
            if (!row || row.recordId !== requestedPart)
                return;
            const target = row.assetRow(asset, ordinal);
            if (target) {
                const top = target.mapToItem(projectTree.contentItem, 0, 0).y;
                if (top < projectTree.contentY)
                    projectTree.contentY = top;
                else if (top + target.height > projectTree.contentY + projectTree.height)
                    projectTree.contentY = top + target.height - projectTree.height;
            }
        });
    }

    function meshTypeText() {
        if (meshType.length === 0)
            return qsTranslate("MeshTool", "Not set");
        const entry = meshTypes.find(entry => entry.id === meshType);
        return entry ? qsTranslate("MeshType", entry.sourceText) : meshType;
    }
    function importedPartDisplayName(index) {
        const name = importedPartNames[index] ?? "";
        const matchingIndexes = [];
        for (let candidate = 0; candidate < importedPartNames.length; ++candidate) {
            if (importedPartNames[candidate] === name) {
                matchingIndexes.push(candidate);
            }
        }
        return matchingIndexes.length < 2 ? name : `${matchingIndexes.indexOf(index) + 1} · ${name}`;
    }
    readonly property var planTaskItems: [
        {
            id: "imported-part",
            text: qsTranslate("ImportTask", "Part (%1)").arg(panel.activePartTitle),
            icon: "stl-file",
            completed: true
        },
        {
            id: "create-mesh",
            text: panel.analysisVolumeMesh?.tetrahedra > 0 ? qsTranslate("VolumeMeshRevision", "Mesh (%1) · %2 tetrahedra").arg(panel.meshTypeText()).arg(Number(panel.analysisVolumeMesh.tetrahedra).toLocaleString(Qt.locale(), 'f', 0)) : qsTranslate("ImportTask", "Mesh (%1)").arg(panel.meshTypeText()),
            icon: "task-mesh",
            completed: panel.fillModel?.hasVolumeMesh ?? false
        },
        {
            id: "bind-volume-mesh",
            text: qsTranslate("VolumeMeshRevision", "Use %1 for analysis").arg(panel.previewedVersion?.name ?? qsTranslate("VolumeMeshRevision", "Solid 3D mesh")),
            icon: "",
            visible: panel.previewedVersion !== undefined && !panel.previewedVersion.analysis && panel.previewedVersion.available,
            enabled: panel.meshType === "solid-3d" && !panel.volumeMeshBusy && (panel.fillModel?.meshChangeAllowed ?? false)
        },
        {
            id: "analysis-sequence",
            text: panel.analysisSequenceText,
            icon: "task-analysis-sequence",
            completed: panel.analysisSequenceId.length > 0
        },
        {
            id: "material-data",
            text: panel.materialText.length > 0 ? panel.materialText : qsTranslate("ImportTask", "Material Data"),
            icon: "task-material",
            completed: panel.materialId.length > 0
        },
        {
            id: "injection-locations",
            text: panel.fillModel?.gateConfirmed ? qsTranslate("FillWorkflow", "Injection Location (Set)") : qsTranslate("ImportTask", "Set Injection Locations..."),
            icon: "task-injection",
            completed: panel.fillModel?.gateConfirmed ?? false,
            enabled: panel.fillModel?.canEditGate ?? true
        },
        {
            id: "gate-candidates",
            text: qsTranslate("FillWorkflow", "Gate candidates"),
            icon: "",
            visible: (panel.fillModel?.gateCandidateCount ?? 0) > 0,
            labelOnly: true,
            indented: true
        },
        ...Array.from({
            length: panel.fillModel?.gateCandidateCount ?? 0
        }, (_, index) => ({
                    id: "gate-candidate-" + index,
                    candidateIndex: index,
                    text: qsTranslate("FillWorkflow", "Candidate %1").arg(index + 1),
                    icon: "",
                    enabled: panel.fillModel.canEditGate && !panel.fillModel.gateEditing,
                    selected: panel.fillModel.selectedGateCandidate === index,
                    indented: true
                })),
        {
            id: "process-settings",
            text: panel.processSettingsConfirmed ? qsTranslate("ProcessTask", "Process Settings (Custom)") : qsTranslate("ProcessTask", "Process Settings (Default)"),
            icon: "task-settings",
            completed: panel.processSettingsConfirmed,
            enabled: panel.processSettingsAvailable
        },
        {
            id: "optimization",
            text: qsTranslate("ImportTask", "Optimization (None)"),
            icon: "task-optimization",
            completed: false
        },
        {
            id: "analyze",
            text: panel.fillModel?.busy ? qsTranslate("FillWorkflow", "Stop analysis") : qsTranslate("UiCommonAnalysis", "Analyze"),
            icon: "task-analysis",
            completed: false,
            enabled: panel.fillModel?.canAnalyze ?? false
        },
        {
            id: "analyze-reason",
            text: panel.fillModel?.reason ?? "",
            icon: "",
            visible: panel.activeDocumentId.length > 0 && !panel.fillModel?.canAnalyze && (panel.fillModel?.reason?.length ?? 0) > 0,
            labelOnly: true
        },
        {
            id: "logs",
            text: panel.logRunCount > 0 ? qsTranslate("AnalysisLogPanel", "Logs (%1)").arg(panel.logRunCount) : qsTranslate("ImportTask", "Logs"),
            icon: "log",
            completed: false
        }
    ]

    signal meshToolRequested
    signal openProjectRequested
    signal analysisSequenceRequested
    signal processSettingsRequested
    signal logsRequested
    signal resultHistoryChanged
    signal resultSelected(string runId, string resultId)
    signal vtuResultSelected(int field)
    signal vtuFrameSelected(int frame)
    signal vtuPlaybackRequested
    signal analyzeRequested
    signal injectionLocationsRequested
    signal materialRequested
    signal newProjectRequested
    signal openImportRequested(string recordId)
    signal volumeMeshPreviewRequested(string part, string asset)
    signal volumeMeshBindingRequested

    function openPlanTask(taskId) {
        if (taskId === "create-mesh") {
            meshToolRequested();
        } else if (taskId === "bind-volume-mesh") {
            volumeMeshBindingRequested();
        } else if (taskId === "analysis-sequence") {
            analysisSequenceRequested();
        } else if (taskId === "process-settings" && panel.processSettingsAvailable) {
            processSettingsRequested();
        } else if (taskId === "material-data") {
            materialRequested();
        } else if (taskId === "injection-locations") {
            injectionLocationsRequested();
        } else if (taskId === "analyze") {
            analyzeRequested();
        } else if (taskId === "logs") {
            logsRequested();
        }
    }

    // Welcome 或空白视口没有对应导入记录，此时仍显示最近导入项。
    readonly property string activePartTitle: importedPartIds.indexOf(activeDocumentId) >= 0 ? importedPartDisplayName(importedPartIds.indexOf(activeDocumentId)) : importedPartDisplayName(importedPartNames.length - 1)

    spacing: 0

    component VolumeMeshRow: ThemedToolButton {
        id: versionRow
        required property var version
        required property string recordId
        readonly property bool showing: panel.activeDocumentId === recordId && panel.previewedVolumeMesh === version?.asset
        objectName: "volumeMeshRevision_" + (version?.asset ?? "")
        text: version?.name ?? qsTranslate("VolumeMeshRevision", "Solid 3D mesh")
        dimText: version?.analysis ? qsTranslate("VolumeMeshRevision", "· Analysis") : ""
        accessibleName: dimText.length > 0 ? text + " " + dimText : text
        iconName: "task-mesh"
        iconSize: Theme.iconSizeSmall
        preserveIconColors: true
        contentPadding: Theme.spacingSmall
        contentAlignLeft: true
        contentColor: Theme.colorText
        primaryAction: showing
        Accessible.selected: showing
        clip: true
        enabled: version?.available === true && !panel.volumeMeshBusy && (panel.fillModel?.meshChangeAllowed ?? true)
        onClicked: panel.volumeMeshPreviewRequested(versionRow.recordId, versionRow.version.asset)
    }

    ListView {
        id: projectTree
        objectName: "projectTreeSection"
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(0, panel.height - (panel.projectOpen ? Theme.borderWidth : 0)) * panel.projectTreeRatio
        clip: true
        model: panel.importedPartNames
        reuseItems: true
        ScrollBar.vertical: ScrollBar {
            policy: ScrollBar.AlwaysOff
        }

        header: ColumnLayout {
            width: projectTree.width
            spacing: 0

            // Tasks 的空工程入口；工程打开后由工程树和 Plan tasks 接替。
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                visible: !panel.projectOpen

                ThemedToolButton {
                    objectName: "openProjectTaskAction"
                    Layout.fillWidth: true
                    text: qsTranslate("IconActionOpenProject", "Open Project")
                    dimText: "…"
                    iconName: "open"
                    preserveIconColors: true
                    iconSize: Theme.iconSizeSmall
                    contentAlignLeft: true
                    contentColor: Theme.colorText
                    contentPadding: Theme.spacingLarge
                    hoverColor: Theme.colorHover
                    onClicked: panel.openProjectRequested()
                }
                ThemedToolButton {
                    objectName: "newProjectTaskAction"
                    Layout.fillWidth: true
                    text: qsTranslate("UiCommonNavigation", "New Project")
                    dimText: "…"
                    iconName: "new"
                    preserveIconColors: true
                    iconSize: Theme.iconSizeSmall
                    contentAlignLeft: true
                    contentColor: Theme.colorText
                    contentPadding: Theme.spacingLarge
                    hoverColor: Theme.colorHover
                    onClicked: panel.newProjectRequested()
                }
            }

            ThemedToolButton {
                id: projectEntry
                objectName: "projectTaskItem"
                Layout.fillWidth: true
                visible: panel.projectOpen
                text: qsTranslate("ProjectTaskItem", "Project '%1'").arg(panel.projectName)
                iconName: "project-file"
                preserveIconColors: true
                iconSize: Theme.iconSizeSmall
                contentAlignLeft: true
                contentColor: Theme.colorText
                contentPadding: Theme.spacingLarge
                hoverColor: Theme.colorHover
                contentItem: RowLayout {
                    spacing: Theme.spacingMedium
                    ThemedIcon {
                        name: projectEntry.iconName
                        iconSize: projectEntry.iconSize
                        preserveSourceColors: true
                        color: projectEntry.contentColor
                    }
                    ThemedLabel {
                        Layout.fillWidth: true
                        text: projectEntry.text
                        textSize: projectEntry.font.pixelSize
                        elide: Text.ElideRight
                    }
                }
            }
        }

        delegate: Column {
            id: partDelegate
            required property int index
            readonly property string recordId: panel.importedPartIds[index] ?? ""
            readonly property bool isActiveDocument: recordId !== "" && recordId === panel.activeDocumentId
            readonly property var versions: panel.volumeMeshCatalog[recordId] ?? []
            readonly property var repairs: (panel.geometryRepairCatalog[recordId] ?? []).filter(repair => repair.ordinal > 0)
            function assetRow(asset: string, ordinal: int): Item {
                if (asset.length > 0)
                    return meshRows.itemAt(versions.findIndex(mesh => mesh.asset === asset));
                if (ordinal > 0)
                    return geometryRows.itemAt(repairs.findIndex(repair => repair.ordinal === ordinal));
                return importedPartEntry;
            }

            width: projectTree.width
            spacing: 0

            Rectangle {
                id: importedPartEntry
                objectName: "importedPartEntry"
                width: partDelegate.width
                height: Theme.controlHeight
                enabled: !panel.volumeMeshBusy
                readonly property bool showingOriginal: partDelegate.isActiveDocument && panel.previewedVolumeMesh.length === 0 && panel.selectedGeometryOrdinal === 0
                color: showingOriginal ? Theme.colorSelected : partHover.hovered ? Theme.colorDocumentHover : Theme.colorTransparent

                HoverHandler {
                    id: partHover
                    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                }
                TapHandler {
                    id: partTap
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: panel.openImportRequested(partDelegate.recordId)
                }

                Keys.onEnterPressed: panel.openImportRequested(partDelegate.recordId)
                Keys.onReturnPressed: panel.openImportRequested(partDelegate.recordId)
                Accessible.role: Accessible.ListItem
                Accessible.name: panel.importedPartDisplayName(partDelegate.index)
                Accessible.selected: showingOriginal
                Accessible.onPressAction: panel.openImportRequested(partDelegate.recordId)
                activeFocusOnTab: true

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.spacingLarge * 2
                    anchors.rightMargin: Theme.spacingSmall
                    spacing: Theme.spacingSmall

                    ThemedIcon {
                        name: "stl-file"
                        iconSize: Theme.iconSizeSmall
                        preserveSourceColors: true
                    }
                    ThemedLabel {
                        Layout.fillWidth: true
                        text: panel.importedPartDisplayName(partDelegate.index)
                        textSize: Theme.fontBody
                        elide: Text.ElideRight
                    }
                }
            }

            Column {
                x: Theme.spacingLarge * 3
                width: partDelegate.width - x
                spacing: 0
                visible: partDelegate.versions.length > 0 || partDelegate.repairs.length > 0
                Repeater {
                    id: geometryRows
                    model: partDelegate.repairs
                    delegate: ThemedToolButton {
                        required property var modelData
                        width: parent.width
                        objectName: "geometryRepair_" + partDelegate.recordId + "_" + modelData.ordinal
                        text: modelData.name
                        iconName: "stl-file"
                        preserveIconColors: true
                        iconSize: Theme.iconSizeSmall
                        contentAlignLeft: true
                        contentPadding: Theme.spacingSmall
                        contentColor: Theme.colorText
                        accessibleName: text
                        primaryAction: partDelegate.isActiveDocument && panel.previewedVolumeMesh.length === 0 && panel.selectedGeometryOrdinal === modelData.ordinal
                        Accessible.selected: primaryAction
                        enabled: !panel.geometrySelectionBusy
                        onClicked: panel.geometrySourceRequested(partDelegate.recordId, modelData.ordinal)
                    }
                }
                Repeater {
                    id: meshRows
                    model: partDelegate.versions
                    delegate: VolumeMeshRow {
                        required property var modelData
                        width: parent.width
                        version: modelData
                        recordId: partDelegate.recordId
                    }
                }
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: Theme.borderWidth
        visible: panel.projectOpen
        color: Theme.colorPanelLine
    }

    ScrollView {
        id: planTaskSection
        objectName: "planTasksSection"
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredHeight: Math.max(0, panel.height - (panel.projectOpen ? Theme.borderWidth : 0)) * (1 - panel.projectTreeRatio)
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ScrollBar.vertical.policy: ScrollBar.AlwaysOff

        ColumnLayout {
            width: planTaskSection.availableWidth
            spacing: 0
            visible: panel.projectOpen && panel.importedPartAvailable

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: Theme.panelToolbarHeight
                color: Theme.colorChrome

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.spacingMedium
                    anchors.rightMargin: Theme.paneCloseSize + Theme.spacingMedium
                    spacing: Theme.spacingSmall

                    ThemedIcon {
                        name: "plan-tasks"
                        iconSize: Theme.iconSizeSmall
                        preserveSourceColors: true
                    }
                    ThemedLabel {
                        Layout.fillWidth: true
                        text: qsTranslate("ProjectTaskItem", "Plan tasks: %1").arg(panel.activePartTitle)
                        textSize: Theme.fontBody
                        elide: Text.ElideRight
                    }
                }
            }

            Repeater {
                model: panel.planTaskItems

                delegate: RowLayout {
                    id: taskRow
                    required property var modelData
                    objectName: "planTaskItem_" + taskRow.modelData.id
                    visible: taskRow.modelData.visible !== false

                    Layout.fillWidth: true
                    Layout.leftMargin: taskRow.modelData.id === "bind-volume-mesh" || taskRow.modelData.indented ? Theme.spacingLarge * 2 : Theme.spacingMedium
                    Layout.rightMargin: Theme.spacingSmall
                    spacing: Theme.spacingSmall

                    Item {
                        Layout.preferredWidth: Theme.iconSizeSmall
                        Layout.preferredHeight: Theme.iconSizeSmall

                        ThemedIcon {
                            anchors.centerIn: parent
                            visible: taskRow.modelData.completed === true || taskRow.modelData.selected === true
                            name: "status-ok"
                            iconSize: Theme.iconSizeSmall
                            preserveSourceColors: true
                        }
                        CheckIndicator {
                            anchors.centerIn: parent
                            objectName: taskRow.modelData.id === "logs" ? "logsVisibilityIndicator" : ""
                            visible: taskRow.modelData.id === "logs"
                            checked: panel.logsOpen
                        }
                    }

                    ThemedLabel {
                        Layout.fillWidth: true
                        visible: taskRow.modelData.labelOnly === true
                        text: visible ? taskRow.modelData.text : ""
                        textSize: Theme.fontSmall
                        textColor: Theme.colorTextMuted
                        wrapMode: Text.Wrap
                    }

                    ThemedToolButton {
                        Layout.fillWidth: true
                        objectName: "planTaskAction_" + taskRow.modelData.id
                        visible: taskRow.modelData.labelOnly !== true
                        text: taskRow.modelData.text
                        iconName: taskRow.modelData.icon
                        preserveIconColors: true
                        iconSize: Theme.iconSizeSmall
                        accessibleName: taskRow.modelData.id === "material-data" ? qsTranslate("MaterialDialog", "Select Material") : taskRow.modelData.id === "analysis-sequence" ? qsTranslate("AnalysisSequenceDialog", "Select Analysis Sequence") : taskRow.modelData.id === "create-mesh" ? qsTranslate("ImportTask", "Create Mesh...") : text
                        Accessible.description: taskRow.modelData.id === "create-mesh" ? text : ""
                        Accessible.checkable: taskRow.modelData.candidateIndex !== undefined
                        Accessible.checked: taskRow.modelData.selected === true
                        enabled: taskRow.modelData.enabled !== false
                        primaryAction: taskRow.modelData.selected === true
                        controlHeight: taskRow.modelData.candidateIndex === undefined ? Theme.controlHeight : Theme.iconSizeSmall + Theme.spacingXSmall
                        contentAlignLeft: true
                        contentColor: Theme.colorText
                        contentPadding: Theme.spacingSmall
                        hoverColor: Theme.colorHover
                        onClicked: taskRow.modelData.candidateIndex === undefined ? panel.openPlanTask(taskRow.modelData.id) : panel.fillModel.selectCachedGateCandidate(taskRow.modelData.candidateIndex)
                    }
                }
            }
            ColumnLayout {
                objectName: "fillResultHistory"
                Layout.fillWidth: true
                Layout.leftMargin: Theme.iconSizeSmall + Theme.spacingMedium + Theme.spacingSmall
                Layout.rightMargin: Theme.spacingSmall
                visible: panel.historyRuns.length > 0
                enabled: !(panel.fillModel?.gateEditing ?? false) && !(panel.fillModel?.gateSaving ?? false)
                spacing: Theme.spacingTiny

                ThemedLabel {
                    text: qsTranslate("FillHistory", "Result history")
                    font.weight: Font.DemiBold
                }
                ThemedComboBox {
                    id: historyChoice
                    objectName: "fillResultRunChoice"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    font.pixelSize: Theme.fontSmall
                    Accessible.name: qsTranslate("FillHistory", "Result history")
                    model: panel.historyRuns.map(run => ({
                                jobId: run.id,
                                label: panel.historyLabel(run)
                            }))
                    valueRole: "jobId"
                    textRole: "label"
                    currentValue: panel.historyRun?.id ?? ""
                    displayText: panel.historyRun ? panel.historyLabel(panel.historyRun) : ""
                    ToolTip.visible: hovered && displayText.length > 0
                    ToolTip.text: displayText
                    onActivated: index => {
                        const id = panel.historyRuns[index].id;
                        if (id !== panel.historyRun?.id)
                            panel.resultHistoryChanged();
                        panel.selectedHistoryId = id;
                    }
                }
                ThemedLabel {
                    objectName: "fillResultHistoryError"
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: panel.historyRun?.historyError ?? ""
                    textSize: Theme.fontSmall
                    textColor: Theme.colorTextMuted
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }
                AnalysisResultsTree {
                    Layout.fillWidth: true
                    visible: (run?.resultGroups.length ?? 0) > 0
                    run: panel.historyRun
                    onResultSelected: resultId => {
                        panel.selectedHistoryId = panel.historyRun.id;
                        panel.resultSelected(panel.historyRun.id, resultId);
                    }
                }
            }
            AnalysisResultsTree {
                Layout.fillWidth: true
                Layout.leftMargin: Theme.iconSizeSmall + Theme.spacingMedium + Theme.spacingSmall
                Layout.rightMargin: Theme.spacingSmall
                visible: panel.gateResultRun !== null
                enabled: !(panel.fillModel?.gateEditing ?? false) && !(panel.fillModel?.gateSaving ?? false)
                run: panel.gateResultRun
                onResultSelected: resultId => panel.resultSelected(panel.gateResultRun.id, resultId)
            }
            ColumnLayout {
                objectName: "importedVtuResults"
                Layout.fillWidth: true
                Layout.leftMargin: Theme.iconSizeSmall + Theme.spacingMedium + Theme.spacingSmall
                Layout.rightMargin: Theme.spacingSmall
                visible: panel.vtuResultFields.length > 0 || panel.vtuResultTimes.length > 0
                enabled: !(panel.fillModel?.gateEditing ?? false) && !(panel.fillModel?.gateSaving ?? false)
                spacing: Theme.spacingTiny

                ThemedLabel {
                    text: qsTranslate("ImportedResults", "Imported Results")
                    font.weight: Font.DemiBold
                }
                RowLayout {
                    Layout.fillWidth: true
                    visible: panel.vtuResultTimes.length > 0

                    ResultFrameComboBox {
                        id: importedFrame
                        objectName: "importedVtuFrame"
                        Layout.fillWidth: true
                        times: panel.vtuResultTimes
                        currentIndex: panel.vtuResultFrame
                        onActivated: index => {
                            panel.vtuFrameSelected(index);
                            importedFrame.currentIndex = Qt.binding(() => panel.vtuResultFrame);
                        }
                    }
                    ThemedButton {
                        objectName: "importedVtuPlayback"
                        visible: panel.vtuResultTimes.length > 1
                        text: panel.vtuResultPlaying ? qsTranslate("ResultsRibbon", "Pause") : qsTranslate("ResultsRibbon", "Play")
                        onClicked: panel.vtuPlaybackRequested()
                    }
                }
                ThemedCheckBox {
                    id: importedMesh
                    objectName: "importedVtuMesh"
                    Layout.fillWidth: true
                    text: panel.unavailableVtuField.length > 0 ? qsTranslate("ImportedResults", "Mesh · %1 unavailable").arg(panel.unavailableVtuField) : qsTranslate("ImportDialogVtu", "Mesh")
                    checked: panel.selectedVtuField < 0
                    nextCheckState: () => importedMesh.checkState
                    onClicked: panel.vtuResultSelected(-1)
                }
                Repeater {
                    model: panel.vtuResultFields
                    delegate: ThemedCheckBox {
                        id: importedField
                        required property int index
                        required property var modelData
                        objectName: "importedVtuField" + index
                        Layout.fillWidth: true
                        text: modelData.name + " (" + (modelData.pointData ? qsTranslate("ImportDialogVtu", "Point data") : qsTranslate("ImportDialogVtu", "Cell data")) + ")"
                        checked: panel.selectedVtuField === index
                        nextCheckState: () => importedField.checkState
                        onClicked: panel.vtuResultSelected(index)
                    }
                }
            }
        }
    }
}
