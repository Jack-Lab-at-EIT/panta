// 原型共享设置对话框保存的用户偏好。
const userPreferences = (() => {
  const storageKey = "panta.prototype.resultColormaps";

  function normalized(value) {
    return {
      ...resultColormaps.preferencesFor(value),
      invertRotationX: value?.invertRotationX === true,
      invertRotationY: value?.invertRotationY === true,
      meshThreads: Number.isSafeInteger(value?.meshThreads) && value.meshThreads > 0 ? value.meshThreads : 0,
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
