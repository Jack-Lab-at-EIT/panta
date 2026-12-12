// 管理 Settings 页面路由，并打开 Dialogs 中的共享弹窗。
pragma ComponentBehavior: Bound

import QtQuick

Item {
    id: router

    objectName: "settingsPageRouter"
    width: 0
    height: 0

    property var registeredPages: [
        {
            routeId: "general",
            title: qsTranslate("SettingsDialog", "General"),
            iconName: "tools-options",
            preserveSourceColors: true,
            pageComponent: generalPageComponent
        },
        {
            routeId: "appearance",
            title: qsTranslate("SettingsDialog", "Appearance"),
            iconName: "task-settings",
            preserveSourceColors: true,
            pageComponent: null
        },
        {
            routeId: "language",
            title: qsTranslate("SettingsDialog", "Language"),
            iconName: "globe",
            preserveSourceColors: false,
            pageComponent: languagePageComponent
        }
    ]
    property string activeRouteId: "general"
    required property Window ownerWindow
    property var settingsService: null
    property string candidateLanguage: ""
    property string languageError: ""
    property var candidateColormaps: ({})
    property bool candidateInvertRotationX: false
    property bool candidateInvertRotationY: false
    property int candidateMeshThreads: 0
    property int candidateMeshVolumeThreads: 0
    property int candidateOcctPreviewThreads: 0
    property int candidateTetQualityThreads: 0
    property string preferencesError: ""

    signal accepted
    signal cancelled

    function registerPage(routeId, title, iconName, pageComponent, preserveSourceColors) {
        if (typeof routeId !== "string" || routeId.length === 0 || typeof title !== "string" || !pageComponent)
            return false;

        const pages = registeredPages.slice();
        const existingIndex = pages.findIndex(page => page.routeId === routeId);
        const existingPage = existingIndex < 0 ? null : pages[existingIndex];
        const page = {
            routeId: routeId,
            title: title,
            iconName: iconName || existingPage?.iconName || "history",
            preserveSourceColors: typeof preserveSourceColors === "boolean" ? preserveSourceColors : existingPage?.preserveSourceColors ?? false,
            pageComponent: pageComponent
        };
        if (existingIndex < 0)
            pages.push(page);
        else
            pages[existingIndex] = page;
        registeredPages = pages;
        return true;
    }

    function pageForRoute(routeId) {
        return registeredPages.find(page => page.routeId === routeId) || null;
    }

    function openPage(routeId) {
        const requestedPage = pageForRoute(routeId);
        const initialPage = requestedPage || pageForRoute("general") || registeredPages[0] || null;
        loadPreferences();
        activeRouteId = initialPage ? initialPage.routeId : "";
        settingsDialog.open();
        return Boolean(requestedPage);
    }

    function loadPreferences() {
        candidateLanguage = settingsService ? settingsService.language : "";
        candidateColormaps = settingsService ? settingsService.resultColormaps : ({});
        candidateInvertRotationX = settingsService?.invertRotationX ?? false;
        candidateInvertRotationY = settingsService?.invertRotationY ?? false;
        candidateMeshThreads = settingsService?.meshThreads ?? 0;
        candidateMeshVolumeThreads = settingsService?.meshVolumeThreads ?? 0;
        candidateOcctPreviewThreads = settingsService?.occtPreviewThreads ?? 0;
        candidateTetQualityThreads = settingsService?.tetQualityThreads ?? 0;
        languageError = "";
        preferencesError = "";
    }

    function acceptPendingChanges() {
        if (settingsService) {
            const colorsChanged = Object.keys(candidateColormaps).some(field => candidateColormaps[field] !== settingsService.resultColormaps[field]);
            const rotationChanged = candidateInvertRotationX !== settingsService.invertRotationX || candidateInvertRotationY !== settingsService.invertRotationY;
            const meshThreadsChanged = candidateMeshThreads !== settingsService.meshThreads;
            const meshVolumeThreadsChanged = candidateMeshVolumeThreads !== settingsService.meshVolumeThreads;
            const occtPreviewThreadsChanged = candidateOcctPreviewThreads !== settingsService.occtPreviewThreads;
            const tetQualityThreadsChanged = candidateTetQualityThreads !== settingsService.tetQualityThreads;
            const languageChanged = candidateLanguage !== settingsService.language;
            const generalChanged = colorsChanged || rotationChanged || meshThreadsChanged || meshVolumeThreadsChanged || occtPreviewThreadsChanged || tetQualityThreadsChanged;
            if ((generalChanged || languageChanged) && !settingsService.applyPreferences(candidateLanguage, candidateColormaps, candidateInvertRotationX, candidateInvertRotationY, candidateMeshThreads, candidateOcctPreviewThreads, candidateTetQualityThreads, candidateMeshVolumeThreads)) {
                if (generalChanged) {
                    preferencesError = qsTranslate("SettingsDialog", "Could not save your preferences.");
                    activeRouteId = "general";
                } else {
                    languageError = qsTranslate("SettingsLanguagePage", "The selected language could not be applied. Your current language is unchanged.");
                    candidateLanguage = settingsService.language;
                    activeRouteId = "language";
                }
                return;
            }
        }
        settingsDialog.completeAccept();
    }

    Component {
        id: generalPageComponent

        GeneralSettingsPage {
            settingsService: router.settingsService
            selectedColormaps: router.candidateColormaps
            invertRotationX: router.candidateInvertRotationX
            invertRotationY: router.candidateInvertRotationY
            meshThreads: router.candidateMeshThreads
            meshThreadLimit: router.settingsService?.meshThreadLimit ?? 1
            automaticMeshThreads: router.settingsService?.automaticMeshThreads ?? 1
            meshVolumeThreads: router.candidateMeshVolumeThreads
            meshVolumeThreadLimit: router.settingsService?.meshVolumeThreadLimit ?? 1
            automaticMeshVolumeThreads: router.settingsService?.automaticMeshVolumeThreads ?? 1
            occtPreviewThreads: router.candidateOcctPreviewThreads
            occtPreviewThreadLimit: router.settingsService?.occtPreviewThreadLimit ?? 1
            automaticOcctPreviewThreads: router.settingsService?.automaticOcctPreviewThreads ?? 1
            tetQualityThreads: router.candidateTetQualityThreads
            tetQualityThreadLimit: router.settingsService?.tetQualityThreadLimit ?? 1
            automaticTetQualityThreads: router.settingsService?.automaticTetQualityThreads ?? 1
            errorText: router.preferencesError
            onColormapSelected: (field, colormap) => {
                const draft = Object.assign({}, router.candidateColormaps);
                draft[field] = colormap;
                router.candidateColormaps = draft;
                router.preferencesError = "";
            }
            onRotationXSelected: inverted => {
                router.candidateInvertRotationX = inverted;
                router.preferencesError = "";
            }
            onRotationYSelected: inverted => {
                router.candidateInvertRotationY = inverted;
                router.preferencesError = "";
            }
            onMeshThreadsSelected: threads => {
                router.candidateMeshThreads = threads;
                router.preferencesError = "";
            }
            onMeshVolumeThreadsSelected: threads => {
                router.candidateMeshVolumeThreads = threads;
                router.preferencesError = "";
            }
            onOcctPreviewThreadsSelected: threads => {
                router.candidateOcctPreviewThreads = threads;
                router.preferencesError = "";
            }
            onTetQualityThreadsSelected: threads => {
                router.candidateTetQualityThreads = threads;
                router.preferencesError = "";
            }
        }
    }

    Component {
        id: languagePageComponent

        LanguageSettingsPage {
            availableLanguages: router.settingsService ? router.settingsService.availableLanguages : []
            selectedLanguage: router.candidateLanguage
            errorText: router.languageError
            onLanguageSelected: locale => {
                router.candidateLanguage = locale;
                router.languageError = "";
            }
        }
    }

    SettingsDialog {
        id: settingsDialog
        ownerWindow: router.ownerWindow
        pages: router.registeredPages
        activeRouteId: router.activeRouteId
        onRouteSelected: routeId => router.activeRouteId = routeId
        onAcceptRequested: router.acceptPendingChanges()
        onAccepted: router.accepted()
        onCancelled: {
            router.loadPreferences();
            router.cancelled();
        }
    }
}
