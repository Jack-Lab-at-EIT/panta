/* 任务 140 的合成几何原型。截面参数只存在于当前页面。 */
if (new URLSearchParams(window.location.search).has("cutting-plane")) {
  const example = document.querySelector("[data-section-example]");
  const panel = document.querySelector("#cutting-plane-controls");
  const canvas = document.querySelector("[data-section-model]");
  const context = canvas.getContext("2d");
  const edit = document.querySelector("[data-section-edit]");
  const move = document.querySelector("[data-section-move]");
  const position = panel.querySelector("#section-offset");
  const positionLabel = panel.querySelector("[data-section-offset]");
  const fields = [...panel.querySelectorAll("[data-section-normal]")];
  const axes = [...panel.querySelectorAll("[data-section-axis]")];
  const error = panel.querySelector("[data-section-error]");
  const tabs = document.querySelector(".document-tab-list");
  const partScene = canvas.closest("[data-document-view]");
  const stlModel = document.querySelector(".stl-model");
  const caption = document.querySelector("[data-viewport-caption]");
  const meshDescription = document.querySelector("[data-section-mesh-description]");
  const vertices = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0],
    [0, 0, 0.45], [1, 0, 0.45], [1, 1, 0.45], [0, 1, 0.45]];
  const edges = [[0, 1], [1, 2], [2, 3], [3, 0], [4, 5], [5, 6],
    [6, 7], [7, 4], [0, 4], [1, 5], [2, 6], [3, 7]];
  const project = ([x, y, z]) => [215 + 290 * x - 125 * y, 205 + 110 * y - 215 * z];
  let plane = { normal: [0, 0, 1], fraction: 0.5 };
  let frame = 0;

  const draw = () => {
    frame = 0;
    if (canvas.hidden || !context) return;
    context.clearRect(0, 0, canvas.width, canvas.height);
    const polygon = (points) => {
      context.beginPath();
      context.moveTo(...points[0]);
      points.slice(1).forEach(point => context.lineTo(...point));
    };
    context.lineWidth = 2;
    context.strokeStyle = "#788d9e";
    edges.forEach(edge => {
      polygon(edge.map(index => project(vertices[index])));
      context.stroke();
    });
    if (panel.hidden) return;

    const projection = vertices.map(point => point.reduce((value, coordinate, axis) =>
      value + coordinate * plane.normal[axis], 0));
    const min = Math.min(...projection);
    const distance = projection.map(value => value - min - (Math.max(...projection) - min) * plane.fraction);
    const points = new Map();
    const add = (point) => {
      const pixels = project(point);
      points.set(pixels.map(value => value.toFixed(3)).join(","), pixels);
    };
    edges.forEach(([a, b]) => {
      if (Math.abs(distance[a]) < 1e-8) add(vertices[a]);
      if (Math.abs(distance[b]) < 1e-8) add(vertices[b]);
      if (distance[a] * distance[b] >= 0) return;
      const fraction = distance[a] / (distance[a] - distance[b]);
      add(vertices[a].map((value, axis) => value + (vertices[b][axis] - value) * fraction));
    });
    const outline = [...points.values()];
    if (outline.length < 3) return;
    const [x, y] = [0, 1].map(axis => outline.reduce((sum, point) => sum + point[axis], 0) / outline.length);
    outline.sort((a, b) => Math.atan2(a[1] - y, a[0] - x) - Math.atan2(b[1] - y, b[0] - x));
    polygon(outline);
    context.closePath();
    context.fillStyle = "rgba(46, 124, 224, .29)";
    context.fill();
    context.strokeStyle = "#2366b5";
    context.stroke();
  };

  const queueDraw = () => {
    if (!frame) frame = requestAnimationFrame(draw);
  };

  const updatePlane = () => {
    const normal = fields.map(field => field.valueAsNumber);
    const scale = Math.max(...normal.map(Math.abs));
    error.hidden = Number.isFinite(scale) && scale > 0;
    axes.forEach((axis, index) => axis.setAttribute("aria-pressed", String(
      normal.every((value, component) => value === Number(component === index)),
    )));
    positionLabel.textContent = `${position.value}%`;
    if (error.hidden) {
      const scaled = normal.map(value => value / scale);
      const length = Math.hypot(...scaled);
      plane = { normal: scaled.map(value => value / length), fraction: Number(position.value) / 100 };
      queueDraw();
    }
  };

  const setPanelOpen = (open) => {
    panel.hidden = !open;
    [edit, move].forEach(button => button.setAttribute("aria-expanded", String(open)));
    queueDraw();
  };

  const syncDocument = () => {
    const active = tabs.querySelector('[role="tab"][aria-selected="true"]');
    const selected = active?.dataset.documentId === example.dataset.importId;
    [edit, move].forEach(button => { button.disabled = !selected; });
    canvas.hidden = !selected;
    stlModel.hidden = selected;
    partScene.setAttribute("aria-label", selected ? "Tetrahedral mesh preview" : "STL model preview");
    meshDescription.textContent = selected ? "Mesh (Tetrahedral)" : "Mesh (Dual Domain)";
    const meshCommand = meshDescription.closest("button");
    meshCommand.disabled = selected;
    meshCommand.setAttribute("aria-label", selected ? "Tetrahedral mesh" : "Create Mesh");
    if (selected) caption.textContent = "Sample cavity · Tetrahedral mesh · Preview";
    else setPanelOpen(false);
    queueDraw();
  };

  edit.addEventListener("click", () => { setPanelOpen(true); fields[0].focus(); });
  move.addEventListener("click", () => { setPanelOpen(true); position.focus(); });
  panel.querySelector("[data-section-close]").addEventListener("click", () => {
    setPanelOpen(false);
    edit.focus();
  });
  axes.forEach((axis, index) => axis.addEventListener("click", () => {
    fields.forEach((field, component) => { field.value = String(Number(component === index)); });
    updatePlane();
  }));
  [...fields, position].forEach(control => control.addEventListener("input", updatePlane));
  new MutationObserver(syncDocument).observe(tabs, {
    childList: true, subtree: true, attributes: true, attributeFilter: ["aria-selected"],
  });
  example.hidden = false;
  example.click();
  document.querySelector('[data-ribbon-tab="view"]').click();
  syncDocument();
}
