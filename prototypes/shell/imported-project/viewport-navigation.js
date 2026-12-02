// 示例模型的姿态和倍率用于验证两个导航入口。
{
  const scene = document.querySelector('[data-document-view="part"]');
  const model = scene.querySelector(".stl-model");
  const result = scene.querySelector("[data-fill-model]");
  const projections = [...document.querySelectorAll("[data-projection]")];
  const actions = [...document.querySelectorAll("[data-camera-action]")];
  let perspective = true;
  let zoom = 1;
  let offsetX = 0;
  let offsetY = 0;
  let angle = 0;
  let tilt = 0;
  let rotation = userPreferences.read();

  const render = () => {
    scene.classList.toggle("is-perspective", perspective);
    scene.style.setProperty("--preview-zoom", zoom);
    scene.style.setProperty("--preview-offset-x", `${offsetX}px`);
    scene.style.setProperty("--preview-offset-y", `${offsetY}px`);
    scene.style.setProperty("--preview-angle", `${angle}deg`);
    scene.style.setProperty("--preview-tilt", `${tilt}deg`);
    for (const button of projections) {
      button.disabled = scene.hidden;
      const orthographic = button.dataset.projection === "orthographic";
      button.setAttribute("aria-pressed", String(orthographic ? !perspective : perspective));
    }
    for (const button of actions) button.disabled = scene.hidden;
  };
  const fit = () => {
    zoom = 1;
    offsetX = 0;
    offsetY = 0;
    render();
  };
  const reset = () => {
    angle = 0;
    tilt = 0;
    fit();
  };

  for (const button of projections) {
    button.addEventListener("click", () => {
      const selection = button.dataset.projection;
      perspective = selection === "toggle" ? !perspective : selection === "perspective";
      render();
    });
  }
  for (const button of actions) {
    button.addEventListener("click", button.dataset.cameraAction === "reset" ? reset : fit);
  }
  scene.addEventListener("wheel", event => {
    if (event.deltaY === 0) return;
    event.preventDefault();
    const nextZoom = Math.max(0.25, Math.min(8, zoom * (event.deltaY < 0 ? 1.15 : 1 / 1.15)));
    const bounds = (result.hidden ? scene : result).getBoundingClientRect();
    const cursorX = event.clientX - bounds.left - bounds.width / 2;
    const cursorY = event.clientY - bounds.top - bounds.height / 2;
    const ratio = nextZoom / zoom;
    offsetX = cursorX + (offsetX - cursorX) * ratio;
    offsetY = cursorY + (offsetY - cursorY) * ratio;
    zoom = nextZoom;
    render();
  }, { passive: false });
  scene.addEventListener("contextmenu", event => event.preventDefault());
  scene.addEventListener("pointermove", event => {
    if (event.buttons !== 2 || (model.hidden && result.hidden)) return;
    angle += rotation.invertRotationX ? -event.movementX : event.movementX;
    tilt += rotation.invertRotationY ? -event.movementY : event.movementY;
    render();
  });
  window.addEventListener("storage", event => {
    if (event.key === userPreferences.storageKey || event.key === null) rotation = userPreferences.read();
  });
  document.addEventListener("panta-document-activated", reset);
  render();
}
