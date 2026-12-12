// 原型共享设置对话框保存的用户偏好。
const userPreferences = (() => {
  const storageKey = "panta.prototype.resultColormaps";

  function normalized(value) {
    return {
      ...resultColormaps.preferencesFor(value),
      invertRotationX: value?.invertRotationX === true,
      invertRotationY: value?.invertRotationY === true,
      meshThreads: Number.isSafeInteger(value?.meshThreads) && value.meshThreads > 0 ? value.meshThreads : 0,
      meshVolumeThreads: Number.isSafeInteger(value?.meshVolumeThreads) && value.meshVolumeThreads > 0 ? value.meshVolumeThreads : 0,
      occtPreviewThreads: value?.occtPreviewThreads === 1 || value?.occtPreviewThreads === 2 ? value.occtPreviewThreads : 0,
      tetQualityThreads: Number.isSafeInteger(value?.tetQualityThreads) && value.tetQualityThreads > 0 && value.tetQualityThreads <= 6 ? value.tetQualityThreads : 0,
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
