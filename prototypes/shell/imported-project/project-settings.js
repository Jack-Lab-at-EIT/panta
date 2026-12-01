// 导入零件的分析序列、材料与工艺表单，仅在工程原型中加载。
const partSettings = new Map();
const defaultProfile = [{ duration: 0, pressure: 100 }, { duration: 10, pressure: 100 }];
function settingsForPart() {
  const part = document.querySelector('.document-tab-select[aria-selected="true"]')?.dataset.documentId;
  if (!partSettings.has(part)) {
    partSettings.set(part, { sequence: 'Fill', material: false, fill: null, gate: null, profile: defaultProfile });
  }
  return partSettings.get(part);
}

function configuredGateCount() {
  return Number(settingsForPart().gate?.numberOfGates ?? 1);
}

function configuredFillSettings() {
  return settingsForPart().fill;
}

function notifySettingsChange() {
  updateProcessAvailability();
  document.dispatchEvent(new Event("panta-plan-settings-changed"));
}

const analysisSequenceOptions = document.querySelector("[data-analysis-sequence-options]");
const analysisSequenceLabel = document.querySelector('[data-analysis-sequence-current]');
analysisSequenceOptions?.addEventListener("change", () => {
  document.querySelector("[data-analysis-sequence-candidate]").textContent = analysisSequenceOptions.value;
});
document.querySelector("[data-analysis-sequence-accept]")?.addEventListener("click", () => {
  settingsForPart().sequence = analysisSequenceOptions.value;
  analysisSequenceLabel.textContent = analysisSequenceOptions.value;
  notifySettingsChange();
  closeDialog(document.querySelector('[data-dialog-panel="analysis-sequence"]'));
});
const materialDialog = document.querySelector('[data-dialog-panel="material"]');
const materialDetails = materialDialog?.querySelector('[data-material-details]');
function updateMaterialMode() {
  const specific = materialDialog.querySelector('[data-material-mode]:checked').value === 'specific';
  materialDialog.querySelector('[data-material-common]').disabled = specific;
  materialDialog.querySelectorAll('[data-material-specific]').forEach((field) => { field.disabled = !specific; });
}
function resetMaterialDialog() {
  materialDialog.querySelector('[data-material-mode][value="common"]').checked = true;
  updateMaterialMode();
  materialDialog.querySelector('#material-properties').hidden = true;
  materialDetails.setAttribute('aria-expanded', 'false');
}
materialDialog?.querySelectorAll('[data-material-mode]').forEach((mode) => mode.addEventListener('change', updateMaterialMode));
materialDetails?.addEventListener('click', () => {
  const properties = materialDialog.querySelector('#material-properties');
  properties.hidden = !properties.hidden;
  materialDetails.setAttribute('aria-expanded', String(!properties.hidden));
});
materialDialog?.querySelector('[data-material-accept]')?.addEventListener('click', () => {
  settingsForPart().material = true;
  updateMaterialSummary();
  closeDialog(materialDialog);
});
function updateMaterialSummary() {
  const confirmed = settingsForPart().material;
  document.querySelector('[data-material-current]').textContent = confirmed ? 'PP — 25% mineral filler' : 'Material Data';
  document.querySelector('[data-material-status]').dataset.completed = String(confirmed);
}

// 两层编辑各持有草稿，确认子弹窗后才更新父级，确认父级后才更新演示状态。
const processDialog = document.querySelector('[data-dialog-panel="process-settings"]');
const processForm = processDialog?.querySelector('[data-process-form]');
const gateLocationDialog = document.querySelector('[data-dialog-panel="gate-location-settings"]');
const gateLocationForm = gateLocationDialog?.querySelector('[data-gate-location-form]');
const profileDialog = document.querySelector('[data-dialog-panel="holding-profile"]');
const profileForm = profileDialog?.querySelector('[data-profile-form]');
const profileRows = profileDialog?.querySelector('[data-profile-rows]');
let processProfile = defaultProfile;

function readForm(form) {
  return Object.fromEntries([...form.elements].filter(field => field.name)
    .map(field => [field.name, field.type === 'checkbox' ? field.checked : field.value]));
}

function setForm(form, settings) {
  form.reset();
  for (const [name, value] of Object.entries(settings ?? {})) {
    const field = form.elements.namedItem(name);
    if (field.type === 'checkbox') field.checked = value;
    else field.value = value;
  }
}

