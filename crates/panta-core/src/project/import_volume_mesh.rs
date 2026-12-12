//! 从工程内的导入表面生成四面体资产，并保持来源和修订的关联。

use super::analysis_mesh_type::mesh_source;
use super::command_job::PendingProjectOperation;
use super::mesh_assets::{self, VolumeOrigin};
use super::mesh_worker::{
    MeshSurfaceStrategy, MeshThreadAllocation, MeshWorkerMetadata, MeshWorkerResult,
    configured_thread_allocation, recipe_id_for,
};
use super::model::{MeshAssetRef, next_revision};
use super::repository::{WriteLease, WriteLeaseError, read_published_project};
use super::{
    ImportRecord, ProjectError, ProjectOperationCompletion, ProjectService, ProjectState,
    resolve_asset_path,
};
use panta_file_exchange::import::ImportFormat;
use panta_mesh::{MeshAsset, SurfaceMesh, TetMesh, VolumeMeshCounts};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const WRITE_RETRY_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct VolumeImport {
    pub(super) import_id: String,
    pub(super) surface_asset_id: String,
    surface_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_size_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    geometry_digest: Option<String>,
    #[serde(default)]
    pub(super) geometry_repair_ordinal: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    geometry_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mesher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) surface_strategy: Option<MeshSurfaceStrategy>,
}

impl VolumeImport {
    pub(super) fn from_indexed_source(record: &ImportRecord, surface: &MeshAssetRef) -> Self {
        Self {
            import_id: record.id.clone(),
            surface_asset_id: surface.id.clone(),
            surface_revision: surface.revision,
            max_size_mm: None,
            geometry_digest: None,
            geometry_repair_ordinal: 0,
            geometry_identity: None,
            mesher: None,
            surface_strategy: None,
        }
    }

    pub(super) fn reuses_indexed_source(&self) -> bool {
        self.max_size_mm.is_none()
    }

    pub(super) fn matches_source(&self, record: &ImportRecord, surface: &MeshAssetRef) -> bool {
        if (self.mesher.is_some() || self.surface_strategy.is_some())
            && self.reuses_indexed_source()
        {
            return false;
        }
        if self.geometry_repair_ordinal > 0 {
            return record.id == self.import_id
                && surface.kind == "surface"
                && self.surface_asset_id == surface.id
                && self.surface_revision == surface.revision
                && self
                    .geometry_digest
                    .as_deref()
                    .is_some_and(super::model::is_sha256_digest)
                && self.geometry_identity.as_deref().is_some_and(|identity| {
                    identity.starts_with("geometry-repair-")
                        && identity.ends_with(&format!("-r{}", self.geometry_repair_ordinal))
                })
                && surface
                    .source_revision
                    .as_deref()
                    .is_some_and(super::model::is_sha256_digest)
                && self.valid_generation_size();
        }
        record.id == self.import_id
            && match (
                surface.kind.as_str(),
                &self.geometry_digest,
                &surface.geometry,
            ) {
                ("surface", None, None) => record.format == "stl" && self.valid_generation_size(),
                ("surface", Some(digest), Some(geometry)) => {
                    ImportFormat::is_geometry_id(&record.format)
                        && record.mesh_type == super::SOLID_3D_MESH_TYPE
                        && digest == &geometry.digest
                        && self.valid_generation_size()
                }
                ("indexed", None, None) => {
                    surface.indexed_import.is_some()
                        && if self.reuses_indexed_source() {
                            record.mesh_type == super::SOLID_3D_MESH_TYPE
                        } else {
                            self.valid_generation_size()
                        }
                }
                _ => false,
            }
            && self.surface_asset_id == record.mesh_asset_id
            && surface.id == record.mesh_asset_id
            && surface.revision == self.surface_revision
            && surface.source_revision == record.source_digest
    }

    pub(super) fn matches_repair(
        &self,
        repair: &super::geometry_repair::GeometryRepairRef,
    ) -> bool {
        self.geometry_repair_ordinal == repair.ordinal
            && self.geometry_identity.as_deref() == Some(repair.geometry_identity.as_str())
            && self.geometry_digest.as_deref() == Some(repair.brep_digest.as_str())
            && self.surface_asset_id == repair.surface_asset_id
    }

    fn valid_generation_size(&self) -> bool {
        self.max_size_mm
            .is_some_and(|size| size.is_finite() && size > 0.0)
    }

    pub(super) fn matches_revision(&self, revision: u64, surface: &MeshAssetRef) -> bool {
        if self.max_size_mm.is_some() {
            revision > surface.revision
        } else {
            revision >= surface.revision
        }
    }

