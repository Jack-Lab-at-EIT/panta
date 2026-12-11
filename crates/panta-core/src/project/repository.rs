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
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use yuki_platform::canonicalize_within;

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);
const TEMPORARY_ATTEMPTS: usize = 32;
const PROJECT_SCHEMA_VERSION_WITH_GEOMETRY_REPAIRS: u32 = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ProjectManifest {
    schema: u32,
    name: String,
    revision: u64,
    #[serde(default)]
    imports: Vec<ImportRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    mesh_assets: BTreeMap<String, MeshAssetRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    geometry_repairs: BTreeMap<String, BTreeMap<u32, super::geometry_repair::GeometryRepairRef>>,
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
    read_project_bytes(path, &bytes)
}

/// 读取已提交的清单，保留未决导入收据供显式恢复入口处理。
pub(super) fn read_published_project(path: &Path) -> Result<ProjectState, ProjectError> {
    require_no_import_recovery_receipt(path)?;
    let state = read_project(path);
    require_no_import_recovery_receipt(path)?;
    state
}

fn require_no_import_recovery_receipt(path: &Path) -> Result<(), ProjectError> {
    if has_import_recovery_receipt(path)? {
        return Err(ProjectError::ImportRecoveryRequired(
            import_receipt_path(path).display().to_string(),
        ));
    }
    Ok(())
}

fn read_project_bytes(path: &Path, bytes: &[u8]) -> Result<ProjectState, ProjectError> {
    // 先只读取版本号，确保旧 schema 不会因其记录形状与当前模型不同而
    // 被误报为当前清单损坏。
    #[derive(serde::Deserialize)]
    struct SchemaEnvelope {
        schema: u32,
    }

    let envelope: SchemaEnvelope = serde_json::from_slice(bytes)
        .map_err(|error| ProjectError::ManifestInvalid(format!("{}: {error}", path.display())))?;
    validate_schema(envelope.schema)?;
    project_state_from_manifest(path, decode_manifest(path, bytes)?)
}

fn validate_schema(schema: u32) -> Result<(), ProjectError> {
    if schema != PROJECT_SCHEMA_VERSION && schema != PROJECT_SCHEMA_VERSION_WITH_GEOMETRY_REPAIRS {
        return Err(ProjectError::UnsupportedSchema(schema));
    }
    Ok(())
}

