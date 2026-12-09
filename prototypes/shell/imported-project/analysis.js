// 桌面的分析结果与日志是独立状态。示例数据只用于预览页面。
(() => {
  const $ = selector => document.querySelector(selector);
  const all = selector => [...document.querySelectorAll(selector)];
  const fixture = new URLSearchParams(location.search);
  const sequenceLabel = $("[data-analysis-sequence-current]");
  const logDock = $("#analysis-log-dock");
  const runSelect = $("[data-log-run]");
  const logTabs = $(".analysis-log-tabs");
  const logText = $("[data-log-text]");
  const resultTree = $("[data-analysis-results]");
  const historyBox = $("[data-result-history]");
  const historySelect = $("#result-history-run");
  const historyError = $("[data-result-history-error]");
  const gateSurface = $("[data-gate-surface]");
  const gates = $("[data-gate-markers]");
  const gateTriggers = all("[data-gate-open]");
  const logToggles = all("[data-logs-toggle]");
  const analyzeButtons = all("[data-preview-analyze]");
  const meshTypeControl = $("#analysis-mesh-type");
  const ribbonMeshType = $("#ribbon-analysis-mesh-type");
  ribbonMeshType.replaceChildren(...Array.from(meshTypeControl.options, option => option.cloneNode(true)));
  const meshTypeControls = [meshTypeControl, ribbonMeshType];
  const meshSource = $("#analysis-mesh-source");
  const meshGenerate = $("[data-mesh-generate]");
  const meshPreviews = all("[data-mesh-preview]");
  const meshSummary = $("#mesh-summary");
  const meshSummaryJump = $("[data-mesh-summary-jump]");
  const candidateSection = $("[data-gate-candidates]");
  const candidateList = $("[data-gate-candidate-list]");
  const status = $(".statusbar");
  const model = $("[data-fill-model]");
  const scene = model.closest("[data-document-view]");
  const bar = $("[data-fill-colorbar]");
  const timeline = $("[data-fill-timeline]");
  const timeLabel = $(".results-time-display");
  const playbackButtons = all("[data-fill-playback]");
  const fillDefaults = Object.fromEntries([...$('[data-process-form]').elements]
    .filter(field => field.name)
    .map(field => [field.name, field.defaultValue]));

  const fields = {
    "Fill fraction": { unit: "%", min: 0, max: 100 },
    "Pressure": { unit: "MPa", min: 0, max: 12 },
    "Temperature": { unit: "°C", min: 40, max: 220 },
  };
  const finalFrame = 12;
  timeline.max = finalFrame;
  const parts = new Map();
  let active = null;
  let sequence = sequenceLabel.textContent;
  let job = null;
  let displayed = null;
  let gateTrigger = null;
  let reviewing = null;
  let gateError = "";
  let activeCategory = "Analysis Log";
  let logTrigger = null;
  let playback = null;

  function currentPart() {
    const id = $(".document-tab-select[aria-selected='true']")?.dataset.documentId;
    if (!id || id === "welcome") return null;
    if (!parts.has(id)) {
      const ready = id === "import-1" && ["mesh-ready", "pick-gate", "fill-colorbar", "mesh-revisions", "result-history"].some(key => fixture.has(key));
      const source = id === "import-1" ? fixture.get("source") ?? (fixture.has("external-result") ? "volume" : "stl") : "stl";
      parts.set(id, {
        id, runs: [], selectedRun: null, selectedHistory: null, inlet: null,
        source, meshType: ready ? "Solid 3D" : "",
        mesh: source === "volume" ? { revision: 1, tetrahedra: 48 } : ready ? { revision: 3, tetrahedra: 28227 } : null,
      });
    }
    return parts.get(id);
  }

  const supported = () => active && ["Fill", "Gate Location"].includes(sequence);
  const canSetGate = () => active?.meshType === "Solid 3D" && supported() && !job;
  const isRepairExample = () => fixture.has("repair-example") && active?.id === "import-1";
  const canEditMesh = () => active && active.id !== "section-example" && !isRepairExample() && !job && !gateTrigger;
  const canGenerateVolume = () => ["stl", "cad"].includes(active?.source);
  const canSelectMeshType = () => {
    if (!active || active.id === "section-example" || job || gateTrigger) return false;
    if (!isRepairExample()) return canGenerateVolume() || active.source === "volume";
    return ["closed", "stl"].includes(fixture.get("repair-example"))
      || $('[data-import-id="import-1"]').dataset.repairAssetReady === "true";
  };
  const canGenerateMesh = () => canEditMesh() && canGenerateVolume() && active.meshType === "Solid 3D";
  const boundInlet = () => active?.inlet && active.mesh && active.inlet.revision === active.mesh.revision;
  const candidates = () => reviewing ?? active?.runs.findLast(run => run.candidates && run.revision === active.mesh?.revision);
  const isFillBusy = () => job?.part === active && job.run.kind === "fill";
  const canStop = () => isFillBusy() && job.run.state !== "Saving run status";
  const selectedRun = () => active?.selectedRun;

  function analyzeReason() {
    if (!active) return "Open a part to start an analysis.";
    if (isRepairExample()) return "This geometry repair example does not run analysis.";
    if (["surface", "cad-surface"].includes(active.source)) return "This part has a surface mesh only.";
    if (!active.meshType) return "Choose an analysis mesh type in Mesh.";
    if (!supported()) return "This analysis sequence is not supported.";
    if (job) return "Wait for the active operation to finish.";
    if (gateTrigger) return "Set the injection location or exit picking before analysis.";
    if (!active.mesh) return "A Solid 3D volume mesh must be assigned to this part.";
    if (sequence === "Gate Location") return configuredGateCount() === 1 ? "" : "Gate Location currently supports one gate.";
    return boundInlet() ? "" : "Set an injection location on the current mesh before analysis.";
  }

  function renderTasks() {
    const reason = canStop() ? "" : analyzeReason();
    const disabled = isFillBusy() ? !canStop() : Boolean(reason);
    const actionLabel = isFillBusy() ? "Stop analysis" : "Analyze";
    analyzeButtons.forEach(button => {
      button.querySelector("[data-analysis-action]").textContent = actionLabel;
      button.setAttribute("aria-label", actionLabel);
      button.disabled = disabled;
      button.title = disabled ? reason : "";
    });
    const hint = $("[data-analyze-hint]");
    hint.hidden = !active || !disabled || !reason;
    hint.textContent = reason;
    const meshNode = $("[data-section-mesh-description]");
    if (active && active.id !== "section-example") {
      const count = active.mesh ? ` · ${active.mesh.tetrahedra.toLocaleString()} tetrahedra` : "";
      meshNode.textContent = `Mesh (${active.meshType || "Not set"})${count}`;
    }
    ribbonMeshType.disabled = !canSelectMeshType();
    ribbonMeshType.value = active?.meshType ?? "";
    meshTypeControl.disabled = ribbonMeshType.disabled;
    meshTypeControl.value = ribbonMeshType.value;
    $("[data-ribbon-mesh-type-label]").textContent = active?.meshType || "Mesh Type";
    $("[data-ribbon-mesh-type-icon]").setAttribute("href", active?.meshType === "Solid 3D" ? "#i-ribbon-solid-3d" : "#i-ribbon-mesh");
    const sourceDescriptions = {
      volume: "Imported volume mesh",
      surface: "Imported surface mesh · 3D analysis unavailable",
      "cad-surface": "Tessellated STEP · No solid geometry",
      cad: "Closed solid · Ready to mesh",
      stl: "Imported triangle surface",
    };
    if (isRepairExample()) {
      meshSource.hidden = true;
      document.dispatchEvent(new Event("panta-analysis-mesh-type-changed"));
    } else {
      meshSource.textContent = active ? sourceDescriptions[active.source] ?? "" : "";
      meshSource.hidden = !meshSource.textContent;
      meshGenerate.disabled = !canGenerateMesh();
      meshPreviews.forEach(button => { button.disabled = !canEditMesh() || !active?.mesh; });
      meshSummaryJump.disabled = !active?.mesh;
      meshSummary.hidden = meshSummaryJump.disabled;
      $("[data-mesh-saved]").textContent = active?.mesh ? `Volume mesh · ${active.mesh.tetrahedra.toLocaleString()} tetrahedra` : "";
      $("#global-edge-length").disabled = !canEditMesh() || !canGenerateVolume();
      $("[data-mesh-length]").hidden = !canGenerateVolume();
    }
    $("[data-gate-task-label]").textContent = boundInlet() ? "Injection Location (Set)" : "Set Injection Locations...";
    $("[data-gate-status]").dataset.completed = String(Boolean(boundInlet()));
    gateTriggers.forEach(button => {
      button.disabled = !canSetGate();
      button.setAttribute("aria-pressed", String(Boolean(gateTrigger)));
    });
    gateSurface.hidden = !gateTrigger;
    const pickingHint = gateTrigger ? "Click the cavity surface to set the injection location. Esc to cancel." : "";
    status.textContent = gateError || pickingHint || (active ? reason : "") || "Ready";
  }

  function setLogsVisible(visible) {
    logDock.hidden = !visible;
    logToggles.forEach(button => button.setAttribute("aria-expanded", String(visible)));
  }

  function renderLog() {
    const run = selectedRun();
    const tabs = [...logTabs.children];
    const selected = tabs.find(button => button.dataset.category === activeCategory) ?? tabs[0];
    for (const tab of tabs) {
      tab.setAttribute("aria-selected", String(tab === selected));
      tab.tabIndex = tab === selected ? 0 : -1;
    }
    logText.parentElement.setAttribute("aria-labelledby", selected.id);
    if (!run) {
      logText.textContent = "No analysis logs yet.";
    } else if (selected.dataset.category === "Files") {
      logText.textContent = run.directory ?? "";
    } else {
      const now = run.finished ?? Date.now();
      const stamp = value => new Date(value).toLocaleString("sv-SE");
      const log = [run.state, `Started ${stamp(run.started)} · Elapsed ${((now - run.started) / 1000).toFixed(1)} s`];
      if (run.finished) log.push(`Finished ${stamp(run.finished)}`);
      if (run.details) log.push("", run.details);
      if (run.target !== undefined) {
        log.push("", "Run parameters", run.parameters);
        if (run.filled !== undefined) {
          log.push("", `Simulation time and fill · ${run.simulationTime.toFixed(3)} s · ${run.filled.toFixed(1)}%`,
            `Fill progress · ${(run.filled / run.target * 100).toFixed(1)}% of the ${run.target}% target`);
        }
      }
      logText.textContent = log.join("\n");
    }
  }

  function renderRuns() {
    const runs = active?.runs ?? [];
    const run = selectedRun();
    runSelect.replaceChildren(...(runs.length ? runs.map((item, index) => new Option(`Run ${index + 1}`, index)) : [new Option("No runs", "")]));
    runSelect.disabled = !run;
    if (run) runSelect.selectedIndex = runs.indexOf(run);
    const categories = run?.kind === "mesh" ? ["Mesh Log"] : run ? ["Analysis Log", "Files"] : ["Mesh Log", "Analysis Log"];
    logTabs.replaceChildren(...categories.map((label, index) => {
      const tab = document.createElement("button");
      tab.type = "button";
      tab.id = `analysis-log-tab-${index}`;
      tab.className = "analysis-log-tab";
      tab.dataset.category = label;
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-controls", "analysis-log-content");
      tab.textContent = label;
      return tab;
    }));
    $("[data-logs-label]").textContent = runs.length ? `Logs (${runs.length})` : "Logs";
    renderLog();
    renderResults();
  }

  function treeGroup(label, icon) {
    const group = document.createElement("details");
    group.open = true;
    const title = document.createElement("summary");
    title.append(createIcon(icon), document.createTextNode(label));
    const children = document.createElement("div");
    children.className = "result-children";
    group.append(title, children);
    return { group, children };
  }

  function renderResults() {
    const history = active?.runs.filter(run => run.kind === "fill" && (run.state === "Completed" || run.historyError)) ?? [];
    const useHistory = fixture.has("result-history") && history.length > 0;
    const run = useHistory ? active.selectedHistory ?? history.findLast(item => !item.historyError) ?? history.at(-1) : selectedRun();
    historyBox.hidden = !useHistory;
    if (useHistory) {
      historySelect.replaceChildren(...history.map((item, index) => {
        const timestamp = new Date(item.started).toLocaleString("sv-SE");
        const status = item.historyError ? "Unavailable" : "Completed";
        return new Option(`${timestamp} · Mesh r${item.revision} · ${status}`, index);
      }));
      historySelect.selectedIndex = history.indexOf(run);
      historySelect.onchange = () => {
        active.selectedHistory = history[historySelect.selectedIndex];
        clearDisplayedResult();
        refresh();
      };
    }
    historyError.textContent = run?.historyError ?? "";
    historyError.hidden = !run?.historyError;
    const names = run?.historyError ? [] : run?.candidates ? ["Gate candidates"] : run?.kind === "fill" && run.state === "Completed" ? Object.keys(fields) : [];
    resultTree.replaceChildren();
    resultTree.hidden = !names.length;
    if (names.length === 0) return;
    const root = treeGroup("Results", "i-ribbon-results");
    const folder = treeGroup(run.kind === "gate" ? "Gate Location" : "Flow", "i-project-folder");
    for (const name of names) {
      const label = document.createElement("label");
      label.className = "analysis-result-item";
      const input = document.createElement("input");
      input.type = "radio";
      input.name = "analysis-result";
      input.checked = run.selectedResult === name;
      input.disabled = Boolean(gateTrigger) || (run.kind === "gate" && (run.revision !== active.mesh?.revision || !canSetGate()));
      input.addEventListener("click", () => {
        run.selectedResult = name;
        if (run.kind === "gate") {
          clearDisplayedResult();
          reviewing = run;
          renderPlayback();
          renderGateMarkers();
          candidateSection.scrollIntoView({block: "nearest"});
        } else {
          pause();
          displayed = { field: name, frame: finalFrame, revision: run.revision };
          refreshResultColors();
          $("[data-ribbon-tab='results']").click();
          renderPlayback();
          renderGateMarkers();
        }
      });
      label.append(input, document.createTextNode(name));
      folder.children.append(label);
    }
    root.children.append(folder.group);
    resultTree.append(root.group);
  }

  function pause() {
    clearInterval(playback);
    playback = null;
  }

  function refreshResultColors() {
    if (!displayed) return;
    const selected = userPreferences.read()[displayed.field];
    scene.style.setProperty("--fill-colors", resultColormaps.colors[selected]);
  }

  function renderPlayback() {
    const field = displayed && fields[displayed.field];
    const hasFill = active?.runs.some(run => run.kind === "fill" && run.state === "Completed");
    const meshPreview = scene.classList.contains("is-volume-preview") ||
      scene.querySelector(".mesh-revision-preview:not([hidden]), .section-demo-model:not([hidden]), [data-repair-overlay]:not([hidden])");
    const showModel = Boolean(field || (hasFill && !gateTrigger && !reviewing && !meshPreview));
    model.hidden = !showModel;
    scene.classList.toggle("is-fill-result", showModel);
    bar.hidden = !field;
    timeline.disabled = !field;
    timeLabel.textContent = field ? `${(displayed.frame * 0.1).toFixed(3)} s` : "";
    playbackButtons.forEach(button => { button.disabled = !field; });
    model.style.setProperty("--fill-position", field ? `${displayed.frame / finalFrame * 100}%` : "0%");
    if (!field) return;
    timeline.value = displayed.frame;
    bar.querySelector("strong").textContent = displayed.field;
    bar.querySelector("[data-fill-unit]").textContent = `(${field.unit})`;
    const meshRevision = bar.querySelector("[data-fill-mesh-revision]");
    meshRevision.hidden = !fixture.has("result-history") || !displayed.revision;
    meshRevision.textContent = meshRevision.hidden ? "" : `Mesh r${displayed.revision}`;
    bar.querySelectorAll("li").forEach((tick, index) => {
      tick.textContent = field.max - index * (field.max - field.min) / 4;
    });
  }

  function clearDisplayedResult() {
    pause();
    displayed = null;
  }

  function seek(frame) {
    if (!displayed) return;
    displayed.frame = Math.max(0, Math.min(finalFrame, frame));
    renderPlayback();
  }

  function renderGateMarkers() {
    const run = candidates();
    candidateSection.hidden = !run;
    candidateList.replaceChildren();
    gates.replaceChildren();
    if (!active) return;
    const selected = active.inlet;
    if (!displayed) {
      reviewing?.candidates.forEach((point, index) => {
        const marker = document.createElement("button");
        marker.type = "button";
        marker.className = "gate-pin";
        marker.disabled = !canSetGate() || Boolean(gateTrigger);
        marker.setAttribute("aria-label", `Gate candidate ${index + 1}`);
        marker.setAttribute("aria-pressed", String(selected?.point === point));
        marker.style.left = `${point[0] * 100}%`;
        marker.style.top = `${point[1] * 100}%`;
        marker.addEventListener("click", () => setCandidate(reviewing, point, index));
        gates.append(marker);
      });
      if (selected && !reviewing?.candidates.includes(selected.point)) {
        const marker = document.createElement("span");
        marker.className = "gate-pin";
        marker.setAttribute("role", "img");
        marker.setAttribute("aria-label", boundInlet() ? "Confirmed gate" : "Injection location");
        marker.style.left = `${selected.point[0] * 100}%`;
        marker.style.top = `${selected.point[1] * 100}%`;
        gates.append(marker);
      }
    }
    run?.candidates.forEach((point, index) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "inspector-row";
      button.append(createIcon("i-check"), document.createTextNode(`Candidate ${index + 1}`));
      button.disabled = !canSetGate() || Boolean(gateTrigger);
      button.setAttribute("aria-pressed", String(selected?.point === point));
      button.addEventListener("click", () => setCandidate(run, point, index));
      candidateList.append(button);
    });
  }

  function setCandidate(run, point, index) {
    if (!run || !canSetGate() || gateTrigger || run.revision !== active.mesh?.revision) return;
    reviewing = run;
    applyInlet(point);
    candidateList.children[index]?.focus({preventScroll: true});
  }

  function applyInlet(point) {
    active.inlet = { point, revision: active.mesh?.revision };
    clearDisplayedResult();
    exitPicking();
  }

  function exitPicking() {
    const trigger = gateTrigger;
    gateTrigger = null;
    gateError = "";
    refresh();
    trigger?.focus({preventScroll: true});
  }

  function refresh() {
    renderTasks();
    renderRuns();
    renderPlayback();
    renderGateMarkers();
  }

  function addRun(part, kind, state, details = "") {
    const run = { kind, state, details, started: Date.now(), revision: part.mesh?.revision };
    if (kind === "fill") run.directory = `runs/fill/${part.id}/run-${part.runs.length + 1}`;
    part.runs.push(run);
    part.selectedRun = run;
    activeCategory = kind === "mesh" ? "Mesh Log" : "Analysis Log";
    setLogsVisible(true);
    return run;
  }

  function finishJob(state, details) {
    const { part, run, timer } = job;
    clearInterval(timer);
    job = null;
    run.state = state;
    run.details = details;
    run.finished = Date.now();
    if (run.kind === "gate" && state === "Completed") {
      run.candidates = [[0.25, 0.32], [0.73, 0.68], [0.42, 0.78]];
      if (part === active && canSetGate()) reviewing = run;
    }
    refresh();
  }

  function analyze() {
    if (canStop()) {
      finishJob("Stopped", "Fill analysis was stopped.");
      return;
    }
    if (analyzeReason()) return;
    clearDisplayedResult();
    reviewing = null;
    if (sequence === "Gate Location") {
      const run = addRun(active, "gate", "Finding gate candidates");
      run.revision = active.mesh.revision;
      job = { part: active, run, timer: setTimeout(() => finishJob("Completed", "3 gate candidates ranked by flow path length."), 250) };
    } else {
      const run = addRun(active, "fill", "Preparing");
      const settings = configuredFillSettings() ?? fillDefaults;
      run.target = Number(settings.switchVolume);
      run.parameters = `Melt ${settings.meltTemperature} °C · Mold ${settings.moldTemperature} °C · Flow ${settings.flowRate} cm³/s · Fill target ${run.target}%`;
      const invalidInput = fixture.get("fill") === "failed" || run.target <= 0 || Number(settings.flowRate) <= 0 ||
        Number(settings.meltTemperature) <= -273.15 || Number(settings.moldTemperature) <= -273.15;
      const stages = ["Checking input", "Running", "Running", "Running", "Validating results", "Saving run status"];
      let step = 0;
      const timer = setInterval(() => {
        if (step === 1 && invalidInput) {
          finishJob("Failed", "Input check failed. Review the mesh and injection boundary.");
          return;
        }
        if (step === stages.length) {
          finishJob("Completed", "");
          return;
        }
        run.state = stages[step];
        if (step > 0) {
          run.filled = run.target * Math.min(step, 4) / 4;
          run.simulationTime = Math.min(step, 4) * 0.3;
        }
        ++step;
        renderTasks();
        renderLog();
      }, 400);
      job = { part: active, run, timer };
    }
    logTrigger = $("[data-logs-toggle].inspector-row");
    refresh();
  }

  function activatePart() {
    const part = currentPart();
    if (part === active) {
      renderTasks();
      return;
    }
    active = part;
    gateTrigger = null;
    gateError = "";
    reviewing = null;
    clearDisplayedResult();
    sequence = sequenceLabel.textContent;
    if (active) active.selectedRun = active.runs.at(-1) ?? null;
    refresh();
  }

  gateTriggers.forEach(button => button.addEventListener("click", () => {
    if (gateTrigger) {
      exitPicking();
    } else if (canSetGate()) {
      gateTrigger = button;
      reviewing = null;
      clearDisplayedResult();
      refresh();
      gateSurface.focus({preventScroll: true});
    }
  }));
  gateSurface.addEventListener("click", event => {
    if (!gateTrigger) return;
    const point = event.detail === 0 ? [0.22, 0.65] : [event.offsetX / gateSurface.clientWidth, event.offsetY / gateSurface.clientHeight];
    const [x, y] = point;
    if (((x - 0.50) / 0.19) ** 2 + ((y - 0.45) / 0.22) ** 2 < 1) {
      gateError = "Choose a point on the cavity surface. Esc to cancel.";
      renderTasks();
    } else {
      applyInlet(point);
    }
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape" && gateTrigger && !event.defaultPrevented) exitPicking();
  });

  logToggles.forEach(button => button.addEventListener("click", () => {
    logTrigger = button;
    setLogsVisible(logDock.hidden);
    if (!logDock.hidden) logTabs.querySelector("[aria-selected='true']")?.focus();
  }));
  $("[data-logs-close]").addEventListener("click", () => {
    setLogsVisible(false);
    logTrigger?.focus();
  });
  runSelect.addEventListener("change", () => {
    if (!active) return;
    active.selectedRun = active.runs[runSelect.selectedIndex];
    renderRuns();
  });
  logTabs.addEventListener("click", event => {
    if (!event.target.dataset.category) return;
    activeCategory = event.target.dataset.category;
    renderLog();
  });
  logTabs.addEventListener("keydown", event => {
    const direction = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!direction && !["Home", "End"].includes(event.key)) return;
    const tabs = [...logTabs.children];
    const current = tabs.indexOf(document.activeElement);
    const next = event.key === "Home" ? 0 : event.key === "End" ? tabs.length - 1 : (current + direction + tabs.length) % tabs.length;
    event.preventDefault();
    tabs[next].click();
    tabs[next].focus();
  });
  timeline.addEventListener("input", () => { pause(); seek(Number(timeline.value)); });
  for (const button of playbackButtons) {
    button.addEventListener("click", () => {
      pause();
      const action = button.dataset.fillPlayback;
      if (action === "first" || action === "stop") seek(0);
      if (action === "last") seek(finalFrame);
      if (action === "play" && displayed) {
        if (displayed.frame === finalFrame) seek(0);
        playback = setInterval(() => {
          if (displayed.frame === finalFrame) pause();
          else seek(displayed.frame + 1);
        }, 140);
      }
    });
  }
  analyzeButtons.forEach(button => button.addEventListener("click", analyze));
  for (const control of meshTypeControls) {
    control.addEventListener("change", () => {
      if (canSelectMeshType() && control.value === "Solid 3D") {
        active.meshType = control.value;
      }
      renderTasks();
    });
  }
  window.addEventListener("storage", event => {
    if (event.key === userPreferences.storageKey || event.key === null) refreshResultColors();
  });
  window.addEventListener("focus", refreshResultColors);
  document.addEventListener("panta-plan-settings-changed", () => {
    if (sequence !== sequenceLabel.textContent) {
      sequence = sequenceLabel.textContent;
      gateTrigger = null;
      gateError = "";
      reviewing = null;
    }
    refresh();
  });
  document.addEventListener("panta-document-activated", activatePart);
  document.addEventListener("panta-geometry-sources-changed", renderTasks);
  document.addEventListener("panta-show-source-geometry", () => {
    reviewing = null;
    clearDisplayedResult();
    renderPlayback();
    renderGateMarkers();
  });
  document.addEventListener("panta-fill-mesh-revision", event => {
    const { partId, revision, tetrahedra } = event.detail;
    const part = partId ? parts.get(partId) : active;
    if (!part || (part.mesh?.revision === revision && part.mesh?.tetrahedra === tetrahedra)) return;
    part.mesh = { revision, tetrahedra };
    if (part === active) {
      reviewing = null;
      clearDisplayedResult();
      exitPicking();
    }
  });
  document.addEventListener("panta-volume-mesh-generated", event => {
    if (!canGenerateMesh()) return;
    const run = addRun(active, "mesh", "Volume mesh generated and assigned for analysis.", `Global edge length: ${event.detail.sizeMm} mm`);
    run.finished = Date.now();
    document.dispatchEvent(new CustomEvent("panta-fill-mesh-revision", {
      detail: { partId: active.id, revision: (active.mesh?.revision ?? 0) + 1, tetrahedra: 28227 },
    }));
    refresh();
  });

  if (fixture.has("fill-colorbar") || fixture.has("pick-gate") || fixture.has("result-history")) {
    $("[data-import-id='import-1']").click();
  }
  activatePart();
  if (active && fixture.has("result-history")) {
    const seed = Date.now() - 3600000;
    const old = addRun(active, "fill", "Completed");
    Object.assign(old, { revision: 2, started: seed, finished: seed + 120000 });
    const recent = addRun(active, "fill", "Completed");
    Object.assign(recent, { revision: 3, started: seed + 300000, finished: seed + 420000 });
    const unavailable = addRun(active, "fill", "Unavailable");
    Object.assign(unavailable, { revision: 4, started: seed + 600000, finished: seed + 720000, historyError: "A result frame is missing. This run cannot be played." });
    const mesh = addRun(active, "mesh", "Volume mesh generated and assigned for analysis.");
    mesh.finished = Date.now();
    active.mesh = { revision: 5, tetrahedra: 28227 };
  }
  if (active && fixture.has("fill-colorbar")) {
    active.inlet = { point: [0.25, 0.32], revision: active.mesh.revision };
    const run = addRun(active, "fill", "Completed");
    run.finished = run.started;
    run.target = 100;
    run.parameters = "Melt 200 °C · Mold 50 °C · Flow 16.06 cm³/s · Fill target 100%";
    run.filled = 100;
    run.simulationTime = 1.2;
    setLogsVisible(false);
  }
  refresh();
  if (fixture.has("pick-gate")) gateTriggers[0]?.click();
})();
