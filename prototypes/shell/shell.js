// HTML 参考件共用壳层；本地模板直接组合，无网络请求或构建步骤。
const shellTemplate = document.createElement("template");
shellTemplate.innerHTML = `
<svg class="icon-symbols" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" focusable="false">
  <defs>
    <symbol id="i-new" viewBox="0 0 15 15" fill="none"><path d="M3 1.5h6l3 3v9H3z" stroke="#4a4a4a" stroke-width="1.2"/><path d="M7.5 6v4M5.5 8h4" stroke="#2e7ce0" stroke-width="1.4"/></symbol>
    <symbol id="i-open" viewBox="0 0 15 15" fill="none"><path d="M1.5 3.5h4l1.5 2h6.5v7h-12z" fill="#f0d491" stroke="#8a6d2f" stroke-width="1.1"/><path d="M1.5 5.5h13" stroke="#8a6d2f" stroke-width="1.1"/></symbol>
    <symbol id="i-save" viewBox="0 0 15 15" fill="none"><path d="M2 2h9l2 2v9H2z" fill="#3d5a80" stroke="#2c3e50" stroke-width="1.1"/><path d="M4.5 2v4h5V2" stroke="#cfd8e3" stroke-width="1.1"/><rect x="4.5" y="8.5" width="6" height="4.5" fill="#cfd8e3"/></symbol>
    <symbol id="i-undo" viewBox="0 0 15 15" fill="none"><path d="M6 3L2.5 6.5 6 10" stroke="#4a4a4a" stroke-width="1.4" stroke-linecap="round"/><path d="M2.5 6.5h5a4 4 0 0 1 4 4v1" stroke="#4a4a4a" stroke-width="1.4" stroke-linecap="round"/></symbol>
    <symbol id="i-redo" viewBox="0 0 15 15" fill="none"><path d="M9 3l3.5 3.5L9 10" stroke="#4a4a4a" stroke-width="1.4" stroke-linecap="round"/><path d="M12.5 6.5h-5a4 4 0 0 0-4 4v1" stroke="#4a4a4a" stroke-width="1.4" stroke-linecap="round"/></symbol>
    <symbol id="i-print" viewBox="0 0 15 15" fill="none"><path d="M4 5V2h7v3M2 5h11v5h-2M4 8h7v5H4z" stroke="#4a4a4a" stroke-width="1.2"/></symbol>
    <symbol id="i-preview" viewBox="0 0 15 15" fill="none"><rect x="1.5" y="2.5" width="12" height="10" stroke="#4a4a4a" stroke-width="1.2"/><path d="M1.5 5.5h12M5.5 5.5v7" stroke="#4a4a4a" stroke-width="1.2"/></symbol>
    <symbol id="i-account" viewBox="0 0 17 17" fill="none"><circle cx="8.5" cy="5.6" r="2.9" stroke="currentColor" stroke-width="1.3"/><path d="M2.8 14.6c.8-3 3-4.5 5.7-4.5s4.9 1.5 5.7 4.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></symbol>
    <symbol id="i-cart" viewBox="0 0 18 18" fill="none"><path d="M2 3h2l1.6 8.4a1 1 0 0 0 1 .8h6.9a1 1 0 0 0 1-.8L15.8 6H4.6" stroke="currentColor" stroke-width="1.3"/><circle cx="7" cy="15" r="1" fill="currentColor"/><circle cx="13" cy="15" r="1" fill="currentColor"/></symbol>
    <symbol id="i-help" viewBox="0 0 17 17" fill="none"><circle cx="8.5" cy="8.5" r="7" stroke="currentColor" stroke-width="1.2"/><path d="M6.6 6.6a2 2 0 1 1 2.7 1.9c-.5.2-.8.6-.8 1.1v.3" stroke="currentColor" stroke-width="1.2"/><circle cx="8.5" cy="12.2" r=".9" fill="currentColor"/></symbol>
    <symbol id="i-minimize" viewBox="0 0 11 11" fill="none"><path d="M1 5.5h9" stroke="currentColor" stroke-width="1.1"/></symbol>
    <symbol id="i-maximize" viewBox="0 0 11 11" fill="none"><rect x="1.5" y="1.5" width="8" height="8" stroke="currentColor" stroke-width="1.1"/></symbol>
    <symbol id="i-close" viewBox="0 0 11 11" fill="none"><path d="M1.5 1.5l8 8M9.5 1.5l-8 8" stroke="currentColor" stroke-width="1.1"/></symbol>
    <symbol id="i-check" viewBox="0 0 15 15" fill="none"><path d="M2.5 8l3 3 7-7.5" stroke="currentColor" stroke-width="1.4"/></symbol>
    <symbol id="i-wizard" viewBox="0 0 15 15" fill="none"><path d="M8 1.5l1.4 3.6L13 6.5l-3.6 1.4L8 11.5 6.6 7.9 3 6.5l3.6-1.4z" stroke="currentColor" stroke-width="1.2"/></symbol>
    <symbol id="i-copy" viewBox="0 0 15 15" fill="none"><rect x="2" y="2" width="8" height="8" stroke="currentColor" stroke-width="1.2"/><rect x="5" y="5" width="8" height="8" stroke="currentColor" stroke-width="1.2"/></symbol>
    <symbol id="i-image" viewBox="0 0 15 15" fill="none"><rect x="1.5" y="2.5" width="12" height="10" stroke="currentColor" stroke-width="1.2"/><circle cx="5" cy="6" r="1.2" fill="currentColor"/><path d="M3 11l3.5-3.5 2.5 2 2-2 3 3.5" stroke="currentColor" stroke-width="1.2"/></symbol>
    <symbol id="i-export" viewBox="0 0 15 15" fill="none"><path d="M7.5 2v8M4.5 7l3 3 3-3" stroke="currentColor" stroke-width="1.3"/><path d="M2 12.5h11" stroke="currentColor" stroke-width="1.3"/></symbol>
    <symbol id="i-delete" viewBox="0 0 15 15" fill="none"><path d="M2.5 4h10M5.5 4V2.5h4V4M4 4l1 9h5l1-9" stroke="currentColor" stroke-width="1.2"/></symbol>
    <symbol id="i-history" viewBox="0 0 16 16" fill="none"><path d="M2.2 5.5A6 6 0 1 1 2 8" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/><path d="M1.5 2.8v3h3M8 4.5V8l2.4 1.5" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-left" viewBox="0 0 15 15" fill="none"><path d="m9.5 2.5-5 5 5 5" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-settings" viewBox="0 0 16 16" fill="none"><path d="M2 4h12M2 8h12M2 12h12" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><circle cx="6" cy="4" r="1.7" fill="#fff" stroke="currentColor" stroke-width="1.2"/><circle cx="10" cy="8" r="1.7" fill="#fff" stroke="currentColor" stroke-width="1.2"/><circle cx="5" cy="12" r="1.7" fill="#fff" stroke="currentColor" stroke-width="1.2"/></symbol>
    <symbol id="i-palette" viewBox="0 0 16 16" fill="none"><path d="M8 1.8a6.2 6.2 0 1 0 0 12.4h1.1a1.5 1.5 0 0 0 1.1-2.5c-.6-.7-.1-1.7.8-1.7h.8A2.2 2.2 0 0 0 14 7.8 6 6 0 0 0 8 1.8Z" stroke="currentColor" stroke-width="1.2"/><circle cx="4.7" cy="7" r=".8" fill="currentColor"/><circle cx="6.7" cy="4.5" r=".8" fill="currentColor"/><circle cx="10" cy="4.7" r=".8" fill="currentColor"/></symbol>
    <symbol id="i-layers" viewBox="0 0 16 16" fill="none"><path d="m1.5 4 6.5-3 6.5 3-6.5 3zM1.5 7l6.5 3 6.5-3M1.5 10l6.5 3 6.5-3" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></symbol>
    <symbol id="i-caret" viewBox="0 0 7 5" fill="none"><path d="M0.7 0.6h5.6L3.5 4.4z" fill="currentColor"/></symbol>
    <symbol id="i-globe" viewBox="0 0 17 17" fill="none"><circle cx="8.5" cy="8.5" r="6.4" stroke="currentColor" stroke-width="1.3"/><ellipse cx="8.5" cy="8.5" rx="2.9" ry="6.4" stroke="currentColor" stroke-width="1.3"/><path d="M2.4 8.5h12.2" stroke="currentColor" stroke-width="1.3"/></symbol>
    <symbol id="i-split" viewBox="0 0 10 12" fill="none"><path d="M1 1.5h8" stroke="currentColor" stroke-width="1.3"/><path d="M2.5 5.5L5 8.8 7.5 5.5z" fill="currentColor"/></symbol>
    <symbol id="i-search" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 14.5 6 5h3l1 9.5M14 14.5 15 5h3l2 9.5M10 10h4"/><rect x="3.5" y="13" width="7" height="7.5" rx="2.5"/><rect x="13.5" y="13" width="7" height="7.5" rx="2.5"/></symbol>
    <symbol id="i-right" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 6 6 6-6 6"/></symbol>
    <symbol id="i-ribbon-project" viewBox="0 0 42 42" fill="none"><path d="M10 8h15l7 7v19H10z" fill="#f2f2f2" stroke="#4a4a4a" stroke-width="1.3"/><path d="M25 8v8h7M21 19v11M15.5 24.5h11" stroke="#2e7ce0" stroke-width="1.6" stroke-linecap="round"/></symbol>
    <symbol id="i-ribbon-open-project" viewBox="0 0 42 42" fill="none"><path d="M5 13h12l3 4h17v16H5z" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.3"/><path d="M5 17h32" stroke="#4a6f9f" stroke-width="1.3"/><path d="M28 8v13m0 0-4-4m4 4 4-4" stroke="#2e7ce0" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-ribbon-new-features" viewBox="0 0 42 42" fill="none"><path d="M21 5a10 10 0 0 1 6 18c-1 .8-1.5 2-1.5 3.3h-9c0-1.3-.5-2.5-1.5-3.3A10 10 0 0 1 21 5z" fill="#f5c518" stroke="#8a6d2f" stroke-width="1.3"/><path d="M16 30h10M17.5 34h7M21 2v2M9 7l2 2M33 7l-2 2" stroke="#f5a623" stroke-width="1.4" stroke-linecap="round"/></symbol>
    <symbol id="i-ribbon-start-here" viewBox="0 0 42 42" fill="none"><rect x="7" y="9" width="28" height="24" rx="2" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.3"/><path d="M11 14h20M14 20h4M24 20h4M14 26h4M24 26h4" stroke="#2e7ce0" stroke-width="1.4" stroke-linecap="round"/><path d="m19 29 5-4-5-4z" fill="#c8322b"/></symbol>
    <symbol id="i-ribbon-tutorials" viewBox="0 0 42 42" fill="none"><path d="M8 8h11c3 0 4 1 4 4v22c0-3-1-4-4-4H8z" fill="#f2f2f2" stroke="#4a4a4a" stroke-width="1.3"/><path d="M34 8H23c-3 0-4 1-4 4v22c0-3 1-4 4-4h11z" fill="#dce9f7" stroke="#4a4a4a" stroke-width="1.3"/><path d="M12 14h6M26 14h5M26 19h5" stroke="#2e7ce0" stroke-width="1.2" stroke-linecap="round"/></symbol>
    <symbol id="i-ribbon-videos" viewBox="0 0 42 42" fill="none"><rect x="6" y="10" width="30" height="22" rx="2" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.3"/><path d="m18 15 10 6-10 6z" fill="#2e7ce0"/></symbol>
    <symbol id="i-ribbon-help" viewBox="0 0 42 42" fill="none"><circle cx="21" cy="21" r="13" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.3"/><path d="M17 17a4 4 0 1 1 5 3.8c-1 .4-1.5 1.1-1.5 2.2v1" stroke="#2e7ce0" stroke-width="1.6" stroke-linecap="round"/><circle cx="20.5" cy="28.5" r="1" fill="#2e7ce0"/></symbol>
    <symbol id="i-ribbon-import" viewBox="0 0 26 26" fill="none"><path d="M4 4h8l3 3h7v15H4z" fill="#f0d491" stroke="#8a6d2f" stroke-width="1.2"/><path d="M13 8v9m0 0-3-3m3 3 3-3" stroke="#2e7ce0" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-ribbon-add" viewBox="0 0 26 26" fill="none"><rect x="4" y="4" width="18" height="18" rx="2" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.2"/><path d="M13 8v10M8 13h10" stroke="#2e7ce0" stroke-width="1.7" stroke-linecap="round"/></symbol>
    <symbol id="i-ribbon-dual-domain" viewBox="0 0 26 26" fill="none"><path d="M4 7h8v12H4zM14 7h8v12h-8z" fill="#d9d9d9" stroke="#666" stroke-width="1.1"/><path d="M12 10h2M12 16h2" stroke="#2e7ce0" stroke-width="1.3"/></symbol>
    <symbol id="i-ribbon-geometry" viewBox="0 0 26 26" fill="none"><path d="m5 18 8-12 8 12H5z" stroke="#4a4a4a" stroke-width="1.2"/><circle cx="13" cy="6" r="2" fill="#e6a33a"/><circle cx="5" cy="18" r="2" fill="#5b8bb2"/><circle cx="21" cy="18" r="2" fill="#5b8bb2"/></symbol>
    <symbol id="i-ribbon-mesh" viewBox="0 0 26 26" fill="none"><path d="m4 6 9-3 9 3v14l-9 3-9-3z" stroke="#3f698b" stroke-width="1.1"/><path d="m4 6 9 4 9-4M13 10v13M8.5 4.5v14M17.5 4.5v14" stroke="#6f9fbe" stroke-width="1"/></symbol>
    <symbol id="i-ribbon-thermoplastics-injection-molding" viewBox="0 0 26 26" fill="none"><path d="M13 3 22 8v10l-9 5-9-5V8z" fill="#cbe6da" stroke="#2e4d3a" stroke-width="1.2"/><path d="m8 10 5 3 5-3M13 13v6" stroke="#2e4d3a" stroke-width="1.2"/></symbol>
    <symbol id="i-ribbon-analysis-sequence" viewBox="0 0 26 26" fill="none"><path d="M4 20V6M4 20h18" stroke="#4a4a4a" stroke-width="1.1"/><path d="m6 16 5-5 3 3 6-7" stroke="#2e7ce0" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-ribbon-select-material" viewBox="0 0 26 26" fill="none"><path d="M13 4c3.5 4.5 6 7.6 6 11a6 6 0 1 1-12 0c0-3.4 2.5-6.5 6-11z" fill="#f5c518" stroke="#8a6d2f" stroke-width="1.2"/><path d="M10 17c.7 1.2 1.6 1.8 3 2" stroke="#fff" stroke-width="1.1" stroke-linecap="round"/></symbol>
    <symbol id="i-ribbon-injection-locations" viewBox="0 0 26 26" fill="none"><path d="M13 22s6-6.2 6-11a6 6 0 1 0-12 0c0 4.8 6 11 6 11z" fill="#e8c4c4" stroke="#a33d3d" stroke-width="1.2"/><circle cx="13" cy="11" r="2" fill="#c8322b"/></symbol>
    <symbol id="i-ribbon-process-settings" viewBox="0 0 26 26" fill="none"><path d="M5 7h16M5 13h16M5 19h16" stroke="#4a4a4a" stroke-width="1.2"/><circle cx="10" cy="7" r="2" fill="#2e7ce0"/><circle cx="17" cy="13" r="2" fill="#2e7ce0"/><circle cx="13" cy="19" r="2" fill="#2e7ce0"/></symbol>
    <symbol id="i-ribbon-optimization" viewBox="0 0 26 26" fill="none"><path d="M5 21V5M5 21h16" stroke="#4a4a4a" stroke-width="1.1"/><path d="m7 17 4-4 3 2 6-7" stroke="#2e7ce0" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-ribbon-boundary-conditions" viewBox="0 0 26 26" fill="none"><rect x="4" y="4" width="18" height="18" stroke="#4a4a4a" stroke-width="1.1" stroke-dasharray="2 2"/><path d="M8 13h10m-3-3 3 3-3 3" stroke="#c8322b" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-ribbon-analyze" viewBox="0 0 26 26" fill="none"><circle cx="13" cy="13" r="8" stroke="#777" stroke-width="1.2"/><path d="m11 9 6 4-6 4z" fill="#777"/></symbol>
    <symbol id="i-ribbon-logs" viewBox="0 0 26 26" fill="none"><path d="M6 3h10l4 4v16H6z" fill="#f2f2f2" stroke="#666" stroke-width="1.1"/><path d="M16 3v5h4M9 13h8M9 17h8" stroke="#4a4a4a" stroke-width="1.1"/></symbol>
    <symbol id="i-ribbon-job-manager" viewBox="0 0 26 26" fill="none"><rect x="4" y="5" width="18" height="16" rx="2" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.1"/><path d="M8 10h10M8 14h10M8 18h6" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-ribbon-results" viewBox="0 0 26 26" fill="none"><path d="M5 21V5M5 21h16" stroke="#4a4a4a" stroke-width="1.1"/><path d="M8 17v-4M13 17V8M18 17v-7" stroke="#2e7ce0" stroke-width="2"/></symbol>
    <symbol id="i-ribbon-reports" viewBox="0 0 26 26" fill="none"><path d="M6 3h10l4 4v16H6z" fill="#f2f2f2" stroke="#666" stroke-width="1.1"/><path d="M16 3v5h4M9 13h8M9 17h6" stroke="#4a4a4a" stroke-width="1.1"/></symbol>
    <symbol id="i-ribbon-shared-views" viewBox="0 0 26 26" fill="none"><path d="m13 3 8 4.5v9L13 21l-8-4.5v-9z" fill="#dce9f7" stroke="#3e6996" stroke-width="1.2"/><path d="m5 7.5 8 4.5 8-4.5M13 12v9" stroke="#3e6996" stroke-width="1.1"/></symbol>
    <symbol id="i-tools-database-search" viewBox="0 0 26 26" fill="none"><ellipse cx="10" cy="6" rx="7" ry="3" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.2"/><path d="M3 6v11c0 1.7 3.1 3 7 3 1.3 0 2.5-.2 3.5-.5M17 6v3" stroke="#4a6f9f" stroke-width="1.2"/><path d="M3 11c0 1.7 3.1 3 7 3 1.1 0 2.1-.1 3-.3" stroke="#4a6f9f" stroke-width="1.2"/><circle cx="18" cy="17" r="4.5" fill="#fff" stroke="#2e7ce0" stroke-width="1.5"/><path d="m21.5 20.5 3 3" stroke="#2e7ce0" stroke-width="1.7" stroke-linecap="round"/></symbol>
    <symbol id="i-tools-database-new" viewBox="0 0 26 26" fill="none"><ellipse cx="11" cy="6" rx="7" ry="3" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.2"/><path d="M4 6v12c0 1.7 3.1 3 7 3 1.3 0 2.5-.2 3.5-.5M18 6v6M4 11c0 1.7 3.1 3 7 3 1.1 0 2.1-.1 3-.3" stroke="#4a6f9f" stroke-width="1.2"/><circle cx="19" cy="19" r="5" fill="#e8f3fd" stroke="#5d9fc7" stroke-width="1.2"/><path d="M19 16v6m-3-3h6" stroke="#2e7ce0" stroke-width="1.4"/></symbol>
    <symbol id="i-tools-database-edit" viewBox="0 0 26 26" fill="none"><ellipse cx="11" cy="6" rx="7" ry="3" fill="#dce9f7" stroke="#4a6f9f" stroke-width="1.2"/><path d="M4 6v12c0 1.7 3.1 3 7 3 1.3 0 2.5-.2 3.5-.5M18 6v6M4 11c0 1.7 3.1 3 7 3 1.1 0 2.1-.1 3-.3" stroke="#4a6f9f" stroke-width="1.2"/><path d="m16 20 5-5 2 2-5 5-3 1z" fill="#f5d97d" stroke="#8a6d2f" stroke-width="1.1"/></symbol>
    <symbol id="i-tools-record" viewBox="0 0 26 26" fill="none"><circle cx="13" cy="13" r="9" fill="#c8322b"/><circle cx="13" cy="13" r="5" fill="#fff"/></symbol>
    <symbol id="i-tools-stop" viewBox="0 0 26 26" fill="none"><rect x="5" y="5" width="16" height="16" rx="2" fill="#c8322b" stroke="#8e241f" stroke-width="1.2"/></symbol>
    <symbol id="i-tools-play" viewBox="0 0 26 26" fill="none"><path d="M7 4v18l15-9z" fill="#4a6f9f" stroke="#345675" stroke-width="1.2"/></symbol>
    <symbol id="i-tools-command-line" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="20" height="18" rx="1.5" fill="#f2f2f2" stroke="#4a4a4a" stroke-width="1.2"/><path d="m7 9 3 3-3 3m6 0h5" stroke="#2e7ce0" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-tools-specify-macro" viewBox="0 0 30 30" fill="none"><rect x="3" y="5" width="22" height="19" rx="1.5" fill="#e9eff5" stroke="#657480" stroke-width="1.2"/><path d="M7 10h14M7 14h14M7 18h8" stroke="#8ba0af" stroke-width="1.1"/><circle cx="23" cy="22" r="6" fill="#fff" stroke="#5d9b54" stroke-width="1.2"/><path d="M23 19v6m-3-3h6" stroke="#5d9b54" stroke-width="1.4"/></symbol>
    <symbol id="i-tools-options" viewBox="0 0 26 26" fill="none"><rect x="4" y="3" width="18" height="20" rx="1.5" fill="#e9eff5" stroke="#4a6f9f" stroke-width="1.2"/><path d="M8 8h10M8 12h10M8 16h6" stroke="#2e7ce0" stroke-width="1.2" stroke-linecap="round"/><circle cx="18" cy="18" r="3" fill="#f5d97d" stroke="#8a6d2f" stroke-width="1"/></symbol>
    <symbol id="i-tools-key-manager" viewBox="0 0 26 26" fill="none"><path d="M14.5 5.5a6 6 0 1 0 0 8.5L22 21.5h2v-3h-2v-2h-2l-3.2-3.2" fill="#dce9f7" stroke="#657480" stroke-width="1.4" stroke-linejoin="round"/><circle cx="10" cy="10" r="1.7" fill="#657480"/></symbol>
    <symbol id="i-tools-rotary-performance" viewBox="0 0 26 26" fill="none"><path d="M21 10a9 9 0 1 0 1 5" stroke="#4a6f9f" stroke-width="2" stroke-linecap="round"/><path d="m18 5 4 5-6 1" fill="#2e7ce0"/><path d="M13 8v5l4 2" stroke="#c8322b" stroke-width="1.6" stroke-linecap="round"/><circle cx="13" cy="13" r="1.5" fill="#c8322b"/></symbol>
    <symbol id="i-view-solid" viewBox="0 0 26 26" fill="none"><path d="m13 3 9 5v10l-9 5-9-5V8z" fill="#dce9f7" stroke="#657480" stroke-width="1.3"/><path d="m4 8 9 5 9-5M13 13v10" stroke="#657480" stroke-width="1.2"/></symbol>
    <symbol id="i-view-model-display" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="20" height="17" rx="1" fill="#e8f3fd" stroke="#2e7ce0" stroke-width="1.4"/><path d="M3 8h20M7 6h1m2 0h1" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-view-perspective" viewBox="0 0 26 26" fill="none"><path d="m4 7 9-4 9 4-9 4zM4 7v12l9 4 9-4V7M13 11v12" fill="#e8f3fd" stroke="#4a6f9f" stroke-width="1.2"/></symbol>
    <symbol id="i-view-interface" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#f7f7f7" stroke="#657480" stroke-width="1.2"/><path d="M3 8h20M8 8v15" stroke="#657480" stroke-width="1.2"/><path d="M5 5.5h1m2 0h1" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-view-clean-screen" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="20" height="16" rx="1" fill="#f7f7f7" stroke="#657480" stroke-width="1.2"/><path d="M9 23h8m-4-3v3M3 8h20" stroke="#657480" stroke-width="1.2"/></symbol>
    <symbol id="i-view-switch" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="14" height="12" fill="#f7f7f7" stroke="#657480"/><rect x="9" y="10" width="14" height="12" fill="#e8f3fd" stroke="#2e7ce0"/><path d="M12 13h8m-3-3 3 3-3 3" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-view-tile" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" fill="#fafafa" stroke="#657480"/><path d="M3 13h20M13 3v20" stroke="#657480" stroke-width="1.2"/></symbol>
    <symbol id="i-view-new-window" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="17" height="18" fill="#f7f7f7" stroke="#657480"/><path d="M15 3h8v8m0-8-9 9" stroke="#2e7ce0" stroke-width="1.5"/></symbol>
    <symbol id="i-view-split" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="20" height="18" fill="#f7f7f7" stroke="#657480"/><path d="M13 4v18M8 8l3 3-3 3m10-6-3 3 3 3" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-view-close-window" viewBox="0 0 26 26" fill="none"><rect x="3" y="4" width="20" height="18" fill="#f7f7f7" stroke="#657480"/><path d="M3 8h20m-14 5 8 7m0-7-8 7" stroke="#c8322b" stroke-width="1.3"/></symbol>
    <symbol id="i-view-cascade" viewBox="0 0 26 26" fill="none"><path d="M4 4h15v14H4zM7 7h15v14H7z" fill="#f7f7f7" stroke="#657480"/><path d="M7 11h15" stroke="#657480"/></symbol>
    <symbol id="i-view-arrange" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="8" height="8" fill="#e8f3fd" stroke="#657480"/><rect x="15" y="3" width="8" height="8" fill="#f7f7f7" stroke="#657480"/><rect x="3" y="15" width="8" height="8" fill="#f7f7f7" stroke="#657480"/><rect x="15" y="15" width="8" height="8" fill="#e8f3fd" stroke="#657480"/></symbol>
    <symbol id="i-view-lock" viewBox="0 0 26 26" fill="none"><rect x="4" y="11" width="18" height="12" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M8 11V8a5 5 0 0 1 10 0v3" stroke="#657480" stroke-width="1.7"/><circle cx="13" cy="16" r="1.4" fill="#657480"/><path d="M13 17v3" stroke="#657480"/></symbol>
    <symbol id="i-view-lock-point" viewBox="0 0 26 26" fill="none"><path d="M13 3v20M3 13h20" stroke="#657480" stroke-width="1.2"/><circle cx="13" cy="13" r="5" fill="#e8f3fd" stroke="#2e7ce0" stroke-width="1.3"/><circle cx="13" cy="13" r="1.5" fill="#c8322b"/></symbol>
    <symbol id="i-view-lock-animation" viewBox="0 0 26 26" fill="none"><path d="M3 7h4v12H3zM11 7h4v12h-4zM19 7h4v12h-4z" fill="#e8f3fd" stroke="#657480"/><path d="M5 4v3m8-3v3m8-3v3" stroke="#2e7ce0" stroke-width="1.3"/></symbol>
    <symbol id="i-view-navigation" viewBox="0 0 26 26" fill="none"><circle cx="13" cy="13" r="10" fill="#e8f3fd" stroke="#657480"/><path d="m17 7-2 8-7 4 3-8z" fill="#2e7ce0" stroke="#4a6f9f" stroke-width="1.1"/></symbol>
    <symbol id="i-view-select" viewBox="0 0 26 26" fill="none"><path d="m6 3 13 11-6 1-3 7z" fill="#e8f3fd" stroke="#2e7ce0" stroke-width="1.4" stroke-linejoin="round"/></symbol>
    <symbol id="i-view-orbit" viewBox="0 0 26 26" fill="none"><ellipse cx="13" cy="13" rx="10" ry="5" transform="rotate(-30 13 13)" stroke="#657480" stroke-width="1.2"/><circle cx="20" cy="8" r="2.2" fill="#2e7ce0"/><path d="m17 5 3 3-4 1" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-view-previous" viewBox="0 0 26 26" fill="none"><path d="M6 5v16M21 6 9 13l12 7z" fill="#e8f3fd" stroke="#2e7ce0" stroke-width="1.3" stroke-linejoin="round"/></symbol>
    <symbol id="i-view-pan" viewBox="0 0 26 26" fill="none"><path d="M13 3v20M3 13h20M13 3l-3 3m3-3 3 3M23 13l-3-3m3 3-3 3M13 23l-3-3m3 3 3-3M3 13l3-3m-3 3 3 3" stroke="#2e7ce0" stroke-width="1.3" stroke-linecap="round"/></symbol>
    <symbol id="i-view-center" viewBox="0 0 26 26" fill="none"><circle cx="13" cy="13" r="8" stroke="#657480" stroke-width="1.2"/><circle cx="13" cy="13" r="3" fill="#e8f3fd" stroke="#2e7ce0" stroke-width="1.3"/><path d="M13 2v4m0 14v4M2 13h4m14 0h4" stroke="#657480" stroke-width="1.2"/></symbol>
    <symbol id="i-view-front" viewBox="0 0 26 26" fill="none"><path d="m13 3 9 5v10l-9 5-9-5V8z" fill="#e8f3fd" stroke="#657480" stroke-width="1.2"/><path d="M13 3v20m-9-15 9 5 9-5" stroke="#657480" stroke-width="1.1"/><path d="M10 13h6" stroke="#2e7ce0" stroke-width="1.5"/></symbol>
    <symbol id="i-view-zoom" viewBox="0 0 26 26" fill="none"><circle cx="11" cy="11" r="7" stroke="#657480" stroke-width="1.5"/><path d="m16 16 6 6M11 7v8M7 11h8" stroke="#2e7ce0" stroke-width="1.5"/></symbol>
    <symbol id="i-view-measure" viewBox="0 0 26 26" fill="none"><path d="M3 8h20v10H3z" fill="#e8f3fd" stroke="#657480" stroke-width="1.2"/><path d="M7 8v5m4-5v3m4-3v5m4-5v3" stroke="#2e7ce0" stroke-width="1.2"/></symbol>
    <symbol id="i-view-cube" viewBox="0 0 26 26" fill="none"><path d="m13 3 9 5v10l-9 5-9-5V8z" fill="#e8f3fd" stroke="#657480" stroke-width="1.2"/><path d="m4 8 9 5 9-5m-9 5v10" stroke="#657480" stroke-width="1.1"/><path d="M9 5.2 18 10" stroke="#2e7ce0" stroke-width="1.3"/></symbol>
    <symbol id="i-view-edit" viewBox="0 0 26 26" fill="none"><path d="M4 18 17 5l4 4L8 22l-5 1z" fill="#f5d97d" stroke="#657480" stroke-width="1.2"/><path d="m15 7 4 4M3 23h20" stroke="#657480" stroke-width="1.2"/></symbol>
    <symbol id="i-view-move" viewBox="0 0 26 26" fill="none"><path d="M13 3v20M3 13h20m-10-10-3 3m3-3 3 3m7 7-3-3m3 3-3 3m-7 7 3-3m-3 3-3-3m-7-7 3 3m-3-3 3-3" stroke="#2e7ce0" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-view-save" viewBox="0 0 26 26" fill="none"><path d="M4 3h16l3 3v17H4z" fill="#dce9f7" stroke="#657480" stroke-width="1.2"/><path d="M8 3v7h10V3M8 16h11v7H8z" fill="#fff" stroke="#657480" stroke-width="1.1"/></symbol>
    <symbol id="i-view-delete" viewBox="0 0 26 26" fill="none"><path d="M4 7h18M9 7V4h8v3m-11 0 1 16h12l1-16" stroke="#657480" stroke-width="1.4"/><path d="M10 11v8m6-8v8" stroke="#c8322b" stroke-width="1.3"/></symbol>
    <symbol id="i-project-file" viewBox="0 0 16 16" fill="none"><path d="M4 1h7l3 3v11H4z" fill="#fff" stroke="#7b858a"/><path d="M11 1v3h3M6 6h6M9 8h3M9 10h3" stroke="#a9b5bc"/><path d="M1 6h4l3 3v4H4l-3-3z" fill="#b9d89b" stroke="#65854c"/><path d="M1 6l3 3h4M4 9v4" stroke="#7d9c61"/></symbol>
    <symbol id="i-project-folder" viewBox="0 0 16 16" fill="none"><path d="M1.5 4h5l1.5 1.7h6.5v8.8h-13z" fill="#e2c47b" stroke="#8a6d2f"/><path d="M1.5 5.7h13" stroke="#8a6d2f"/></symbol>
    <symbol id="i-plan-tasks" viewBox="0 0 16 16" fill="none"><path d="M3 1.5h7l3 3v11H3z" fill="#fff" stroke="#7b858a"/><path d="M10 1.5v3h3M5 7h6M5 9.5h6M5 12h4" stroke="#6d8ba8"/></symbol>
    <symbol id="i-stl-file" viewBox="0 0 16 16" fill="none"><path d="M3 1.5h7l3 3v11H3z" fill="#e8f0f7" stroke="#4a6f9f"/><path d="M10 1.5v3h3M5 11l2-3 2 2 1.5-2 1.5 3z" stroke="#2e7ce0" stroke-width="1.1" stroke-linejoin="round"/></symbol>
    <symbol id="i-status-ok" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6.3" fill="#fff" stroke="#5d9b54"/><path d="m4.8 8 2 2 4.4-4.5" stroke="#5d9b54" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-task-mesh" viewBox="0 0 16 16" fill="none"><path d="m8 1.5 5 3v7l-5 3-5-3v-7z" stroke="#5c8e66"/><path d="m3 4.5 5 3 5-3M8 7.5v7" stroke="#5c8e66"/></symbol>
    <symbol id="i-task-analysis-sequence" viewBox="0 0 26 26" fill="none"><path d="M4 20V6M4 20h18" stroke="#4a4a4a" stroke-width="1.1"/><path d="m6 16 5-5 3 3 6-7" stroke="#2e7ce0" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-task-material" viewBox="0 0 16 16" fill="none"><circle cx="5" cy="5" r="2.6" fill="#f0d491" stroke="#8a6d2f"/><circle cx="10.5" cy="5" r="2.6" fill="#dce9f7" stroke="#4a6f9f"/><path d="M2.5 13c.6-2 1.4-3 2.5-3s1.9 1 2.5 3M8 13c.6-2 1.4-3 2.5-3s1.9 1 2.5 3" stroke="#5a5a5a"/></symbol>
    <symbol id="i-task-injection" viewBox="0 0 16 16" fill="none"><path d="M8 1.5 13 6.5 8 14.5 3 6.5z" fill="#dce9f7" stroke="#4a6f9f"/><circle cx="8" cy="6.5" r="1.4" fill="#c8322b"/></symbol>
    <symbol id="i-task-settings" viewBox="0 0 16 16" fill="none"><path d="M2 4h12M2 8h12M2 12h12" stroke="#4a4a4a"/><circle cx="5" cy="4" r="1.5" fill="#2e7ce0"/><circle cx="11" cy="8" r="1.5" fill="#2e7ce0"/><circle cx="7" cy="12" r="1.5" fill="#2e7ce0"/></symbol>
    <symbol id="i-task-optimization" viewBox="0 0 16 16" fill="none"><path d="M3 13V3M3 13h10" stroke="#4a4a4a"/><path d="m5 10 2-2 2 1 3-4" stroke="#2e7ce0" stroke-width="1.3" stroke-linecap="round"/></symbol>
    <symbol id="i-task-analysis" viewBox="0 0 16 16" fill="none"><path d="M3 13V3M3 13h10" stroke="#5c8e66"/><path d="m5 10 2-3 2 2 3-5" stroke="#5c8e66" stroke-width="1.3" stroke-linecap="round"/></symbol>
    <symbol id="i-log" viewBox="0 0 16 16" fill="none"><path d="M3 1.5h7l3 3v11H3z" fill="#fff" stroke="#7b858a"/><path d="M10 1.5v3h3M5 8h6M5 10.5h5" stroke="#7b858a"/></symbol>
    <symbol id="i-results-new-plot" viewBox="0 0 26 26" fill="none"><defs><linearGradient id="legend-0" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#c8322b"/><stop offset=".45" stop-color="#f5c518"/><stop offset=".7" stop-color="#46a35e"/><stop offset="1" stop-color="#2e7ce0"/></linearGradient></defs><rect x="5" y="3" width="14" height="20" rx="1" fill="url(#legend-0)" stroke="#555"/><path d="M19 2v8M15 6h8" stroke="#2e7ce0" stroke-width="2"/></symbol>
    <symbol id="i-results-notes" viewBox="0 0 26 26" fill="none"><path d="M5 3h12l4 4v16H5z" fill="#f2f2f2" stroke="#666"/><path d="M17 3v5h4M8 12h10M8 16h10M8 20h6" stroke="#2e7ce0" stroke-width="1.3"/></symbol>
    <symbol id="i-results-xy-curve" viewBox="0 0 26 26" fill="none"><path d="M4 4v18h18" stroke="#555"/><path d="m6 18 4-7 4 4 6-10" stroke="#2e7ce0" stroke-width="1.7"/><circle cx="14" cy="15" r="2" fill="#c8322b"/></symbol>
    <symbol id="i-results-plot-properties" viewBox="0 0 26 26" fill="none"><defs><linearGradient id="legend-3" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#c8322b"/><stop offset=".45" stop-color="#f5c518"/><stop offset=".7" stop-color="#46a35e"/><stop offset="1" stop-color="#2e7ce0"/></linearGradient></defs><rect x="3" y="3" width="10" height="20" fill="url(#legend-3)" stroke="#555"/><path d="M15 7h8M15 13h8M15 19h8" stroke="#555"/><circle cx="18" cy="7" r="2" fill="#2e7ce0"/><circle cx="21" cy="13" r="2" fill="#46a35e"/><circle cx="17" cy="19" r="2" fill="#c8322b"/></symbol>
    <symbol id="i-results-save-defaults" viewBox="0 0 26 26" fill="none"><path d="M4 3h16l3 3v17H4z" fill="#dce9f7" stroke="#555"/><path d="M8 3v7h10V3M8 16h11v7H8z" fill="#fff" stroke="#555"/><path d="m13 13 2 2 4-4" stroke="#46a35e" stroke-width="1.7"/></symbol>
    <symbol id="i-results-examine" viewBox="0 0 26 26" fill="none"><defs><linearGradient id="legend-5" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#c8322b"/><stop offset=".45" stop-color="#f5c518"/><stop offset=".7" stop-color="#46a35e"/><stop offset="1" stop-color="#2e7ce0"/></linearGradient></defs><rect x="3" y="3" width="11" height="19" fill="url(#legend-5)" stroke="#555"/><circle cx="17" cy="16" r="5" fill="#e8f2ff" stroke="#555"/><path d="m21 20 3 4" stroke="#2e7ce0" stroke-width="2"/></symbol>
    <symbol id="i-results-min-max" viewBox="0 0 26 26" fill="none"><rect x="3" y="5" width="8" height="7" fill="#e8f2ff" stroke="#555"/><rect x="15" y="14" width="8" height="7" fill="#e8f2ff" stroke="#555"/><path d="m15 7 3-4 3 4M5 19l3 4 3-4" stroke="#2e7ce0" stroke-width="1.5"/></symbol>
    <symbol id="i-results-histogram" viewBox="0 0 26 26" fill="none"><path d="M4 3v20h19" stroke="#555"/><path d="M5 6h14v3H5zM5 12h9v3H5zM5 18h17v3H5z" fill="#dce9f7" stroke="#2e7ce0"/></symbol>
    <symbol id="i-results-scale" viewBox="0 0 26 26" fill="none"><path d="M3 17h20M5 17v6M9 17v4M13 17v6M17 17v4M21 17v6" stroke="#657480" stroke-width="1.2"/><path d="m5 10 5 4L21 3" stroke="#46a35e" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-warpage" viewBox="0 0 26 26" fill="none"><path d="m4 9 15-4 4 11-15 5z" fill="#dce9f7" stroke="#555"/><path d="M5 10q8-7 16 4M7 15q8-6 15 2" stroke="#2e7ce0" stroke-width="1.4"/></symbol>
    <symbol id="i-results-defect" viewBox="0 0 26 26" fill="none"><path d="m13 3 9 5v10l-9 5-9-5V8z" fill="#dce9f7" stroke="#555"/><path d="m4 8 9 5 9-5M13 13v10" stroke="#555"/><circle cx="17" cy="13" r="4" fill="#f9e4df" stroke="#c8322b"/><path d="M17 10v4m0 1v1" stroke="#c8322b"/></symbol>
    <symbol id="i-results-export" viewBox="0 0 26 26" fill="none"><path d="M4 3h12l4 4v16H4z" fill="#f2f2f2" stroke="#555"/><path d="M9 14h14m-4-4 4 4-4 4" stroke="#2e7ce0" stroke-width="2"/></symbol>
    <symbol id="i-results-mark" viewBox="0 0 26 26" fill="none"><rect x="4" y="4" width="17" height="18" fill="#dce9f7" stroke="#555"/><path d="m8 13 4 4 7-9" stroke="#46a35e" stroke-width="2"/></symbol>
    <symbol id="i-results-unmark" viewBox="0 0 26 26" fill="none"><rect x="4" y="4" width="17" height="18" fill="#dce9f7" stroke="#555"/><path d="m9 9 8 8m0-8-8 8" stroke="#c8322b" stroke-width="1.7"/></symbol>
    <symbol id="i-results-cutting-plane" viewBox="0 0 26 26" fill="none"><path d="m13 3 9 5v10l-9 5-9-5V8z" fill="#dce9f7" stroke="#555"/><path d="m2 16 15-8 7 3-15 8z" fill="#edf5fc" stroke="#2e7ce0"/></symbol>
    <symbol id="i-results-first" viewBox="0 0 26 26" fill="none"><path d="M8 5v16M20 5 10 13l10 8z" fill="#dce9f7" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-last" viewBox="0 0 26 26" fill="none"><path d="M18 5v16M6 5 16 13 6 21z" fill="#dce9f7" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-play" viewBox="0 0 26 26" fill="none"><path d="M8 5 20 13 8 21z" fill="#dce9f7" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-pause" viewBox="0 0 26 26" fill="none"><path d="M7 5h4v16H7zM15 5h4v16h-4z" fill="#dce9f7" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-stop" viewBox="0 0 26 26" fill="none"><path d="M6 6h14v14H6z" fill="#dce9f7" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-loop" viewBox="0 0 26 26" fill="none"><path d="M21 12a8 8 0 1 0-2 7M21 4v8h-8" fill="none" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-ping-pong" viewBox="0 0 26 26" fill="none"><path d="M3 9h20l-4-4m4 4-4 4M23 18H3l4-4m-4 4 4 4" fill="none" stroke="#2e7ce0" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-tile-horizontal" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M6 6h14v5H6zM6 15h14v5H6z" stroke="#657480" stroke-width="1.5"/></symbol>
    <symbol id="i-results-tile-vertical" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M6 6h5v14H6zM15 6h5v14h-5z" stroke="#657480" stroke-width="1.5"/></symbol>
    <symbol id="i-results-window-grid" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M3 10h20M3 16h20M10 3v20M16 3v20" stroke="#657480" stroke-width="1.5" stroke-dasharray="2 2"/></symbol>
    <symbol id="i-results-window-horizontal" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M3 13h20" stroke="#657480" stroke-width="1.5" stroke-dasharray="2 2"/></symbol>
    <symbol id="i-results-window-vertical" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M13 3v20" stroke="#657480" stroke-width="1.5" stroke-dasharray="2 2"/></symbol>
    <symbol id="i-results-window-sync" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="20" height="20" rx="1" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M7 12a6 6 0 0 1 11-4M18 4v5h-5M19 14a6 6 0 0 1-11 4M8 22v-5h5" stroke="#657480" stroke-width="1.5" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-lock-window" viewBox="0 0 26 26" fill="none"><rect x="2" y="3" width="18" height="17" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M2 7h18" stroke="#657480" stroke-width="1.5"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-results-lock-legend" viewBox="0 0 26 26" fill="none"><rect x="3" y="3" width="12" height="18" fill="url(#legend-0)" stroke="#657480" stroke-width="1.3"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-results-lock-mesh" viewBox="0 0 26 26" fill="none"><path d="m3 13 10-10 10 10-10 10zM6 10l10 10M10 6l10 10M6 16 16 6M10 20 20 10" fill="#edf3f7" stroke="#657480" stroke-width="1.2"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-results-sync-lock-window" viewBox="0 0 26 26" fill="none"><path d="M1 1h17v15H1zM3 3h17v15H3z" fill="#fafafa" stroke="#657480"/><rect x="2" y="3" width="18" height="17" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M2 7h18" stroke="#657480" stroke-width="1.5"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-results-sync-lock-legend" viewBox="0 0 26 26" fill="none"><path d="M1 1h17v15H1zM3 3h17v15H3z" fill="#fafafa" stroke="#657480"/><rect x="3" y="3" width="12" height="18" fill="url(#legend-0)" stroke="#657480" stroke-width="1.3"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-results-sync-lock-mesh" viewBox="0 0 26 26" fill="none"><path d="M1 1h17v15H1zM3 3h17v15H3z" fill="#fafafa" stroke="#657480"/><path d="m3 13 10-10 10 10-10 10zM6 10l10 10M10 6l10 10M6 16 16 6M10 20 20 10" fill="#edf3f7" stroke="#657480" stroke-width="1.2"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></symbol>
    <symbol id="i-results-release-lock-window" viewBox="0 0 26 26" fill="none"><g opacity=".45"><rect x="2" y="3" width="18" height="17" fill="#fafafa" stroke="#657480" stroke-width="1.3"/><path d="M2 7h18" stroke="#657480" stroke-width="1.5"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></g></symbol>
    <symbol id="i-results-release-lock-legend" viewBox="0 0 26 26" fill="none"><g opacity=".45"><rect x="3" y="3" width="12" height="18" fill="url(#legend-0)" stroke="#657480" stroke-width="1.3"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></g></symbol>
    <symbol id="i-results-release-lock-mesh" viewBox="0 0 26 26" fill="none"><g opacity=".45"><path d="m3 13 10-10 10 10-10 10zM6 10l10 10M10 6l10 10M6 16 16 6M10 20 20 10" fill="#edf3f7" stroke="#657480" stroke-width="1.2"/><path d="M17 15v-2a3 3 0 0 1 6 0v2" stroke="#657480" stroke-width="1.4"/><rect x="15" y="15" width="10" height="9" rx="1.5" fill="#f5d97d" stroke="#657480"/><path d="M20 18v3" stroke="#526779" stroke-width="1.5" stroke-linecap="round"/></g></symbol>
    <symbol id="i-results-reset-scale" viewBox="0 0 26 26" fill="none"><path d="M3 17h20M5 17v6M9 17v4M13 17v6M17 17v4M21 17v6" stroke="#657480" stroke-width="1.2"/><path d="M20 10a7 7 0 0 0-12-5M8 1v5h5" stroke="#657480" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></symbol>
    <symbol id="i-results-scale-range" viewBox="0 0 120 24" fill="none"><path d="m7 3-5 6 5 6zM113 3l5 6-5 6z" fill="#657480"/><path d="M14 15v7 M24 15v4 M34 15v7 M44 15v4 M54 15v7 M64 15v4 M74 15v7 M84 15v4 M94 15v7 M104 15v4" stroke="#657480" stroke-width="1.4"/></symbol>
  </defs>
</svg>

<header class="top-chrome">
  <div class="brand" aria-label="panta">P</div>
  <div class="titlebar">
    <div class="titlebar-content">
      <div class="tool-group" role="group" aria-label="Quick actions">
        <button type="button" class="tool-button" aria-label="New document" title="New document"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-new"/></svg><svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
        <button type="button" class="tool-button" aria-label="Open document" title="Open document"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-open"/></svg></button>
        <button type="button" class="tool-button" aria-label="Save document" title="Save document"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-save"/></svg><svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
        <button type="button" class="tool-button" aria-label="Undo" title="Undo"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-undo"/></svg></button>
        <button type="button" class="tool-button" aria-label="Redo" title="Redo"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-redo"/></svg></button>
        <button type="button" class="tool-button" aria-label="Print" title="Print"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-print"/></svg></button>
        <button type="button" class="tool-button" aria-label="Preview animation" title="Preview animation"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-preview"/></svg><svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
        <button type="button" class="tool-button activate">Activate Animation (A)<svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
        <svg class="icon" aria-hidden="true" focusable="false"><use href="#i-split"/></svg>
      </div>
      <span class="caption"></span>
      <div class="tool-group" role="group" aria-label="Search and account">
        <label class="search-field">
          <svg class="icon" aria-hidden="true" focusable="false"><use href="#i-right"/></svg>
          <input type="search" aria-label="Search" placeholder="Enter a keyword or phrase">
        </label>
        <button type="button" class="tool-button" aria-label="Search" title="Search"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-search"/></svg></button>
        <button type="button" class="tool-button"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-account"/></svg>Sign in<svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
        <button type="button" class="tool-button" aria-label="Shopping cart" title="Shopping cart"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-cart"/></svg></button>
        <button type="button" class="tool-button" aria-label="Help" title="Help"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-help"/></svg><svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
      </div>
      <div class="window-controls" role="group" aria-label="Window controls">
        <button type="button" class="tool-button" aria-label="Minimize" title="Minimize"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-minimize"/></svg></button>
        <button type="button" class="tool-button" aria-label="Maximize" title="Maximize"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-maximize"/></svg></button>
        <button type="button" class="tool-button window-close" aria-label="Close window" title="Close window"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
      </div>
    </div>
  </div>
  <nav class="menubar" aria-label="Main menu">
    <template data-slot="menu"></template>
    <button type="button" class="language" aria-label="Language" title="Language"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-globe"/></svg><svg class="icon caret" aria-hidden="true" focusable="false"><use href="#i-caret"/></svg></button>
  </nav>
</header>

<template data-slot="ribbon"></template>

<main class="workspace">
  <aside class="left-column" aria-label="Project panels">
    <div class="task-workspace-dock" role="group" aria-label="Project and task dock">
      <section class="panel tasks-panel" aria-label="Tasks">
        <button type="button" class="pane-close" aria-label="Close tasks" title="Close tasks"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
        <div class="tabs tabs-closable">
          <div class="tab-strip" role="tablist" aria-label="Task panel">
            <button type="button" role="tab" data-panel-tab="tasks" aria-selected="true" tabindex="0">Tasks</button>
            <button type="button" role="tab" data-panel-tab="tools" aria-selected="false" tabindex="-1">Tools</button>
            <button type="button" role="tab" data-panel-tab="shared-views" aria-selected="false" tabindex="-1">Shared Views</button>
          </div>
        </div>
        <div class="panel-content task-panel-pages">
          <div class="task-panel-page" data-panel-page="tasks"><template data-slot="tasks"></template></div>
          <div class="task-panel-page" data-panel-page="tools">
            <template data-slot="tools"></template>
            <section class="task-panel-information" aria-label="Information">
              <h2>Information</h2>
              <p>Use the tools above to access each tool.</p>
              <p>Open a tool's help to learn how to use it.</p>
              <p>Hold Ctrl while clicking to select multiple entities.</p>
            </section>
          </div>
          <div class="task-panel-page" data-panel-page="shared-views">
            <section class="task-panel-information" aria-label="Information">
              <h2>Information</h2>
              <p>Access Shared Views from the Shared panel on the Home tab.</p>
            </section>
          </div>
        </div>
      </section>
      <section class="panel output-panel" aria-label="Output">
        <button type="button" class="pane-close" aria-label="Close output" title="Close output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
        <div class="output-toolbar" role="group" aria-label="Output actions">
          <button type="button" class="tool-button" aria-label="New output" title="New output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-new"/></svg></button>
          <button type="button" class="tool-button" aria-label="Open output" title="Open output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-open"/></svg></button>
          <button type="button" class="tool-button" aria-label="Save output" title="Save output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-save"/></svg></button>
          <button type="button" class="tool-button" aria-label="Check output" title="Check output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-check"/></svg></button>
          <button type="button" class="tool-button" aria-label="Output wizard" title="Output wizard"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-wizard"/></svg></button>
          <button type="button" class="tool-button" aria-label="Clear output" title="Clear output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
          <button type="button" class="tool-button" aria-label="Copy output" title="Copy output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-copy"/></svg></button>
          <button type="button" class="tool-button" aria-label="Image" title="Image"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-image"/></svg></button>
          <button type="button" class="tool-button" aria-label="Export output" title="Export output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-export"/></svg></button>
          <button type="button" class="tool-button" aria-label="Delete output" title="Delete output"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-delete"/></svg></button>
        </div>
        <div class="panel-content"><template data-slot="inspector"></template></div>
      </section>
    </div>
    <section class="panel layer-panel" aria-label="Model layers" hidden>
      <button type="button" class="pane-close" aria-label="Close model layers" title="Close model layers"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
      <div class="layer-toolbar" role="toolbar" aria-label="Layer tools">
        <button type="button" class="tool-button" aria-label="New layer"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-new"/></svg></button>
        <button type="button" class="tool-button" aria-label="Open layer"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-open"/></svg></button>
        <button type="button" class="tool-button" aria-label="Validate layer"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-check"/></svg></button>
        <button type="button" class="tool-button" aria-label="Edit layer"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-wizard"/></svg></button>
        <button type="button" class="tool-button" aria-label="Remove layer"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-delete"/></svg></button>
        <button type="button" class="tool-button" aria-label="Layer options"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-copy"/></svg></button>
        <button type="button" class="tool-button" aria-label="Move layer"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-export"/></svg></button>
        <button type="button" class="tool-button" aria-label="Close layer tools"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
      </div>
      <div class="layer-tabs" role="tablist" aria-label="Model tree views">
        <button type="button" role="tab" aria-selected="true" tabindex="0"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-layers"/></svg><span>Layers</span></button>
      </div>
      <div class="panel-content"><template data-slot="layers"></template></div>
    </section>
  </aside>
  <section class="panel viewport" aria-label="Viewport">
    <button type="button" class="pane-close" aria-label="Close viewport" title="Close viewport"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
    <div class="panel-content viewport-content" id="viewport-document-panel" role="tabpanel" aria-labelledby="viewport-tab-welcome">
      <div class="welcome-scene" data-document-view="welcome" aria-label="Welcome to panta">
        <div class="welcome-wordmark" aria-label="panta">panta</div>
        <p>Welcome to panta</p>
      </div>
      <template data-slot="viewport"></template>
    </div>
    <template data-slot="section"></template>
    <template data-slot="logs"></template>
    <div class="tabs tabs-bottom document-tabs">
      <div class="document-tab-list" role="tablist" aria-label="Viewport documents">
        <div class="document-tab-item is-active" role="presentation">
          <button type="button" class="document-tab-select" role="tab" id="viewport-tab-welcome" data-document-id="welcome" data-document-label="Welcome" aria-controls="viewport-document-panel" aria-selected="true" tabindex="0"><span class="welcome-tab-icon" aria-hidden="true">P</span><span class="document-tab-label">Welcome</span></button>
          <button type="button" class="document-tab-close" aria-label="Close Welcome" title="Close Welcome"><svg class="icon" aria-hidden="true" focusable="false"><use href="#i-close"/></svg></button>
        </div>
      </div>
    </div>
  </section>
</main>

<template data-slot="dialog"></template>
<footer class="statusbar">Ready</footer>
`;