    fn matches_generation(&self, input: &Self) -> bool {
        self.import_id == input.import_id
            && self.surface_asset_id == input.surface_asset_id
            && self.surface_revision == input.surface_revision
            && self.max_size_mm == input.max_size_mm
            && self.geometry_digest == input.geometry_digest
            && self.geometry_repair_ordinal == input.geometry_repair_ordinal
            && self.geometry_identity == input.geometry_identity
            && self.mesher == input.mesher
            && self.surface_strategy.is_some_and(|surface| {
                (surface == MeshSurfaceStrategy::Cad) == input.geometry_digest.is_some()
            })
    }
}

#[derive(Debug, PartialEq)]
struct VolumeGenerationInput {
    generation: VolumeImport,
    allocation: MeshThreadAllocation,
    source_digest: String,
    input_path: String,
}

impl VolumeGenerationInput {
    fn new(
        state: &ProjectState,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
        allocation: MeshThreadAllocation,
    ) -> Result<Self, ProjectError> {
        let record = state.import_record(part)?;
        let repair = if ordinal == 0 {
            None
        } else {
            Some(
                state
                    .geometry_repairs
                    .get(part)
                    .and_then(|revisions| revisions.get(&ordinal))
                    .ok_or_else(|| {
                        ProjectError::CommandInvalid(format!(
                            "unknown geometry repair ordinal {ordinal}"
                        ))
                    })?,
            )
        };
        let surface_id = repair.map_or(record.mesh_asset_id.as_str(), |repair| {
            repair.surface_asset_id.as_str()
        });
        let surface = state.mesh_assets.get(surface_id).ok_or_else(|| {
            ProjectError::ManifestInvalid("import surface asset is missing".to_owned())
        })?;
        let geometry = surface.geometry.as_ref();
        let generation = VolumeImport {
            import_id: part.to_owned(),
            surface_asset_id: surface.id.clone(),
            surface_revision: surface.revision,
            max_size_mm: Some(max_size_mm),
            geometry_digest: repair
                .map(|repair| repair.brep_digest.clone())
                .or_else(|| geometry.map(|geometry| geometry.digest.clone())),
            geometry_repair_ordinal: ordinal,
            geometry_identity: repair.map(|repair| repair.geometry_identity.clone()),
            mesher: Some(
                recipe_id_for(allocation).map_err(|error| ProjectError::Io(error.to_string()))?,
            ),
            surface_strategy: None,
        };
        if !generation.matches_source(record, surface)
            || repair.is_some_and(|repair| !generation.matches_repair(repair))
        {
            return Err(ProjectError::CommandInvalid(
                "meshing requires a supported Solid 3D part and a positive finite size in millimeters"
                    .to_owned(),
            ));
        }
        let input_path = repair
            .map(|repair| &repair.brep_relative_path)
            .or_else(|| geometry.map(|geometry| &geometry.relative_path))
            .unwrap_or(&surface.relative_path);
        Ok(Self {
            generation,
            allocation,
            source_digest: surface.digest.clone(),
            input_path: input_path.clone(),
        })
    }

    fn still_matches_source(&self, state: &ProjectState) -> bool {
        Self::new(
            state,
            &self.generation.import_id,
            self.generation.geometry_repair_ordinal,
            self.max_size_mm(),
            self.allocation,
        )
        .is_ok_and(|current| current == *self)
    }

    fn max_size_mm(&self) -> f64 {
        self.generation.max_size_mm.unwrap_or_default()
    }

    fn candidates<'a>(&'a self, state: &'a ProjectState) -> impl Iterator<Item = &'a MeshAssetRef> {
        state.mesh_assets.values().filter(|asset| {
            asset.kind == "volume"
                && asset.source_revision.as_ref() == Some(&self.source_digest)
                && asset
                    .volume_import
                    .as_ref()
                    .is_some_and(|origin| origin.matches_generation(&self.generation))
        })
    }

