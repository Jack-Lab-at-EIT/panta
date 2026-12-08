//! 工程清单的磁盘格式与读写事务，集中处理版本检查、修订复核和原子提交。
use super::analysis_mesh_type::AnalysisMeshType;
use super::model::{MeshAssetRef, is_sha256_digest, validate_name};
use super::{
    FillSettings, GateLocationSettings, IMPORT_RECORD_VERSION, ImportRecord,
    PROJECT_SCHEMA_VERSION, ProjectError, ProjectState, analysis_mesh_type, analysis_sequence,
    gate_location, material, process_settings,
};
use fs4::{FileExt, TryLockError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);
const TEMPORARY_ATTEMPTS: usize = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ProjectManifest {
    schema: u32,
    name: String,
    revision: u64,
    #[serde(default)]
    imports: Vec<ImportRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    mesh_assets: BTreeMap<String, MeshAssetRef>,
    // 稀疏覆盖表；未设置的方案采用领域默认 Fill。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    analysis_sequences: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    analysis_mesh_types: BTreeMap<String, AnalysisMeshType>,
    // 只保存已确认的材料引用；空表表示尚未分配材料。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    materials: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fill_settings: BTreeMap<String, FillSettings>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    gate_location_settings: BTreeMap<String, GateLocationSettings>,
}

/// 读取由应用命令确认的工程主文件，在候选状态发布前校验清单和资产引用。
pub(super) fn read_project(path: &Path) -> Result<ProjectState, ProjectError> {
    let bytes = read_manifest_bytes(path)?;
    // 先只读取版本号，确保旧 schema 不会因其记录形状与当前模型不同而
    // 被误报为当前清单损坏。
    #[derive(serde::Deserialize)]
    struct SchemaEnvelope {
        schema: u32,
    }

    let envelope: SchemaEnvelope = serde_json::from_slice(&bytes)
        .map_err(|error| ProjectError::ManifestInvalid(format!("{}: {error}", path.display())))?;
    if envelope.schema != PROJECT_SCHEMA_VERSION {
        return Err(ProjectError::UnsupportedSchema(envelope.schema));
    }
    let manifest = decode_manifest(path, &bytes)?;
    validate_mesh_assets(&manifest.imports, &manifest.mesh_assets)?;
    validate_name(&manifest.name)?;
    analysis_sequence::validate_sequences(&manifest.imports, &manifest.analysis_sequences)?;
    analysis_mesh_type::validate_mesh_types(
        &manifest.imports,
        &manifest.mesh_assets,
        &manifest.analysis_mesh_types,
    )?;
    material::validate_materials(&manifest.imports, &manifest.materials)?;
    process_settings::validate_settings(&manifest.imports, &manifest.fill_settings)?;
    gate_location::validate_settings(&manifest.imports, &manifest.gate_location_settings)?;
    let project_root = path
        .parent()
        .ok_or_else(|| ProjectError::Io("project has no package directory".to_owned()))?;
    for asset in manifest.mesh_assets.values() {
        resolve_asset_path(project_root, &asset.relative_path)?;
        if let Some(geometry) = &asset.geometry {
            resolve_asset_path(project_root, &geometry.relative_path)?;
        }
        if let Some(indexed) = &asset.indexed_import {
            indexed.validate(project_root)?;
        }
    }
    Ok(ProjectState {
        path: path.to_path_buf(),
        name: manifest.name,
        revision: manifest.revision,
        persisted_revision: Some(manifest.revision),
        dirty: false,
        imports: manifest.imports,
        mesh_assets: manifest.mesh_assets,
        analysis_sequences: manifest.analysis_sequences,
        analysis_mesh_types: manifest.analysis_mesh_types,
        materials: manifest.materials,
        fill_settings: manifest.fill_settings,
        gate_location_settings: manifest.gate_location_settings,
    })
}

fn read_manifest_bytes(path: &Path) -> Result<Vec<u8>, ProjectError> {
    fs::read(path).map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))
}

fn decode_manifest(path: &Path, bytes: &[u8]) -> Result<ProjectManifest, ProjectError> {
    serde_json::from_slice(bytes)
        .map_err(|error| ProjectError::ManifestInvalid(format!("{}: {error}", path.display())))
}

