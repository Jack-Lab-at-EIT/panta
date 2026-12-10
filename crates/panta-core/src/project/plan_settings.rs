//! 当前零件方案快照及配置命令的目标校验。
use super::analysis_mesh_type;
use super::analysis_sequence::{DEFAULT_SEQUENCE_ID, definition};
use super::{
    FillSettings, GateLocationSettings, ImportRecord, ProjectError, ProjectService, ProjectState,
    default_material,
};
use std::path::{Path, PathBuf};

/// 当前任务面板关联零件的轻量快照，复用会话已核验的来源资格。
#[derive(Debug, Clone, PartialEq)]
pub struct PlanSettings {
    pub project_path: PathBuf,
    pub revision: u64,
    pub import_id: String,
    pub mesh_type: String,
    pub can_select_solid_3d: bool,
    pub can_generate_volume_mesh: bool,
    /// 无法用离散体网格路径重划索引来源时的诊断代码。
    pub volume_mesh_blocked_reason: Option<&'static str>,
    pub sequence_id: String,
    pub sequence_source_text: String,
    pub material_id: String,
    pub material_source_text: String,
    pub fill_settings: FillSettings,
    pub fill_settings_confirmed: bool,
    pub gate_location_settings: GateLocationSettings,
    pub gate_location_settings_confirmed: bool,
}

impl ProjectService {
    /// 活动导入记录优先；Welcome / 空页签时展示最近导入记录。
    pub fn plan_settings(&self, preferred_import_id: &str) -> Option<PlanSettings> {
        let state = self.current.as_ref()?;
        let record = state
            .imports
            .iter()
            .find(|record| record.id == preferred_import_id)
            .or_else(|| state.imports.last())?;
        let sequence_id = state
            .analysis_sequences
            .get(&record.id)
            .map_or(DEFAULT_SEQUENCE_ID, String::as_str);
        let sequence = definition(sequence_id)?;
        let source = self.resolved_mesh_source(
            state,
            record,
            state.mesh_assets.get(&record.mesh_asset_id),
            None,
        );
        Some(PlanSettings {
            project_path: state.path.clone(),
            revision: state.revision,
            import_id: record.id.clone(),
            mesh_type: self
                .analysis_mesh_type(&record.id)
                .unwrap_or_default()
                .to_owned(),
            can_select_solid_3d: source.can_select_solid_3d()
                || analysis_mesh_type::has_repair_geometry(&record.id, &state.geometry_repairs),
            can_generate_volume_mesh: source.can_generate_volume_mesh(),
            volume_mesh_blocked_reason: source.volume_mesh_blocked_reason(),
            sequence_id: sequence.id.to_owned(),
            sequence_source_text: sequence.source_text.to_owned(),
            fill_settings: state
                .fill_settings
                .get(&record.id)
                .cloned()
                .unwrap_or_default(),
            fill_settings_confirmed: state.fill_settings.contains_key(&record.id),
            gate_location_settings: state
                .gate_location_settings
                .get(&record.id)
                .cloned()
                .unwrap_or_default(),
            gate_location_settings_confirmed: state.gate_location_settings.contains_key(&record.id),
            material_id: state.materials.get(&record.id).cloned().unwrap_or_default(),
            material_source_text: if state.materials.contains_key(&record.id) {
                default_material().ok()?.source_text.clone()
            } else {
                String::new()
            },
        })
    }

    pub(super) fn checked_plan_target(
        &self,
        expected_path: &Path,
        expected_revision: u64,
        import_id: &str,
    ) -> Result<&ProjectState, ProjectError> {
        self.ensure_project_writable()?;
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        validate_plan_target(state, expected_path, expected_revision, import_id)?;
        Ok(state)
    }
}

pub(super) fn validate_plan_target<'a>(
    state: &'a ProjectState,
    expected_path: &Path,
    expected_revision: u64,
    import_id: &str,
) -> Result<&'a ImportRecord, ProjectError> {
    if state.path != expected_path || state.revision != expected_revision {
        return Err(ProjectError::CommandInvalid(
            "plan settings changed".to_owned(),
        ));
    }
    state
        .imports
        .iter()
        .find(|record| record.id == import_id)
        .ok_or_else(|| ProjectError::ImportRecordMissing(import_id.to_owned()))
}
