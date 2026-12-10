// Ribbon 公共外壳：保持背景与滚动规则，只实例化当前页签。
pragma ComponentBehavior: Bound

import QtQuick

Rectangle {
    id: panel
    objectName: "ribbonPanel"

    property string activeRibbonTab: "start-learn"
    property bool cameraNavigationAvailable: false
    property bool perspectiveProjection: true
    property bool projectOpen: false
    signal perspectiveRequested(bool enabled)
    signal zoomAllRequested
    signal resetViewRequested
    signal newProjectRequested
    signal openProjectRequested
    signal importRequested
    signal exportRequested(bool results)
    signal resultsRequested
    signal logsRequested
    signal analyzeRequested
    signal fillMeshRequested
    signal injectionLocationsRequested
    property var fillModel: null
    property var resultPlayback: null
    property var meshTypes: []
    property var meshPlan: ({})
    property bool meshTypeSelectionAvailable: false
    property bool meshTypeSelectionPending: false
    property bool meshHasImportedParts: false
    property bool meshHasGeometrySources: false
    property bool meshBusy: false
    property bool meshCanGenerate: false
    property bool meshPreviewAvailable: false
    signal meshCommandRequested(string command)
    signal analysisMeshTypeRequested(string projectPath, real revision, string importId, string meshType)

    implicitHeight: Theme.ribbonHeight
    color: Theme.colorRibbon

    HorizontalToolStrip {
        id: ribbonStrip
        objectName: "ribbonStrip"
        anchors.fill: parent
        anchors.bottomMargin: Theme.borderWidth
        contentRoot: ribbonLoader

        Loader {
            id: ribbonLoader
            objectName: "ribbonLoader"
            height: ribbonStrip.height
            // 不约束宽度，由页签内容决定滚动范围；Loader 的 focus scope 放行工具键盘焦点。
            focus: true
            sourceComponent: {
                switch (panel.activeRibbonTab) {
                case "home":
                    return homeComponent;
                case "results":
                    return resultsComponent;
                case "tools":
                    return toolsComponent;
                case "mesh":
                    return meshComponent;
                case "view":
                    return viewComponent;
                default:
                    return startLearnComponent;
                }
            }
        }
    }

    Component {
        id: homeComponent
        HomeRibbon {
            fillModel: panel.fillModel
            meshTypes: panel.meshTypes
            meshPlan: panel.meshPlan
            meshTypeSelectionAvailable: panel.meshTypeSelectionAvailable
            meshTypeSelectionPending: panel.meshTypeSelectionPending
            onAnalysisMeshTypeRequested: (projectPath, revision, importId, meshType) => panel.analysisMeshTypeRequested(projectPath, revision, importId, meshType)
            onImportRequested: panel.importRequested()
            onExportRequested: panel.exportRequested(false)
            onResultsRequested: panel.resultsRequested()
            onLogsRequested: panel.logsRequested()
            onAnalyzeRequested: panel.analyzeRequested()
            onFillMeshRequested: panel.fillMeshRequested()
            onInjectionLocationsRequested: panel.injectionLocationsRequested()
        }
    }

    Component {
        id: resultsComponent
        ResultsRibbon {
            resultPlayback: panel.resultPlayback
            projectOpen: panel.projectOpen
            onExportRequested: panel.exportRequested(true)
        }
    }

    Component {
        id: toolsComponent
        ToolsRibbon {}
    }

    Component {
        id: meshComponent
        MeshRibbon {
            cameraNavigationAvailable: panel.cameraNavigationAvailable
            hasImportedParts: panel.meshHasImportedParts
            hasGeometrySources: panel.meshHasGeometrySources
            meshBusy: panel.meshBusy
            canGenerate: panel.meshCanGenerate
            meshPreviewAvailable: panel.meshPreviewAvailable
            onCommandRequested: command => panel.meshCommandRequested(command)
        }
    }

    Component {
        id: viewComponent
        ViewRibbon {
            cameraNavigationAvailable: panel.cameraNavigationAvailable
            perspectiveProjection: panel.perspectiveProjection
            onPerspectiveRequested: enabled => panel.perspectiveRequested(enabled)
            onZoomAllRequested: panel.zoomAllRequested()
            onResetViewRequested: panel.resetViewRequested()
        }
    }

    Component {
        id: startLearnComponent
        StartLearnRibbon {
            onNewProjectRequested: panel.newProjectRequested()
            onOpenProjectRequested: panel.openProjectRequested()
        }
    }

    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: Theme.borderWidth
        color: Theme.colorChromeLine
    }
}