const shell = shellTemplate.content.cloneNode(true);
shell.querySelector(".caption").textContent = document.title;
shell.querySelectorAll("[data-slot]").forEach((slot) => {
  const content = document.getElementById("page-" + slot.dataset.slot);
  if (content) {
    slot.replaceWith(content.content.cloneNode(true));
  } else {
    slot.remove();
  }
});
document.body.append(shell);

// 页签只切换工具栏，各份 DOM 保持存活，工程与视口交互状态不随之重建。
const ribbonTemplates = ["results", "tools", "view"];
if (ribbonTemplates.some(name => document.getElementById(`page-ribbon-${name}`))) {
  const homeRibbon = document.querySelector(".ribbon");
  homeRibbon.dataset.ribbonPage = "home";
  let previousRibbon = homeRibbon;
  ribbonTemplates.forEach(name => {
    const template = document.getElementById(`page-ribbon-${name}`);
    if (template) {
      const ribbon = template.content.cloneNode(true);
      previousRibbon.after(ribbon);
      previousRibbon = document.querySelector(`.ribbon[data-ribbon-page="${name}"]`);
    }
  });
  document.addEventListener("click", event => {
    const trigger = event.target.closest("[data-ribbon-tab]");
    if (!trigger) return;
    const tab = trigger.dataset.ribbonTab;
    document.querySelectorAll(".ribbon[data-ribbon-page]").forEach(ribbon => {
      ribbon.hidden = ribbon.dataset.ribbonPage !== tab;
    });
    document.querySelectorAll(".menubar [data-ribbon-tab]").forEach(button => {
      if (button.dataset.ribbonTab === tab) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    });
  });
}