fn project_state_from_manifest(
    path: &Path,
    manifest: ProjectManifest,
) -> Result<ProjectState, ProjectError> {
    validate_mesh_assets(&manifest.imports, &manifest.mesh_assets)?;
    super::geometry_repair::validate_geometry_repairs(
        &manifest.imports,
        &manifest.mesh_assets,
        &manifest.geometry_repairs,
    )?;
    validate_name(&manifest.name)?;
    analysis_sequence::validate_sequences(&manifest.imports, &manifest.analysis_sequences)?;
    analysis_mesh_type::validate_mesh_types(
        &manifest.imports,
        &manifest.mesh_assets,
        &manifest.analysis_mesh_types,
        &manifest.geometry_repairs,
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
        geometry_repairs: manifest.geometry_repairs,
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
            || !panta_file_exchange::parser::geometry::validate_layers(
                &import.geometry_layers,
                &import.format,
                import.triangle_count,
            )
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
#[derive(Debug)]
pub(super) struct WriteLease {
    target: PathBuf,
    expected_revision: Option<u64>,
    lock: File,
}

/// 供需要异步重试的写入方区分租约冲突。工程命令仍使用既有的工程诊断。
#[derive(Debug)]
pub(crate) enum WriteLeaseError {
    Busy,
    RevisionChanged,
    Project(ProjectError),
}

impl From<ProjectError> for WriteLeaseError {
    fn from(error: ProjectError) -> Self {
        Self::Project(error)
    }
}

impl From<WriteLeaseError> for ProjectError {
    fn from(error: WriteLeaseError) -> Self {
        match error {
            WriteLeaseError::Busy => Self::CommandInvalid("project write pending".to_owned()),
            WriteLeaseError::RevisionChanged => {
                Self::CommandInvalid("project changed on disk".to_owned())
            }
            WriteLeaseError::Project(error) => error,
        }
    }
}

impl WriteLease {
    pub(super) fn acquire(state: &ProjectState) -> Result<Self, ProjectError> {
        Self::try_acquire(state).map_err(ProjectError::from)
    }

    pub(super) fn try_acquire(state: &ProjectState) -> Result<Self, WriteLeaseError> {
        Self::acquire_mode(state, false)
    }

    fn acquire_mode(state: &ProjectState, allow_receipt: bool) -> Result<Self, WriteLeaseError> {
        let lease = Self::lock_manifest(state, allow_receipt)?;
        lease.check_disk_revision()?;
        Ok(lease)
    }

    /// 在租约内获取不同修订的已提交状态，调用方只能用它作只读裁决。
    pub(super) fn try_acquire_or_read_latest(
        state: &ProjectState,
    ) -> Result<(Self, Option<ProjectState>), WriteLeaseError> {
        let lease = Self::lock_manifest(state, false)?;
        let latest = lease
            .read_changed_manifest()?
            .map(|manifest| {
                validate_schema(manifest.schema)?;
                project_state_from_manifest(&lease.target, manifest)
            })
            .transpose()?;
        Ok((lease, latest))
    }

    fn lock_manifest(state: &ProjectState, allow_receipt: bool) -> Result<Self, WriteLeaseError> {
        let path = state.path.with_extension("panta.lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
        FileExt::try_lock(&lock).map_err(|error| match error {
            TryLockError::WouldBlock => WriteLeaseError::Busy,
            TryLockError::Error(error) => {
                ProjectError::Io(format!("{}: {error}", path.display())).into()
            }
        })?;
        let lease = Self {
            target: state.path.clone(),
            expected_revision: state.persisted_revision,
            lock,
        };
        if !allow_receipt {
            require_no_import_recovery_receipt(&lease.target)?;
        }
        Ok(lease)
    }

    fn check_disk_revision(&self) -> Result<(), WriteLeaseError> {
        if self.read_changed_manifest()?.is_some() {
            return Err(WriteLeaseError::RevisionChanged);
        }
        Ok(())
    }

    fn read_changed_manifest(&self) -> Result<Option<ProjectManifest>, WriteLeaseError> {
        let Some(expected) = self.expected_revision else {
            return if self.target.exists() {
                Err(ProjectError::AlreadyExists(self.target.display().to_string()).into())
            } else {
                Ok(None)
            };
        };
        let bytes = read_manifest_bytes(&self.target)?;
        let manifest = decode_manifest(&self.target, &bytes)?;
        Ok((manifest.revision != expected).then_some(manifest))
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
        self.commit_protocol(
            state,
            None,
            before_replace,
            |from, to| fs::rename(from, to),
            |path| fs::read(path),
        )?;
        Ok(())
    }

    pub(super) fn commit_import_with_before_publish(
        &self,
        state: &mut ProjectState,
        import_id: &str,
        candidate_created: &[(PathBuf, String)],
        before_publish: impl FnOnce() -> Result<(), ProjectError>,
    ) -> Result<PathBuf, ProjectError> {
        self.commit_protocol(
            state,
            Some((import_id, candidate_created)),
            before_publish,
            |from, to| fs::rename(from, to),
            |path| fs::read(path),
        )?
        .ok_or_else(|| ProjectError::Io("import commit receipt missing".to_owned()))
    }

    #[cfg(test)]
    pub(super) fn commit_import_with_hooks(
        &self,
        state: &mut ProjectState,
        import_id: &str,
        candidate_created: &[(PathBuf, String)],
        before_publish: impl FnOnce() -> Result<(), ProjectError>,
        replace: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
        observe: impl FnOnce(&Path) -> std::io::Result<Vec<u8>>,
    ) -> Result<PathBuf, ProjectError> {
        self.commit_protocol(
            state,
            Some((import_id, candidate_created)),
            before_publish,
            replace,
            observe,
        )?
        .ok_or_else(|| ProjectError::Io("import commit receipt missing".to_owned()))
    }

    fn commit_protocol(
        &self,
        state: &mut ProjectState,
        import: Option<(&str, &[(PathBuf, String)])>,
        before_publish: impl FnOnce() -> Result<(), ProjectError>,
        replace: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
        observe: impl FnOnce(&Path) -> std::io::Result<Vec<u8>>,
    ) -> Result<Option<PathBuf>, ProjectError> {
        if state.path != self.target || state.persisted_revision != self.expected_revision {
            return Err(ProjectError::CommandInvalid(
                "project write lease changed".to_owned(),
            ));
        }
        self.check_disk_revision()?;
        let manifest = ProjectManifest {
            schema: if state.geometry_repairs.is_empty() {
                PROJECT_SCHEMA_VERSION
            } else {
                PROJECT_SCHEMA_VERSION_WITH_GEOMETRY_REPAIRS
            },
            name: state.name.clone(),
            revision: state.revision,
            imports: state.imports.clone(),
            mesh_assets: state.mesh_assets.clone(),
            geometry_repairs: state.geometry_repairs.clone(),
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
        let receipt = if let Some((import_id, created_paths)) = import {
            let old_bytes = read_manifest_bytes(&self.target)?;
            let old_manifest = decode_manifest(&self.target, &old_bytes)?;
            let mut candidate_created = Vec::with_capacity(created_paths.len());
            for (path, sha256) in created_paths {
                let relative = path
                    .strip_prefix(self.target.parent().ok_or_else(|| {
                        ProjectError::Io("project has no package directory".to_owned())
                    })?)
                    .map_err(|_| {
                        ProjectError::Io("candidate file is outside project root".to_owned())
                    })?;
                let relative_path = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                candidate_created.push(OwnedCandidateFile {
                    relative_path,
                    sha256: sha256.clone(),
                });
            }
            Some(ImportRecoveryReceipt {
                version: 1,
                old: ManifestIdentity {
                    sha256: bytes_digest(&old_bytes),
                    revision: old_manifest.revision,
                },
                candidate: ManifestIdentity {
                    sha256: bytes_digest(&bytes),
                    revision: state.revision,
                },
                import_id: import_id.to_owned(),
                old_import_ids: old_manifest
                    .imports
                    .iter()
                    .map(|record| record.id.clone())
                    .collect(),
                candidate_created,
            })
        } else {
            None
        };
        // 取消获受理后调用方可放弃回执，因此裁决必须早于任何持久恢复凭据。
        before_publish()?;
        if let Some(receipt) = &receipt {
            write_import_receipt(&self.target, receipt)?;
        }
        if let Err(error) = replace(&temporary.path, &self.target) {
            if let Some(receipt) = &receipt {
                match observe(&self.target) {
                    Ok(observed) if bytes_digest(&observed) == receipt.candidate.sha256 => (),
                    Ok(observed) if bytes_digest(&observed) == receipt.old.sha256 => {
                        let old_manifest = decode_manifest(&self.target, &observed)?;
                        cleanup_candidate_files(&self.target, receipt, &old_manifest)?;
                        fs::remove_file(import_receipt_path(&self.target)).map_err(
                            |remove_error| {
                                ProjectError::ImportRecoveryRequired(remove_error.to_string())
                            },
                        )?;
                        return Err(ProjectError::Io(format!(
                            "{}: {error}",
                            self.target.display()
                        )));
                    }
                    _ => {
                        return Err(ProjectError::ImportRecoveryRequired(
                            import_receipt_path(&self.target).display().to_string(),
                        ));
                    }
                }
            } else if !observe(&self.target).is_ok_and(|observed| observed == bytes) {
                return Err(ProjectError::Io(format!(
                    "{}: {error}",
                    self.target.display()
                )));
            }
        }
        temporary.committed = true;
        state.persisted_revision = Some(state.revision);
        Ok(receipt.as_ref().map(|_| import_receipt_path(&self.target)))
    }
}

fn write_import_receipt(
    target: &Path,
    receipt: &ImportRecoveryReceipt,
) -> Result<(), ProjectError> {
    let path = import_receipt_path(target);
    if has_import_recovery_receipt(target)? {
        return Err(ProjectError::ImportRecoveryRequired(
            path.display().to_string(),
        ));
    }
    let bytes = serde_json::to_vec_pretty(receipt)
        .map_err(|error| ProjectError::Io(format!("serialize import receipt: {error}")))?;
    let mut temporary = Temporary::create(
        target.with_extension("panta-recovery-write"),
        &NEXT_TEMPORARY,
    )?;
    let file = temporary
        .file
        .as_mut()
        .ok_or_else(|| ProjectError::Io("temporary receipt closed".to_owned()))?;
    file.write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| ProjectError::Io(format!("{}: {error}", temporary.path.display())))?;
    drop(temporary.file.take());
    if let Err(error) =
        yuki_platform::file_publication::publish_without_replace(&temporary.path, &path)
    {
        return if has_import_recovery_receipt(target).unwrap_or(true) {
            Err(ProjectError::ImportRecoveryRequired(
                path.display().to_string(),
            ))
        } else {
            Err(ProjectError::Io(format!("{}: {error}", path.display())))
        };
    }
    // 成功后源文件可能仍存在；Temporary 会尽力清理，清理失败不影响收据发布。
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ImportRecoveryReceipt {
    version: u32,
    old: ManifestIdentity,
    candidate: ManifestIdentity,
    import_id: String,
    old_import_ids: Vec<String>,
    candidate_created: Vec<OwnedCandidateFile>,
}

#[derive(Debug)]
pub(super) struct RecoveredImport {
    pub(super) record: ImportRecord,
    pub(super) acknowledgement: ImportPublicationAck,
}

#[derive(Debug)]
pub(super) struct ImportPublicationAck {
    receipt_path: PathBuf,
    lease: WriteLease,
}

impl ImportPublicationAck {
    pub(super) fn new(receipt_path: PathBuf, lease: WriteLease) -> Self {
        Self {
            receipt_path,
            lease,
        }
    }

    pub(super) fn acknowledge(self) -> Result<(), ProjectError> {
        let result = match fs::remove_file(&self.receipt_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(ProjectError::ImportRecoveryRequired(format!(
                "{}: {error}",
                self.receipt_path.display()
            ))),
        };
        drop(self.lease);
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ManifestIdentity {
    sha256: String,
    revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OwnedCandidateFile {
    relative_path: String,
    sha256: String,
}

fn import_receipt_path(target: &Path) -> PathBuf {
    target.with_extension("panta.import-recovery.json")
}

pub(super) fn has_import_recovery_receipt(target: &Path) -> Result<bool, ProjectError> {
    let path = import_receipt_path(target);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(ProjectError::ImportRecoveryRequired(
            path.display().to_string(),
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(ProjectError::ImportRecoveryRequired(format!(
            "{}: {error}",
            path.display()
        ))),
    }
}

pub(super) fn bytes_digest(bytes: &[u8]) -> String {
    panta_mesh::format_asset_digest(Sha256::digest(bytes).as_ref())
}

fn valid_import_receipt(receipt: &ImportRecoveryReceipt) -> bool {
    receipt.version == 1
        && receipt
            .import_id
            .strip_prefix("import-")
            .is_some_and(|number| {
                !number.is_empty()
                    && number.bytes().all(|byte| byte.is_ascii_digit())
                    && number.parse::<usize>().ok() == Some(receipt.old_import_ids.len() + 1)
            })
        && !receipt
            .old_import_ids
            .iter()
            .any(|id| id == &receipt.import_id)
        && is_sha256_digest(&receipt.old.sha256)
        && is_sha256_digest(&receipt.candidate.sha256)
        && receipt.old.sha256 != receipt.candidate.sha256
        && receipt.candidate.revision > receipt.old.revision
        && receipt.candidate_created.iter().all(|entry| {
            is_sha256_digest(&entry.sha256)
                && is_import_asset_path(Path::new(&entry.relative_path), &receipt.import_id)
        })
}

fn file_digest(path: &Path) -> Result<String, ProjectError> {
    let mut file = File::open(path)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(panta_mesh::format_asset_digest(digest.finalize().as_ref()))
}

/// 在工程写租约内协调一份持久导入收据。
/// 未知或损坏状态保留收据，等待显式恢复。
pub(super) fn recover_import_for_open(
    path: &Path,
) -> Result<(ProjectState, Option<RecoveredImport>), ProjectError> {
    let receipt_path = import_receipt_path(path);
    let receipt_present = has_import_recovery_receipt(path)?;
    let initial = match read_project(path) {
        Ok(state) => state,
        Err(error) if receipt_present => {
            return Err(ProjectError::ImportRecoveryRequired(format!(
                "cannot inspect manifest: {error}"
            )));
        }
        Err(error) => return Err(error),
    };
    if !receipt_present && !has_import_recovery_receipt(path)? {
        return Ok((initial, None));
    }
    let lease = WriteLease::acquire_mode(&initial, true)?;
    if !has_import_recovery_receipt(path)? {
        let observed = fs::read(path).map_err(|error| {
            ProjectError::ImportRecoveryRequired(format!("{}: {error}", path.display()))
        })?;
        let state = read_project_bytes(path, &observed)
            .map_err(|error| ProjectError::ImportRecoveryRequired(error.to_string()))?;
        drop(lease);
        return Ok((state, None));
    }
    let raw = fs::read(&receipt_path).map_err(|error| {
        ProjectError::ImportRecoveryRequired(format!("{}: {error}", receipt_path.display()))
    })?;
    let receipt: ImportRecoveryReceipt = serde_json::from_slice(&raw).map_err(|error| {
        ProjectError::ImportRecoveryRequired(format!("{}: {error}", receipt_path.display()))
    })?;
    if !valid_import_receipt(&receipt) {
        return Err(ProjectError::ImportRecoveryRequired(
            receipt_path.display().to_string(),
        ));
    }
    let observed = fs::read(path).map_err(|error| {
        ProjectError::ImportRecoveryRequired(format!("{}: {error}", path.display()))
    })?;
    let observed_manifest = decode_manifest(path, &observed).map_err(|error| {
        ProjectError::ImportRecoveryRequired(format!("cannot decode observed manifest: {error}"))
    })?;
    let identity = ManifestIdentity {
        sha256: bytes_digest(&observed),
        revision: observed_manifest.revision,
    };
    if identity == receipt.candidate {
        let observed_ids = observed_manifest
            .imports
            .iter()
            .map(|record| record.id.as_str())
            .collect::<BTreeSet<_>>();
        if receipt
            .old_import_ids
            .iter()
            .any(|id| !observed_ids.contains(id.as_str()))
        {
            return Err(ProjectError::ImportRecoveryRequired(
                receipt_path.display().to_string(),
            ));
        }
        if !observed_manifest
            .imports
            .iter()
            .any(|record| record.id == receipt.import_id)
        {
            return Err(ProjectError::ImportRecoveryRequired(
                receipt_path.display().to_string(),
            ));
        }
        let recovered = observed_manifest
            .imports
            .iter()
            .find(|record| record.id == receipt.import_id)
            .cloned()
            .ok_or_else(|| {
                ProjectError::ImportRecoveryRequired(receipt_path.display().to_string())
            })?;
        let state = read_project_bytes(path, &observed)
            .map_err(|error| ProjectError::ImportRecoveryRequired(error.to_string()))?;
        return Ok((
            state,
            Some(RecoveredImport {
                record: recovered,
                acknowledgement: ImportPublicationAck::new(receipt_path, lease),
            }),
        ));
    }
    if identity == receipt.old {
        let observed_ids = observed_manifest
            .imports
            .iter()
            .map(|record| record.id.as_str())
            .collect::<BTreeSet<_>>();
        if receipt
            .old_import_ids
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != observed_ids
        {
            return Err(ProjectError::ImportRecoveryRequired(
                receipt_path.display().to_string(),
            ));
        }
        let state = read_project_bytes(path, &observed)
            .map_err(|error| ProjectError::ImportRecoveryRequired(error.to_string()))?;
        cleanup_candidate_files(path, &receipt, &observed_manifest)?;
        fs::remove_file(&receipt_path).map_err(|error| {
            ProjectError::ImportRecoveryRequired(format!("{}: {error}", receipt_path.display()))
        })?;
        drop(lease);
        return Ok((state, None));
    }
    Err(ProjectError::ImportRecoveryRequired(
        receipt_path.display().to_string(),
    ))
}

fn cleanup_candidate_files(
    path: &Path,
    receipt: &ImportRecoveryReceipt,
    old_manifest: &ProjectManifest,
) -> Result<(), ProjectError> {
    if receipt.candidate_created.is_empty() {
        return Ok(());
    }
    let root = path
        .parent()
        .ok_or_else(|| ProjectError::ImportRecoveryRequired(path.display().to_string()))?;
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        ProjectError::ImportRecoveryRequired(format!("{}: {error}", root.display()))
    })?;
    let root_metadata = fs::metadata(&canonical_root).map_err(|error| {
        ProjectError::ImportRecoveryRequired(format!("{}: {error}", canonical_root.display()))
    })?;
    if !root_metadata.is_dir() {
        return Err(ProjectError::ImportRecoveryRequired(
            canonical_root.display().to_string(),
        ));
    }
    let old_paths = referenced_asset_paths(&canonical_root, old_manifest.mesh_assets.values())
        .map_err(|error| ProjectError::ImportRecoveryRequired(error.to_string()))?;
    let mut targets = Vec::with_capacity(receipt.candidate_created.len());
    'entries: for entry in &receipt.candidate_created {
        let relative = Path::new(&entry.relative_path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
            || !is_import_asset_path(relative, &receipt.import_id)
        {
            return Err(ProjectError::ImportRecoveryRequired(
                entry.relative_path.clone(),
            ));
        }
        let mut components = relative.components();
        let filename = components
            .next_back()
            .ok_or_else(|| ProjectError::ImportRecoveryRequired(entry.relative_path.clone()))?;
        let mut parent = canonical_root.to_path_buf();
        for component in components {
            let directory = parent.join(component);
            match fs::symlink_metadata(&directory) {
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue 'entries,
                Err(error) => {
                    return Err(ProjectError::ImportRecoveryRequired(format!(
                        "{}: {error}",
                        directory.display()
                    )));
                }
            }
            // 与资产写入共用根内判定，并将后续删除固定在解析后的目录上。
            parent = canonicalize_within(&canonical_root, &directory).map_err(|error| {
                ProjectError::ImportRecoveryRequired(format!("{}: {error}", directory.display()))
            })?;
            if !parent.is_dir() {
                return Err(ProjectError::ImportRecoveryRequired(
                    parent.display().to_string(),
                ));
            }
        }
        let target = parent.join(filename);
        let metadata = match fs::symlink_metadata(&target) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(ProjectError::ImportRecoveryRequired(format!(
                    "{}: {error}",
                    target.display()
                )));
            }
        };
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(ProjectError::ImportRecoveryRequired(
                target.display().to_string(),
            ));
        }
        let canonical_target = canonicalize_within(&canonical_root, &target).map_err(|error| {
            ProjectError::ImportRecoveryRequired(format!("{}: {error}", target.display()))
        })?;
        if old_paths.contains(&canonical_target) {
            return Err(ProjectError::ImportRecoveryRequired(
                target.display().to_string(),
            ));
        }
        if file_digest(&canonical_target)
            .map_err(|error| ProjectError::ImportRecoveryRequired(error.to_string()))?
            != entry.sha256
        {
            return Err(ProjectError::ImportRecoveryRequired(
                target.display().to_string(),
            ));
        }
        // 删除解析后目录中的文件名，避免跟随最后一级链接。
        targets.push(target);
    }
    for target in targets {
        fs::remove_file(&target).map_err(|error| {
            ProjectError::ImportRecoveryRequired(format!("{}: {error}", target.display()))
        })?;
    }
    Ok(())
}

fn is_import_asset_path(path: &Path, import_id: &str) -> bool {
    let Some(number) = import_id
        .strip_prefix("import-")
        .filter(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
    else {
        return false;
    };
    let base = format!("mesh-import-{number}");
    let parts = path
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>();
    let ["assets", kind, filename] = parts.as_slice() else {
        return false;
    };
    for attempt in 0..=32 {
        let asset_id = if attempt == 0 {
            base.clone()
        } else {
            format!("{base}-recovery-{attempt}")
        };
        let file_prefix = if *kind == "geometry" {
            format!("geometry-{asset_id}")
        } else {
            asset_id.clone()
        };
        let Some(suffix) = filename.strip_prefix(&file_prefix) else {
            continue;
        };
        let valid = match *kind {
            "meshes" => suffix == "-r1.pmesh",
            "geometry" => suffix
                .strip_prefix("-r1-")
                .is_some_and(|value| value.strip_suffix(".pbrep").is_some_and(is_hex_digest)),
            "results" => suffix
                .strip_prefix('-')
                .is_some_and(|value| value.strip_suffix(".presult").is_some_and(is_hex_digest)),
            _ => false,
        };
        if valid {
            return true;
        }
    }
    false
}

fn referenced_asset_paths<'a>(
    root: &Path,
    assets: impl Iterator<Item = &'a MeshAssetRef>,
) -> Result<BTreeSet<PathBuf>, ProjectError> {
    let mut paths = BTreeSet::new();
    for asset in assets {
        let mut references = vec![asset.relative_path.as_str()];
        if let Some(geometry) = &asset.geometry {
            references.push(&geometry.relative_path);
        }
        if let Some(indexed) = &asset.indexed_import {
            if let Some(results) = &indexed.results {
                references.push(&results.relative_path);
            }
            if let Some(series) = &indexed.series {
                references.extend(
                    series
                        .iter()
                        .map(|frame| frame.results.relative_path.as_str()),
                );
            }
        }
        for relative in references {
            let path = resolve_asset_path(root, relative)?;
            match fs::canonicalize(&path) {
                Ok(canonical) => {
                    paths.insert(canonical);
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(ProjectError::Io(format!("{}: {error}", path.display()))),
            }
        }
    }
    Ok(paths)
}

fn is_hex_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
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
