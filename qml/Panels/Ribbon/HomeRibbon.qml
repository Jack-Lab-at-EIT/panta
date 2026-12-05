// Home 页签的工程工具定义；Import 发语义信号，业务操作由 App 注入的 ViewModel 承接。
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls

RibbonContent {
    id: homeRibbon

    signal importRequested
    signal exportRequested
    signal resultsRequested
    signal logsRequested
    signal analyzeRequested
    signal fillMeshRequested
    signal injectionLocationsRequested
    property var fillModel: null
    property var meshTypes: []
    property var meshPlan: ({})
    property bool meshTypeSelectionAvailable: false
    property bool meshTypeSelectionPending: false
    signal analysisMeshTypeRequested(string projectPath, real revision, string importId, string meshType)

    readonly property string meshTypeLabel: {
        const selected = meshTypes.find(entry => entry.id === meshPlan.meshType);
        return selected ? qsTranslate("MeshType", selected.sourceText) : qsTranslate("MeshTool", "Mesh Type");
    }

    onMeshPlanChanged: meshTypeMenu.close()
    onMeshTypeSelectionAvailableChanged: meshTypeMenu.close()
    onMeshTypeSelectionPendingChanged: meshTypeMenu.close()

    onMenuRequested: (key, anchor) => {
        if (key !== "mesh-type" || !meshTypeSelectionAvailable || meshTypeSelectionPending)
            return;
        meshTypeMenu.targetPlan = {
            projectPath: meshPlan.projectPath,
            revision: meshPlan.revision,
            importId: meshPlan.importId
        };
        meshTypeMenu.popup(anchor, 0, anchor.height);
    }

    Menu {
        id: meshTypeMenu
        objectName: "analysisMeshTypeMenu"
        property var targetPlan: ({})

        Instantiator {
            model: homeRibbon.meshTypes
            delegate: MenuItem {
                id: meshOption
                required property var modelData
                objectName: "analysisMeshTypeMenu_" + modelData.id
                text: qsTranslate("MeshType", modelData.sourceText)
                checkable: true
                checked: homeRibbon.meshPlan.meshType === modelData.id
                enabled: modelData.id === "solid-3d" && homeRibbon.meshTypeSelectionAvailable && !homeRibbon.meshTypeSelectionPending
                onTriggered: {
                    checked = homeRibbon.meshPlan.meshType === modelData.id;
                    const captured = meshTypeMenu.targetPlan;
                    const current = homeRibbon.meshPlan;
                    if (!enabled || captured.projectPath !== current.projectPath || captured.revision !== current.revision || captured.importId !== current.importId)
                        return;
                    homeRibbon.analysisMeshTypeRequested(captured.projectPath, captured.revision, captured.importId, modelData.id);
                }
                Connections {
                    target: homeRibbon
                    function onMeshPlanChanged() {
                        meshOption.checked = homeRibbon.meshPlan.meshType === meshOption.modelData.id;
                    }
                }
            }
            onObjectAdded: (index, item) => meshTypeMenu.insertItem(index, item)
            onObjectRemoved: (index, item) => meshTypeMenu.removeItem(item)
        }
    }

    groups: [
        {
            title: qsTranslate("RibbonGroupFileExchange", "File Exchange"),
            caret: false,
            tools: [
                {
                    key: "import",
                    label: qsTranslate("UiCommon", "Import"),
                    icon: "ribbon-import"
                },
                {
                    key: "export",
                    label: qsTranslate("FileExport", "Export"),
                    icon: "results-export"
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupCreate", "Create"),
            caret: false,
            tools: [
                {
                    key: "add",
                    label: qsTranslate("RibbonActionAdd", "Add"),
                    icon: "ribbon-add"
                },
                {
                    key: "mesh-type",
                    label: homeRibbon.meshTypeLabel,
                    icon: homeRibbon.meshPlan.meshType === "solid-3d" ? "ribbon-solid-3d" : "ribbon-mesh",
                    caret: true,
                    menu: true,
                    enabled: homeRibbon.meshTypeSelectionAvailable && !homeRibbon.meshTypeSelectionPending
                },
                {
                    key: "geometry",
                    label: qsTranslate("UiCommonModeling", "Geometry"),
                    icon: "ribbon-geometry"
                },
                {
                    key: "mesh",
                    label: qsTranslate("UiCommonModeling", "Mesh"),
                    icon: "ribbon-mesh"
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupSetup", "Molding Process Setup"),
            caret: false,
            tools: [
                {
                    key: "molding",
                    label: qsTranslate("RibbonActionMolding", "Thermoplastics\nInjection Molding"),
                    icon: "ribbon-thermoplastics-injection-molding"
                },
                {
                    key: "sequence",
                    label: qsTranslate("RibbonActionSequence", "Analysis\nSequence"),
                    icon: "ribbon-analysis-sequence"
                },
                {
                    key: "material",
                    label: qsTranslate("RibbonActionMaterial", "Select\nMaterial"),
                    icon: "ribbon-select-material"
                },
                {
                    key: "injection",
                    label: qsTranslate("RibbonActionInjection", "Injection\nLocations"),
                    icon: "ribbon-injection-locations",
                    enabled: homeRibbon.fillModel?.canEditGate ?? true
                },
                {
                    key: "settings",
                    label: qsTranslate("RibbonActionSettings", "Process\nSettings"),
                    icon: "ribbon-process-settings"
                }
            ]
        },
        {
            title: qsTranslate("UiCommonResults", "Results"),
            caret: false,
            tools: [
                {
                    key: "optimization",
                    label: qsTranslate("UiCommonModeling", "Optimization"),
                    icon: "ribbon-optimization"
                },
                {
                    key: "boundary",
                    label: qsTranslate("RibbonActionBoundary", "Boundary\nConditions"),
                    icon: "ribbon-boundary-conditions"
                },
                {
                    key: "analyze",
                    label: homeRibbon.fillModel?.busy ? qsTranslate("FillWorkflow", "Stop analysis") : qsTranslate("UiCommonAnalysis", "Analyze"),
                    icon: "ribbon-analyze",
                    enabled: homeRibbon.fillModel?.canAnalyze ?? false
                },
                {
                    key: "logs",
                    label: qsTranslate("RibbonActionLogs", "Logs"),
                    icon: "ribbon-logs"
                },
                {
                    key: "jobs",
                    label: qsTranslate("RibbonActionJobs", "Job\nManager"),
                    icon: "ribbon-job-manager"
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupReporting", "Reporting"),
            caret: false,
            tools: [
                {
                    key: "results",
                    label: qsTranslate("UiCommonResults", "Results"),
                    icon: "ribbon-results"
                },
                {
                    key: "reports",
                    label: qsTranslate("UiCommonReports", "Reports"),
                    icon: "ribbon-reports"
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupShare", "Share"),
            caret: false,
            tools: [
                {
                    key: "shared-views",
                    label: qsTranslate("RibbonActionSharedViews", "Shared\nViews"),
                    icon: "ribbon-shared-views"
                }
            ]
        }
    ]

    onActionRequested: key => {
        if (key === "import")
            homeRibbon.importRequested();
        else if (key === "export")
            homeRibbon.exportRequested();
        else if (key === "results")
            homeRibbon.resultsRequested();
        else if (key === "logs")
            homeRibbon.logsRequested();
        else if (key === "analyze")
            homeRibbon.analyzeRequested();
        else if (key === "mesh")
            homeRibbon.fillMeshRequested();
        else if (key === "injection")
            homeRibbon.injectionLocationsRequested();
    }
}