fn validate_mesh_assets(
    imports: &[ImportRecord],
    mesh_assets: &BTreeMap<String, MeshAssetRef>,
) -> Result<(), ProjectError> {
    let mut imports_by_id = BTreeMap::new();
    let mut asset_ids = BTreeSet::new();
    if imports.iter().any(|import| {
        import.id.is_empty()
            || import.record_version != IMPORT_RECORD_VERSION
            || import.display_name.is_empty()
            || import.mesh_asset_id.is_empty()
            || imports_by_id.insert(import.id.as_str(), import).is_some()
            || !asset_ids.insert(import.mesh_asset_id.as_str())
            || import
                .source_digest
                .as_deref()
                .is_some_and(|digest| !is_sha256_digest(digest))
            || mesh_assets
                .get(&import.mesh_asset_id)
                .is_none_or(|asset| !asset.is_part_mesh())
    }) {
        return Err(ProjectError::ManifestInvalid(
            "imports require a mesh asset index entry and display name".to_owned(),
        ));
    }
    for (id, asset) in mesh_assets {
        if id != &asset.id
            || asset.revision == 0
            || asset.format_version != panta_mesh::MESH_ASSET_FORMAT_VERSION
            || !is_sha256_digest(&asset.digest)
            || asset.units != "millimeters"
            || !asset.is_part_mesh() && asset.kind != "volume"
            || (asset.kind == "indexed") != asset.indexed_import.is_some()
            || asset.kind == "indexed"
                && (!asset_ids.contains(asset.id.as_str())
                    || Path::new(&asset.relative_path)
                        .extension()
                        .is_none_or(|extension| extension != "pmesh"))
            || asset.geometry.as_ref().is_some_and(|geometry| {
                asset.kind != "surface"
                    || !imports
                        .iter()
                        .any(|record| record.mesh_asset_id == asset.id && geometry.is_valid(record))
            })
            || asset.step_generation.as_ref().is_some_and(|generation| {
                asset.kind != "volume"
                    || Path::new(&asset.relative_path)
                        .extension()
                        .is_none_or(|ext| ext != "pmesh")
                    || !asset
                        .source_revision
                        .as_deref()
                        .is_some_and(is_sha256_digest)
                    || !generation.is_valid()
            })
            || asset.volume_import.as_ref().is_some_and(|origin| {
                asset.kind != "volume"
                    || asset.step_generation.is_some()
                    || Path::new(&asset.relative_path)
                        .extension()
                        .is_none_or(|ext| ext != "pmesh")
                    || !imports_by_id
                        .get(origin.import_id.as_str())
                        .is_some_and(|record| {
                            mesh_assets
                                .get(&origin.surface_asset_id)
                                .is_some_and(|source| {
                                    origin.matches_source(record, source)
                                        && asset.source_revision.as_ref() == Some(&source.digest)
                                        && origin.matches_revision(asset.revision, source)
                                        && (!origin.reuses_indexed_source()
                                            || (asset.relative_path == source.relative_path
                                                && asset.digest == source.digest))
                                })
                        })
            })
        {
            return Err(ProjectError::ManifestInvalid(
                "mesh asset index contains an invalid entry".to_owned(),
            ));
        }
    }
    Ok(())
}

/// 解析工程相对资产引用为绝对路径，允许尚未写入的目标。
/// 根据工程根检查逻辑引用及已存在祖先，失败时返回清单诊断。
pub(crate) fn resolve_asset_path(root: &Path, relative: &str) -> Result<PathBuf, ProjectError> {
    let mut paths = crate::path::PathService::new();
    paths
        .set_root(crate::path::RootCategory::Project, root)
        .map_err(|error| ProjectError::ManifestInvalid(error.to_string()))?;
    paths
        .resolve_write_target(&crate::path::ResourceRef {
            category: crate::path::RootCategory::Project,
            relative: relative.to_owned(),
        })
        .map_err(|error| ProjectError::ManifestInvalid(error.to_string()))
}

/// 租约覆盖资产写入、清单提交及失败回滚；销毁时先显式解锁再关闭句柄。
/// 稳定锁文件不能删除，否则另一个等待者可能持有不同 inode。
pub(super) struct WriteLease {
    target: PathBuf,
    expected_revision: Option<u64>,
    lock: File,
}

