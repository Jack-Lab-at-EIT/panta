// 合成工程资产的树、预览与分析绑定交互。
if (new URLSearchParams(location.search).has("mesh-revisions")) {
  const part = document.querySelector("[data-import-id='import-1']");
  const meshTask = document.querySelector("[data-section-mesh-description]");
  const bind = document.querySelector("[data-bind-preview]");
  const canvas = document.querySelector("[data-mesh-revision-preview]");
  const source = canvas.parentElement.querySelector(".stl-model");
  const counts = new Map([[3, 28227], [2, 12640]]);
  let bound = 3;
  let preview = null;
  let historyOpen = false;
  part.dataset.studyName = "Box";
  part.dataset.sourceName = "Box.stl";
  part.querySelector("span").textContent = "Box";
  const rows = document.createElement("div");
  rows.className = "tree-children";
  rows.setAttribute("role", "group");
  rows.setAttribute("aria-label", "Saved volume meshes");
  part.after(rows);

  function draw() {
    const ctx = canvas.getContext("2d");
    const step = preview === 3 ? 24 : 40;
    ctx.fillStyle = "#dbeaf7";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.beginPath();
    for (let y = 0; y < canvas.height; y += step) {
      ctx.moveTo(0, y);
      ctx.lineTo(canvas.width, y);
      for (let x = 0; x < canvas.width; x += step) {
        ctx.moveTo(x, y);
        ctx.lineTo(x, y + step);
        ctx.lineTo(x + step, y);
      }
    }
    ctx.strokeStyle = "#4f7599";
    ctx.stroke();
  }

  function render() {
    const active = !canvas.parentElement.hidden && part.getAttribute("aria-selected") === "true";
    const showing = active && preview !== null;
    source.hidden = showing;
    canvas.hidden = !showing;
    if (showing) draw();
    meshTask.textContent = active ? `Mesh (Solid 3D) · ${counts.get(bound).toLocaleString("en-US")} tetrahedra` : "Mesh (Solid 3D)";
    bind.hidden = !showing || preview === bound;
    bind.textContent = `Use r${preview} for analysis`;
    const meshRow = revision => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "tree-node";
      button.setAttribute("role", "treeitem");
      button.setAttribute("aria-selected", String(showing && preview === revision));
      button.append(createIcon("i-task-mesh"), document.createTextNode(`Solid 3D mesh · r${revision}${revision === bound ? " · Analysis" : ""}`));
      button.addEventListener("click", () => {
        part.click();
        preview = revision;
        render();
        document.dispatchEvent(new Event("panta-show-source-geometry"));
      });
      return button;
    };
    rows.replaceChildren(meshRow(bound));
    const history = document.createElement("button");
    history.type = "button";
    history.className = "tree-node";
    history.setAttribute("role", "treeitem");
    history.setAttribute("aria-expanded", String(historyOpen));
    history.append(createIcon("i-caret"), document.createTextNode("Mesh history (1)"));
    history.onclick = () => {
      historyOpen = !historyOpen;
      render();
      rows.children[1].focus();
    };
    rows.append(history);
    if (historyOpen) {
      const children = document.createElement("div");
      children.className = "tree-children";
      children.append(meshRow(bound === 3 ? 2 : 3));
      rows.append(children);
    }
  }

  document.addEventListener("plan-selection-changed", () => {
    preview = null;
    render();
  });
  bind.addEventListener("click", () => {
    bound = preview;
    document.dispatchEvent(new CustomEvent("panta-fill-mesh-revision", {
      detail: {partId: part.dataset.importId, revision: bound, tetrahedra: counts.get(bound)},
    }));
    render();
  });
  part.click();
}
