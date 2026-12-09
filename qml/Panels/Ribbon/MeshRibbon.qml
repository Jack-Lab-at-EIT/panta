import QtQuick

RibbonContent {
    id: meshRibbon
    signal commandRequested(string command)
    property bool hasImportedParts: false
    property bool hasGeometrySources: false
    property bool canGenerate: false
    property bool meshBusy: false
    property bool meshPreviewAvailable: false
    property bool cameraNavigationAvailable: false

    groups: [
        {
            title: qsTranslate("RibbonGroupMesh", "Mesh"),
            tools: [
                {
                    key: "generate",
                    label: qsTranslate("MeshGeometryRepair", "Generate Mesh"),
                    icon: "ribbon-mesh",
                    enabled: canGenerate && !meshBusy
                },
                {
                    key: "preview",
                    label: qsTranslate("MeshGeometryRepair", "Preview Mesh"),
                    icon: "results-lock-mesh",
                    enabled: meshPreviewAvailable && !meshBusy
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupMeshDiagnostics", "Mesh Diagnostics"),
            tools: [
                {
                    key: "statistics",
                    label: qsTranslate("MeshGeometryRepair", "Mesh Statistics"),
                    icon: "results-histogram",
                    enabled: meshPreviewAvailable && !meshBusy
                },
                {
                    key: "geometry-check",
                    label: qsTranslate("MeshGeometryRepair", "Geometry Check"),
                    icon: "ribbon-geometry",
                    enabled: hasImportedParts
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupMeshEdit", "Mesh Edit"),
            tools: [
                {
                    key: "repair",
                    label: qsTranslate("MeshGeometryRepair", "Repair Geometry"),
                    icon: "results-mark",
                    // 修复命令打开诊断。面板按来源资格限制候选创建。
                    enabled: hasImportedParts
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupSelection", "Selection"),
            tools: [
                {
                    key: "source",
                    label: qsTranslate("MeshGeometryRepair", "Geometry Source"),
                    icon: "results-window-grid",
                    enabled: !meshBusy && hasGeometrySources
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupProperties", "Properties"),
            tools: [
                {
                    key: "settings",
                    label: qsTranslate("MeshGeometryRepair", "Mesh Settings"),
                    icon: "tools-options",
                    enabled: !meshBusy
                }
            ]
        },
        {
            title: qsTranslate("RibbonGroupUtilities", "Utilities"),
            tools: [
                {
                    key: "fit-model",
                    label: qsTranslate("RibbonActionFitModel", "Fit Model"),
                    icon: "view-zoom",
                    enabled: meshRibbon.cameraNavigationAvailable
                }
            ]
        }
    ]

    onActionRequested: key => meshRibbon.commandRequested(key)
}
