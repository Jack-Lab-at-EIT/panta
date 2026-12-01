// 浏览器原型只记录选中的文件名，真实 STL 检查由 QML 的工程服务完成。
const importTrigger = document.querySelector('[data-dialog="import"]');
const importPicker = document.querySelector("[data-import-picker]");
const importSource = document.querySelector("#import-source");
const importMeshChoice = document.querySelector("#mesh-type");
const importDimensions = document.querySelector("#import-dimensions");
const importMessage = document.querySelector("#import-message");
const importConfirm = document.querySelector("[data-import-confirm]");
const importHelp = document.querySelector("[data-import-help]");
const importHelpText = document.querySelector("#import-help-text");

function updateImportForm() {
  const name = importPicker.files[0]?.name ?? "";
  const supported = importMeshChoice.value === "solid-3d";
  const stlSelected = /\.stl$/i.test(name);
  importSource.value = name;
  importDimensions.textContent = stlSelected ? "—" : "Select an STL file";
  importMessage.textContent = !supported
    ? "This mesh type is not supported for Fill. Select Solid 3D."
    : name && !stlSelected ? "Choose an STL file to import." : "";
  importMessage.hidden = !importMessage.textContent;
  importConfirm.disabled = !supported || !stlSelected;
}

document.querySelector("[data-import-browse]").addEventListener("click", () => importPicker.click());
importPicker.addEventListener("change", updateImportForm);
importMeshChoice.addEventListener("change", updateImportForm);
importHelp.addEventListener("click", () => {
  importHelpText.hidden = !importHelpText.hidden;
  importHelp.setAttribute("aria-expanded", String(!importHelpText.hidden));
});
importTrigger.addEventListener("click", () => {
  document.querySelector("[data-import-form]").reset();
  updateImportForm();
  importHelpText.hidden = true;
  importHelp.setAttribute("aria-expanded", "false");
});

if (new URLSearchParams(location.search).has("import")) importTrigger.click();
