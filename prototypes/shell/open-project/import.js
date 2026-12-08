// 几何预览使用合成数据；文件选择只用于演示格式筛选。
const importTrigger = document.querySelector('[data-dialog="import"]');
const importForm = document.querySelector("[data-import-form]");
const importPicker = document.querySelector("[data-import-picker]");
const importSource = document.querySelector("#import-source");
const importAsset = document.querySelector("#import-asset");
const importSourceUnits = document.querySelector("#import-source-units");
const vtuMesh = document.querySelector("#import-vtu-mesh");
const vtuResults = document.querySelector("#import-vtu-results");
const vtuUnits = document.querySelector("#vtu-units");
const importDimensions = document.querySelector("#import-dimensions");
const importMessage = document.querySelector("#import-message");
const importConfirm = document.querySelector("[data-import-confirm]");
const importHelp = document.querySelector("[data-import-help]");
const importHelpText = document.querySelector("#import-help-text");
const stlOptions = document.querySelectorAll("[data-stl-option]");
const geometryPreview = document.querySelectorAll("[data-geometry-preview]");
const vtuPreview = document.querySelectorAll("[data-vtu-preview]");
const query = new URLSearchParams(location.search);
const importExamples = new Map([
  ["stl", { name: "cover.stl", dimensions: "100 × 60 × 20 mm" }],
  ["step", { name: "example-block.step", asset: "CAD geometry", units: "Metres", dimensions: "100 × 60 × 20 mm" }],
  ["faceted", { name: "example-faceted.stp", asset: "Surface mesh", units: "Millimetres", dimensions: "45 × 25 × 12 mm", surfaceOnly: true }],
  ["combined", { name: "example-combined.step", asset: "CAD geometry and surface mesh", units: "Millimetres", dimensions: "80 × 45 × 15 mm" }],
  ["iges-solid", { name: "box_in.iges", asset: "CAD geometry", units: "Inches", dimensions: "25.4 × 50.8 × 76.2 mm" }],
  ["iges-surface", { name: "cylinder_surface_mm.igs", asset: "CAD geometry", units: "Millimetres", dimensions: "10 × 10 × 20 mm", surfaceOnly: true }],
  ["vtu", { name: "example-results.vtu", mesh: "48 tetrahedra", fields: "Temperature (point), Pressure (cell)", extents: [40, 25, 10] }],
  ["vtk", { name: "example-results.vtk", mesh: "48 tetrahedra", fields: "Temperature (point), Pressure (cell)", extents: [40, 25, 10] }],
  ["vtp", { name: "indexed_surface.vtp", mesh: "3 triangles", fields: "Temperature (point), Pressure (cell)", extents: [2, 1, 0] }],
  ["pvtu", { name: "partitioned-volume.pvtu", mesh: "3 tetrahedra", fields: "GlobalNodeId (point), Temperature (point), GlobalElementId (cell), Pressure (cell)", extents: [2, 1, 2] }],
  ["pvtp", { name: "partitioned-surface.pvtp", mesh: "3 triangles", fields: "GlobalNodeId (point), Temperature (point), GlobalElementId (cell), Pressure (cell)", extents: [2, 2, 0] }],
  ["pvd", { name: "fill-series.pvd", mesh: "48 tetrahedra", fields: "Temperature (point), Pressure (cell)", extents: [40, 25, 10] }],
  ["vtu-mesh", { name: "example-mesh.vtu", mesh: "48 tetrahedra", fields: "None", vtuUnits: "mm", extents: [40, 25, 10] }],
  ["vtu-surface", { name: "example-surface.vtu", mesh: "32 triangles", fields: "None", vtuUnits: "mm", extents: [40, 25, 10] }],
]);
let example;

function updateImportForm() {
  const name = importPicker.files[0]?.name ?? example?.name ?? "";
  const stlSelected = /\.stl$/i.test(name);
  const geometrySelected = /\.(step|stp|iges|igs)$/i.test(name);
  const polyDataSelected = /\.p?vtp$/i.test(name);
  const partitionedSelected = /\.pvt[up]$/i.test(name);
  const seriesSelected = /\.pvd$/i.test(name);
  const vtuSelected = polyDataSelected || partitionedSelected || seriesSelected || /\.vt[uk]$/i.test(name);
  const supportedFile = stlSelected || geometrySelected || vtuSelected;
  importSource.value = name;
  stlOptions.forEach((element) => { element.hidden = geometrySelected || vtuSelected; });
  geometryPreview.forEach((element) => { element.hidden = !geometrySelected; });
  vtuPreview.forEach((element) => { element.hidden = !vtuSelected; });
  importAsset.textContent = example?.asset ?? "Available after desktop preview";
  importSourceUnits.textContent = example?.units ?? "From file";
  vtuMesh.textContent = example?.mesh ?? "Available after desktop preview";
  vtuResults.textContent = example?.fields ?? "Available after desktop preview";
  vtuUnits.disabled = Boolean(example?.vtuUnits);
  if (example?.vtuUnits) vtuUnits.value = example.vtuUnits;
  const scale = { mm: 1, m: 1000, in: 25.4 }[vtuUnits.value];
  const vtuDimensions = example?.extents && scale
    ? `${example.extents.map(value => value * scale).join(" × ")} mm`
    : undefined;
  importDimensions.textContent = example?.dimensions ?? vtuDimensions ?? (supportedFile ? "—" : "Select a file");
  importMessage.textContent = name && !supportedFile ? "Choose a STEP, IGES, STL, VTU, VTP, VTK, PVD, PVTU, or PVTP file." : "";
  importMessage.hidden = !importMessage.textContent;
  importConfirm.disabled = !supportedFile || (vtuSelected && !scale);
  const destination = new URL("../imported-project/imported-project.html", location.href);
  if (stlSelected) destination.searchParams.set("source", "stl");
  if (geometrySelected) {
    destination.searchParams.set("source", example?.surfaceOnly ? "cad-surface" : "cad");
    destination.searchParams.set("source-name", name);
  }
  if (vtuSelected) {
    destination.searchParams.set("source", polyDataSelected || example?.mesh === "32 triangles" ? "surface" : "volume");
    if (polyDataSelected || seriesSelected || partitionedSelected) destination.searchParams.set("source-name", name);
    if (example?.fields !== "None") destination.searchParams.set("external-result", "");
    if (seriesSelected) {
      destination.searchParams.set("result-series", "");
      destination.searchParams.set("file-export", "");
    }
  }
  importForm.action = destination.href;
}

document.querySelector("[data-import-browse]").addEventListener("click", () => importPicker.click());
importPicker.addEventListener("change", () => {
  example = undefined;
  vtuUnits.value = "";
  updateImportForm();
});
vtuUnits.addEventListener("change", updateImportForm);
importHelp.addEventListener("click", () => {
  importHelpText.hidden = !importHelpText.hidden;
  importHelp.setAttribute("aria-expanded", String(!importHelpText.hidden));
});
importTrigger.addEventListener("click", () => {
  importForm.reset();
  example = importExamples.get(query.get("example"));
  updateImportForm();
  importHelpText.hidden = true;
  importHelp.setAttribute("aria-expanded", "false");
});

importForm.addEventListener("submit", (event) => {
  event.preventDefault();
  location.assign(importForm.action);
});

if (query.has("import")) importTrigger.click();
