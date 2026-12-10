//! 从工程内的导入表面生成四面体资产，并保持来源和修订的关联。

use super::analysis_mesh_type::{MeshSource, mesh_source};
use super::command_job::PendingProjectOperation;
use super::mesh_assets::{self, VolumeOrigin};
use super::mesh_worker::{
    MeshSurfaceStrategy, MeshWorkerMetadata, MeshWorkerResult, current_recipe_id,
};
use super::model::{MeshAssetRef, next_revision};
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
                    record.mesh_type == super::SOLID_3D_MESH_TYPE
                        && surface.indexed_import.is_some()
                        && (self.reuses_indexed_source() || self.valid_generation_size())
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

pub(crate) struct PartVolumeRevisions<'a> {
    pub(crate) part: &'a str,
    pub(crate) versions: Vec<(String, u64)>,
}

/// 后台网格任务的拥有式输入。来源读写由 worker 完成，服务只准入及消费终态。
#[derive(Debug)]
pub struct PreparedImportVolumeMesh {
    identity: Arc<()>,
    cancelled: Arc<AtomicBool>,
    candidate: ProjectState,
    generation: VolumeImport,
}

impl PreparedImportVolumeMesh {
    pub fn max_size_mm(&self) -> f64 {
        self.generation.max_size_mm.unwrap_or_default()
    }

    pub fn cancellation(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelled)
    }

    pub fn read_brep(&self) -> Result<Option<Vec<u8>>, ProjectError> {
        check_cancelled(&self.cancelled)?;
        if self.generation.geometry_repair_ordinal > 0 {
            let repair = self
                .candidate
                .geometry_repairs
                .get(&self.generation.import_id)
                .and_then(|repairs| repairs.get(&self.generation.geometry_repair_ordinal))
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
        let source = &self.candidate.mesh_assets[&self.generation.surface_asset_id];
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
        let source = &self.candidate.mesh_assets[&self.generation.surface_asset_id];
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
        let source = &self.candidate.mesh_assets[&self.generation.surface_asset_id];
        let path = resolve_asset_path(
            mesh_assets::project_root(&self.candidate)?,
            &source.relative_path,
        )?;
        std::fs::copy(path, destination)
            .map_err(|error| ProjectError::ManifestInvalid(error.to_string()))?;
        check_cancelled(&self.cancelled)?;
        Ok(source.digest.clone())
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
        let Self {
            identity,
            cancelled,
            candidate,
            mut generation,
        } = self;
        // 停止失败时子进程可能仍在运行。保留该诊断，而普通计算结果仍以取消为先。
        let outcome = match outcome {
            Err(error @ ProjectError::VolumeMeshWorkerReapFailed(_)) => {
                return ProjectOperationCompletion::update(identity, Err(error));
            }
            outcome => outcome,
        };
        let result = (|| {
            check_cancelled(&cancelled)?;
            let (mesh, metadata) = outcome?;
            if let Some(metadata) = metadata {
                generation.mesher = Some(metadata.recipe);
                generation.surface_strategy = Some(metadata.surface);
            }
            let digest = candidate.mesh_assets[&generation.surface_asset_id]
                .digest
                .clone();
            let (state, _) = mesh_assets::publish_generated_volume(
                candidate,
                mesh,
                VolumeOrigin::Import { digest, generation },
                || check_cancelled(&cancelled),
            )?;
            Ok(state)
        })();
        ProjectOperationCompletion::update(identity, result)
    }
}

impl ProjectService {
    /// 准入当前工程内的 Solid 3D 导入件；worker 消费前保持清单写操作排他。
    pub fn begin_import_volume_mesh(
        &mut self,
        part: &str,
        max_size_mm: f64,
    ) -> Result<PreparedImportVolumeMesh, ProjectError> {
        self.begin_import_volume_mesh_from_geometry(part, 0, max_size_mm)
    }

    pub fn begin_import_volume_mesh_from_geometry(
        &mut self,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
    ) -> Result<PreparedImportVolumeMesh, ProjectError> {
        self.ensure_project_writable()?;
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        next_revision(state.revision)?;
        let record = state
            .imports
            .iter()
            .find(|record| record.id == part)
            .ok_or_else(|| ProjectError::ImportRecordMissing(part.to_owned()))?;
        if ordinal == 0 && self.analysis_mesh_type(part) != Some(super::SOLID_3D_MESH_TYPE) {
            return Err(ProjectError::CommandInvalid(
                "select Solid 3D before generating a volume mesh".to_owned(),
            ));
        }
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
        let generation = VolumeImport {
            import_id: part.to_owned(),
            surface_asset_id: surface.id.clone(),
            surface_revision: surface.revision,
            max_size_mm: Some(max_size_mm),
            geometry_digest: surface
                .geometry
                .as_ref()
                .map(|geometry| geometry.digest.clone())
                .or_else(|| repair.map(|repair| repair.brep_digest.clone())),
            geometry_repair_ordinal: ordinal,
            geometry_identity: repair.map(|repair| repair.geometry_identity.clone()),
            mesher: None,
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
            generation,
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

    pub fn matching_import_volume_mesh(
        &self,
        part: &str,
        ordinal: u32,
        max_size_mm: f64,
    ) -> Option<(String, u64)> {
        if !max_size_mm.is_finite() || max_size_mm <= 0.0 {
            return None;
        }
        let recipe = current_recipe_id().ok()?;
        self.volume_mesh_refs_for_import(part)
            .filter(|asset| {
                asset.volume_import.as_ref().is_some_and(|origin| {
                    origin.geometry_repair_ordinal == ordinal
                        && origin.mesher.as_deref() == Some(recipe)
                        && origin
                            .max_size_mm
                            .is_some_and(|size| size.to_bits() == max_size_mm.to_bits())
                }) && self.require_generated_volume_mesh_file(&asset.id).is_ok()
            })
            .max_by_key(|asset| asset.revision)
            .map(|asset| (asset.id.clone(), asset.revision))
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
            if mesh_source(record, Some(surface), candidates.clone()) == MeshSource::DisplayOnly
                && !candidates
                    .clone()
                    .any(|asset| volume_matches_state(state, asset, record))
            {
                return None;
            }
            Some(PartVolumeRevisions {
                part: &record.id,
                versions: ordered_versions(
                    candidates.filter(|asset| volume_matches_state(state, asset, record)),
                ),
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
            (true, MeshAsset::Indexed(mesh)) => {
                mesh.volume().map_err(ProjectError::ManifestInvalid)?
            }
            _ => None,
        }
        .ok_or_else(|| ProjectError::ManifestInvalid("mesh asset is not a volume".to_owned()))?;
        if mesh.region_count != 1 || mesh.boundary_group_count == 0 {
            return Err(ProjectError::ManifestInvalid(
                "generated mesh asset requires one bounded volume region".to_owned(),
            ));
        }
        Ok(mesh)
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

fn check_cancelled(cancelled: &AtomicBool) -> Result<(), ProjectError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(ProjectError::VolumeMeshCancelled);
    }
    Ok(())
}
