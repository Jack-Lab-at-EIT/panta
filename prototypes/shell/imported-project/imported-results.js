// 合成字段和帧用于演示已导入结果的显示与播放。
(() => {
  const query = new URLSearchParams(location.search);
  if (!query.has("external-result")) return;
  const find = selector => document.querySelector(selector);
  const part = find("[data-import-id='import-1']");
  const fields = find("[data-imported-results]");
  const source = find(".stl-model");
  const model = find("[data-imported-result-model]");
  const legend = find("[data-imported-result-legend]");
  const series = fields.querySelector("[data-imported-series]");
  const frame = series.querySelector("[data-imported-frame]");
  const play = series.querySelector("[data-imported-play]");
  const times = [0, 0.75, 1.5];
  let timer;
  const colors = {
    temperature: { label: "Temperature", unit: "K", range: [295, 375], gradient: "#233778, #21a5a1, #eece5a, #bc3b34" },
    pressure: { label: "Pressure", unit: "Pa", range: [12000, 86000], gradient: "#22174d, #5b3a85, #bc6688, #f6b276" },
  };

  function renderField() {
    const active = Boolean(find("[data-document-id='import-1'][aria-selected='true']"));
    const field = active ? colors[fields.querySelector(":checked").value] : undefined;
    fields.hidden = !active;
    if (!active) stopPlayback();
    model.hidden = legend.hidden = !field;
    source.hidden = Boolean(field);
    if (!field) return;
    legend.querySelector("strong").textContent = field.label;
    legend.querySelector("header span").textContent = field.unit;
    const offset = (series.hidden ? 0 : Number(frame.value)) * (field.unit === "K" ? 5 : 3000);
    legend.querySelector("li:first-child").textContent = (field.range[1] + offset).toLocaleString();
    legend.querySelector("li:last-child").textContent = (field.range[0] + offset).toLocaleString();
    model.style.setProperty("--fill-colors", field.gradient);
    legend.style.setProperty("--fill-colors", field.gradient);
  }

  function stopPlayback() {
    clearInterval(timer);
    timer = undefined;
    play.textContent = "Play";
  }

  if (query.has("result-series")) {
    series.hidden = false;
    frame.replaceChildren(...times.map((time, index) => new Option(`${time.toFixed(3)} s`, index)));
    play.addEventListener("click", () => {
      if (timer !== undefined) {
        stopPlayback();
        return;
      }
      if (frame.selectedIndex === times.length - 1) frame.selectedIndex = 0;
      if (!colors[fields.querySelector(":checked").value]) {
        fields.querySelector('[value="temperature"]').checked = true;
      }
      renderField();
      play.textContent = "Pause";
      timer = setInterval(() => {
        frame.selectedIndex += 1;
        renderField();
        if (frame.selectedIndex === times.length - 1) stopPlayback();
      }, 600);
    });
  }

  part.dataset.sourceName = query.get("source-name") ?? "example-results.vtu";
  part.dataset.studyName = part.dataset.sourceName.replace(/\.[^.]*$/, "");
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
