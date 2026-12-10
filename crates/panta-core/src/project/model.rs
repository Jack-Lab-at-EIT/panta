//! 工程应用命令、状态与清单数据；不依赖 Qt、CXX 或命令行解析。
use super::analysis_mesh_type::AnalysisMeshType;
use super::{FillSettings, GateLocationSettings, ImportRecord, ProjectError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 可被工程服务接受的命令；扩展命令时必须增加对应行为与持久化测试。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectCommand {
    Open { path: PathBuf },
    Rename { name: String },
}

/// 提供给 UI/FFI 的工程值快照；path 标识主文件，不暴露可变会话状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSnapshot {
    pub path: PathBuf,
    pub name: String,
    pub revision: u64,
    pub dirty: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ProjectState {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) revision: u64,
    pub(super) dirty: bool,
    // 最近成功读取 / 提交的磁盘修订，与尚未保存的内存 revision 分开。
    pub(super) persisted_revision: Option<u64>,
    pub(super) imports: Vec<ImportRecord>,
    pub(super) mesh_assets: BTreeMap<String, MeshAssetRef>,
    pub(super) geometry_repairs:
        BTreeMap<String, BTreeMap<u32, super::geometry_repair::GeometryRepairRef>>,
    pub(super) analysis_sequences: BTreeMap<String, String>,
    pub(super) analysis_mesh_types: BTreeMap<String, AnalysisMeshType>,
    pub(super) materials: BTreeMap<String, String>,
    pub(super) fill_settings: BTreeMap<String, FillSettings>,
    pub(super) gate_location_settings: BTreeMap<String, GateLocationSettings>,
}

impl ProjectState {
    pub(super) fn import_record(&self, import_id: &str) -> Result<&ImportRecord, ProjectError> {
        self.imports
            .iter()
            .find(|record| record.id == import_id)
            .ok_or_else(|| ProjectError::ImportRecordMissing(import_id.to_owned()))
    }

    pub(super) fn import_source(
        &self,
        record: &ImportRecord,
    ) -> Result<&MeshAssetRef, ProjectError> {
        let asset = self.mesh_assets.get(&record.mesh_asset_id).ok_or_else(|| {
            ProjectError::ManifestInvalid("mesh asset index entry is missing".to_owned())
        })?;
        if asset.revision == 0
            || asset.format_version != panta_mesh::MESH_ASSET_FORMAT_VERSION
            || !asset.is_part_mesh()
            || asset.source_revision != record.source_digest
        {
            return Err(ProjectError::ManifestInvalid(
                "mesh asset index entry is unsupported".to_owned(),
            ));
        }
        Ok(asset)
    }
}

/// `.panta` 中独立的权威 Mesh 索引项；来源文件元数据仍留在 ImportRecord。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct MeshAssetRef {
    pub(super) id: String,
    pub(super) revision: u64,
    pub(super) format_version: u32,
    pub(super) kind: String,
    pub(super) relative_path: String,
    pub(super) digest: String,
    pub(super) units: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) source_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) step_generation: Option<super::step_mesh::StepGeneration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) volume_import: Option<super::import_volume_mesh::VolumeImport>,
    // Schema 5 沿用已提交工程的 JSON 字段名。
    #[serde(
        default,
        rename = "step_geometry",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) geometry: Option<super::geometry_import::GeometryAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) indexed_import: Option<super::mesh_results::IndexedImport>,
}

impl MeshAssetRef {
    pub(super) fn is_part_mesh(&self) -> bool {
        matches!(self.kind.as_str(), "surface" | "indexed")
    }

    pub(super) fn is_display_tessellation(&self) -> bool {
        self.geometry
            .as_ref()
            .is_some_and(|geometry| geometry.embedded_triangle_count == 0)
    }
}

pub(super) fn validate_name(name: &str) -> Result<(), ProjectError> {
    if name.is_empty() {
        return Err(ProjectError::EmptyName);
    }
    if name.len() > 255
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.ends_with('.')
        || name.ends_with(' ')
        || name.to_ascii_lowercase().ends_with(".panta")
        || name.chars().any(|character| character.is_control())
    {
        return Err(ProjectError::InvalidName(name.to_owned()));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if yuki_platform::is_dos_device_name(&stem) {
        return Err(ProjectError::InvalidName(name.to_owned()));
    }
    Ok(())
}

/// 修订是过期请求的相关性键；耗尽时必须在任何变更或 I/O 前拒绝。
pub(super) fn next_revision(revision: u64) -> Result<u64, ProjectError> {
    revision
        .checked_add(1)
        .ok_or_else(|| ProjectError::CommandInvalid("project revision exhausted".to_owned()))
}

pub(super) fn is_sha256_digest(value: &str) -> bool {
    value
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}