const selectedPanelTab = document.body.dataset.panelTab || "tasks";
const selectPanelTab = (tabName, showMeshTool = false) => {
  document.querySelectorAll(".tasks-panel [data-panel-tab]").forEach((tab) => {
    const selected = tab.dataset.panelTab === tabName;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
  });
  document.querySelectorAll(".tasks-panel [data-panel-page]").forEach((page) => {
    page.hidden = page.dataset.panelPage !== tabName;
  });
  const meshToolPage = document.querySelector(".mesh-tool-page");
  if (meshToolPage) {
    meshToolPage.hidden = !showMeshTool;
    document.querySelector('[data-panel-page="tools"] .task-panel-information').hidden = showMeshTool;
  }
};
selectPanelTab(selectedPanelTab, document.body.classList.contains("mesh-tool-workspace"));
document.querySelectorAll(".tasks-panel [data-panel-tab]").forEach((tab) => {
  tab.addEventListener("click", () => {
    if (document.body.classList.contains("mesh-tool-workspace") && tab.dataset.panelTab === "tasks") {
      window.location.href = "../imported-project/imported-project.html";
      return;
    }
    selectPanelTab(tab.dataset.panelTab);
  });
});

if (document.body.classList.contains("project-workspace")) {
  document.querySelector(".tasks-panel")?.setAttribute("aria-label", "Tasks and tools");
  const partTasks = document.querySelector(".output-panel");
  partTasks?.setAttribute("aria-label", "Part tasks");
  partTasks?.querySelector(".pane-close")?.remove();
  const layerPanel = document.querySelector(".layer-panel");
  if (document.getElementById("page-layers")) layerPanel?.removeAttribute("hidden");
  layerPanel?.querySelector(".layer-tabs")?.toggleAttribute("hidden", !document.getElementById("page-layer-tab"));
}

