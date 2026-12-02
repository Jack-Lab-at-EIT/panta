// 每种色图从 CFD_colormaps.svg 中同名 Matplotlib 色带的中心行等距采样，按低值到高值排列。
const resultColormaps = (() => {
  const colors = {
    coolwarm: "#3a4cc0, #4d67d7, #6182ea, #779af6, #8daffd, #a3c1fe, #b8cff8, #ccd8ed, #dddcdb, #ecd2c4, #f4c4ad, #f7b092, #f49a7b, #ea7d61, #dd604c, #c93b37, #b30326",
    RdBu_r: "#053061, #165190, #2971b1, #3f8dc0, #6bacd0, #9ac9e0, #c2ddeb, #dfecf2, #f7f6f6, #fae4d7, #faceb6, #f4aa88, #e58368, #d05447, #bb2a33, #930e26, #67001f",
    viridis: "#440154, #47186a, #472c7b, #424085, #3a528b, #32628d, #2c728e, #26818e, #20908c, #1e9f88, #27ad80, #3ebc73, #5bc862, #83d34b, #aadb32, #d7e219, #fde724",
    inferno: "#000003, #0a0723, #200c4a, #3c0965, #570f6d, #70196e, #892269, #a32b61, #bb3754, #d14643, #e35832, #f1721d, #f98c09, #fbac10, #f8c931, #f1e968, #fcfea4",
    plasma: "#0c0786, #310496, #4c02a1, #6500a7, #7e03a7, #9511a1, #a92395, #bb3586, #cb4777, #d95969, #e56b5c, #f0804d, #f79341, #fcac32, #fdc328, #f8df24, #eff821",
    hot: "#0a0000, #340000, #5e0000, #880000, #b20000, #dc0000, #ff0700, #ff3100, #ff5b00, #ff8500, #ffac00, #ffd900, #ffff02, #ffff45, #ffff80, #ffffc3, #ffffff",
    Blues: "#f7fbff, #eaf2fa, #ddeaf6, #d1e2f2, #c5daee, #b1d2e7, #9dc9e0, #83bbdb, #6aadd5, #559fcd, #4292c6, #3080bd, #2171b5, #1360a7, #08519c, #083f82, #08306b",
    cividis: "#00224d, #002d69, #1a386f, #31436c, #434e6b, #52596c, #61646f, #6e7073, #7c7b78, #8b8778, #9a9376, #aba072, #baac6c, #ccbb63, #dcc858, #efd846, #fde737",
    turbo: "#30123b, #4040a1, #466be3, #4193fe, #28bbeb, #17dcc2, #32f197, #6dfd62, #a4fc3b, #cdeb34, #ecd139, #fdab33, #fb8022, #ea500d, #d23005, #a91501, #7a0402",
    jet: "#00007f, #0000c8, #0000ff, #0040ff, #0080ff, #00c0ff, #15ffe1, #49ffad, #7cff79, #b0ff46, #e0ff15, #ffcf00, #ff9800, #ff5900, #ff2100, #c30000, #7f0000",
  };
  const options = {
    Pressure: ["coolwarm", "RdBu_r", "viridis", "turbo", "jet"],
    Temperature: ["inferno", "plasma", "hot", "turbo", "jet"],
    "Fill fraction": ["Blues", "cividis", "turbo", "jet"],
  };
  const storageKey = "panta.prototype.resultColormaps";

  function preferencesFor(value) {
    return Object.fromEntries(Object.entries(options).map(([field, choices]) => [
      field, choices.includes(value?.[field]) ? value[field] : choices[0],
    ]));
  }

  function read() {
    try {
      return preferencesFor(JSON.parse(localStorage.getItem(storageKey)));
    } catch {
      return preferencesFor(null);
    }
  }

  function save(preferences) {
    localStorage.setItem(storageKey, JSON.stringify(preferencesFor(preferences)));
  }

  return { options, colors, storageKey, read, save };
})();