function resetProcessDialog() {
  const settings = settingsForPart();
  setForm(processForm, settings.fill);
  processProfile = settings.profile;
  updateProfileSummary();
}
function updateProfileSummary() {
  const duration = processProfile.reduce((total, point) => total + point.duration, 0);
  const pressures = processProfile.map((point) => point.pressure);
  const min = Math.min(...pressures);
  const max = Math.max(...pressures);
  processDialog.querySelector('[data-profile-summary]').textContent = `${min === max ? min : `${min}–${max}`}% filling pressure · ${duration} s`;
}
function appendProfileRow(point) {
  const row = document.createElement('tr');
  row.innerHTML = `<td></td><td><input type="number" min="0" step="any" data-profile-duration required></td><td><input type="number" min="0" max="200" step="any" data-profile-pressure required></td><td><button type="button" data-profile-remove aria-label="Remove step">×</button></td>`;
  row.querySelector('[data-profile-duration]').value = point.duration;
  row.querySelector('[data-profile-pressure]').value = point.pressure;
  row.querySelector('[data-profile-remove]').addEventListener('click', () => {
    row.remove();
    updateProfileRows();
  });
  profileRows.append(row);
  updateProfileRows();
}
function updateProfileRows() {
  validateProfileRows();
  [...profileRows.children].forEach((row, index) => {
    row.cells[0].textContent = index + 1;
    row.querySelector('[data-profile-duration]').setAttribute('aria-label', `Step ${index + 1} duration in seconds`);
    row.querySelector('[data-profile-pressure]').setAttribute('aria-label', `Step ${index + 1} filling pressure in percent`);
    row.querySelector('button').disabled = profileRows.children.length <= 3;
  });
  updateProfilePlot();
}
function validateProfileRows() {
  [...profileRows.children].forEach((row) => {
    const duration = row.querySelector('[data-profile-duration]');
    const pressure = row.querySelector('[data-profile-pressure]');
    const occupied = duration.value !== '' || pressure.value !== '';
    duration.required = occupied;
    pressure.required = occupied;
    duration.setCustomValidity('');
  });
  const occupied = [...profileRows.children].some((row) => row.querySelector('input').value !== '' || row.querySelector('[data-profile-pressure]').value !== '');
  if (!occupied) profileRows.querySelector('input').setCustomValidity('Enter at least one profile step.');
}
function readProfile() {
  return [...profileRows.children].filter((row) => row.querySelector('[data-profile-duration]').value !== '' || row.querySelector('[data-profile-pressure]').value !== '').map((row) => ({
    duration: row.querySelector('[data-profile-duration]').valueAsNumber,
    pressure: row.querySelector('[data-profile-pressure]').valueAsNumber,
  }));
}
function resetProfileDialog() {
  profileRows.replaceChildren();
  processProfile.forEach(appendProfileRow);
  if (profileRows.children.length < 3) {
    while (profileRows.children.length < 3) appendProfileRow({ duration: '', pressure: '' });
  }
  profileDialog.querySelector('#profile-plot').hidden = true;
  profileDialog.querySelector('[data-profile-plot]').setAttribute('aria-expanded', 'false');
}
function updateProfilePlot() {
  const points = readProfile();
  const line = profileDialog.querySelector('[data-profile-line]');
  if (!points.every((point) => Number.isFinite(point.duration) && point.duration >= 0 && Number.isFinite(point.pressure) && point.pressure >= 0 && point.pressure <= 200)) {
    line.removeAttribute('points');
    profileDialog.querySelector('[data-profile-end-time]').textContent = '';
    return;
  }
  const total = points.reduce((sum, point) => sum + point.duration, 0);
  let time = 0;
  line.setAttribute('points', points.map((point) => {
    time += point.duration;
    return `${40 + time / (total || 1) * 385},${120 - point.pressure / 200 * 110}`;
  }).join(' '));
  profileDialog.querySelector('[data-profile-end-time]').textContent = `${total} s`;
}
profileRows?.addEventListener('input', () => {
  validateProfileRows();
  updateProfilePlot();
});
profileDialog?.querySelector('[data-profile-add]').addEventListener('click', () => {
  appendProfileRow({ duration: '', pressure: '' });
  profileRows.lastElementChild.querySelector('input').focus();
});
profileDialog?.querySelector('[data-profile-plot]').addEventListener('click', (event) => {
  const plot = profileDialog.querySelector('#profile-plot');
  plot.hidden = !plot.hidden;
  event.currentTarget.setAttribute('aria-expanded', String(!plot.hidden));
  updateProfilePlot();
});
profileForm?.addEventListener('submit', (event) => {
  event.preventDefault();
  processProfile = readProfile();
  updateProfileSummary();
  closeDialog(profileDialog);
});
processForm?.addEventListener('submit', (event) => {
  event.preventDefault();
  const settings = settingsForPart();
  settings.fill = readForm(processForm);
  settings.profile = processProfile;
  notifySettingsChange();
  closeDialog(processDialog);
});
gateLocationForm?.addEventListener('submit', (event) => {
  event.preventDefault();
  settingsForPart().gate = readForm(gateLocationForm);
  notifySettingsChange();
  closeDialog(gateLocationDialog);
});
function updateProcessAvailability() {
  const sequence = document.querySelector('[data-analysis-sequence-current]')?.textContent;
  const available = sequence === 'Fill' || sequence === 'Gate Location';
  const settings = settingsForPart();
  const confirmed = sequence === 'Fill' ? settings.fill : sequence === 'Gate Location' ? settings.gate : null;
  document.querySelector('[data-process-current]').textContent = `Process Settings (${confirmed ? 'Custom' : 'Default'})`;
  document.querySelector('[data-process-status]').dataset.completed = String(Boolean(confirmed));
  document.querySelectorAll('[data-dialog="process-settings"]').forEach((button) => {
    button.disabled = !available;
    button.title = available ? '' : 'Process settings for this analysis sequence are not included in this preview.';
  });
}
document.addEventListener('panta-dialog-request', event => {
  switch (event.detail) {
    case 'analysis-sequence':
      analysisSequenceOptions.value = document.querySelector('[data-analysis-sequence-current]').textContent;
      document.querySelector('[data-analysis-sequence-candidate]').textContent = analysisSequenceOptions.value;
      break;
    case 'material':
      resetMaterialDialog();
      break;
    case 'process-settings':
      if (document.querySelector('[data-analysis-sequence-current]').textContent === 'Gate Location') {
        setForm(gateLocationForm, settingsForPart().gate);
        event.preventDefault();
        openDialog(gateLocationDialog);
      } else {
        resetProcessDialog();
      }
      break;
    case 'holding-profile':
      resetProfileDialog();
      break;
  }
});
document.addEventListener('panta-document-activated', () => {
  analysisSequenceLabel.textContent = settingsForPart().sequence;
  updateMaterialSummary();
  updateProcessAvailability();
});
updateProcessAvailability();