const dialogFocus = new WeakMap();
const dialogFrameFocus = new WeakMap();
const openDialog = (dialog) => {
  dialogFocus.set(dialog, document.activeElement);
  document.querySelectorAll('[data-dialog-panel]:not([hidden])').forEach((parent) => { parent.inert = true; });
  dialog.inert = false;
  dialog.hidden = false;
  const initialFocus = [...dialog.querySelectorAll('input, select, button')]
    .find((control) => !control.disabled && control.getClientRects().length);
  initialFocus?.focus();
};
const closeDialog = (dialog) => {
  if (!dialog || dialog.hidden) return;
  dialog.hidden = true;
  const parent = [...document.querySelectorAll('[data-dialog-panel]:not([hidden])')].at(-1);
  if (parent) parent.inert = false;
  dialogFocus.get(dialog)?.focus();
  if (document.body.hasAttribute("data-dialog-frame-page") && window.parent !== window) {
    window.parent.postMessage({ type: "panta-dialog-frame-closed" }, "*");
  }
};

document.querySelectorAll("[data-dialog-frame-host]").forEach((host) => {
  const frame = host.querySelector("iframe");
  if (!frame) return;

  frame.addEventListener("load", () => {
    frame.dataset.dialogFrameLoaded = "true";
    if (host.dataset.dialogOpenPending !== "true" || host.hidden) return;
    frame.contentWindow?.postMessage({ type: "panta-dialog-frame-open" }, "*");
    delete host.dataset.dialogOpenPending;
  });

  // The frame may finish loading before the deferred shell script runs.
  try {
    if (frame.contentDocument?.readyState === "complete") {
      frame.dataset.dialogFrameLoaded = "true";
    }
  } catch {
    // Cross-origin frames will be notified from their load event instead.
  }
});

