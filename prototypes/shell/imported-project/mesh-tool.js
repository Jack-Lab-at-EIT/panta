// 复用当前工程和视口演示 Mesh Tool。生成事件只交付示例结果。
(() => {
  const panel = document.querySelector(".mesh-tool-page");
  const size = panel.querySelector("#global-edge-length");
  const scene = document.querySelector('[data-document-view="part"]');
  const revisions = new Set();
  const fixture = new URLSearchParams(location.search);
  if (["mesh-ready", "pick-gate", "fill-colorbar", "mesh-revisions"].some(key => fixture.has(key))) {
    revisions.add("import-1");
  }

  function currentPartId() {
    return document.querySelector('.document-tab-select[aria-selected="true"]')?.dataset.documentId;
  }

  function openMeshTool() {
    if (!currentPartId() || currentPartId() === "welcome") {
      [...document.querySelectorAll('.part-node:not([hidden])')].at(-1)?.click();
    }
    selectPanelTab("tools", true);
  }

  document.querySelectorAll("[data-mesh-open]").forEach(button => {
    button.addEventListener("click", openMeshTool);
  });
  panel.querySelector("[data-mesh-generate]").addEventListener("click", () => {
    if (!size.reportValidity()) return;
    const sizeMm = size.valueAsNumber || 1.5;
    document.dispatchEvent(new Event("panta-show-source-geometry"));
    document.dispatchEvent(new CustomEvent("panta-volume-mesh-generated", {detail: {sizeMm}}));
  });
  panel.querySelector("[data-mesh-preview]").addEventListener("click", () => {
    if (!revisions.has(currentPartId())) return;
    const preview = scene.classList.toggle("is-volume-preview");
    document.dispatchEvent(new Event("panta-show-source-geometry"));
    statusBar.textContent = preview ? "Volume mesh preview" : "Ready";
  });
  panel.querySelector("[data-mesh-cancel]").addEventListener("click", () => selectPanelTab("tasks"));
  document.addEventListener("panta-document-activated", () => scene.classList.remove("is-volume-preview"));
  document.addEventListener("panta-fill-mesh-revision", event => {
    const id = event.detail.partId ?? currentPartId();
    revisions.add(id);
    if (id === currentPartId()) {
      scene.classList.add("is-volume-preview");
      document.dispatchEvent(new Event("panta-show-source-geometry"));
    }
  });

  if (fixture.has("mesh-tool")) {
    document.querySelector('[data-import-id="import-1"]').click();
    openMeshTool();
  }
})();
