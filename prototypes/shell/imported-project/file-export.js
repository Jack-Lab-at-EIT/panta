// 展示导出选择、格式限制及重名确认，文件落盘由桌面实现。
(() => {
  if (!new URLSearchParams(location.search).has("file-export")) return;
  const dialog = document.querySelector("[data-file-export]");
  const form = dialog.querySelector("form");
  const { part, asset, frame, format } = form.elements;
  const saveDialog = document.querySelector("[data-export-save]");
  const saveForm = saveDialog.querySelector("form");
  const { destination } = saveForm.elements;
  const frameRow = dialog.querySelector("[data-export-frames]");
  const note = dialog.querySelector("[data-export-note]");
  const status = saveDialog.querySelector("[data-export-status]");
  const toast = document.querySelector(".file-export-toast");
  const parts = [
    {
      title: "cover_study",
      assets: [
        { key: "surface", label: "Surface mesh", formats: ["stl"] },
        { key: "mesh-r3", label: "Volume mesh · r3 · Analysis", formats: ["vtu", "vtk"] },
        { key: "mesh-r2", label: "Volume mesh · r2", formats: ["vtu", "vtk"] },
      ],
      results: [
        { key: "fill-r3", label: "Fill · 14:05 · Mesh r3", formats: ["vtu", "pvd"], times: ["0.000 s", "0.750 s", "1.500 s"] },
        { key: "fill-r2", label: "Fill · 13:50 · Mesh r2", formats: ["vtu", "pvd"], times: ["0.000 s", "0.500 s", "1.000 s"] },
      ],
    },
    {
      title: "housing_study",
      assets: [
        { key: "geometry", label: "B-rep geometry", formats: ["step", "stp"] },
        { key: "surface", label: "Surface mesh", formats: ["stl"] },
      ],
      results: [],
    },
    {
      title: "bracket_study",
      assets: [{ key: "mesh-r1", label: "Imported grid", formats: ["vtu", "vtk"] }],
      results: [{ key: "imported-results", label: "Imported results", formats: ["vtu", "vtk"] }],
    },
  ];
  const descriptions = {
    stl: "Binary STL writes triangles in millimetres at float32 precision. STL carries no units or result fields.",
    step: "STEP writes the stored B-rep geometry in millimetres.",
    stp: "STEP writes the stored B-rep geometry in millimetres.",
    pvd: "PVD writes every frame of the selected job. Keep the index and its frame folder together.",
  };
  let section = "assets";

  function choices(select, items) {
    select.replaceChildren(...items.map(({ label, value }) => new Option(label, value)));
  }

  function selectedAsset() {
    return parts[Number(part.value)][section][Number(asset.value)];
  }

  function updateDestination() {
    const input = selectedAsset();
    frameRow.hidden = !input.times || format.value === "pvd";
    const at = frameRow.hidden ? "" : `-frame-${Number(frame.value) + 1}`;
    destination.value = `${parts[Number(part.value)].title}-${input.key}${at}.${format.value}`;
    const resultNote = input.times
      ? "VTU includes the grid paired with these fields and this frame."
      : `${format.value === "vtk" ? "Binary VTK 4.2" : "VTU"} writes the source grid and its point and cell fields.`;
    const meshNote = format.value === "vtk"
      ? "Binary VTK 4.2 writes the selected grid in millimetres and preserves available mesh labels."
      : "VTU writes the selected grid, its units and available mesh attributes.";
    note.textContent = descriptions[format.value] ?? (section === "results" ? resultNote : meshNote);
    status.hidden = true;
  }

  function updateAsset() {
    const input = selectedAsset();
    choices(frame, (input.times ?? []).map((label, value) => ({ label, value })));
    frame.selectedIndex = input.times ? input.times.length - 1 : -1;
    choices(format, input.formats.map(value => ({ label: value.toUpperCase(), value })));
    updateDestination();
  }

  function updatePart() {
    choices(asset, parts[Number(part.value)][section].map(({ label }, value) => ({ label, value })));
    updateAsset();
  }

  function open(kind) {
    section = kind;
    dialog.querySelector("h2").textContent = kind === "results" ? "Export Results" : "Export";
    choices(part, parts.flatMap((item, value) => item[kind].length ? [{ label: item.title, value }] : []));
    updatePart();
    dialog.showModal();
  }

  document.querySelectorAll("[data-export-open]").forEach(button => {
    button.hidden = false;
    button.disabled = false;
    button.addEventListener("click", () => open(button.dataset.exportOpen));
  });
  dialog.querySelectorAll("[data-export-cancel]").forEach(button => {
    button.addEventListener("click", () => dialog.close());
  });
  saveDialog.querySelector("[data-export-save-cancel]").addEventListener("click", () => saveDialog.close());
  part.addEventListener("change", updatePart);
  asset.addEventListener("change", updateAsset);
  frame.addEventListener("change", updateDestination);
  format.addEventListener("change", updateDestination);
  form.addEventListener("submit", event => {
    event.preventDefault();
    updateDestination();
    saveDialog.showModal();
  });
  saveForm.addEventListener("submit", event => {
    event.preventDefault();
    const name = destination.value.trim();
    if (!name.toLowerCase().endsWith(`.${format.value}`)) {
      status.textContent = `Choose a .${format.value} file name.`;
      status.hidden = false;
      return;
    }
    if (name === "existing.vtu" && !window.confirm(`Replace ${name}?`)) return;
    saveDialog.close();
    dialog.close();
    toast.textContent = `Exported ${name}`;
    toast.hidden = false;
  });
})();