document.querySelectorAll("[data-dialog-frame]").forEach((trigger) => {
  trigger.addEventListener("click", () => {
    const id = trigger.dataset.dialogFrame;
    const host = document.querySelector(`[data-dialog-frame-host="${id}"]`);
    const frame = host?.querySelector("iframe");
    if (!host || !frame) return;
    dialogFrameFocus.set(host, document.activeElement);
    host.dataset.dialogOpenPending = "true";
    host.hidden = false;
    frame.focus();
    if (frame.dataset.dialogFrameLoaded === "true") {
      frame.contentWindow?.postMessage({ type: "panta-dialog-frame-open" }, "*");
      delete host.dataset.dialogOpenPending;
    }
  });
});

window.addEventListener("message", (event) => {
  if (event.data?.type !== "panta-dialog-frame-closed") return;
  const host = [...document.querySelectorAll("[data-dialog-frame-host]")]
    .find(candidate => candidate.querySelector("iframe")?.contentWindow === event.source);
  if (!host) return;
  host.hidden = true;
  dialogFrameFocus.get(host)?.focus();
  document.dispatchEvent(new CustomEvent("panta:dialog-frame-closed", {
    detail: { id: host.dataset.dialogFrameHost }
  }));
});

document.querySelectorAll("[data-dialog]").forEach((trigger) => {
  trigger.addEventListener("click", () => {
    const dialogId = trigger.dataset.dialog === 'process-settings' && document.querySelector('[data-analysis-sequence-current]')?.textContent === 'Gate Location' ? 'gate-location-settings' : trigger.dataset.dialog;
    const dialog = document.querySelector(`[data-dialog-panel="${dialogId}"]`);
    if (!dialog) return;
    if (trigger.dataset.dialog === "analysis-sequence") {
      const options = dialog.querySelector("[data-analysis-sequence-options]");
      options.value = document.querySelector("[data-analysis-sequence-current]").textContent;
      dialog.querySelector("[data-analysis-sequence-candidate]").textContent = options.value;
    }
    if (trigger.dataset.dialog === "material") resetMaterialDialog();
    if (dialogId === "process-settings") resetProcessDialog();
    if (dialogId === "gate-location-settings") resetGateLocationDialog();
    if (trigger.dataset.dialog === "holding-profile") resetProfileDialog();
    openDialog(dialog);
  });
});

document.querySelectorAll("[data-dialog-close]").forEach((trigger) => {
  trigger.addEventListener("click", () => closeDialog(trigger.closest("[data-dialog-panel]")));
});

if (document.body.classList.contains("settings-dialog-document")) {
  const dialog = document.querySelector('[data-dialog-panel="settings"]');
  const categories = [...document.querySelectorAll("[data-settings-route]")];
  const pages = [...document.querySelectorAll("[data-settings-page]")];
  const language = document.querySelector("[data-settings-language]");
  const error = document.querySelector("[data-settings-error]");
  const accept = document.querySelector("[data-settings-accept]");
  let committedLanguage = language?.value ?? "en";

  const selectRoute = (routeId) => {
    categories.forEach((candidate) => {
      const selected = candidate.dataset.settingsRoute === routeId;
      candidate.classList.toggle("is-current", selected);
      if (selected) candidate.setAttribute("aria-current", "page");
      else candidate.removeAttribute("aria-current");
    });
    pages.forEach((page) => { page.hidden = page.dataset.settingsPage !== routeId; });
  };

  categories.forEach((category) => category.addEventListener("click", () => {
    selectRoute(category.dataset.settingsRoute);
  }));

  language?.addEventListener("change", () => { if (error) error.hidden = true; });
  document.querySelectorAll("[data-dialog-close]").forEach((trigger) => {
    trigger.addEventListener("click", () => {
      if (trigger.closest('[data-dialog-panel="settings"]')) {
        if (language) language.value = committedLanguage;
        if (error) error.hidden = true;
      }
    });
  });
  accept?.addEventListener("click", () => {
    if (!dialog) return;
    if (language?.value !== committedLanguage && new URLSearchParams(window.location.search).has("preview-failure")) {
      selectRoute("language");
      if (error) error.hidden = false;
      if (language) language.value = committedLanguage;
      error?.focus();
      return;
    }
    committedLanguage = language?.value ?? committedLanguage;
    closeDialog(dialog);
  });

  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || event.data?.type !== "panta-dialog-frame-open") return;
    if (language) language.value = committedLanguage;
    if (error) error.hidden = true;
  });
}

document.querySelectorAll("[data-dismiss-on-backdrop]").forEach((backdrop) => {
  backdrop.addEventListener("pointerdown", (event) => {
    if (event.target === backdrop) closeDialog(backdrop);
  });
});

const initialDialog = document.querySelector('[data-dialog-panel]:not([hidden])');
if (initialDialog && document.body.hasAttribute("data-dialog-frame-page")) openDialog(initialDialog);

if (document.body.hasAttribute("data-dialog-frame-page") && window.parent !== window) {
  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || event.data?.type !== "panta-dialog-frame-open") return;
    const dialog = document.querySelector('[data-dialog-panel="settings"]');
    if (!dialog) return;
    if (dialog.hidden) {
      openDialog(dialog);
      return;
    }
    const initialFocus = [...dialog.querySelectorAll('input, select, button')]
      .find((control) => !control.disabled && control.getClientRects().length);
    initialFocus?.focus();
  });
}

document.querySelectorAll("[data-file-picker]").forEach((trigger) => {
  trigger.addEventListener("click", () => {
    const picker = document.querySelector(`[data-import-file-input="${trigger.dataset.filePicker}"]`);
    picker?.click();
  });
});

document.querySelectorAll("[data-import-file-input]").forEach((picker) => {
  picker.addEventListener("change", () => {
    const files = [...(picker.files || [])];
    if (!files.length) return;
    document.querySelectorAll("[data-import-count]").forEach((target) => {
      target.textContent = `${files.length} ${files.length === 1 ? "file" : "files"} selected`;
    });
    document.querySelectorAll("[data-import-files]").forEach((target) => {
      target.replaceChildren(...files.map((file) => {
        const item = document.createElement("li");
        item.textContent = file.name;
        return item;
      }));
    });
    const dialog = document.querySelector('[data-dialog-panel="import"]');
    if (dialog) {
      dialog.hidden = false;
      dialog.querySelector("select")?.focus();
    }
  });
});

const importMeshType = document.querySelector("[data-import-mesh-type]");
if (importMeshType) {
  const message = document.querySelector("#import-mesh-support");
  const confirm = document.querySelector("[data-import-confirm]");
  const updateImportMeshSupport = () => {
    const supported = importMeshType.value === "solid-3d";
    message.hidden = supported;
    message.textContent = supported ? "" : `${importMeshType.selectedOptions[0].text} is not supported for Fill. Select Solid 3D.`;
    confirm.disabled = !supported;
  };
  importMeshType.addEventListener("change", updateImportMeshSupport);
  updateImportMeshSupport();
  if (new URLSearchParams(location.search).has("import")) {
    openDialog(importMeshType.closest("[data-dialog-panel]"));
  }
}

document.querySelectorAll("[data-demo-navigate]").forEach((trigger) => {
  trigger.addEventListener("click", () => {
    window.location.href = trigger.dataset.demoNavigate;
  });
});

const documentTabList = document.querySelector(".document-tab-list");
const documentTabBar = document.querySelector(".document-tabs");
const viewportPanel = document.querySelector("#viewport-document-panel");
const welcomeScene = document.querySelector('[data-document-view="welcome"]');
const partScene = document.querySelector('[data-document-view="part"]');
const partNodes = [...document.querySelectorAll(".part-node")];
const statusBar = document.querySelector(".statusbar");
const inspectorHeading = document.querySelector("[data-inspector-heading]");
const inspectorList = document.querySelector("[data-inspector-list]");

const updateInspector = (part) => {
  if (!part) return;
  partNodes.forEach((item) => item.setAttribute("aria-selected", String(item === part)));
  if (inspectorHeading) inspectorHeading.textContent = `Plan tasks: ${part.dataset.studyName || part.dataset.sourceName || "STL"}`;
  const partLabel = document.querySelector(".inspector-part-name");
  if (partLabel && part) partLabel.textContent = `Part (${part.dataset.sourceName || "STL"})`;
  if (inspectorList) inspectorList.hidden = false;
  document.dispatchEvent(new Event("plan-selection-changed"));
};

const activateDocument = (documentId) => {
  const tabs = [...(documentTabList?.querySelectorAll(".document-tab-select") || [])];
  const activeTab = tabs.find((tab) => tab.dataset.documentId === documentId);
  if (!activeTab) return;
  tabs.forEach((tab) => {
    const active = tab === activeTab;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
    tab.closest(".document-tab-item")?.classList.toggle("is-active", active);
  });

  const isWelcome = documentId === "welcome";
  if (welcomeScene) welcomeScene.hidden = !isWelcome;
  if (partScene) partScene.hidden = isWelcome;
  if (viewportPanel) viewportPanel.setAttribute("aria-labelledby", activeTab.id);
  const part = partNodes.find((item) => item.dataset.importId === documentId) || null;
  if (part) updateInspector(part);
  else if (isWelcome) document.dispatchEvent(new Event("plan-selection-changed"));
  const caption = document.querySelector("[data-viewport-caption]");
  if (caption && part) {
    const type = new URLSearchParams(location.search).get("mesh");
    const label = type === "dual-domain" ? "Dual Domain" : type === "midplane" ? "Midplane" : "Solid 3D";
    caption.textContent = `${part.dataset.sourceName} · ${label} · Millimeters`;
  }
  if (statusBar) {
    statusBar.textContent = isWelcome
      ? "Welcome · select an STL in the project tree to open its viewport tab."
      : `Viewport · ${part?.dataset.sourceName || activeTab.dataset.documentLabel || "STL"}`;
  }
};

// Keep the initial Welcome tab, viewport scene, and accessibility state in sync.
activateDocument("welcome");

