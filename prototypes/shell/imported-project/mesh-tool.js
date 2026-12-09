(() => {
  const panel = document.querySelector(".mesh-tool-page");
  const $ = selector => panel.querySelector(selector);
  const size = panel.querySelector("#global-edge-length");
  const meshType = $("#analysis-mesh-type");
  const scene = document.querySelector('[data-document-view="part"]');
  const model = scene.querySelector(".stl-model");
  const caption = scene.querySelector("[data-viewport-caption]");
  const previewButtons = [...document.querySelectorAll("[data-mesh-preview]")];
  const menu = document.querySelector('.menubar [data-ribbon-tab="mesh"]');
  const geometrySection = $(".mesh-geometry");
  const settings = $(".mesh-tool-settings");
  const geometryTree = document.querySelector("[data-repair-tree]");
  const meshTree = document.querySelector("[data-repair-mesh-tree]");
  const originalPart = document.querySelector('[data-import-id="import-1"]');
  const tolerance = $("#mesh-repair-tolerance");
  const repairPreview = $("[data-repair-preview]");
  const repairSave = $("[data-repair-save]");
  const overlay = scene.querySelector("[data-repair-overlay]");
  const edge = model.querySelector(".mesh-repair-edge");
  const comparisonButtons = [...overlay.querySelectorAll("[data-repair-view]")];
  const repairJump = document.querySelector("[data-mesh-repair-jump]");
  const geometryCheck = document.querySelector("[data-mesh-geometry-check]");
  const sourceJump = document.querySelector("[data-mesh-source-jump]");
  const summaryJump = document.querySelector("[data-mesh-summary-jump]");
  const existingDialog = document.querySelector("[data-mesh-existing]");
  const fixture = new URLSearchParams(location.search);
  const sourceFiles = {
    stl: "cover.stl",
    cad: "example-block.step",
    "cad-surface": "example-faceted.stp",
    volume: "example-mesh.vtu",
    surface: "example-surface.vtu",
  };
  const examples = {
    step: { file: "Cover.step", diagnosis: "Open shell · 4 free edges", detail: "Free edges detected along one seam. Try sewing within a specified tolerance.", repairable: true },
    stl: { file: "Cover.stl", diagnosis: "Closed triangle surface", detail: "Build faceted geometry to use this surface as a solid meshing source.", repairable: true },
    discrete: { file: "Cover.stp", diagnosis: "Tessellated STEP · No solid geometry", detail: "Import a STEP file with a closed solid to generate a volume mesh." },
    closed: { file: "Cover.step", diagnosis: "Closed solid · Ready to mesh", ready: true },
  };
  const exampleKey = fixture.get("repair-example");
  const example = fixture.has("repair-example") ? examples[exampleKey] ?? examples.step : null;
  const isExample = () => example && currentPartId() === "import-1";
  const canRepairGeometry = () => isExample() && example.repairable && geometryOrdinal === 0;
  const meshes = [new Map()];
  const sourceRows = [originalPart];
  const meshRows = new Map();
  const toolNames = {generate: "Generate Mesh", diagnosis: "Geometry Check", repair: "Repair Geometry", statistics: "Mesh Statistics"};
  let tool = "generate";
  let geometryOrdinal = 0;
  let stage = "idle";
  let shownGeometry = "candidate";
  let validCandidate = false;
  let previewMesh = null;
  let pendingMesh = null;
  let trigger = null;
  let activePartId = currentPartId();

  function currentPartId() {
    return document.querySelector('.document-tab-select[aria-selected="true"]')?.dataset.documentId;
  }

  function openMeshTool(event) {
    if (!currentPartId() || currentPartId() === "welcome") {
      [...document.querySelectorAll(".part-node:not([hidden])")].at(-1)?.click();
    }
    trigger = event?.currentTarget ?? null;
    if (stage !== "candidate") {
      tool = trigger?.dataset.meshTool ?? "generate";
      stage = tool === "repair" && canRepairGeometry() ? "settings" : "idle";
    }
    selectPanelTab("tools", true);
    render();
    if (stage === "settings") {
      (exampleKey === "stl" ? repairPreview : tolerance).focus();
      return;
    }
    const target = trigger?.dataset.meshFocus ? $(trigger.dataset.meshFocus) : null;
    const unavailable = target?.disabled || target?.closest("[hidden]");
    const fallback = !meshType.disabled && !meshType.closest("[hidden]") ? meshType : $("[data-mesh-tool-title]");
    (unavailable ? fallback : target ?? fallback).focus();
  }

  document.querySelectorAll("[data-mesh-open]").forEach(button => {
    button.addEventListener("click", openMeshTool);
  });
  repairJump.addEventListener("click", openMeshTool);
  sourceJump.addEventListener("click", () => {
    selectPanelTab("tasks");
    sourceRows[geometryOrdinal].focus();
  });

  function setMeshPreview(on) {
    scene.classList.toggle("is-volume-preview", on);
    previewButtons.forEach(button => button.setAttribute("aria-pressed", String(on)));
  }

  function repairName(index) {
    const digits = [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]];
    let numeral = "";
    for (const [value, glyph] of digits) {
      numeral += glyph.repeat(Math.floor(index / value));
      index %= value;
    }
    return `Repair ${numeral}`;
  }

  function latestMesh() {
    return [...meshes[geometryOrdinal].values()].at(-1);
  }

  function addTreeRow(group, label, icon, action) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "tree-node";
    row.setAttribute("role", "treeitem");
    const symbol = originalPart.querySelector("svg:last-of-type").cloneNode(true);
    symbol.querySelector("use").setAttribute("href", `#${icon}`);
    const title = document.createElement("span");
    title.textContent = label;
    row.append(symbol, title);
    row.addEventListener("click", action);
    group.append(row);
    group.hidden = false;
    return row;
  }

  function selectGeometry(ordinal, mesh = null) {
    if (!isExample()) originalPart.click();
    geometryOrdinal = ordinal;
    showExampleMesh(mesh);
  }

  function addRepair() {
    const index = meshes.length;
    meshes.push(new Map());
    originalPart.dataset.repairAssetReady = "true";
    sourceRows.push(addTreeRow(geometryTree, repairName(index), "i-ribbon-geometry", () => selectGeometry(index)));
    return index;
  }

  function addMesh(ordinal, sizeMm) {
    const suffix = ordinal ? ` · ${repairName(ordinal)}` : "";
    const mesh = { name: `Mesh · ${sizeMm.toFixed(2)} mm${suffix}` };
    meshes[ordinal].set(sizeMm, mesh);
    meshRows.set(mesh, addTreeRow(meshTree, mesh.name, "i-task-mesh", () => selectGeometry(ordinal, mesh)));
    return mesh;
  }

  function render() {
    const demo = isExample();
    const part = document.querySelector(`[data-import-id="${currentPartId()}"]`);
    const checkingCandidate = demo && stage === "candidate";
    const repaired = demo && geometryOrdinal > 0;
    const geometryName = repaired ? repairName(geometryOrdinal) : "Original geometry";
    const ready = demo && (repaired || example.ready) && stage === "idle";
    const diagnosis = $("[data-mesh-diagnosis]");
    const detail = $("[data-mesh-diagnosis-detail]");
    $("[data-mesh-tool-title]").textContent = toolNames[tool];
    $("[data-mesh-cancel]").hidden = tool === "generate";
    $("[data-mesh-source-file]").textContent = demo ? `${example.file} · ${geometryName}` : part?.dataset.sourceName ?? "Open a part to view its geometry.";
    geometrySection.hidden = Boolean(demo && (tool === "statistics" || (tool === "generate" && ready)));
    diagnosis.hidden = !demo;
    diagnosis.textContent = repaired ? "Repaired geometry · Ready to mesh" : demo ? example.diagnosis : "";
    diagnosis.dataset.ready = String(Boolean(repaired || example?.ready));
    detail.textContent = demo && !repaired ? example.detail ?? "" : "";
    detail.hidden = !detail.textContent;
    geometryCheck.disabled = repairJump.disabled = !part && !document.querySelector(".part-node:not([hidden])");
    sourceJump.disabled = !demo || stage !== "idle";
    $("[data-repair-settings]").hidden = !demo || stage !== "settings";
    $("[data-repair-tolerance]").hidden = exampleKey === "stl";
    $("[data-repair-candidate]").hidden = !checkingCandidate;
    repairSave.disabled = !validCandidate;
    overlay.hidden = !checkingCandidate;
    overlay.querySelector("[data-repair-overlay-source]").textContent = demo ? `${example.file} · Original geometry` : "";
    for (const button of comparisonButtons) {
      button.setAttribute("aria-pressed", String(button.dataset.repairView === shownGeometry));
      button.disabled = !validCandidate && button.dataset.repairView === "candidate";
    }
    const showStepSeam = demo && example === examples.step && !previewMesh;
    edge.hidden = !showStepSeam;
    edge.dataset.closed = String(Boolean(repaired || (checkingCandidate && validCandidate && shownGeometry === "candidate")));
    settings.hidden = tool !== "generate";
    if (example) {
      sourceRows.forEach((row, index) => row.setAttribute("aria-selected", String(Boolean(demo && !previewMesh && index === geometryOrdinal))));
      for (const [mesh, row] of meshRows) row.setAttribute("aria-selected", String(Boolean(demo && mesh === previewMesh)));
    }
    if (!demo) return;

    caption.textContent = previewMesh?.name ?? `${example.file} · ${geometryName} · Millimeters`;
    const saved = previewMesh ?? latestMesh();
    const canGenerate = ready && (repaired || meshType.value === "Solid 3D");
    $("[data-mesh-length]").hidden = false;
    size.disabled = !canGenerate;
    $("[data-mesh-generate]").disabled = !canGenerate;
    previewButtons.forEach(button => { button.disabled = !ready || !saved; });
    summaryJump.disabled = !ready || !saved;
    $("#mesh-summary").hidden = summaryJump.disabled || tool !== "statistics";
    $("[data-mesh-saved]").textContent = saved ? `${saved.name} · Solid 3D · 28,227 tetrahedra` : "";
  }

  function resetRepair() {
    stage = "idle";
    validCandidate = false;
    render();
  }

  repairPreview.addEventListener("click", () => {
    const faceted = exampleKey === "stl";
    if (!faceted && !tolerance.reportValidity()) return;
    validCandidate = faceted || tolerance.valueAsNumber >= 0.02;
    stage = "candidate";
    shownGeometry = validCandidate ? "candidate" : "original";
    $("[data-repair-report]").textContent = faceted
      ? "Closed surface converted to one faceted solid. Face positions retained."
      : validCandidate
        ? `Sewing at ${tolerance.value} mm · Free edges 4 → 0 · 1 closed solid.`
        : `Sewing at ${tolerance.value} mm left 4 free edges. Discard to try another tolerance.`;
    render();
    document.dispatchEvent(new Event("panta-show-source-geometry"));
    if (validCandidate) repairSave.focus();
    else $("[data-repair-candidate] [data-repair-discard]").focus();
  });
  comparisonButtons.forEach(button => button.addEventListener("click", () => {
    shownGeometry = button.dataset.repairView;
    render();
  }));
  $("[data-repair-discard]").addEventListener("click", () => {
    stage = "settings";
    validCandidate = false;
    render();
    (exampleKey === "stl" ? repairPreview : tolerance).focus();
  });
  repairSave.addEventListener("click", () => {
    const index = addRepair();
    selectPanelTab("tasks");
    selectGeometry(index);
    document.dispatchEvent(new Event("panta-geometry-sources-changed"));
    sourceRows[index].focus();
  });

  function showExampleMesh(mesh) {
    previewMesh = mesh;
    setMeshPreview(Boolean(mesh));
    render();
    document.dispatchEvent(new Event("panta-show-source-geometry"));
  }

  function goToMesh(mesh) {
    selectPanelTab("tasks");
    showExampleMesh(mesh);
    meshRows.get(mesh).focus();
  }

  $("[data-mesh-generate]").addEventListener("click", () => {
    if (!size.reportValidity() || size.valueAsNumber <= 0) return;
    const sizeMm = size.valueAsNumber;
    if (isExample()) {
      const bySize = meshes[geometryOrdinal];
      const existing = bySize.get(sizeMm);
      if (existing) {
        pendingMesh = existing;
        existingDialog.returnValue = "cancel";
        existingDialog.querySelector("[data-mesh-existing-name]").textContent = existing.name;
        existingDialog.showModal();
        return;
      }
      goToMesh(addMesh(geometryOrdinal, sizeMm));
      return;
    }
    document.dispatchEvent(new Event("panta-show-source-geometry"));
    document.dispatchEvent(new CustomEvent("panta-volume-mesh-generated", {detail: {sizeMm}}));
  });
  existingDialog.addEventListener("close", () => {
    if (isExample() && pendingMesh && existingDialog.returnValue === "show") goToMesh(pendingMesh);
    pendingMesh = null;
  });

  previewButtons.forEach(button => button.addEventListener("click", () => {
    if (isExample()) {
      showExampleMesh(previewMesh ? null : latestMesh());
      return;
    }
    const on = !scene.classList.contains("is-volume-preview");
    setMeshPreview(on);
    document.dispatchEvent(new Event("panta-show-source-geometry"));
    statusBar.textContent = on ? "Volume mesh preview" : "Ready";
  }));
  $("[data-mesh-cancel]").addEventListener("click", () => {
    selectPanelTab("tools");
    const toolsTab = document.querySelector('[data-panel-tab="tools"]');
    (trigger?.getClientRects().length ? trigger : toolsTab).focus();
  });
  $("[data-mesh-return]").addEventListener("click", () => {
    selectPanelTab("tasks");
    document.querySelector('[data-panel-tab="tasks"]').focus();
  });
  document.addEventListener("panta-analysis-mesh-type-changed", render);
  document.addEventListener("panta-panel-tab-changed", () => {
    if (panel.hidden && stage !== "idle") resetRepair();
  });
  document.addEventListener("panta-document-activated", () => {
    const partId = currentPartId();
    if (partId !== activePartId) {
      activePartId = partId;
      stage = "idle";
      previewMesh = null;
      validCandidate = false;
      setMeshPreview(false);
    }
    render();
    size.min = isExample() ? "0.01" : "0";
    size.step = isExample() ? "0.01" : "any";
  });
  originalPart.addEventListener("click", () => {
    if (isExample()) selectGeometry(0);
  });
  document.addEventListener("panta-fill-mesh-revision", event => {
    const id = event.detail.partId ?? currentPartId();
    if (id === currentPartId()) {
      setMeshPreview(true);
      document.dispatchEvent(new Event("panta-show-source-geometry"));
    }
  });

  const source = example?.file ?? (fixture.get("source-name") || sourceFiles[fixture.get("source")]);
  if (source || fixture.has("mesh-tool")) {
    if (source) originalPart.dataset.sourceName = source;
    if (example) {
      scene.setAttribute("aria-label", "Geometry preview");
      model.setAttribute("aria-label", "Sample geometry");
    }
    originalPart.click();
  }
  if (example?.repairable && fixture.has("geometry-tree")) {
    addMesh(addRepair(), 1.50);
    addMesh(addRepair(), 1.50);
  }
  render();
  if (example) menu.click();
  if ((example && !fixture.has("geometry-tree")) || fixture.has("mesh-tool")) openMeshTool();
})();
