// Shell 页面装配；页面持有 ViewModel 和对话框，面板只发语义命令信号。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import Panta.Bridge
import Panta.Shell

ApplicationWindow {
    id: shellWindow
    minimumWidth: Theme.windowMinimumWidth
    minimumHeight: Theme.windowMinimumHeight
    width: Theme.windowMinimumWidth
    height: Theme.windowMinimumHeight
    // Linux XCB 会把空标题替换为应用名；零宽字符让窗口管理器保留原生标题栏按钮，
    // 同时不显示文字。应用显示名在 Linux 入口中显式留空，避免 QPA 追加名称。
    title: Qt.platform.os === "linux" ? "\u200B" : ""
    // Windows 隐藏系统图标/标题但保留 Qt 原生控制按钮。Linux 显式保留空标题
    // 和系统按钮提示，使 XCB 保留窗口管理器装饰及操作按钮。
    flags: Qt.Window | Qt.ExpandedClientAreaHint | Qt.NoTitleBarBackgroundHint | (Qt.platform.os === "windows" ? Qt.CustomizeWindowHint | Qt.WindowMinimizeButtonHint | Qt.WindowMaximizeButtonHint | Qt.WindowCloseButtonHint : Qt.platform.os === "linux" ? Qt.CustomizeWindowHint | Qt.WindowTitleHint | Qt.WindowMinimizeButtonHint | Qt.WindowMaximizeButtonHint | Qt.WindowCloseButtonHint : 0)
    topPadding: 0
    leftPadding: 0
    rightPadding: 0
    visible: true
    property int lastWindowedWidth: Settings.windowWidth
    property int lastWindowedHeight: Settings.windowHeight
    property bool lastRestorableMaximized: Settings.windowMaximized
    property alias settingsRouter: settingsPageRouter
    color: Theme.colorPanel
    onClosing: event => {
        if (projectViewModel.materialConfirmationPending || projectViewModel.fillSettingsConfirmationPending || projectViewModel.gateLocationSettingsConfirmationPending)
            event.accepted = false;
        else
            Settings.saveWindowState(Qt.size(lastWindowedWidth, lastWindowedHeight), lastRestorableMaximized);
    }
    onVisibilityChanged: function (visibility) {
        if (visibility === Window.Maximized)
            lastRestorableMaximized = true;
        else if (visibility === Window.Windowed)
            lastRestorableMaximized = false;
    }
    onWidthChanged: function (width) {
        if (shellWindow.visibility === Window.Windowed)
            lastWindowedWidth = width;
    }
    onHeightChanged: function (height) {
        if (shellWindow.visibility === Window.Windowed)
            lastWindowedHeight = height;
    }

    menuBar: Qt.platform.os === "osx" ? platformMenuBar : null

    PlatformMenuBar {
        id: platformMenuBar
        objectName: "platformApplicationMenuBar"
        visible: Qt.platform.os === "osx"
        hostWindow: shellWindow
        projectCommandsEnabled: true
        onSettingsRequested: settingsPageRouter.openPage("general")
        onQuitRequested: shellWindow.close()
        onNewProjectRequested: newProjectDialog.open()
        onOpenProjectRequested: openProjectFileDialog.open()
    }

    SettingsPageRouter {
        id: settingsPageRouter
        objectName: "settingsPageRouter"
        ownerWindow: shellWindow
        settingsService: Settings
    }
    readonly property bool projectOpen: projectViewModel.currentPath.length > 0
    readonly property real nativeControlsLeftInset: WindowChromeMetrics.leadingSystemControlsInset
    readonly property bool layersDockShown: layersPanel.dockOpen
    readonly property var geometryRepairState: projectViewModel.geometryRepair
    readonly property bool repairedGeometrySelected: geometryRepairState.selectedOrdinal > 0
    readonly property bool selectedGeometryMeshable: repairedGeometrySelected ? geometryRepairState.canGenerate === true : (projectViewModel.planSettings.canGenerateVolumeMesh ?? false)
    readonly property bool selectedGeometryMeshTypeReady: repairedGeometrySelected || projectViewModel.planSettings.meshType === "solid-3d"
    readonly property string selectedMeshSourceDescription: {
        const plan = projectViewModel.planSettings;
        if (repairedGeometrySelected || plan.importId !== projectViewModel.activeDocumentId)
            return "";
        switch (plan.volumeMeshBlockedReason) {
        case "indexed-open-surface":
            return qsTranslate("MeshTool", "Remeshing requires a closed surface.");
        case "indexed-nonmanifold-surface":
            return qsTranslate("MeshTool", "This mesh has a non-manifold boundary.");
        case "indexed-inconsistent-orientation":
            return qsTranslate("MeshTool", "This mesh has inconsistent boundary orientation.");
        case "indexed-multiple-shells":
            return qsTranslate("MeshTool", "Remeshing requires a single closed boundary.");
        case "indexed-multiple-regions":
            return qsTranslate("MeshTool", "Remeshing cannot preserve multiple volume regions.");
        case "indexed-boundary-labels":
            return qsTranslate("MeshTool", "Remeshing cannot preserve this mesh's boundary labels.");
        case "indexed-unverified":
            return qsTranslate("MeshTool", "The source mesh could not be verified for remeshing.");
        case "indexed-invalid-boundary":
            return qsTranslate("MeshTool", "The source mesh does not have a valid boundary for remeshing.");
        }
        return plan.canSelectSolid3d ? "" : qsTranslate("MeshTool", "3D analysis unavailable for this source");
    }
    readonly property bool meshTypeSelectionAvailable: fillController.meshChangeAllowed && !projectViewModel.volumeMeshBusy && !geometryRepairState.busy && !geometryRepairState.candidate && projectViewModel.planSettings.importId === projectViewModel.activeDocumentId && (projectViewModel.planSettings.canSelectSolid3d ?? false)
    readonly property var selectedGeometryMeshes: (projectViewModel.volumeMeshCatalog[projectViewModel.activeDocumentId] ?? []).filter(mesh => mesh.asset === projectViewModel.previewedVolumeMesh || (mesh.geometryOrdinal ?? 0) === geometryRepairState.selectedOrdinal)
    readonly property bool meshStatusVisible: projectViewModel.volumeMeshStatus.length > 0
    readonly property bool gateStatusVisible: fillController.gateEditing || fillController.gateSaving || fillController.gateError.length > 0
    property string exportNotice: ""
    readonly property string statusMessage: {
        if (projectViewModel.error.length > 0)
            return projectViewModel.error;
        if (Settings.settingsError.length > 0)
            return qsTranslate("App", "Some application preferences could not be applied. (%1)").arg(Settings.settingsError.split(":")[0]);
        if (fillController.gateError.length > 0)
            return fillController.gateError;
        if (fillController.gateSaving)
            return qsTranslate("FillWorkflow", "Applying the injection location…");
        if (fillController.gateEditing)
            return qsTranslate("FillWorkflow", "Click the cavity surface to set the injection location. Esc to cancel.");
        if (fillController.resultError.length > 0)
            return fillController.resultError;
        if (projectViewModel.volumeMeshCatalogError.length > 0)
            return qsTranslate("VolumeMeshRevision", "Mesh catalog: %1").arg(projectViewModel.volumeMeshCatalogError);
        if (meshStatusVisible)
            return projectViewModel.volumeMeshStatus;
        if (exportNotice.length > 0)
            return exportNotice;
        const part = projectViewModel.planSettings.importId;
        return part && part === projectViewModel.activeDocumentId && !fillController.canAnalyze ? fillController.reason : "";
    }
    // 展示状态独立于工程快照，浏览开始页不卸载工程或视口。
    property string activeRibbonTab: "start-learn"

    Component.onCompleted: {
        // 只在启动时读取一次；后续偏好快照变更不能通过 QML binding 改写用户正在调整的窗口。
        shellWindow.width = Settings.windowWidth;
        shellWindow.height = Settings.windowHeight;
        shellWindow.visibility = Settings.windowMaximized ? Window.Maximized : Window.Windowed;
        WindowChromeMetrics.observeWindow(shellWindow);
        ThemeViewModel.selectTheme(Settings.themeId);
    }

    Connections {
        target: ThemeViewModel
        function onActiveThemeChanged() {
            if (!Settings.setThemeId(ThemeViewModel.activeTheme))
                ThemeViewModel.selectTheme(Settings.themeId);
        }
    }

    function selectRibbonTab(tab) {
        // 工程工具仅在打开工程后可达，开始页始终可达。
        if (tab === "start-learn" || ((tab === "home" || tab === "results" || tab === "tools" || tab === "view" || tab === "mesh") && projectOpen))
            activeRibbonTab = tab;
    }

    function analyzeFill() {
        const wasBusy = fillController.busy;
        if (fillController.analyze()) {
            viewportPane.logsOpen = true;
            if (!wasBusy)
                viewportPane.selectLatestLogRun();
        }
    }

    function bindFillPlan() {
        fillController.bindPlan(projectViewModel.currentPath, projectViewModel.planSettings, projectViewModel.activeDocumentId);
    }

    function selectAnalysisMeshType(projectPath, revision, importId, meshType) {
        const plan = projectViewModel.planSettings;
        if (meshTypeSelectionAvailable && !projectViewModel.projectOperationPending && plan.projectPath === projectPath && plan.revision === revision && plan.importId === importId)
            projectViewModel.setAnalysisMeshType(projectPath, revision, importId, meshType);
    }

    FillController {
        id: fillController
        objectName: "fillModel"
        resultColormaps: Settings.resultColormaps
        meshGenerationBusy: projectViewModel.volumeWriting
    }

    ProjectViewModel {
        id: projectViewModel
        objectName: "projectModel"
        meshThreads: Settings.meshThreads
        meshVolumeThreads: Settings.meshVolumeThreads
        occtPreviewThreads: Settings.occtPreviewThreads
        fillResultController: fillController
        onPlanSettingsChanged: shellWindow.bindFillPlan()
        onActiveDocumentChanged: shellWindow.bindFillPlan()
        onVolumeMeshCommitted: part => {
            if (part === projectViewModel.activeDocumentId)
                fillController.refreshMeshBinding();
        }
        onVolumeMeshGenerationStarted: (project, part, sizeMm) => {
            fillController.recordVolumeMeshStart(project, part, sizeMm);
            viewportPane.logsOpen = true;
            viewportPane.selectLatestLogRun();
        }
        onVolumeMeshGenerationFinished: (message, asset, revision) => fillController.recordVolumeMeshFinish(message, asset, revision)
        onVolumeMeshGenerationCancelling: fillController.recordVolumeMeshCancelling()
        onGeometrySourceSelected: (part, ordinal) => {
            if (part === projectViewModel.activeDocumentId)
                fillController.showGeometry();
        }
        onGeometryRepairSaved: (part, ordinal) => {
            if (part !== projectViewModel.activeDocumentId)
                return;
            fillController.showGeometry();
            if (sidebarPanel.meshToolOpen && sidebarPanel.meshToolMode === "repair")
                sidebarPanel.revealCurrentAsset(false);
        }
        onVolumeMeshPreviewReady: (part, asset) => {
            if (part !== projectViewModel.activeDocumentId)
                return;
            fillController.showGeometry();
            if (sidebarPanel.meshToolOpen && sidebarPanel.meshToolMode === "generate")
                sidebarPanel.revealCurrentAsset(false);
        }
        // 仅成功创建 / 打开时导航；改名、保存和失败不打断当前页签。
        onProjectCreated: path => {
            fillController.beginProjectSession();
            Settings.recordRecentProject(path);
            shellWindow.selectRibbonTab("home");
        }
        onProjectOpened: path => {
            fillController.beginProjectSession();
            Settings.recordRecentProject(path);
            shellWindow.selectRibbonTab("home");
        }
        onProjectImported: layersPanel.dockOpen = true
        onGateLocationSettingsConfirmationFinished: succeeded => {
            if (succeeded)
                gateLocationSettingsDialog.close();
        }
        onFillSettingsConfirmationFinished: succeeded => {
            if (succeeded)
                fillSettingsDialog.close();
        }
        onMaterialConfirmationFinished: succeeded => {
            if (succeeded)
                materialDialog.close();
        }
        onProjectOperationFinished: (operation, succeeded) => {
            if (operation === "analysis-sequence" && succeeded)
                analysisSequenceDialog.close();
        }
    }

    Connections {
        target: Settings
        function onLanguageChanged() {
            projectViewModel.retranslateError();
            projectViewModel.retranslateGeometryLabels();
        }
    }

    NewProjectDialog {
        id: newProjectDialog
        ownerWindow: shellWindow
        projectModel: projectViewModel
    }

    ImportDialog {
        id: importDialog
        ownerWindow: shellWindow
        projectModel: projectViewModel
    }

    AnalysisSequenceDialog {
        id: analysisSequenceDialog
        ownerWindow: shellWindow
        sequences: projectViewModel.analysisSequences
        planSettings: projectViewModel.planSettings
        errorText: projectViewModel.error
        saving: projectViewModel.projectOperationPending
        onSelectionRequested: (path, revision, importId, sequenceId) => {
            projectViewModel.setAnalysisSequence(path, revision, importId, sequenceId);
        }
    }

    GateLocationSettingsDialog {
        id: gateLocationSettingsDialog
        ownerWindow: shellWindow
        planSettings: projectViewModel.planSettings
        validationModel: projectViewModel
        saving: projectViewModel.gateLocationSettingsConfirmationPending
        errorText: projectViewModel.error
        onSettingsRequested: (path, revision, importId, settings) => projectViewModel.setGateLocationSettings(path, revision, importId, settings)
    }

    FillProcessSettingsDialog {
        id: fillSettingsDialog
        ownerWindow: shellWindow
        planSettings: projectViewModel.planSettings
        validationModel: projectViewModel
        saving: projectViewModel.fillSettingsConfirmationPending
        errorText: projectViewModel.error
        onSettingsRequested: (path, revision, importId, settings) => {
            projectViewModel.setFillSettings(path, revision, importId, settings);
        }
    }

    MaterialSelectionDialog {
        id: materialDialog
        ownerWindow: shellWindow
        material: projectViewModel.defaultMaterial
        planSettings: projectViewModel.planSettings
        errorText: projectViewModel.error
        saving: projectViewModel.materialConfirmationPending
        onSelectionRequested: (path, revision, importId, materialId) => {
            projectViewModel.setMaterial(path, revision, importId, materialId);
        }
    }

    FileDialog {
        id: openProjectFileDialog
        objectName: "openProjectFileDialog"
        title: qsTranslate("IconActionOpenProject", "Open Project")
        currentFolder: projectViewModel.defaultLocationUrl
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTranslate("ProjectFileDialog", "Panta project files") + " (*.panta)"]
        onAccepted: {
            projectViewModel.openProjectUrl(selectedFile);
        }
    }

    FileExportDialog {
        id: fileExportDialog
        ownerWindow: shellWindow
        initialFolder: projectViewModel.defaultLocationUrl
        onExported: file => {
            shellWindow.exportNotice = qsTranslate("FileExport", "Exported %1").arg(file);
            exportNoticeTimer.restart();
        }
    }

    Timer {
        id: exportNoticeTimer
        interval: 5000
        onTriggered: shellWindow.exportNotice = ""
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        TopChromePanel {
            objectName: "titleChromePanel"
            Layout.fillWidth: true
            caption: shellWindow.projectOpen ? "panta 2027 · " + projectViewModel.currentName : "panta 2027"
            projectOpen: shellWindow.projectOpen
            activeRibbonTab: shellWindow.activeRibbonTab
            nativeControlsLeftInset: shellWindow.nativeControlsLeftInset
            nativeControlsRightInset: WindowChromeMetrics.trailingSystemControlsInset
            hostWindow: shellWindow
            recentProjects: Settings.recentProjectPaths
            onMenuRequested: key => shellWindow.selectRibbonTab(key)
            onNewProjectRequested: newProjectDialog.open()
            onOpenProjectRequested: openProjectFileDialog.open()
            onRecentProjectRequested: path => projectViewModel.openProject(path)
            onSettingsRequested: settingsPageRouter.openPage("general")
            onExitRequested: shellWindow.close()
        }

        RibbonPanel {
            Layout.fillWidth: true
            activeRibbonTab: shellWindow.activeRibbonTab
            resultPlayback: projectViewModel
            fillModel: fillController
            meshTypes: projectViewModel.meshTypes
            meshPlan: projectViewModel.planSettings
            meshTypeSelectionAvailable: shellWindow.meshTypeSelectionAvailable
            meshTypeSelectionPending: projectViewModel.projectOperationPending
            meshHasImportedParts: projectViewModel.importedPartIds.length > 0
            meshHasGeometrySources: (shellWindow.geometryRepairState.sources ?? []).length > 0
            meshBusy: projectViewModel.volumeMeshBusy || shellWindow.geometryRepairState.busy || shellWindow.geometryRepairState.candidate || projectViewModel.projectOperationPending || !fillController.meshChangeAllowed
            meshCanGenerate: shellWindow.selectedGeometryMeshable
            meshPreviewAvailable: fillController.meshChangeAllowed && shellWindow.selectedGeometryMeshes.some(mesh => mesh.available)
            onMeshCommandRequested: command => {
                if (command === "fit-model") {
                    viewportPane.camera.zoomAll();
                } else if (command === "preview") {
                    if (projectViewModel.previewedVolumeMesh.length > 0)
                        projectViewModel.selectPartGeometry(projectViewModel.activeDocumentId, shellWindow.geometryRepairState.selectedOrdinal);
                    else
                        projectViewModel.toggleVolumeMeshPreview();
                } else if (command === "statistics") {
                    sidebarPanel.openMeshTool("statistics");
                } else if (command === "geometry-check") {
                    sidebarPanel.openMeshTool("diagnosis");
                } else if (command === "repair") {
                    sidebarPanel.openMeshTool("repair");
                } else if (command === "source") {
                    sidebarPanel.revealCurrentAsset(true);
                } else {
                    sidebarPanel.openMeshTool("generate");
                }
            }
            onAnalysisMeshTypeRequested: (projectPath, revision, importId, meshType) => shellWindow.selectAnalysisMeshType(projectPath, revision, importId, meshType)
            projectOpen: shellWindow.projectOpen
            cameraNavigationAvailable: viewportPane.visible && viewportPane.camera.hasModel
            perspectiveProjection: viewportPane.camera.perspectiveProjection
            onPerspectiveRequested: enabled => viewportPane.camera.perspectiveProjection = enabled
            onZoomAllRequested: viewportPane.camera.zoomAll()
            onResetViewRequested: viewportPane.camera.resetView()
            onOpenProjectRequested: openProjectFileDialog.open()
            onNewProjectRequested: newProjectDialog.open()
            onImportRequested: importDialog.open()
            onExportRequested: results => fileExportDialog.open(projectViewModel.currentPath, projectViewModel.activeDocumentId, results)
            onResultsRequested: shellWindow.selectRibbonTab("results")
            onLogsRequested: {
                sidebarPanel.visible = true;
                sidebarPanel.revealCurrentLogs();
                viewportPane.logsOpen = !viewportPane.logsOpen;
            }
            onFillMeshRequested: sidebarPanel.openMeshTool("generate")
            onAnalyzeRequested: shellWindow.analyzeFill()
            onInjectionLocationsRequested: {
                projectViewModel.vtuResult.clear();
                fillController.openManualGate();
            }
        }

        // 先确定左栏比例宽度，再把剩余区域交给原生视口。
        Item {
            id: workspace

            Layout.fillWidth: true
            Layout.fillHeight: true

            ColumnLayout {
                id: leftColumn
                readonly property real panelContentHeight: Math.max(0, height - (shellWindow.layersDockShown ? Theme.borderWidth : 0))

                anchors.left: parent.left
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                // 栏宽取工作区宽的比例，下限 leftPanelMinimumWidth；锚定工作区
                // 宽而非自身宽，避免首选宽与分配宽互相依赖成绑定环。
                width: Math.max(workspace.width * Theme.leftPanelRatio, Theme.leftPanelMinimumWidth)
                spacing: 0

                SidebarPanel {
                    id: sidebarPanel
                    objectName: "sidebarPanel"

                    Layout.fillWidth: true
                    Layout.fillHeight: !shellWindow.layersDockShown
                    Layout.preferredHeight: shellWindow.layersDockShown ? leftColumn.panelContentHeight * (1 - Theme.layersPanelRatio) : 0
                    projectOpen: shellWindow.projectOpen
                    projectName: projectViewModel.currentName
                    logsProject: projectViewModel.currentPath
                    resultSelectionBlocked: geometryRepair.candidate === true || geometryRepair.saving === true
                    meshLogGroups: projectViewModel.meshLogGroups
                    viewportLogMeshKey: projectViewModel.viewportLogMeshKey
                    viewportAssetKey: projectViewModel.viewportAssetKey
                    gateResultRun: viewportPane.selectedLogRun?.gateHistory ? viewportPane.selectedLogRun : null
                    vtuResultFields: projectViewModel.vtuResult.fields
                    selectedVtuField: projectViewModel.vtuResult.selectedField
                    unavailableVtuField: projectViewModel.vtuResult.unavailableField
                    fillModel: fillController
                    meshActionsAvailable: fillController.meshChangeAllowed && projectViewModel.planSettings.importId === projectViewModel.activeDocumentId && canGenerateVolumeMesh && !projectViewModel.projectOperationPending
                    geometryRepair: shellWindow.geometryRepairState
                    geometryRepairCatalog: projectViewModel.geometryRepairCatalog
                    selectedGeometryOrdinal: geometryRepair.selectedOrdinal
                    geometrySelectionBusy: projectViewModel.volumeMeshBusy || projectViewModel.projectOperationPending || !fillController.meshChangeAllowed
                    meshStatisticsCatalog: shellWindow.selectedGeometryMeshes
                    meshStatisticsPreviewedAsset: projectViewModel.previewedVolumeMesh
                    canGenerateVolumeMesh: shellWindow.selectedGeometryMeshable && shellWindow.selectedGeometryMeshTypeReady
                    meshPlan: projectViewModel.planSettings
                    meshTypeSelectionAvailable: shellWindow.meshTypeSelectionAvailable
                    meshSourceDescription: shellWindow.selectedMeshSourceDescription
                    meshBusy: projectViewModel.volumeMeshBusy || projectViewModel.projectOperationPending || !fillController.meshChangeAllowed
                    volumeMeshCatalog: projectViewModel.volumeMeshCatalog
                    previewedVolumeMesh: projectViewModel.previewedVolumeMesh
                    volumeMeshBusy: projectViewModel.volumeMeshBusy
                    onVolumeMeshPreviewRequested: (part, asset) => projectViewModel.previewVolumeMesh(part, asset)
                    onVolumeMeshBindingRequested: projectViewModel.bindPreviewedVolumeMesh()
                    onAnalysisMeshTypeRequested: (projectPath, revision, importId, meshType) => shellWindow.selectAnalysisMeshType(projectPath, revision, importId, meshType)
                    onMeshGenerateRequested: sizeMm => projectViewModel.generateVolumeMesh(sizeMm)
                    onMeshCancelRequested: {
                        if (!projectViewModel.cancelVolumeMeshTool()) {
                            projectViewModel.cancelMatchingVolumeMesh();
                            sidebarPanel.revealCurrentAsset(false);
                        }
                    }
                    onGeometrySourceRequested: (part, ordinal) => projectViewModel.selectPartGeometry(part, ordinal)
                    onRepairRequested: toleranceMm => projectViewModel.previewGeometryRepair(toleranceMm)
                    onRepairSavedRequested: projectViewModel.saveGeometryRepair()
                    onRepairDiscardedRequested: projectViewModel.discardGeometryRepair()
                    onMatchingMeshRequested: projectViewModel.showMatchingVolumeMesh()
                    onMatchingMeshCancelled: projectViewModel.cancelMatchingVolumeMesh()
                    onAnalyzeRequested: shellWindow.analyzeFill()
                    onInjectionLocationsRequested: {
                        projectViewModel.vtuResult.clear();
                        fillController.openManualGate();
                    }
                    onLogRunSelected: runId => {
                        viewportPane.selectLogRun(runId);
                        viewportPane.logsOpen = true;
                    }
                    onResultSelected: (runId, resultId) => {
                        if (projectViewModel.selectFillResult(runId, resultId) && resultId !== "gate-candidates")
                            shellWindow.selectRibbonTab("results");
                    }
                    onVtuResultSelected: field => {
                        projectViewModel.selectImportedResult(field);
                        if (field >= 0)
                            shellWindow.selectRibbonTab("results");
                    }
                    importedPartNames: projectViewModel.importedPartNames
                    importedPartIds: projectViewModel.importedPartIds
                    activeDocumentId: projectViewModel.activeDocumentId
                    activeDocumentTitle: projectViewModel.activeDocumentTitle
                    analysisSequenceText: qsTranslate("AnalysisSequence", projectViewModel.planSettings.sequenceSourceText ?? "")
                    analysisSequenceId: projectViewModel.planSettings.sequenceId ?? ""
                    materialText: qsTranslate("Material", projectViewModel.planSettings.materialSourceText ?? "")
                    materialId: projectViewModel.planSettings.materialId ?? ""
                    fillSettingsConfirmed: projectViewModel.planSettings.fillSettingsConfirmed ?? false
                    gateLocationSettingsConfirmed: projectViewModel.planSettings.gateLocationSettingsConfirmed ?? false
                    onProcessSettingsRequested: {
                        projectViewModel.clearError();
                        if (projectViewModel.planSettings.sequenceId === "gate-location")
                            gateLocationSettingsDialog.open();
                        else
                            fillSettingsDialog.open();
                    }
                    onMaterialRequested: {
                        projectViewModel.clearError();
                        materialDialog.open();
                    }
                    meshType: projectViewModel.planSettings.meshType ?? ""
                    meshTypes: projectViewModel.meshTypes
                    onAnalysisSequenceRequested: {
                        projectViewModel.clearError();
                        analysisSequenceDialog.open();
                    }
                    onOpenImportRequested: recordId => projectViewModel.selectPartGeometry(recordId, 0)
                    onCloseRequested: {
                        sidebarPanel.leaveMeshTool();
                        sidebarPanel.visible = false;
                    }
                    onOpenProjectRequested: openProjectFileDialog.open()
                    onNewProjectRequested: newProjectDialog.open()
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Theme.borderWidth
                    visible: shellWindow.layersDockShown
                    color: Theme.colorPanelLine
                }

                LayersPanel {
                    id: layersPanel
                    objectName: "layersPanel"
                    Layout.fillWidth: true
                    Layout.fillHeight: shellWindow.layersDockShown
                    Layout.preferredHeight: shellWindow.layersDockShown ? leftColumn.panelContentHeight * Theme.layersPanelRatio : 0
                    importedPartNames: projectViewModel.importedPartNames
                    partName: projectViewModel.importedPartIds.includes(projectViewModel.activeDocumentId) ? projectViewModel.activeDocumentTitle : ""
                    layers: projectViewModel.viewportLayers
                    onLayerVisibilityToggled: (layer, visible) => projectViewModel.setViewportLayerVisible(layer, visible)
                    onLayerMeshToggled: (layer, visible) => projectViewModel.setViewportLayerMeshVisible(layer, visible)
                    onCloseRequested: dockOpen = false
                }
            }

            Rectangle {
                id: workspaceSplit

                anchors.left: leftColumn.right
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                width: Theme.borderWidth
                color: Theme.colorPanelLine
            }

            ViewportPane {
                id: viewportPane

                meshSource: projectViewModel
                geometryRepair: shellWindow.geometryRepairState
                fillModel: fillController
                resultScale: projectViewModel.viewportResultScale
                logRuns: fillController.logRuns
                reducedMotion: Settings.reducedMotion
                invertRotationX: Settings.invertRotationX
                invertRotationY: Settings.invertRotationY
                logContextId: projectViewModel.currentPath + ":" + (projectViewModel.planSettings.importId ?? "")
                anchors.left: workspaceSplit.right
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                onCloseRequested: viewportPane.visible = false
                onGeometryRepairShownRequested: shown => projectViewModel.showGeometryRepairCandidate(shown)
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: Theme.statusbarHeight
            color: Theme.colorStatus

            Rectangle {
                anchors.top: parent.top
                width: parent.width
                height: Theme.borderWidth
                color: Theme.colorChromeLine
            }

            ThemedLabel {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.margins: Theme.spacingStrip
                text: shellWindow.statusMessage.length > 0 ? shellWindow.statusMessage : qsTr("Ready")
                textSize: Theme.fontSmall
                textColor: fillController.gateError.length > 0 || (!shellWindow.gateStatusVisible && shellWindow.statusMessage.length > 0 && !shellWindow.meshStatusVisible) ? Theme.colorError : Theme.colorTextMuted
                maximumLineCount: 1
                elide: Text.ElideRight
            }
        }
    }
}