    fn verify_candidates(
        &self,
        state: &ProjectState,
        check_cancelled: impl Fn() -> Result<(), ProjectError>,
    ) -> Result<VolumeLookup, ProjectError> {
        check_cancelled()?;
        let mut candidates = self.candidates(state).collect::<Vec<_>>();
        candidates.sort_unstable_by(|first, second| {
            second
                .revision
                .cmp(&first.revision)
                .then_with(|| second.id.cmp(&first.id))
        });
        let mut lookup = VolumeLookup::default();
        for asset in candidates {
            let verified = read_import_volume_mesh(state, asset);
            check_cancelled()?;
            match verified {
                Ok(_) => {
                    lookup.matched = Some(VolumeMeshMatch {
                        asset_id: asset.id.clone(),
                        asset_revision: asset.revision,
                        project_revision: state.persisted_revision.ok_or_else(|| {
                            ProjectError::ManifestInvalid(
                                "volume mesh has no committed revision".to_owned(),
                            )
                        })?,
                        size_mm: self.max_size_mm(),
                        preserves_surface: asset.volume_import.as_ref().is_some_and(|origin| {
                            origin.surface_strategy == Some(MeshSurfaceStrategy::Preserved)
                        }),
                        published: Arc::new(state.clone()),
                    });
                    break;
                }
                Err(error) => {
                    lookup.warning.get_or_insert(error);
                }
            }
        }
        Ok(lookup)
    }
}

#[derive(Debug, Clone)]
pub struct VolumeMeshMatch {
    pub asset_id: String,
    pub asset_revision: u64,
    pub project_revision: u64,
    pub size_mm: f64,
    pub preserves_surface: bool,
    published: Arc<ProjectState>,
}

#[derive(Default)]
struct VolumeLookup {
    matched: Option<VolumeMeshMatch>,
    warning: Option<ProjectError>,
}

pub(super) fn volume_assets_by_import(
    assets: &BTreeMap<String, MeshAssetRef>,
) -> BTreeMap<&str, Vec<&MeshAssetRef>> {
    let mut by_import = BTreeMap::<_, Vec<_>>::new();
    for asset in assets.values() {
        if let Some(origin) = &asset.volume_import {
            by_import
                .entry(origin.import_id.as_str())
                .or_default()
                .push(asset);
        }
    }
    by_import
}

fn volume_matches_source(
    asset: &MeshAssetRef,
    record: &ImportRecord,
    surface: &MeshAssetRef,
) -> bool {
    asset
        .volume_import
        .as_ref()
        .is_some_and(|origin| origin.matches_source(record, surface))
        && asset.source_revision.as_ref() == Some(&surface.digest)
}

fn volume_matches_state(state: &ProjectState, asset: &MeshAssetRef, record: &ImportRecord) -> bool {
    let Some(origin) = &asset.volume_import else {
        return false;
    };
    if origin.geometry_repair_ordinal == 0 {
        return state
            .mesh_assets
            .get(&record.mesh_asset_id)
            .is_some_and(|surface| volume_matches_source(asset, record, surface));
    }
    let Some(repair) = state
        .geometry_repairs
        .get(&record.id)
        .and_then(|repairs| repairs.get(&origin.geometry_repair_ordinal))
    else {
        return false;
    };
    let Some(surface) = state.mesh_assets.get(&repair.surface_asset_id) else {
        return false;
    };
    volume_matches_source(asset, record, surface) && origin.matches_repair(repair)
}

fn ordered_versions<'a>(assets: impl Iterator<Item = &'a MeshAssetRef>) -> Vec<(String, u64)> {
    let mut versions: Vec<_> = assets
        .map(|asset| (asset.id.clone(), asset.revision))
        .collect();
    versions.sort_unstable_by(|first, second| {
        second.1.cmp(&first.1).then_with(|| second.0.cmp(&first.0))
    });
    versions
}

fn default_analysis_volume<'a>(
    assets: impl Iterator<Item = &'a MeshAssetRef>,
) -> Option<&'a MeshAssetRef> {
    assets
        .filter_map(|asset| {
            let source = asset.volume_import.as_ref()?;
            (source.geometry_repair_ordinal == 0).then_some((asset, source.reuses_indexed_source()))
        })
        .max_by_key(|(asset, reuses_source)| (*reuses_source, asset.revision))
        .map(|(asset, _)| asset)
}

pub(crate) struct PartVolumeRevisions<'a> {
    pub(crate) part: &'a str,
    pub(crate) versions: Vec<(String, u64)>,
    pub(crate) default_analysis: Option<(String, u64)>,
}

/// 后台网格任务的拥有式输入。来源读写由 worker 完成，服务只准入及消费终态。
#[derive(Debug)]
pub struct PreparedImportVolumeMesh {
    identity: Arc<()>,
    cancelled: Arc<AtomicBool>,
    candidate: ProjectState,
    input: VolumeGenerationInput,
    warning: Option<ProjectError>,
}

/// 已核对来源及同参资产，只有这种请求可启动生成器。
pub struct CheckedImportVolumeMesh(PreparedImportVolumeMesh);

