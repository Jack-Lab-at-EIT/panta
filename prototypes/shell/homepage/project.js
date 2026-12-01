// 工程选择器只导航到已有工程的参考场景，不读取或创建真实工程。
const projectPicker = document.querySelector("[data-project-picker]");
document.querySelectorAll("[data-open-project]").forEach((trigger) => {
  trigger.addEventListener("click", () => projectPicker.click());
});
projectPicker.addEventListener("change", () => {
  if (/\.panta$/i.test(projectPicker.files[0]?.name ?? "")) {
    location.href = "../open-project/open-project.html";
  }
});

const newProjectForm = document.querySelector("[data-new-project-form]");
if (newProjectForm) {
  const locationPicker = newProjectForm.querySelector("[data-project-location-picker]");
  newProjectForm.querySelector("[data-project-location-browse]").addEventListener("click", () => locationPicker.click());
  locationPicker.addEventListener("change", () => {
    const folder = locationPicker.files[0]?.webkitRelativePath.split("/")[0];
    if (folder) newProjectForm.querySelector("#project-location").value = folder;
  });
  document.querySelectorAll('[data-dialog="new-project"]').forEach((trigger) => {
    trigger.addEventListener("click", () => {
      newProjectForm.reset();
      newProjectForm.querySelector("#project-name").focus();
    });
  });
  if (new URLSearchParams(location.search).has("new-project")) {
    document.querySelector('[data-dialog="new-project"]').click();
  }
}
