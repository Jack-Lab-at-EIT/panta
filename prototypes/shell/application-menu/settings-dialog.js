// 切换设置页只改变可见内容；重新打开对话框时从已保存的值重建草稿。
(() => {
  const dialog = document.querySelector('[data-dialog-panel="settings"]');
  const categories = [...dialog.querySelectorAll("[data-settings-route]")];
  const pages = [...dialog.querySelectorAll("[data-settings-page]")];
  const language = dialog.querySelector("[data-settings-language]");
  const languageError = dialog.querySelector("[data-settings-error]");
  const preferencesError = dialog.querySelector("[data-preferences-error]");
  const availableThreads = Math.max(1, navigator.hardwareConcurrency - 1);
  const threadPickers = [
    { select: document.getElementById("settings-mesh-threads"), limit: availableThreads, automatic: 6 },
    { select: document.getElementById("settings-volume-threads"), limit: availableThreads, automatic: 1 },
    { select: document.getElementById("settings-occt-threads"), limit: Math.min(2, availableThreads), automatic: 2 },
    { select: document.getElementById("settings-quality-threads"), limit: Math.min(6, availableThreads), automatic: 6 },
  ];
  const rotationChecks = [...dialog.querySelectorAll('.settings-viewport-rotation input[type="checkbox"]')];
  const template = document.getElementById("colormap-row");
  const pickers = new Map();
  let committedLanguage = language.value;
  let committedPreferences;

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
  for (const checkbox of rotationChecks) {
    checkbox.addEventListener("change", () => { preferencesError.hidden = true; });
  }
  for (const { select, limit, automatic } of threadPickers) {
    select.add(new Option(`Auto (up to ${Math.min(automatic, limit)})`, "0"));
    for (let count = 1; count <= limit; count++) {
      select.add(new Option(count === 1 ? "Single thread" : String(count), String(count)));
    }
    select.addEventListener("change", () => { preferencesError.hidden = true; });
  }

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
      preferencesError.hidden = true;
    });
    template.parentElement.append(row);
    pickers.set(field, { select, preview });
  }

  function loadPreferences() {
    committedPreferences = userPreferences.read();
    for (const [field, { select, preview }] of pickers) {
      select.value = committedPreferences[field];
      preview();
    }
    for (const checkbox of rotationChecks) checkbox.checked = committedPreferences[checkbox.name];
    for (const { select, limit } of threadPickers) {
      select.value = String(Math.min(committedPreferences[select.name], limit));
    }
    language.value = committedLanguage;
    languageError.hidden = true;
    preferencesError.hidden = true;
  }

  dialog.querySelector("[data-settings-accept]").addEventListener("click", () => {
    if (language.value !== committedLanguage && new URLSearchParams(location.search).has("preview-failure")) {
      selectRoute("language");
      languageError.hidden = false;
      language.value = committedLanguage;
      languageError.focus();
      return;
    }
    const draft = [
      ...[...pickers].map(([field, { select }]) => [field, select.value]),
      ...rotationChecks.map(checkbox => [checkbox.name, checkbox.checked]),
      ...threadPickers.map(({ select }) => [select.name, Number(select.value)]),
    ];
    const changes = draft.filter(([field, value]) => value !== committedPreferences[field]);
    if (changes.length) {
      try {
        userPreferences.save({ ...userPreferences.read(), ...Object.fromEntries(changes) });
      } catch {
        selectRoute("general");
        preferencesError.hidden = false;
        preferencesError.focus();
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
