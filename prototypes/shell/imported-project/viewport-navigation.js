// 示例模型的姿态和倍率用于验证两个导航入口。
{
  const scene = document.querySelector('[data-document-view="part"]');
  const model = scene.querySelector(".stl-model");
  const result = scene.querySelector("[data-fill-model]");
  const projections = [...document.querySelectorAll("[data-projection]")];
  const actions = [...document.querySelectorAll("[data-camera-action]")];
  let perspective = true;
  let zoom = 1;
  let angle = 0;
  let tilt = 0;

  const render = () => {
    scene.classList.toggle("is-perspective", perspective);
    scene.style.setProperty("--preview-zoom", zoom);
    scene.style.setProperty("--preview-angle", `${angle}deg`);
    scene.style.setProperty("--preview-tilt", `${tilt}deg`);
    for (const button of projections) {
      button.disabled = scene.hidden;
      const orthographic = button.dataset.projection === "orthographic";
      button.setAttribute("aria-pressed", String(orthographic ? !perspective : perspective));
    }
    for (const button of actions) button.disabled = scene.hidden;
  };
  const reset = () => {
    zoom = 1;
    angle = 0;
    tilt = 0;
    render();
  };

  for (const button of projections) {
    button.addEventListener("click", () => {
      const selection = button.dataset.projection;
      perspective = selection === "toggle" ? !perspective : selection === "perspective";
      render();
    });
  }
  for (const button of actions) {
    button.addEventListener("click", button.dataset.cameraAction === "reset" ? reset : () => {
      zoom = 1;
      render();
    });
  }
  scene.addEventListener("wheel", event => {
    event.preventDefault();
    zoom = Math.max(0.25, Math.min(8, zoom * (event.deltaY < 0 ? 1.15 : 1 / 1.15)));
    render();
  }, { passive: false });
  scene.addEventListener("contextmenu", event => event.preventDefault());
  scene.addEventListener("pointermove", event => {
    if (event.buttons !== 2 || (model.hidden && result.hidden)) return;
    angle += event.movementX;
    tilt += event.movementY;
    render();
  });
  document.addEventListener("panta-document-activated", reset);
  render();
}
