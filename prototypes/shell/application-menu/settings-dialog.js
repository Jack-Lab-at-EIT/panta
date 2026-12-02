// 切换设置页只改变可见内容；重新打开对话框时从已保存的值重建草稿。
(() => {
  const dialog = document.querySelector('[data-dialog-panel="settings"]');
  const categories = [...dialog.querySelectorAll("[data-settings-route]")];
  const pages = [...dialog.querySelectorAll("[data-settings-page]")];
  const language = dialog.querySelector("[data-settings-language]");
  const languageError = dialog.querySelector("[data-settings-error]");
  const colormapError = dialog.querySelector("[data-colormap-error]");
  const template = document.getElementById("colormap-row");
  const pickers = new Map();
  let committedLanguage = language.value;
  let committedColormaps;

  function selectRoute(routeId) {
    for (const category of categories) {
      const selected = category.dataset.settingsRoute === routeId;
      category.classList.toggle("is-current", selected);
      if (selected) category.setAttribute("aria-current", "page");
      else category.removeAttribute("aria-current");
    }
    for (const page of pages) page.hidden = page.dataset.settingsPage !== routeId;
  }

  for (const category of categories) {
    category.addEventListener("click", () => selectRoute(category.dataset.settingsRoute));
  }
  language.addEventListener("change", () => { languageError.hidden = true; });

  for (const [field, options] of Object.entries(resultColormaps.options)) {
    const row = template.content.firstElementChild.cloneNode(true);
    const select = row.querySelector("select");
    select.id = "colormap-" + field.toLowerCase().replaceAll(" ", "-");
    const label = row.querySelector("label");
    label.htmlFor = select.id;
    label.textContent = field;
    for (const id of options) {
      select.add(new Option(id === options[0] ? `${id} (default)` : id, id));
    }
    const swatch = row.querySelector(".colormap-swatch");
    const preview = () => {
      swatch.style.backgroundImage = `linear-gradient(to right, ${resultColormaps.colors[select.value]})`;
    };
    select.addEventListener("change", () => {
      preview();
      colormapError.hidden = true;
    });
    template.parentElement.append(row);
    pickers.set(field, { select, preview });
  }

  function loadPreferences() {
    committedColormaps = resultColormaps.read();
    for (const [field, { select, preview }] of pickers) {
      select.value = committedColormaps[field];
      preview();
    }
    language.value = committedLanguage;
    languageError.hidden = true;
    colormapError.hidden = true;
  }

  dialog.querySelector("[data-settings-accept]").addEventListener("click", () => {
    if (language.value !== committedLanguage && new URLSearchParams(location.search).has("preview-failure")) {
      selectRoute("language");
      languageError.hidden = false;
      language.value = committedLanguage;
      languageError.focus();
      return;
    }
    const changes = [...pickers].filter(([field, { select }]) => select.value !== committedColormaps[field]);
    if (changes.length) {
      const preferences = resultColormaps.read();
      for (const [field, { select }] of changes) preferences[field] = select.value;
      try {
        resultColormaps.save(preferences);
      } catch {
        selectRoute("general");
        colormapError.hidden = false;
        colormapError.focus();
        return;
      }
    }
    committedLanguage = language.value;
    closeDialog(dialog);
  });

  window.addEventListener("message", (event) => {
    if (event.source === window.parent && event.data?.type === "panta-dialog-frame-open") loadPreferences();
  });
  loadPreferences();
})();