impl CheckedImportVolumeMesh {
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }

    pub fn reuse_warning(&self) -> Option<&ProjectError> {
        self.0.warning.as_ref()
    }

    pub fn run(self) -> ProjectOperationCompletion {
        super::mesh_worker::run_checked_import(self.0)
    }

    pub fn abort(self, error: ProjectError) -> ProjectOperationCompletion {
        self.0.finish(Err(error))
    }
}

impl PreparedImportVolumeMesh {
    pub fn max_size_mm(&self) -> f64 {
        self.input.max_size_mm()
    }

    pub(super) fn allocation(&self) -> MeshThreadAllocation {
        self.input.allocation
    }

    pub fn cancellation(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelled)
    }

    pub fn read_brep(&self) -> Result<Option<Vec<u8>>, ProjectError> {
        check_cancelled(&self.cancelled)?;
        let generation = &self.input.generation;
        if generation.geometry_repair_ordinal > 0 {
            let repair = self
                .candidate
                .geometry_repairs
                .get(&generation.import_id)
                .and_then(|repairs| repairs.get(&generation.geometry_repair_ordinal))
                .ok_or_else(|| {
                    ProjectError::ManifestInvalid(
                        "volume generation repair source is missing".to_owned(),
                    )
                })?;
            let bytes = super::geometry_repair::read_repair_brep(
                mesh_assets::project_root(&self.candidate)?,
                repair,
            )?;
            check_cancelled(&self.cancelled)?;
            return Ok(Some(bytes));
        }
        let source = &self.candidate.mesh_assets[&generation.surface_asset_id];
        let bytes = source
            .geometry
            .as_ref()
            .map(|geometry| geometry.read(mesh_assets::project_root(&self.candidate)?))
            .transpose()?;
        check_cancelled(&self.cancelled)?;
        Ok(bytes)
    }

    /// 读取已提交的毫米坐标。不会读取导入时记录的原始文件路径。
    pub fn read_surface(&self) -> Result<SurfaceMesh, ProjectError> {
        check_cancelled(&self.cancelled)?;
        let source = &self.candidate.mesh_assets[&self.input.generation.surface_asset_id];
        let path = resolve_asset_path(
            mesh_assets::project_root(&self.candidate)?,
            &source.relative_path,
        )?;
        let mesh = mesh_assets::read_verified_mesh(&path, &source.digest)?
            .into_surface()
            .map_err(|error| ProjectError::ManifestInvalid(error.to_string()))?;
        check_cancelled(&self.cancelled)?;
        Ok(mesh)
    }

    /// 将准入时冻结的表面资产原样复制到 worker 目录，并返回其清单摘要。
    pub fn stage_surface(&self, destination: &Path) -> Result<String, ProjectError> {
        check_cancelled(&self.cancelled)?;
        let source = &self.candidate.mesh_assets[&self.input.generation.surface_asset_id];
        let path = resolve_asset_path(
            mesh_assets::project_root(&self.candidate)?,
            &source.relative_path,
        )?;
        std::fs::copy(path, destination)
            .map_err(|error| ProjectError::ManifestInvalid(error.to_string()))?;
        check_cancelled(&self.cancelled)?;
        Ok(source.digest.clone())
    }

    /// 在后台核对已提交的来源和同参资产。只将仍需生成的请求交给计算阶段。
    pub fn check_existing(
        mut self,
    ) -> Result<CheckedImportVolumeMesh, Box<ProjectOperationCompletion>> {
        let lookup = (|| {
            check_cancelled(&self.cancelled)?;
            let published = read_published_project(&self.candidate.path)?;
            if !self.input.still_matches_source(&published) {
                return Err(ProjectError::CommandInvalid(
                    "the volume mesh source changed on disk; reopen the project".to_owned(),
                ));
            }
            self.input
                .verify_candidates(&published, || check_cancelled(&self.cancelled))
        })();
        match lookup {
            Ok(VolumeLookup {
                matched: Some(matched),
                warning,
            }) => Err(Box::new(
                ProjectOperationCompletion::matched_volume(self.identity, matched)
                    .with_volume_mesh_warning(warning),
            )),
            Ok(VolumeLookup {
                matched: None,
                warning,
            }) => {
                self.warning = warning;
                Ok(CheckedImportVolumeMesh(self))
            }
            Err(error) => Err(Box::new(ProjectOperationCompletion::update(
                self.identity,
                Err(error),
            ))),
        }
    }

    /// 无论生成、读取或提交是否成功，都返回同一请求的一个完成值。
    pub fn finish(self, outcome: Result<TetMesh, ProjectError>) -> ProjectOperationCompletion {
        self.finish_result(outcome.map(|mesh| (mesh, None)))
    }

    /// 将已核对的独立计算结果和来源元数据一同发布。
    pub(super) fn finish_computed(
        self,
        outcome: Result<MeshWorkerResult, ProjectError>,
    ) -> ProjectOperationCompletion {
        self.finish_result(outcome.map(|result| (result.mesh, Some(result.metadata))))
    }

    fn finish_result(
        self,
        outcome: Result<(TetMesh, Option<MeshWorkerMetadata>), ProjectError>,
    ) -> ProjectOperationCompletion {
        self.finish_result_with_wait(outcome, || std::thread::sleep(WRITE_RETRY_INTERVAL))
    }

    fn finish_result_with_wait(
        self,
        outcome: Result<(TetMesh, Option<MeshWorkerMetadata>), ProjectError>,
        mut wait_for_writer: impl FnMut(),
    ) -> ProjectOperationCompletion {
        let Self {
            identity,
            cancelled,
            candidate,
            input,
            mut warning,
        } = self;
        // 停止失败时子进程可能仍在运行。保留该诊断，而普通计算结果仍以取消为先。
        let outcome = match outcome {
            Err(error @ ProjectError::VolumeMeshWorkerReapFailed(_)) => {
                return ProjectOperationCompletion::update(identity, Err(error))
                    .with_volume_mesh_warning(warning);
            }
            outcome => outcome,
        };
        let result = (|| {
            check_cancelled(&cancelled)?;
            let (mesh, metadata) = outcome?;
            let encoded = mesh_assets::encode_generated_volume(mesh)?;
            let check = || check_cancelled(&cancelled);
            let (lease, latest) = loop {
                check()?;
                match WriteLease::try_acquire_or_read_latest(&candidate) {
                    Ok(acquired) => break acquired,
                    Err(WriteLeaseError::Busy) => wait_for_writer(),
                    Err(error) => return Err(error.into()),
                }
            };
            let published = latest.as_ref().unwrap_or(&candidate);
            if !input.still_matches_source(published) {
                return Err(WriteLeaseError::RevisionChanged.into());
            }
            let lookup = input.verify_candidates(published, check)?;
            if lookup.warning.is_some() {
                warning = lookup.warning;
            }
            if let Some(matched) = lookup.matched {
                return Ok(ProjectOperationCompletion::matched_volume(
                    Arc::clone(&identity),
                    matched,
                ));
            }
            if latest.is_some() {
                return Err(WriteLeaseError::RevisionChanged.into());
            }
            let mut generation = input.generation;
            generation.mesher = metadata.as_ref().map(|metadata| metadata.recipe.clone());
            generation.surface_strategy = metadata.map(|metadata| metadata.surface);
            let (state, id) = mesh_assets::publish_encoded_volume(
                candidate,
                encoded,
                VolumeOrigin::Import {
                    digest: input.source_digest,
                    generation,
                },
                &lease,
                check,
            )?;
            Ok(ProjectOperationCompletion::published_volume(
                Arc::clone(&identity),
                state,
                id,
            ))
        })();
        result
            .unwrap_or_else(|error| ProjectOperationCompletion::update(identity, Err(error)))
            .with_volume_mesh_warning(warning)
    }
}

