// 原型同时保存色图和视口旋转偏好，继续读取已保存的色图。
const userPreferences = (() => {
  const storageKey = "panta.prototype.resultColormaps";

  function normalized(value) {
    return {
      ...resultColormaps.preferencesFor(value),
      invertRotationX: value?.invertRotationX === true,
      invertRotationY: value?.invertRotationY === true,
    };
  }

  function read() {
    try {
      return normalized(JSON.parse(localStorage.getItem(storageKey)));
    } catch {
      return normalized(null);
    }
  }

  function save(preferences) {
    localStorage.setItem(storageKey, JSON.stringify(normalized(preferences)));
  }

  return { storageKey, read, save };
})();
