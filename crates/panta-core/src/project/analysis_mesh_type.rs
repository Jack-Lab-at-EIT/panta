//! 每个零件显式提交的分析网格类型与来源能力校验。
use super::import_volume_mesh::volume_assets_by_import;
use super::model::{MeshAssetRef, next_revision};
use super::plan_settings::validate_plan_target;
use super::storage::write_manifest;
use super::{ImportRecord, ProjectError, ProjectService, ProjectSnapshot, ProjectState};
use panta_file_exchange::import::ImportFormat;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const SOLID_3D_MESH_TYPE: &str = "solid-3d";

pub struct MeshTypeDefinition {
    pub id: &'static str,
    pub source_text: &'static str,
}

pub const MESH_TYPES: &[MeshTypeDefinition] = &[
    MeshTypeDefinition {
        id: SOLID_3D_MESH_TYPE,
        source_text: "Solid 3D",
    },
    MeshTypeDefinition {
        id: "dual-domain",
        source_text: "Dual Domain",
    },
    MeshTypeDefinition {
        id: "midplane",
        source_text: "Midplane",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum AnalysisMeshType {
    #[serde(rename = "solid-3d")]
    Solid3d,
}

impl AnalysisMeshType {
    fn id(self) -> &'static str {
        match self {
            Self::Solid3d => SOLID_3D_MESH_TYPE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MeshSource {
    DisplayOnly,
    Generatable,
    ImportedVolume,
}

pub(super) fn mesh_source<'a>(
    record: &ImportRecord,
    source: Option<&MeshAssetRef>,
    mut volumes: impl Iterator<Item = &'a MeshAssetRef>,
) -> MeshSource {
    let Some(source) = source else {
        return MeshSource::DisplayOnly;
    };
    match (record.format.as_str(), source.kind.as_str()) {
        ("stl", "surface") => MeshSource::Generatable,
        (format, "surface")
            if ImportFormat::is_geometry_id(format)
                && record.mesh_type == SOLID_3D_MESH_TYPE
                && source.geometry.is_some() =>
        {
            MeshSource::Generatable
        }
        (_, "indexed")
            if volumes.any(|asset| {
                asset.volume_import.as_ref().is_some_and(|origin| {
                    origin.reuses_indexed_source() && origin.matches_source(record, source)
                })
            }) =>
        {
            MeshSource::ImportedVolume
        }
        _ => MeshSource::DisplayOnly,
    }
}

pub(super) fn validate_mesh_types(
    imports: &[ImportRecord],
    mesh_assets: &BTreeMap<String, MeshAssetRef>,
    mesh_types: &BTreeMap<String, AnalysisMeshType>,
    repairs: &BTreeMap<String, BTreeMap<u32, super::geometry_repair::GeometryRepairRef>>,
) -> Result<(), ProjectError> {
    if mesh_types.is_empty() {
        return Ok(());
    }
    let imports: BTreeMap<_, _> = imports
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect();
    let volumes = volume_assets_by_import(mesh_assets);
    for part in mesh_types.keys() {
        if imports.get(part.as_str()).is_none_or(|record| {
            mesh_source(
                record,
                mesh_assets.get(&record.mesh_asset_id),
                volumes.get(part.as_str()).into_iter().flatten().copied(),
            ) == MeshSource::DisplayOnly
                && !has_repair_geometry(part, repairs)
        }) {
            return Err(ProjectError::ManifestInvalid(format!(
                "invalid analysis mesh type for {part}"
            )));
        }
    }
    Ok(())
}

impl ProjectService {
    pub fn analysis_mesh_type(&self, part: &str) -> Option<&'static str> {
        self.current
            .as_ref()?
            .analysis_mesh_types
            .get(part)
            .map(|kind| kind.id())
    }

    /// 对无界面的调用者提交选择，桌面通过后台工程命令复用同一事务。
    pub fn set_analysis_mesh_type(
        &mut self,
        expected_path: &Path,
        expected_revision: u64,
        import_id: &str,
        mesh_type: &str,
    ) -> Result<ProjectSnapshot, ProjectError> {
        self.ensure_project_writable()?;
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        self.current = Some(prepare_mesh_type(
            state,
            expected_path,
            expected_revision,
            import_id,
            mesh_type,
        )?);
        self.snapshot()
    }
}

pub(super) fn prepare_mesh_type(
    state: &ProjectState,
    expected_path: &Path,
    expected_revision: u64,
    import_id: &str,
    mesh_type: &str,
) -> Result<ProjectState, ProjectError> {
    let record = validate_plan_target(state, expected_path, expected_revision, import_id)?;
    if mesh_type != SOLID_3D_MESH_TYPE
        || mesh_source(
            record,
            state.mesh_assets.get(&record.mesh_asset_id),
            state.mesh_assets.values(),
        ) == MeshSource::DisplayOnly
            && !has_repair_geometry(import_id, &state.geometry_repairs)
    {
        return Err(ProjectError::CommandInvalid(
            "analysis mesh type is unavailable for this part".to_owned(),
        ));
    }
    let kind = AnalysisMeshType::Solid3d;
    let mut candidate = state.clone();
    if state.analysis_mesh_types.get(import_id) != Some(&kind) {
        candidate.revision = next_revision(candidate.revision)?;
        candidate
            .analysis_mesh_types
            .insert(import_id.to_owned(), kind);
        candidate.dirty = false;
        write_manifest(&mut candidate)?;
    }
    Ok(candidate)
}

pub(super) fn has_repair_geometry(
    part: &str,
    repairs: &BTreeMap<String, BTreeMap<u32, super::geometry_repair::GeometryRepairRef>>,
) -> bool {
    repairs.get(part).is_some_and(|entries| !entries.is_empty())
}