impl WriteLease {
    pub(super) fn acquire(state: &ProjectState) -> Result<Self, ProjectError> {
        let path = state.path.with_extension("panta.lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
        FileExt::try_lock(&lock).map_err(|error| match error {
            TryLockError::WouldBlock => {
                ProjectError::CommandInvalid("project write pending".to_owned())
            }
            TryLockError::Error(error) => ProjectError::Io(format!("{}: {error}", path.display())),
        })?;
        let lease = Self {
            target: state.path.clone(),
            expected_revision: state.persisted_revision,
            lock,
        };
        lease.check_disk_revision()?;
        Ok(lease)
    }

    fn check_disk_revision(&self) -> Result<(), ProjectError> {
        let Some(expected) = self.expected_revision else {
            return if self.target.exists() {
                Err(ProjectError::AlreadyExists(
                    self.target.display().to_string(),
                ))
            } else {
                Ok(())
            };
        };
        let bytes = read_manifest_bytes(&self.target)?;
        let manifest = decode_manifest(&self.target, &bytes)?;
        if manifest.revision != expected {
            return Err(ProjectError::CommandInvalid(
                "project changed on disk".to_owned(),
            ));
        }
        Ok(())
    }

    /// rename 成功就是提交点；其后不再执行会改变提交结果的可失败操作。
    /// sync_all 保证文件内容同步，不承诺各平台断电后的目录项持久性。
    pub(super) fn commit(&self, state: &mut ProjectState) -> Result<(), ProjectError> {
        self.commit_with_before_replace(state, || Ok(()))
    }

    /// 在同目录候选已写入并同步后、原子替换前执行提交裁决。
    /// 取消调用方可在此处关闭取消窗口，避免提交成功但服务丢弃结果。
    pub(super) fn commit_with_before_replace(
        &self,
        state: &mut ProjectState,
        before_replace: impl FnOnce() -> Result<(), ProjectError>,
    ) -> Result<(), ProjectError> {
        if state.path != self.target || state.persisted_revision != self.expected_revision {
            return Err(ProjectError::CommandInvalid(
                "project write lease changed".to_owned(),
            ));
        }
        self.check_disk_revision()?;
        let manifest = ProjectManifest {
            schema: PROJECT_SCHEMA_VERSION,
            name: state.name.clone(),
            revision: state.revision,
            imports: state.imports.clone(),
            mesh_assets: state.mesh_assets.clone(),
            analysis_sequences: state.analysis_sequences.clone(),
            analysis_mesh_types: state.analysis_mesh_types.clone(),
            materials: state.materials.clone(),
            fill_settings: state.fill_settings.clone(),
            gate_location_settings: state.gate_location_settings.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|error| ProjectError::Io(format!("serialize manifest: {error}")))?;
        let mut temporary =
            Temporary::create(self.target.with_extension("panta.write"), &NEXT_TEMPORARY)?;
        let file = temporary
            .file
            .as_mut()
            .ok_or_else(|| ProjectError::Io("temporary file closed".to_owned()))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| ProjectError::Io(format!("{}: {error}", temporary.path.display())))?;
        drop(temporary.file.take());
        before_replace()?;
        fs::rename(&temporary.path, &self.target)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", self.target.display())))?;
        temporary.committed = true;
        state.persisted_revision = Some(state.revision);
        Ok(())
    }
}

impl Drop for WriteLease {
    fn drop(&mut self) {
        // fork / dup 可保留同一 open file description，单独 close 不能及时释放锁。
        // 提交点已由 rename 裁定，解锁失败仅记录诊断；不把已提交状态改报失败。
        if let Err(error) = FileExt::unlock(&self.lock) {
            let _ = writeln!(
                std::io::stderr().lock(),
                "panta: release project write lease {}: {error}",
                self.target.display()
            );
        }
    }
}

struct Temporary {
    path: PathBuf,
    file: Option<File>,
    committed: bool,
}

impl Temporary {
    fn create(directory: PathBuf, counter: &AtomicU64) -> Result<Self, ProjectError> {
        fs::create_dir_all(&directory)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", directory.display())))?;
        // create_new 不覆盖遗留文件；碰撞重试有上限，避免在途租约无限等待。
        for _ in 0..TEMPORARY_ATTEMPTS {
            let id = counter
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(|_| ProjectError::Io("temporary file identifiers exhausted".to_owned()))?;
            let path = directory.join(format!("{}-{id}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                        committed: false,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(ProjectError::Io(format!("{}: {error}", path.display()))),
            }
        }
        Err(ProjectError::Io(
            "temporary file collision limit reached".to_owned(),
        ))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests;