impl ProjectService {
    /// 准入当前工程内的 Solid 3D 导入件；worker 消费前保持清单写操作排他。
    pub fn begin_import_volume_mesh(
        &mut self,
        part: &str,
        max_size_mm: f64,
    ) -> Result<PreparedImportVolumeMesh, ProjectError> {
        self.begin_import_volume_mesh_from_geometry(part, 0, max_size_mm, 0)
    }

    pub fn begin_import_volume_mesh_from_geometry(
        &mut self,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
        preferred_threads: u32,
    ) -> Result<PreparedImportVolumeMesh, ProjectError> {
        self.begin_import_volume_mesh_with_threads(part, ordinal, max_size_mm, preferred_threads, 0)
    }

    /// 冻结本次边界与体网格额度，后续设置变更不影响已准入任务。
    pub fn begin_import_volume_mesh_with_threads(
        &mut self,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
        preferred_threads: u32,
        preferred_volume_threads: u32,
    ) -> Result<PreparedImportVolumeMesh, ProjectError> {
        self.ensure_project_writable()?;
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        next_revision(state.revision)?;
        if ordinal == 0 {
            let record = state.import_record(part)?;
            self.require_volume_mesh_source(state, record, state.import_source(record)?)?;
            if self.analysis_mesh_type(part) != Some(super::SOLID_3D_MESH_TYPE) {
                return Err(ProjectError::CommandInvalid(
                    "select Solid 3D before generating a volume mesh".to_owned(),
                ));
            }
        }
        let allocation = configured_thread_allocation(preferred_threads, preferred_volume_threads)
            .map_err(|error| ProjectError::CommandInvalid(error.to_string()))?;
        let input = VolumeGenerationInput::new(state, part, ordinal, max_size_mm, allocation)?;
        let candidate = state.clone();
        let identity = Arc::new(());
        self.pending_project = Some(PendingProjectOperation {
            identity: Arc::clone(&identity),
            expected: Some(self.current()?),
        });
        Ok(PreparedImportVolumeMesh {
            identity,
            cancelled: Arc::new(AtomicBool::new(false)),
            candidate,
            input,
            warning: None,
        })
    }