const createIcon = (symbolId) => {
  const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  icon.classList.add("icon");
  icon.setAttribute("aria-hidden", "true");
  icon.setAttribute("focusable", "false");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#${symbolId}`);
  icon.append(use);
  return icon;
};

const addDocumentTab = (part) => {
  const documentId = part.dataset.importId;
  const existing = [...documentTabList.querySelectorAll(".document-tab-select")]
    .find((tab) => tab.dataset.documentId === documentId);
  if (existing) {
    activateDocument(documentId);
    if (statusBar) statusBar.textContent = `Activated existing tab · ${part.dataset.sourceName}`;
    return;
  }

  const item = document.createElement("div");
  item.className = "document-tab-item";
  item.setAttribute("role", "presentation");

  const tab = document.createElement("button");
  tab.type = "button";
  tab.className = "document-tab-select";
  tab.setAttribute("role", "tab");
  tab.id = `viewport-tab-${documentId.replace(/[^a-zA-Z0-9_-]/g, "-")}`;
  tab.dataset.documentId = documentId;
  tab.dataset.documentLabel = part.dataset.sourceName || "STL";
  tab.setAttribute("aria-controls", "viewport-document-panel");
  tab.setAttribute("aria-selected", "false");
  tab.tabIndex = -1;
  const label = document.createElement("span");
  label.className = "document-tab-label";
  label.textContent = part.dataset.sourceName || "STL";
  tab.append(createIcon("i-stl-file"), label);
  const close = document.createElement("button");
  close.type = "button";
  close.className = "document-tab-close";
  close.setAttribute("aria-label", `Close ${part.dataset.sourceName || "STL"}`);
  close.title = close.getAttribute("aria-label");
  close.append(createIcon("i-close"));
  item.append(tab, close);
  if (documentTabBar) documentTabBar.hidden = false;
  documentTabList.append(item);
  activateDocument(documentId);
};

function closeDocumentTab(documentId) {
  const tabs = [...documentTabList.querySelectorAll(".document-tab-select")];
  const closingTab = tabs.find((tab) => tab.dataset.documentId === documentId);
  if (!closingTab) return;
  const closingIndex = tabs.indexOf(closingTab);
  const wasActive = closingTab.getAttribute("aria-selected") === "true";
  const label = closingTab.dataset.documentLabel || "STL";
  closingTab.closest(".document-tab-item")?.remove();
  if (!wasActive) {
    if (statusBar) statusBar.textContent = `Closed tab · ${label}`;
    return;
  }
  const remaining = [...documentTabList.querySelectorAll(".document-tab-select")];
  if (!remaining.length) {
    if (welcomeScene) welcomeScene.hidden = true;
    if (partScene) partScene.hidden = true;
    viewportPanel?.removeAttribute("aria-labelledby");
    if (documentTabBar) documentTabBar.hidden = true;
    if (statusBar) statusBar.textContent = "No viewport document open";
    return;
  }
  const fallback = remaining[Math.min(closingIndex, remaining.length - 1)];
  activateDocument(fallback.dataset.documentId);
  fallback.focus();
  if (statusBar) statusBar.textContent = `Closed ${label} · showing ${fallback.dataset.documentLabel || "Welcome"}`;
}

documentTabList?.addEventListener("click", (event) => {
  const tab = event.target.closest(".document-tab-select");
  if (tab) activateDocument(tab.dataset.documentId);
  const close = event.target.closest(".document-tab-close");
  if (close) {
    const documentId = close.closest(".document-tab-item")?.querySelector(".document-tab-select")?.dataset.documentId;
    if (documentId) closeDocumentTab(documentId);
  }
});

let tabDrag = null;
const tabReorderAnimations = new WeakMap();
const reducedMotionPreference = window.matchMedia("(prefers-reduced-motion: reduce)");
const tabLayoutLeft = (item) => {
  const transform = getComputedStyle(item).transform;
  const animatedX = transform === "none" ? 0 : new DOMMatrixReadOnly(transform).m41;
  return item.getBoundingClientRect().left - animatedX;
};
const animateTabX = (item, offsetX) => {
  if (reducedMotionPreference.matches || !offsetX) return;
  const animation = item.animate(
    [{ transform: `translateX(${offsetX}px)` }, { transform: "translateX(0)" }],
    { duration: 150, easing: "ease-out" },
  );
  tabReorderAnimations.set(item, animation);
  animation.onfinish = () => {
    if (tabReorderAnimations.get(item) === animation) tabReorderAnimations.delete(item);
  };
};
const finishTabDrag = (pointerId) => {
  if (!tabDrag || tabDrag.pointerId !== pointerId) return;
  const { tab, item, dragging, captureTarget } = tabDrag;
  tabDrag = null;
  const visualLeft = item.getBoundingClientRect().left;
  item.style.transform = "";
  item.classList.remove("is-dragging");
  if (dragging) animateTabX(item, visualLeft - item.getBoundingClientRect().left);
  if (captureTarget?.hasPointerCapture(pointerId)) captureTarget.releasePointerCapture(pointerId);
};

const reorderDocumentTab = (draggedItem, pointerX) => {
  const items = [...documentTabList.children];
  const target = items.find((item) =>
    item !== draggedItem && pointerX < tabLayoutLeft(item) + item.offsetWidth / 2,
  );
  if (target ? draggedItem.nextElementSibling === target : documentTabList.lastElementChild === draggedItem) return;

  // Preserve each sibling's current visual position so repeated pointer moves retarget smoothly.
  const siblings = items.filter((item) => item !== draggedItem);
  const previousPositions = new Map(siblings.map((item) => [item, item.getBoundingClientRect().left]));
  for (const item of siblings) {
    tabReorderAnimations.get(item)?.cancel();
    tabReorderAnimations.delete(item);
  }
  if (target) documentTabList.insertBefore(draggedItem, target);
  else documentTabList.append(draggedItem);

  if (reducedMotionPreference.matches) return;
  for (const item of siblings) {
    const deltaX = previousPositions.get(item) - item.getBoundingClientRect().left;
    animateTabX(item, deltaX);
  }
};

documentTabList?.addEventListener("pointerdown", (event) => {
  if (!event.isPrimary || event.button !== 0 || tabDrag) return;
  const tab = event.target.closest(".document-tab-select");
  const item = tab?.closest(".document-tab-item");
  if (!item) return;
  tabDrag = {
    tab,
    item,
    pointerId: event.pointerId,
    captureTarget: null,
    startX: event.clientX,
    startY: event.clientY,
    grabOffsetX: 0,
    dragOffsetX: 0,
    dragging: false,
  };
});

document.addEventListener("pointermove", (event) => {
  if (!tabDrag || tabDrag.pointerId !== event.pointerId) return;
  const deltaX = event.clientX - tabDrag.startX;
  const deltaY = event.clientY - tabDrag.startY;
  if (!tabDrag.dragging) {
    if (Math.max(Math.abs(deltaX), Math.abs(deltaY)) < 4) return;
    if (Math.abs(deltaX) <= Math.abs(deltaY)) {
      finishTabDrag(event.pointerId);
      return;
    }
    activateDocument(tabDrag.tab.dataset.documentId);
    tabDrag.tab.focus({ preventScroll: true });
    // Capture only after a drag starts, so ordinary tab clicks retain their target.
    tabDrag.captureTarget = documentTabList;
    documentTabList.setPointerCapture(event.pointerId);
    // Take over any in-flight reorder animation without jumping before following the pointer.
    const visualLeft = tabDrag.item.getBoundingClientRect().left;
    tabReorderAnimations.get(tabDrag.item)?.cancel();
    tabReorderAnimations.delete(tabDrag.item);
    tabDrag.dragOffsetX = visualLeft - tabDrag.item.getBoundingClientRect().left;
    tabDrag.grabOffsetX = event.clientX - visualLeft;
    tabDrag.item.style.transform = `translateX(${tabDrag.dragOffsetX}px)`;
    tabDrag.dragging = true;
    tabDrag.item.classList.add("is-dragging");
  }

  event.preventDefault();
  reorderDocumentTab(tabDrag.item, event.clientX);
  const renderedLeft = tabDrag.item.getBoundingClientRect().left;
  const layoutLeft = renderedLeft - tabDrag.dragOffsetX;
  const desiredLeft = event.clientX - tabDrag.grabOffsetX;
  tabDrag.dragOffsetX = desiredLeft - layoutLeft;
  tabDrag.item.style.transform = `translateX(${tabDrag.dragOffsetX}px)`;
});

document.addEventListener("pointerup", (event) => finishTabDrag(event.pointerId));
document.addEventListener("pointercancel", (event) => finishTabDrag(event.pointerId));
documentTabList?.addEventListener("lostpointercapture", (event) => finishTabDrag(event.pointerId));

partNodes.forEach((part) => {
  part.addEventListener("click", () => addDocumentTab(part));
});

documentTabList?.addEventListener("keydown", (event) => {
  const tabs = [...documentTabList.querySelectorAll(".document-tab-select")];
  const currentIndex = tabs.findIndex((tab) => tab === document.activeElement);
  if (currentIndex < 0) return;
  let nextIndex = currentIndex;
  if (event.key === "ArrowRight") nextIndex = (currentIndex + 1) % tabs.length;
  else if (event.key === "ArrowLeft") nextIndex = (currentIndex + tabs.length - 1) % tabs.length;
  else if (event.key === "Home") nextIndex = 0;
  else if (event.key === "End") nextIndex = tabs.length - 1;
  else return;
  event.preventDefault();
  const nextTab = tabs[nextIndex];
  activateDocument(nextTab.dataset.documentId);
  nextTab.focus();
});

// 仅演示页签选中状态；工程命令和视图内容由后续 QML 实现承接。
document.querySelectorAll('[role="tablist"]').forEach((bar) => {
  if (bar.classList.contains("document-tab-list")) return;
  const tabs = [...bar.querySelectorAll('[role="tab"]')];
  const selectTab = (index) => {
    bar.style.setProperty("--tab-index", index);
    tabs.forEach((tab, position) => {
      const selected = position === index;
      tab.setAttribute("aria-selected", String(selected));
      tab.tabIndex = selected ? 0 : -1;
    });
  };
  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => selectTab(index));
    tab.addEventListener("keydown", (event) => {
      let next = index;
      if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
      else if (event.key === "ArrowLeft") next = (index + tabs.length - 1) % tabs.length;
      else if (event.key === "Home") next = 0;
      else if (event.key === "End") next = tabs.length - 1;
      else return;
      event.preventDefault();
      selectTab(next);
      tabs[next].focus();
    });
  });
});

const analysisSequenceOptions = document.querySelector("[data-analysis-sequence-options]");
analysisSequenceOptions?.addEventListener("change", () => {
  document.querySelector("[data-analysis-sequence-candidate]").textContent = analysisSequenceOptions.value;
});
document.querySelector("[data-analysis-sequence-accept]")?.addEventListener("click", () => {
  document.querySelector("[data-analysis-sequence-current]").textContent = analysisSequenceOptions.value;
  closeDialog(document.querySelector('[data-dialog-panel="analysis-sequence"]'));
});
document.addEventListener("keydown", (event) => {
  const dialog = [...document.querySelectorAll('[data-dialog-panel]:not([hidden])')].at(-1);
  if (!dialog) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    closeDialog(dialog);
  }
  if (event.key === 'Tab') {
    const controls = [...dialog.querySelectorAll('button, input, select, [tabindex="0"]')].filter((control) => !control.disabled && control.getClientRects().length);
    const next = event.shiftKey ? controls.at(-1) : controls[0];
    if (document.activeElement === (event.shiftKey ? controls[0] : controls.at(-1))) {
      event.preventDefault();
      next?.focus();
    }
  }
  if (event.key === 'Enter' && !event.target.closest('button, form')) {
    const accept = dialog.querySelector('[data-material-accept], [data-analysis-sequence-accept]');
    if (accept) {
      event.preventDefault();
      accept.click();
    }
  }
});

const materialDialog = document.querySelector('[data-dialog-panel="material"]');
const materialDetails = materialDialog?.querySelector('[data-material-details]');
function updateMaterialMode() {
  const specific = materialDialog.querySelector('[data-material-mode]:checked').value === 'specific';
  materialDialog.querySelector('[data-material-common]').disabled = specific;
  materialDialog.querySelectorAll('[data-material-specific]').forEach((field) => { field.disabled = !specific; });
}
function resetMaterialDialog() {
  materialDialog.querySelector('[data-material-mode][value="common"]').checked = true;
  updateMaterialMode();
  materialDialog.querySelector('#material-properties').hidden = true;
  materialDetails.setAttribute('aria-expanded', 'false');
}
materialDialog?.querySelectorAll('[data-material-mode]').forEach((mode) => mode.addEventListener('change', updateMaterialMode));
materialDetails?.addEventListener('click', () => {
  const properties = materialDialog.querySelector('#material-properties');
  properties.hidden = !properties.hidden;
  materialDetails.setAttribute('aria-expanded', String(!properties.hidden));
});
materialDialog?.querySelector('[data-material-accept]')?.addEventListener('click', () => {
  document.querySelector('[data-material-current]').textContent = 'PP — 25% mineral filler';
  document.querySelector('[data-material-status]').dataset.completed = 'true';
  closeDialog(materialDialog);
});

// 两层编辑各持有草稿，确认子弹窗后才更新父级，确认父级后才更新演示状态。
const processDialog = document.querySelector('[data-dialog-panel="process-settings"]');
const processForm = processDialog?.querySelector('[data-process-form]');
const gateLocationDialog = document.querySelector('[data-dialog-panel="gate-location-settings"]');
const gateLocationForm = gateLocationDialog?.querySelector('[data-gate-location-form]');
let confirmedGateLocation = null;
const profileDialog = document.querySelector('[data-dialog-panel="holding-profile"]');
const profileForm = profileDialog?.querySelector('[data-profile-form]');
const profileRows = profileDialog?.querySelector('[data-profile-rows]');
let confirmedProcess = null;
let processProfile = [{ duration: 0, pressure: 100 }, { duration: 10, pressure: 100 }];
let confirmedProfile = structuredClone(processProfile);

