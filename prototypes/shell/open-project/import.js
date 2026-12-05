// STEP 预览使用合成数据；文件选择只用于演示格式筛选。
const importTrigger = document.querySelector('[data-dialog="import"]');
const importForm = document.querySelector("[data-import-form]");
const importPicker = document.querySelector("[data-import-picker]");
const importSource = document.querySelector("#import-source");
const importMeshChoice = document.querySelector("#mesh-type");
const importAsset = document.querySelector("#import-asset");
const importSourceUnits = document.querySelector("#import-source-units");
const importDimensions = document.querySelector("#import-dimensions");
const importMessage = document.querySelector("#import-message");
const importConfirm = document.querySelector("[data-import-confirm]");
const importHelp = document.querySelector("[data-import-help]");
const importHelpText = document.querySelector("#import-help-text");
const stlOptions = document.querySelectorAll("[data-stl-option]");
const stepPreview = document.querySelectorAll("[data-step-preview]");
const query = new URLSearchParams(location.search);
const stepExamples = new Map([
  ["step", { name: "example-block.step", asset: "CAD geometry", units: "Metres", dimensions: "100 × 60 × 20 mm" }],
  ["faceted", { name: "example-faceted.stp", asset: "Surface mesh", units: "Millimetres", dimensions: "45 × 25 × 12 mm" }],
  ["combined", { name: "example-combined.step", asset: "CAD geometry and surface mesh", units: "Millimetres", dimensions: "80 × 45 × 15 mm" }],
]);
let example;

function updateImportForm() {
  const name = importPicker.files[0]?.name ?? example?.name ?? "";
  const stlSelected = /\.stl$/i.test(name);
  const stepSelected = /\.(step|stp)$/i.test(name);
  const meshTypeSupported = !stlSelected || importMeshChoice.value === "solid-3d";
  importSource.value = name;
  stlOptions.forEach((element) => { element.hidden = stepSelected; });
  stepPreview.forEach((element) => { element.hidden = !stepSelected; });
  importAsset.textContent = example?.asset ?? "Available after desktop preview";
  importSourceUnits.textContent = example?.units ?? "From STEP file";
  importDimensions.textContent = example?.dimensions ?? (stlSelected || stepSelected ? "—" : "Select a file");
  importMessage.textContent = !meshTypeSupported
    ? "This mesh type is not supported for Fill. Select Solid 3D."
    : name && !stlSelected && !stepSelected ? "Choose a STEP, STP, or STL file." : "";
  importMessage.hidden = !importMessage.textContent;
  importConfirm.disabled = !meshTypeSupported || (!stlSelected && !stepSelected);
}

document.querySelector("[data-import-browse]").addEventListener("click", () => importPicker.click());
importPicker.addEventListener("change", () => {
  example = undefined;
  updateImportForm();
});
importMeshChoice.addEventListener("change", updateImportForm);
importHelp.addEventListener("click", () => {
  importHelpText.hidden = !importHelpText.hidden;
  importHelp.setAttribute("aria-expanded", String(!importHelpText.hidden));
});
importTrigger.addEventListener("click", () => {
  importForm.reset();
  example = stepExamples.get(query.get("example"));
  updateImportForm();
  importHelpText.hidden = true;
  importHelp.setAttribute("aria-expanded", "false");
});

if (query.has("import")) importTrigger.click();