    /// 查找同一零件及来源表面修订最后发布的体网格，旧修订仍可独立读取。
    pub fn generated_volume_for_import(&self, part: &str) -> Option<(String, u64)> {
        self.volume_mesh_refs_for_import(part)
            .filter(|asset| {
                asset
                    .volume_import
                    .as_ref()
                    .is_some_and(|origin| origin.geometry_repair_ordinal == 0)
            })
            .max_by_key(|asset| asset.revision)
            .map(|asset| (asset.id.clone(), asset.revision))
    }

    pub(crate) fn default_analysis_volume_for_import(&self, part: &str) -> Option<(String, u64)> {
        default_analysis_volume(self.volume_mesh_refs_for_import(part))
            .map(|asset| (asset.id.clone(), asset.revision))
    }

    #[cfg(test)]
    pub(super) fn matching_import_volume_mesh(
        &self,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
    ) -> Option<(String, u64)> {
        self.verify_matching_volume_mesh(part, ordinal, max_size_mm)
            .ok()?
            .map(|matched| (matched.asset_id, matched.asset_revision))
    }

    #[cfg(test)]
    fn verify_matching_volume_mesh(
        &self,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
    ) -> Result<Option<VolumeMeshMatch>, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let allocation = configured_thread_allocation(0, 0)
            .map_err(|error| ProjectError::CommandInvalid(error.to_string()))?;
        let input = VolumeGenerationInput::new(state, part, ordinal, max_size_mm, allocation)?;
        let lookup = input.verify_candidates(state, || Ok(()))?;
        match lookup {
            VolumeLookup {
                matched: Some(matched),
                ..
            } => Ok(Some(matched)),
            VolumeLookup {
                warning: Some(error),
                ..
            } => Err(error),
            _ => Ok(None),
        }
    }

    /// 跳转时合并纯新增的已发布网格引用，保留工作区、缓存和当前绑定。
    pub fn synchronize_volume_mesh_match(
        &mut self,
        matched: &VolumeMeshMatch,
    ) -> Result<(), ProjectError> {
        let current = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let published = &matched.published;
        let cannot_locate = || {
            ProjectError::CommandInvalid(
            "project changed on disk; the matching volume mesh cannot be located in this session".to_owned()
        )
        };
        let asset = published
            .mesh_assets
            .get(&matched.asset_id)
            .filter(|asset| asset.revision == matched.asset_revision)
            .ok_or_else(cannot_locate)?;
        if current.path != published.path
            || published.persisted_revision != Some(matched.project_revision)
        {
            return Err(cannot_locate());
        }
        let locally_known = current.mesh_assets.get(&matched.asset_id) == Some(asset);
        if current.persisted_revision == Some(matched.project_revision) {
            return if locally_known {
                Ok(())
            } else {
                Err(cannot_locate())
            };
        }
        self.ensure_project_writable()?;
        let current_revision = current.persisted_revision.ok_or_else(cannot_locate)?;
        if current.dirty || current_revision >= matched.project_revision {
            return Err(cannot_locate());
        }
        let mut unchanged = (**published).clone();
        unchanged.revision = current.revision;
        unchanged.persisted_revision = current.persisted_revision;
        let mut only_added_volumes = true;
        unchanged.mesh_assets.retain(|id, asset| {
            let known = current.mesh_assets.contains_key(id);
            if !known {
                only_added_volumes &= asset.kind == "volume" && asset.revision > current_revision;
            }
            known
        });
        if !only_added_volumes || unchanged != *current {
            return Err(cannot_locate());
        }
        let preserves_bindings = match self.preserves_analysis_bindings(current, published) {
            Ok(preserves) => preserves,
            Err(_error) if locally_known => return Ok(()),
            Err(error) => {
                return Err(ProjectError::CommandInvalid(format!(
                    "jumping to the matching volume mesh requires reopening the project because its current analysis binding could not be verified: {error}"
                )));
            }
        };
        if !preserves_bindings {
            // 目标已在本地工程树中时，无需采纳会改变分析绑定的清单。
            return if locally_known {
                Ok(())
            } else {
                Err(ProjectError::CommandInvalid(
                    "jumping to the matching volume mesh would change the current analysis binding; reopen the project"
                        .to_owned(),
                ))
            };
        }
        self.current = Some((**published).clone());
        Ok(())
    }

    fn preserves_analysis_bindings(
        &self,
        current: &ProjectState,
        published: &ProjectState,
    ) -> Result<bool, ProjectError> {
        let volumes = volume_assets_by_import(&published.mesh_assets);
        for record in &current.imports {
            if self.analysis_mesh_type(&record.id) != Some(super::SOLID_3D_MESH_TYPE) {
                continue;
            }
            let candidates = volumes
                .get(record.id.as_str())
                .into_iter()
                .flatten()
                .copied()
                .filter(|asset| volume_matches_state(published, asset, record));
            let Some(previous) = default_analysis_volume(
                candidates
                    .clone()
                    .filter(|asset| current.mesh_assets.contains_key(&asset.id)),
            ) else {
                continue;
            };
            if default_analysis_volume(candidates).is_some_and(|asset| asset.id != previous.id)
                && self
                    .require_generated_volume_mesh_file(&previous.id)
                    .is_ok()
                && super::MeshBindingPlan::manual_for_part(self, &record.id)
                    .map_err(|error| ProjectError::Io(error.to_string()))?
                    .is_none()
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn volume_mesh_generation(&self, asset: &str) -> Option<(u32, f64)> {
        let (_, asset) = self.generated_volume_asset(asset).ok()?;
        let origin = asset.volume_import.as_ref()?;
        Some((origin.geometry_repair_ordinal, origin.max_size_mm?))
    }

    /// 体网格是否为该零件来源索引网格的分析别名。
    pub fn volume_mesh_reuses_source(&self, asset: &str) -> bool {
        self.current
            .as_ref()
            .and_then(|state| state.mesh_assets.get(asset))
            .and_then(|asset| asset.volume_import.as_ref())
            .is_some_and(VolumeImport::reuses_indexed_source)
    }

    /// 已发布的离散体网格在生成时是否保留了原始表面三角形。
    pub fn volume_mesh_preserves_surface(&self, asset: &str) -> bool {
        self.current
            .as_ref()
            .and_then(|state| state.mesh_assets.get(asset))
            .and_then(|asset| asset.volume_import.as_ref())
            .is_some_and(|origin| origin.surface_strategy == Some(MeshSurfaceStrategy::Preserved))
    }

    /// 列出同一导入表面的已提交体网格修订，从新到旧，不读取载荷。
    pub fn volume_mesh_versions_for_import(&self, part: &str) -> Vec<(String, u64)> {
        ordered_versions(self.volume_mesh_refs_for_import(part))
    }

    /// 批量查询目录时按来源分组，每个旁置资产仅进入所属零件的候选集。
    pub(crate) fn part_volume_revisions(
        &self,
    ) -> Result<impl Iterator<Item = PartVolumeRevisions<'_>>, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let volumes = volume_assets_by_import(&state.mesh_assets);
        Ok(state.imports.iter().filter_map(move |record| {
            let surface = state.mesh_assets.get(&record.mesh_asset_id)?;
            let candidates = volumes
                .get(record.id.as_str())
                .into_iter()
                .flatten()
                .copied();
            if !mesh_source(record, Some(surface), candidates.clone()).can_select_solid_3d()
                && !candidates
                    .clone()
                    .any(|asset| volume_matches_state(state, asset, record))
            {
                return None;
            }
            let matching = candidates.filter(|asset| volume_matches_state(state, asset, record));
            Some(PartVolumeRevisions {
                part: &record.id,
                default_analysis: default_analysis_volume(matching.clone())
                    .map(|asset| (asset.id.clone(), asset.revision)),
                versions: ordered_versions(matching),
            })
        }))
    }

    fn volume_mesh_refs_for_import(&self, part: &str) -> impl Iterator<Item = &MeshAssetRef> {
        let source = self.current.as_ref().and_then(|state| {
            let record = state.imports.iter().find(|record| record.id == part)?;
            Some((state, record))
        });
        source.into_iter().flat_map(|(state, record)| {
            state
                .mesh_assets
                .values()
                .filter(move |asset| volume_matches_state(state, asset, record))
        })
    }

    pub fn volume_asset_revision(&self, id: &str) -> Option<u64> {
        self.generated_volume_asset(id)
            .ok()
            .map(|(_, asset)| asset.revision)
    }

    pub fn generated_volume_provenance(&self, id: &str) -> Option<(u64, String)> {
        let (_, asset) = self.generated_volume_asset(id).ok()?;
        Some((asset.revision, asset.source_revision.clone()?))
    }

    pub fn volume_asset_import_id(&self, id: &str) -> Option<&str> {
        let (_, asset) = self.generated_volume_asset(id).ok()?;
        asset
            .volume_import
            .as_ref()
            .map(|origin| origin.import_id.as_str())
    }

    pub fn require_generated_volume_mesh_file(&self, id: &str) -> Result<(), ProjectError> {
        let (state, asset) = self.generated_volume_asset(id)?;
        let path = resolve_asset_path(mesh_assets::project_root(state)?, &asset.relative_path)?;
        mesh_assets::require_volume_file(&path)
    }

    /// 读取已提交体网格的节点和四面体数量，只核对格式、摘要与计数前缀。
    pub fn generated_volume_mesh_counts(&self, id: &str) -> Result<VolumeMeshCounts, ProjectError> {
        let (state, asset) = self.generated_volume_asset(id)?;
        let path = resolve_asset_path(mesh_assets::project_root(state)?, &asset.relative_path)?;
        if asset
            .volume_import
            .as_ref()
            .is_some_and(VolumeImport::reuses_indexed_source)
        {
            return mesh_assets::read_imported_mesh_counts(&path, &asset.digest);
        }
        let counts = mesh_assets::read_volume_metadata(&path, &asset.digest)?;
        if counts.region_count != 1
            || counts.boundary_group_count == 0
            || asset.step_generation.as_ref().is_some_and(|generation| {
                generation.boundary_group_face_ids.len() != counts.boundary_group_count as usize
            })
        {
            return Err(ProjectError::ManifestInvalid(format!(
                "volume mesh metadata does not match asset {id}"
            )));
        }
        Ok(counts.counts)
    }

    pub fn read_generated_volume_mesh(&self, id: &str) -> Result<TetMesh, ProjectError> {
        let (state, asset) = self.generated_volume_asset(id)?;
        if asset.step_generation.is_some() {
            return self.read_generated_step_mesh(id).map(|(_, mesh)| mesh);
        }
        read_import_volume_mesh(state, asset)
    }

    fn generated_volume_asset(
        &self,
        id: &str,
    ) -> Result<(&ProjectState, &MeshAssetRef), ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let asset = state
            .mesh_assets
            .get(id)
            .filter(|asset| {
                asset.kind == "volume"
                    && (asset.step_generation.is_some() || asset.volume_import.is_some())
            })
            .ok_or_else(|| {
                ProjectError::CommandInvalid(format!("unknown generated mesh asset {id}"))
            })?;
        Ok((state, asset))
    }
}

fn read_import_volume_mesh(
    state: &ProjectState,
    asset: &MeshAssetRef,
) -> Result<TetMesh, ProjectError> {
    let path = resolve_asset_path(mesh_assets::project_root(state)?, &asset.relative_path)?;
    let imported = asset
        .volume_import
        .as_ref()
        .is_some_and(VolumeImport::reuses_indexed_source);
    let mesh = match (
        imported,
        mesh_assets::read_verified_mesh(&path, &asset.digest)?,
    ) {
        (false, MeshAsset::Volume(mesh)) => Some(mesh),
        (true, MeshAsset::Indexed(mesh)) => mesh.volume().map_err(ProjectError::ManifestInvalid)?,
        _ => None,
    }
    .ok_or_else(|| {
        ProjectError::ManifestInvalid(format!("mesh asset {} is not a volume", asset.id))
    })?;
    if mesh.region_count != 1 || mesh.boundary_group_count == 0 {
        return Err(ProjectError::ManifestInvalid(format!(
            "mesh asset {} requires one bounded volume region",
            asset.id
        )));
    }
    Ok(mesh)
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), ProjectError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(ProjectError::VolumeMeshCancelled);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