function resetProcessDialog() {
  processForm.reset();
  if (confirmedProcess) {
    Object.entries(confirmedProcess).forEach(([name, value]) => {
      const field = processForm.elements.namedItem(name);
      if (field.type === 'checkbox') field.checked = value;
      else field.value = value;
    });
  }
  processProfile = structuredClone(confirmedProfile);
  updateProfileSummary();
}
function updateProfileSummary() {
  const duration = processProfile.reduce((total, point) => total + point.duration, 0);
  const pressures = processProfile.map((point) => point.pressure);
  const min = Math.min(...pressures);
  const max = Math.max(...pressures);
  processDialog.querySelector('[data-profile-summary]').textContent = `${min === max ? min : `${min}–${max}`}% filling pressure · ${duration} s`;
}
function appendProfileRow(point) {
  const row = document.createElement('tr');
  row.innerHTML = `<td></td><td><input type="number" min="0" step="any" data-profile-duration required></td><td><input type="number" min="0" max="200" step="any" data-profile-pressure required></td><td><button type="button" data-profile-remove aria-label="Remove step">×</button></td>`;
  row.querySelector('[data-profile-duration]').value = point.duration;
  row.querySelector('[data-profile-pressure]').value = point.pressure;
  row.querySelector('[data-profile-remove]').addEventListener('click', () => {
    row.remove();
    updateProfileRows();
  });
  profileRows.append(row);
  updateProfileRows();
}
function updateProfileRows() {
  validateProfileRows();
  [...profileRows.children].forEach((row, index) => {
    row.cells[0].textContent = index + 1;
    row.querySelector('[data-profile-duration]').setAttribute('aria-label', `Step ${index + 1} duration in seconds`);
    row.querySelector('[data-profile-pressure]').setAttribute('aria-label', `Step ${index + 1} filling pressure in percent`);
    row.querySelector('button').disabled = profileRows.children.length <= 3;
  });
  updateProfilePlot();
}
function validateProfileRows() {
  [...profileRows.children].forEach((row) => {
    const duration = row.querySelector('[data-profile-duration]');
    const pressure = row.querySelector('[data-profile-pressure]');
    const occupied = duration.value !== '' || pressure.value !== '';
    duration.required = occupied;
    pressure.required = occupied;
    duration.setCustomValidity('');
  });
  const occupied = [...profileRows.children].some((row) => row.querySelector('input').value !== '' || row.querySelector('[data-profile-pressure]').value !== '');
  if (!occupied) profileRows.querySelector('input').setCustomValidity('Enter at least one profile step.');
}
function readProfile() {
  return [...profileRows.children].filter((row) => row.querySelector('[data-profile-duration]').value !== '' || row.querySelector('[data-profile-pressure]').value !== '').map((row) => ({
    duration: row.querySelector('[data-profile-duration]').valueAsNumber,
    pressure: row.querySelector('[data-profile-pressure]').valueAsNumber,
  }));
}
function resetProfileDialog() {
  profileRows.replaceChildren();
  processProfile.forEach(appendProfileRow);
  if (profileRows.children.length < 3) {
    while (profileRows.children.length < 3) appendProfileRow({ duration: '', pressure: '' });
  }
  profileDialog.querySelector('#profile-plot').hidden = true;
  profileDialog.querySelector('[data-profile-plot]').setAttribute('aria-expanded', 'false');
}
function updateProfilePlot() {
  const points = readProfile();
  const line = profileDialog.querySelector('[data-profile-line]');
  if (!points.every((point) => Number.isFinite(point.duration) && point.duration >= 0 && Number.isFinite(point.pressure) && point.pressure >= 0 && point.pressure <= 200)) {
    line.removeAttribute('points');
    profileDialog.querySelector('[data-profile-end-time]').textContent = '';
    return;
  }
  const total = points.reduce((sum, point) => sum + point.duration, 0);
  let time = 0;
  line.setAttribute('points', points.map((point) => {
    time += point.duration;
    return `${40 + time / (total || 1) * 385},${120 - point.pressure / 200 * 110}`;
  }).join(' '));
  profileDialog.querySelector('[data-profile-end-time]').textContent = `${total} s`;
}
profileRows?.addEventListener('input', () => {
  validateProfileRows();
  updateProfilePlot();
});
profileDialog?.querySelector('[data-profile-add]').addEventListener('click', () => {
  appendProfileRow({ duration: '', pressure: '' });
  profileRows.lastElementChild.querySelector('input').focus();
});
profileDialog?.querySelector('[data-profile-plot]').addEventListener('click', (event) => {
  const plot = profileDialog.querySelector('#profile-plot');
  plot.hidden = !plot.hidden;
  event.currentTarget.setAttribute('aria-expanded', String(!plot.hidden));
  updateProfilePlot();
});
profileForm?.addEventListener('submit', (event) => {
  event.preventDefault();
  processProfile = readProfile();
  updateProfileSummary();
  closeDialog(profileDialog);
});
processForm?.addEventListener('submit', (event) => {
  event.preventDefault();
  confirmedProcess = Object.fromEntries([...processForm.elements].filter((field) => field.name).map((field) => [field.name, field.type === 'checkbox' ? field.checked : field.value]));
  confirmedProfile = structuredClone(processProfile);
  updateProcessAvailability();
  closeDialog(processDialog);
});
function resetGateLocationDialog() {
  gateLocationForm.reset();
  if (confirmedGateLocation) {
    Object.entries(confirmedGateLocation).forEach(([name, value]) => {
      gateLocationForm.elements.namedItem(name).value = value;
    });
  }
}
gateLocationForm?.addEventListener('submit', (event) => {
  event.preventDefault();
  confirmedGateLocation = Object.fromEntries([...gateLocationForm.elements].filter((field) => field.name).map((field) => [field.name, field.value]));
  updateProcessAvailability();
  closeDialog(gateLocationDialog);
});
function updateProcessAvailability() {
  const sequence = document.querySelector('[data-analysis-sequence-current]')?.textContent;
  const available = sequence === 'Fill' || sequence === 'Gate Location';
  const confirmed = sequence === 'Fill' ? confirmedProcess : sequence === 'Gate Location' ? confirmedGateLocation : null;
  document.querySelector('[data-process-current]').textContent = `Process Settings (${confirmed ? 'Custom' : 'Default'})`;
  document.querySelector('[data-process-status]').dataset.completed = String(Boolean(confirmed));
  document.querySelectorAll('[data-dialog="process-settings"]').forEach((button) => {
    button.disabled = !available;
    button.title = available ? '' : 'Process settings for this analysis sequence are not included in this preview.';
  });
}
document.querySelector('[data-analysis-sequence-accept]')?.addEventListener('click', updateProcessAvailability);
if (processDialog) updateProcessAvailability();

