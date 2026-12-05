// 合成 VTU 字段只用于演示直接查看已导入结果。
(() => {
  if (!new URLSearchParams(location.search).has("external-result")) return;
  const find = selector => document.querySelector(selector);
  const part = find("[data-import-id='import-1']");
  const fields = find("[data-imported-results]");
  const source = find(".stl-model");
  const model = find("[data-imported-result-model]");
  const legend = find("[data-imported-result-legend]");
  const colors = {
    temperature: { label: "Temperature", unit: "K", range: [295, 375], gradient: "#233778, #21a5a1, #eece5a, #bc3b34" },
    pressure: { label: "Pressure", unit: "Pa", range: [12000, 86000], gradient: "#22174d, #5b3a85, #bc6688, #f6b276" },
  };

  function renderField() {
    const active = Boolean(find("[data-document-id='import-1'][aria-selected='true']"));
    const field = active ? colors[fields.querySelector(":checked").value] : undefined;
    fields.hidden = !active;
    model.hidden = legend.hidden = !field;
    source.hidden = Boolean(field);
    if (!field) return;
    legend.querySelector("strong").textContent = field.label;
    legend.querySelector("header span").textContent = field.unit;
    legend.querySelector("li:first-child").textContent = field.range[1].toLocaleString();
    legend.querySelector("li:last-child").textContent = field.range[0].toLocaleString();
    model.style.setProperty("--fill-colors", field.gradient);
    legend.style.setProperty("--fill-colors", field.gradient);
  }

  part.dataset.studyName = "example-results";
  part.dataset.sourceName = "example-results.vtu";
  part.querySelector("span").textContent = part.dataset.studyName;
  fields.addEventListener("change", renderField);
  document.addEventListener("panta-document-activated", renderField);
  document.addEventListener("panta-show-source-geometry", () => {
    if (fields.hidden) return;
    fields.querySelector('[value="mesh"]').checked = true;
    renderField();
  });
  part.click();
  renderField();
})();