// HTML 演示记录与各方案隔离；Analyze 只演示输出结构，不调用求解器。
const analysisLogDock = document.querySelector("#analysis-log-dock");
if (analysisLogDock) {
  const planOutputs = new Map();
  const logTabs = analysisLogDock.querySelector(".analysis-log-tabs");
  const logContent = analysisLogDock.querySelector(".analysis-log-content");
  const logText = analysisLogDock.querySelector("[data-log-text]");
  const runSelect = analysisLogDock.querySelector("[data-log-run]");
  const resultTree = document.querySelector("[data-analysis-results]");
  const toggles = [...document.querySelectorAll("[data-logs-toggle]")];
  const analyzeActions = [...document.querySelectorAll("[data-preview-analyze]")];
  const analyzeHint = document.querySelector("[data-analyze-hint]");
  const gateTriggers = [...document.querySelectorAll("[data-gate-open]")];
  const gateEditor = document.querySelector("#gate-editor");
  const gateTitle = gateEditor.querySelector("#gate-editor-title");
  const gateHint = gateEditor.querySelector("[data-gate-hint]");
  const gateDiameter = gateEditor.querySelector("#gate-diameter");
  const gateConfirm = gateEditor.querySelector("[data-gate-confirm]");
  const gateSurface = document.querySelector("[data-gate-surface]");
  const gateMarkers = document.querySelector("[data-gate-markers]");
  const gateCandidateSection = document.querySelector("[data-gate-candidates]");
  const gateCandidateList = gateCandidateSection.querySelector("[data-gate-candidate-list]");
  const fillModel = document.querySelector("[data-fill-model]");
  const partView = fillModel.closest("[data-document-view]");
  const animation = document.querySelector(".results-animation");
  const timeline = animation.querySelector("input[type='range']");
  const timeDisplay = animation.querySelector(".results-time-display");
  const transport = new Map([...animation.querySelectorAll(".results-transport button")].map(button => [button.getAttribute("aria-label"), button]));
  const fixtureMode = new URLSearchParams(location.search);
  const fields = {
    "Fill fraction": ["0–100%", "#315da8, #20aa9a, #eeaa43"],
    "Pressure": ["0–12 MPa", "#263a74, #3d89c2, #ffe267"],
    "Temperature": ["40–220 °C", "#2557ab, #f5c35a, #d94142"],
  };
  let activeCategory = "Analysis Log";
  let returnFocus = null;
  let activeExecution = null;
  let playbackTimer = null;
  let gateDraft = null;
  let listedCandidates = null;

  const currentOutput = () => {
    if (partView.hidden) return null;
    const part = document.querySelector(".study-node[aria-selected='true']");
    const key = part?.dataset.importId;
    if (!key) return null;
    if (!planOutputs.has(key)) {
      planOutputs.set(key, { runs: [], selected: 0, mesh: key === "import-1" && fixtureMode.has("mesh-ready"), inlet: null });
    }
    return planOutputs.get(key);
  };
  const selectedRun = () => {
    const output = currentOutput();
    return output?.runs[output.selected] || null;
  };
  const setLogsVisible = (visible) => {
    analysisLogDock.hidden = !visible;
    toggles.forEach(button => button.setAttribute("aria-expanded", String(visible)));
  };
  const renderLogContent = () => {
    const run = selectedRun();
    if (run && activeCategory === "Analysis Log") {
      const timestamp = date => date.toLocaleString(undefined, {dateStyle: "short", timeStyle: "medium"});
      const elapsed = ((run.durationMs ?? (performance.now() - run.startedTick)) / 1000).toFixed(1);
      const heading = [run.state, `Started ${timestamp(run.startedAt)} · Elapsed ${elapsed} s`];
      if (run.finishedAt) heading.push(`Finished ${timestamp(run.finishedAt)}`);
      logText.textContent = heading.join("\n") + "\n\n" + run.logs[activeCategory];
    } else {
      logText.textContent = run ? run.logs[activeCategory] : "No analysis logs yet. Run Analyze to preview the output layout.";
    }
    [...logTabs.children].forEach((button, index) => {
      const active = button.dataset.logCategory === activeCategory;
      button.setAttribute("aria-selected", String(active));
      button.tabIndex = active ? 0 : -1;
      button.id = `analysis-log-tab-${index}`;
      if (active) logContent.setAttribute("aria-labelledby", button.id);
    });
  };
  const resultGroup = (title, symbol) => {
    const group = document.createElement("details");
    group.open = true;
    const summary = document.createElement("summary");
    summary.append(createIcon(symbol), document.createTextNode(title));
    group.append(summary);
    return group;
  };
  const renderResults = () => {
    const run = selectedRun();
    resultTree.replaceChildren();
    resultTree.hidden = !run?.results.length;
    if (!run?.results.length) return;
    const root = resultGroup("Results", "i-ribbon-results");
    const children = document.createElement("div");
    children.className = "result-children";
    const group = run.sequence === "Gate Location" ? children : resultGroup("Flow", "i-project-folder");
    const list = document.createElement("div");
    list.className = "result-children";
    run.results.forEach(name => {
      const label = document.createElement("label");
      label.className = "analysis-result-item";
      const check = document.createElement("input");
      check.type = "radio";
      check.name = "analysis-result";
      check.checked = run.selectedResult === name;
      check.addEventListener("change", () => {
        run.selectedResult = name;
        if (run.sequence === "Fill") document.querySelector("[data-ribbon-tab='results']").click();
        syncPlayback();
      });
      label.append(check, document.createTextNode(name));
      list.append(label);
    });
    if (run.candidates?.length) {
      const review = document.createElement("button");
      review.type = "button";
      review.className = "analysis-result-item";
      review.textContent = "Review gate candidates";
      review.addEventListener("click", () => openGateEditor(currentOutput(), review, run.candidates));
      list.append(review);
    }
    group.append(list);
    if (group !== children) children.append(group);
    root.append(children);
    resultTree.append(root);
  };
  const refreshOutput = () => {
    const output = currentOutput();
    const run = selectedRun();
    runSelect.replaceChildren();
    if (!output?.runs.length) runSelect.append(new Option("No runs", ""));
    else output.runs.forEach((item, index) => runSelect.append(new Option(`Run ${index + 1} · ${item.sequence}`, String(index))));
    runSelect.disabled = !run;
    runSelect.value = run ? String(output.selected) : "";
    const categories = run ? Object.keys(run.logs) : ["Mesh Log", "Analysis Log"];
    if (!categories.includes(activeCategory)) activeCategory = "Analysis Log";
    logTabs.replaceChildren();
    categories.forEach(category => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "analysis-log-tab";
      button.dataset.logCategory = category;
      button.setAttribute("role", "tab");
      button.setAttribute("aria-controls", "analysis-log-content");
      button.textContent = category;
      logTabs.append(button);
    });
    logContent.id = "analysis-log-content";
    document.querySelector("[data-logs-label]").textContent = output?.runs.length ? `Logs (${output.runs.length})` : "Logs";
    renderLogContent();
    renderResults();
    updateAnalyzeAvailability();
    syncPlayback();
  };
  toggles.forEach(button => button.addEventListener("click", () => {
    returnFocus = button;
    refreshOutput();
    setLogsVisible(analysisLogDock.hidden);
    if (!analysisLogDock.hidden) logTabs.querySelector("[aria-selected='true']")?.focus();
  }));
  analysisLogDock.querySelector("[data-logs-close]").addEventListener("click", () => {
    setLogsVisible(false);
    returnFocus?.focus();
  });
  runSelect.addEventListener("change", () => {
    const output = currentOutput();
    if (!output) return;
    output.selected = Number(runSelect.value);
    refreshOutput();
  });
  logTabs.addEventListener("click", event => {
    const button = event.target.closest("[data-log-category]");
    if (!button) return;
    activeCategory = button.dataset.logCategory;
    renderLogContent();
  });
  logTabs.addEventListener("keydown", event => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const buttons = [...logTabs.children];
    const index = buttons.indexOf(document.activeElement);
    const next = event.key === "Home" ? 0 : event.key === "End" ? buttons.length - 1 : (index + (event.key === "ArrowRight" ? 1 : -1) + buttons.length) % buttons.length;
    activeCategory = buttons[next].dataset.logCategory;
    renderLogContent();
    buttons[next].focus();
  });
  function updateAnalyzeAvailability() {
    const sequence = document.querySelector("[data-analysis-sequence-current]").textContent;
    const output = currentOutput();
    const solid = !["dual-domain", "midplane"].includes(fixtureMode.get("mesh"));
    const isRunning = output !== null && output === activeExecution?.output;
    const supported = sequence === "Fill" || sequence === "Gate Location";
    let reason = "";
    if (!output) reason = "Open a part to start an analysis.";
    else if (activeExecution && !isRunning) reason = "A fill analysis is running in another plan.";
    else if (!supported) reason = "This analysis sequence is not supported.";
    else if (!solid) reason = "This mesh type is not supported. Select Solid 3D.";
    else if (!output.mesh) reason = "A Solid 3D volume mesh must be assigned to this part.";
    else if (sequence === "Fill" && !output.inlet) reason = "Confirm the injection location to analyze.";

    if (!document.querySelector("[data-section-example]")?.matches("[aria-selected='true']")) {
      const meshLabel = solid ? "Solid 3D" : fixtureMode.get("mesh") === "midplane" ? "Midplane" : "Dual Domain";
      document.querySelector("[data-section-mesh-description]").textContent = `Mesh (${meshLabel})${output?.mesh ? " · Ready" : ""}`;
    }
    const canEditGate = Boolean(output) && solid && supported && !isRunning;
    if (gateDraft && (!canEditGate || gateDraft.output !== output)) {
      gateDraft = null;
    }
    gateTriggers.forEach(button => { button.disabled = !canEditGate; });
    document.querySelector("[data-gate-task-label]").textContent = output?.inlet
      ? `Injection Location (Ø ${output.inlet.diameter} mm)` : "Set Injection Locations...";
    renderGateEditor();
    renderGateCandidates(output, canEditGate);
    analyzeHint.hidden = !output || !reason || !solid || !supported;
    analyzeHint.textContent = reason;
    analyzeActions.forEach(button => {
      const label = isRunning ? "Stop analysis" : "Analyze";
      button.querySelector("[data-analysis-action]").textContent = label;
      button.setAttribute("aria-label", label);
      button.disabled = !isRunning && Boolean(reason || gateDraft);
      button.title = button.disabled ? reason : label;
    });
  }

  function syncPlayback() {
    const run = selectedRun();
    const field = run?.state === "Completed" && fields[run.selectedResult];
    const available = Boolean(field);
    fillModel.hidden = !available || gateDraft !== null;
    partView.classList.toggle("is-fill-result", !fillModel.hidden);
    fillModel.querySelector(".fill-playback-legend").hidden = !available;
    timeline.disabled = !available;
    ["First frame", "Last frame", "Play", "Pause", "Stop"].forEach(action => {
      transport.get(action).disabled = !available;
    });
    timeDisplay.textContent = available ? `${(run.frame * 0.1).toFixed(1)} s` : "";
    if (!available) {
      fillModel.style.setProperty("--fill-position", "0%");
      return;
    }
    timeline.min = "0";
    timeline.max = "12";
    timeline.value = run.frame;
    fillModel.style.setProperty("--fill-position", `${100 * run.frame / 12}%`);
    fillModel.style.setProperty("--fill-colors", field[1]);
    fillModel.querySelector("[data-fill-field]").textContent = run.selectedResult;
    fillModel.querySelector("[data-fill-field-range]").textContent = field[0];
  }

  const pausePlayback = () => {
    clearInterval(playbackTimer);
    playbackTimer = null;
  };
  const seek = frame => {
    const run = selectedRun();
    if (run?.state !== "Completed") return;
    run.frame = frame;
    syncPlayback();
  };
  timeline.addEventListener("input", () => { pausePlayback(); seek(Number(timeline.value)); });
  transport.get("First frame").addEventListener("click", () => { pausePlayback(); seek(0); });
  transport.get("Last frame").addEventListener("click", () => { pausePlayback(); seek(12); });
  transport.get("Pause").addEventListener("click", pausePlayback);
  transport.get("Stop").addEventListener("click", () => { pausePlayback(); seek(0); });
  transport.get("Play").addEventListener("click", () => {
    pausePlayback();
    const run = selectedRun();
    if (run?.state !== "Completed") return;
    if (run.frame === 12) seek(0);
    playbackTimer = setInterval(() => {
      if (run !== selectedRun() || run.frame >= 12) { pausePlayback(); return; }
      seek(run.frame + 1);
    }, 130);
  });
  function renderGateEditor() {
    const draft = gateDraft;
    const generated = draft?.mode === "generated";
    const diameter = gateDiameter.valueAsNumber;
    gateEditor.hidden = !draft;
    gateSurface.hidden = !draft || generated;
    gateMarkers.replaceChildren();
    gateTriggers.forEach(button => button.setAttribute("aria-expanded", String(Boolean(draft))));
    if (draft) {
      gateTitle.textContent = generated ? "Gate Location Results" : "Injection Locations";
      gateConfirm.disabled = !draft.point || !(diameter > 0);
      const ready = draft.output.mesh ? "Confirm to apply this gate." : "You can save this location now. Fill also requires a volume mesh.";
      gateHint.textContent = draft.message || (draft.point ? ready : generated
        ? "Select a candidate on the model." : "Click the cavity surface to place the gate.");
    }
    const saved = currentOutput()?.inlet;
    const points = draft ? draft.candidates.length ? draft.candidates : draft.point ? [draft.point] : [] : saved ? [saved.point] : [];
    points.forEach((point, index) => {
      const candidate = Boolean(draft?.candidates.length);
      const pin = document.createElement(candidate ? "button" : "span");
      pin.className = "gate-pin";
      pin.style.left = `${point[0] * 100}%`;
      pin.style.top = `${point[1] * 100}%`;
      if (candidate) {
        pin.type = "button";
        pin.setAttribute("aria-label", `Gate candidate ${index + 1}`);
        pin.setAttribute("aria-pressed", String(draft.point === point));
        pin.addEventListener("click", () => {
          selectGatePoint(point);
          gateMarkers.children[index].focus();
        });
      } else {
        pin.setAttribute("role", "img");
        pin.setAttribute("aria-label", draft ? "Draft gate" : "Confirmed gate");
      }
      gateMarkers.append(pin);
    });
  }

  function renderGateCandidates(output, canEditGate) {
    const candidates = gateDraft?.mode === "generated" ? gateDraft.candidates
      : output?.mesh ? output.runs.findLast(run => run.candidates.length)?.candidates : null;
    gateCandidateSection.hidden = !candidates;
    if (listedCandidates !== candidates) {
      listedCandidates = candidates;
      gateCandidateList.replaceChildren();
      candidates?.forEach((point, index) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "inspector-row";
        button.append(createIcon("i-check"), document.createTextNode(`Candidate ${index + 1}`));
        button.setAttribute("aria-controls", "gate-editor");
        button.addEventListener("click", () => {
          if (gateDraft) selectGatePoint(point);
          else openGateEditor(currentOutput(), button, candidates, point);
        });
        gateCandidateList.append(button);
      });
    }
    const selectedPoint = gateDraft ? gateDraft.point : output?.inlet?.mode === "generated" ? output.inlet.point : null;
    [...gateCandidateList.children].forEach((button, index) => {
      button.disabled = !canEditGate || gateDraft?.mode === "manual";
      button.setAttribute("aria-pressed", String(selectedPoint === candidates[index]));
    });
  }

  function selectGatePoint(point) {
    gateDraft.point = point;
    gateDraft.message = "";
    renderGateEditor();
    renderGateCandidates(gateDraft.output, true);
  }

  function openGateEditor(output, trigger, candidates = [], candidate = candidates[0]) {
    if (gateDraft) return;
    const mode = candidates.length ? "generated" : "manual";
    const point = candidate ?? (output.inlet?.mode === "manual" ? output.inlet.point : null);
    gateDraft = { output, trigger, point, mode, candidates, message: "" };
    gateDiameter.value = output.inlet?.diameter ?? 4;
    updateAnalyzeAvailability();
    syncPlayback();
    (candidate ? gateMarkers.children[candidates.indexOf(candidate)] : gateSurface).focus({ preventScroll: true });
  }
  gateTriggers.forEach(trigger => trigger.addEventListener("click", () => openGateEditor(currentOutput(), trigger)));
  gateSurface.addEventListener("click", event => {
    if (!gateDraft) return;
    const point = event.detail === 0 ? [0.22, 0.65] : [event.offsetX / gateSurface.clientWidth, event.offsetY / gateSurface.clientHeight];
    const [x, y] = point;
    const inHole = ((x - 0.50) / 0.19) ** 2 + ((y - 0.45) / 0.22) ** 2 < 1;
    if (inHole) {
      gateDraft.message = "Choose a point on the cavity surface.";
    } else {
      gateDraft.point = point;
      gateDraft.message = "";
    }
    renderGateEditor();
  });
  gateDiameter.addEventListener("input", () => {
    if (gateDraft) gateDraft.message = "";
    renderGateEditor();
  });
  const closeGateEditor = () => {
    const { trigger } = gateDraft;
    gateDraft = null;
    updateAnalyzeAvailability();
    syncPlayback();
    trigger.focus();
  };
  gateEditor.querySelector("[data-gate-cancel]").addEventListener("click", closeGateEditor);
  gateEditor.querySelector("[data-gate-close]").addEventListener("click", closeGateEditor);
  gateConfirm.addEventListener("click", () => {
    const { output, point, mode } = gateDraft;
    if (output.mesh && fixtureMode.has("coarse-gate") && gateDiameter.valueAsNumber < 2) {
      gateDraft.message = "The mesh is too coarse for this gate. Set a smaller global edge length in Mesh and regenerate the volume mesh, or use a larger gate if the design allows.";
      renderGateEditor();
      return;
    }
    output.inlet = { point, mode, diameter: gateDiameter.valueAsNumber };
    closeGateEditor();
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && gateDraft && !event.defaultPrevented) closeGateEditor();
  });
  const recordState = (run, state, details, percent) => {
    run.state = state;
    const sections = [percent === undefined ? details : `${details}\nFill progress · ${percent}% of the 100% target`];
    const recent = run.progress.slice(-5).filter(step => step !== details);
    if (recent.length) sections.push(`Recent accepted steps\n${recent.join("\n")}`);
    run.logs["Analysis Log"] = sections.join("\n\n");
    if (state === "Running") run.progress.push(details);
    if (run === selectedRun()) renderLogContent();
  };
  const finishFill = (run, state, details, percent) => {
    clearInterval(activeExecution.timer);
    activeExecution = null;
    run.finishedAt = new Date();
    run.durationMs = performance.now() - run.startedTick;
    if (state === "Completed") {
      run.results = Object.keys(fields);
      run.selectedResult = run.results[0];
      run.frame = 12;
    }
    recordState(run, state, details, percent);
    refreshOutput();
    if (state === "Completed" && run === selectedRun()) resultTree.scrollIntoView({block: "nearest"});
  };
  analyzeActions.forEach(button => button.addEventListener("click", () => {
    const output = currentOutput();
    const sequence = document.querySelector("[data-analysis-sequence-current]").textContent;
    if (!output) return;
    if (activeExecution?.output === output) {
      finishFill(activeExecution.run, "Stopped", "Fill analysis was stopped.");
      return;
    }
    if (!output.mesh || (sequence === "Fill" && !output.inlet)) return;
    const results = sequence === "Gate Location" ? ["Flow resistance indicator", "Gating suitability"] : [];
    const candidates = sequence === "Gate Location" ? [[0.25, 0.32], [0.73, 0.68], [0.42, 0.78]] : [];
    const number = output.runs.length + 1;
    const prefix = `Preview run ${number}\nAnalysis sequence: ${sequence}\n\n`;
    const startedAt = new Date();
    const run = {
      sequence, results, candidates, selectedResult: results[0], state: "Completed", frame: 0, progress: [],
      startedAt, startedTick: performance.now(), finishedAt: candidates.length ? startedAt : null,
      durationMs: candidates.length ? 0 : null,
      logs: {
        "Mesh Log": prefix + (sequence === "Fill" ? `Solid 3D volume mesh\nInjection gate diameter: ${output.inlet.diameter} mm\n` : "Model and mesh diagnostics\n"),
        "Analysis Log": candidates.length ? `${candidates.length} gate candidates are ready for review.` : "",
      },
    };
    output.runs.push(run);
    output.selected = output.runs.length - 1;
    activeCategory = "Analysis Log";
    returnFocus = document.querySelector("[data-logs-toggle].inspector-row");
    if (sequence === "Fill") {
      pausePlayback();
      let tick = 0;
      recordState(run, "Preparing", "Checking mesh and boundary assignments.");
      const timer = setInterval(() => {
        tick += 1;
        if (tick === 1 && fixtureMode.get("fill") === "failed") {
          finishFill(run, "Failed", "Input check failed. Review the mesh and injection boundary.");
        } else if (tick < 5) {
          recordState(run, "Running", `Simulation time ${(tick * 0.25).toFixed(2)} s · ${tick * 20}% filled`, tick * 20);
        } else {
          finishFill(run, "Completed", "Simulation time 1.20 s · 100% filled", 100);
        }
      }, 650);
      activeExecution = { output, run, timer };
    }
    refreshOutput();
    setLogsVisible(true);
    if (candidates.length) openGateEditor(output, button, candidates);
  }));
  document.querySelector("[data-analysis-sequence-accept]")?.addEventListener("click", updateAnalyzeAvailability);
  document.addEventListener("plan-selection-changed", refreshOutput);
  updateAnalyzeAvailability();
  refreshOutput();
}
