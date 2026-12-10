//! 每个零件显式提交的分析网格类型与来源能力校验。
use super::import_volume_mesh::volume_assets_by_import;
use super::model::{MeshAssetRef, next_revision};
use super::plan_settings::validate_plan_target;
use super::storage::write_manifest;
use super::{ImportRecord, ProjectError, ProjectService, ProjectSnapshot, ProjectState};
use panta_file_exchange::import::ImportFormat;
use panta_mesh::{IndexedRemeshCapability, MeshAsset};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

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
pub(super) struct MeshSource {
    generation: MeshGeneration,
    original_tet: bool,
}

impl MeshSource {
    pub(super) fn can_select_solid_3d(self) -> bool {
        self.can_generate_volume_mesh() || self.can_reuse_original_tet()
    }

    pub(super) fn can_generate_volume_mesh(self) -> bool {
        self.generation == MeshGeneration::Available
    }

    pub(super) fn can_reuse_original_tet(self) -> bool {
        self.original_tet
    }

    pub(super) fn volume_mesh_blocked_reason(self) -> Option<&'static str> {
        match self.generation {
            MeshGeneration::Blocked { code, .. } => Some(code),
            MeshGeneration::Available | MeshGeneration::Unsupported => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MeshGeneration {
    Available,
    Unsupported,
    Blocked {
        code: &'static str,
        detail: &'static str,
    },
}

pub(super) fn mesh_source<'a>(
    record: &ImportRecord,
    source: Option<&MeshAssetRef>,
    volumes: impl Iterator<Item = &'a MeshAssetRef>,
) -> MeshSource {
    mesh_source_with_remesh(record, source, volumes, None)
}

fn mesh_source_with_remesh<'a>(
    record: &ImportRecord,
    source: Option<&MeshAssetRef>,
    mut volumes: impl Iterator<Item = &'a MeshAssetRef>,
    legacy_remesh: Option<IndexedRemeshCapability>,
) -> MeshSource {
    MeshSource {
        generation: source.map_or(MeshGeneration::Unsupported, |source| {
            mesh_generation(record, source, legacy_remesh)
        }),
        original_tet: source.is_some_and(|source| {
            source.kind == "indexed"
                && volumes.any(|asset| {
                    asset.volume_import.as_ref().is_some_and(|origin| {
                        origin.reuses_indexed_source() && origin.matches_source(record, source)
                    })
                })
        }),
    }
}

fn mesh_generation(
    record: &ImportRecord,
    source: &MeshAssetRef,
    legacy_remesh: Option<IndexedRemeshCapability>,
) -> MeshGeneration {
    match (record.format.as_str(), source.kind.as_str()) {
        ("stl", "surface") => MeshGeneration::Available,
        (format, "surface")
            if ImportFormat::is_geometry_id(format)
                && record.mesh_type == SOLID_3D_MESH_TYPE
                && source.geometry.is_some() =>
        {
            MeshGeneration::Available
        }
        (_, "indexed") => indexed_mesh_generation(
            source
                .indexed_import
                .as_ref()
                .and_then(|indexed| indexed.remesh)
                .or(legacy_remesh),
        ),
        _ => MeshGeneration::Unsupported,
    }
}

type LegacyRemeshResults = HashMap<(String, String), IndexedRemeshCapability>;

/// 每个工程会话只为缺少重划资格的来源验证已提交的拓扑。
#[derive(Debug, Default)]
pub(super) struct LegacyRemeshCache(Mutex<LegacyRemeshResults>);

impl LegacyRemeshCache {
    fn get(&self, asset: &MeshAssetRef) -> Option<IndexedRemeshCapability> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&Self::key(asset))
            .copied()
    }

    pub(super) fn needs_activation_check(&self, asset: &MeshAssetRef) -> bool {
        asset
            .indexed_import
            .as_ref()
            .is_some_and(|indexed| indexed.remesh.is_none())
            && self.get(asset).is_none()
    }

    pub(super) fn cache_activation(
        &self,
        asset: &MeshAssetRef,
        result: crate::fsm::open_saved_stl::ActivatedRemesh,
    ) {
        if asset.relative_path == result.relative_path && asset.digest == result.digest {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert((result.relative_path, result.digest), result.capability);
        }
    }

    fn key(asset: &MeshAssetRef) -> (String, String) {
        (asset.relative_path.clone(), asset.digest.clone())
    }

    fn resolve(
        &self,
        state: &ProjectState,
        source: &MeshAssetRef,
        verified: Option<&MeshAsset>,
    ) -> Option<IndexedRemeshCapability> {
        if source.indexed_import.as_ref()?.remesh.is_some() {
            return None;
        }
        if let Some(cached) = self.get(source) {
            return Some(cached);
        }
        let root = state.path.parent()?;
        let result = super::indexed_import::read_indexed_remesh(root, source, verified)?;
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(Self::key(source), result);
        Some(result)
    }
}

fn indexed_mesh_generation(capability: Option<IndexedRemeshCapability>) -> MeshGeneration {
    use IndexedRemeshCapability::{
        BoundaryLabels, Eligible, InconsistentOrientation, InvalidBoundary, MultipleRegions,
        MultipleShells, NonmanifoldSurface, OpenSurface,
    };

    let (code, detail) = match capability {
        Some(Eligible) => return MeshGeneration::Available,
        Some(OpenSurface) => (
            "indexed-open-surface",
            "indexed mesh has an open boundary and requires a closed surface for remeshing",
        ),
        Some(NonmanifoldSurface) => (
            "indexed-nonmanifold-surface",
            "indexed mesh has a nonmanifold boundary",
        ),
        Some(InconsistentOrientation) => (
            "indexed-inconsistent-orientation",
            "indexed mesh has inconsistent boundary triangle orientation",
        ),
        Some(MultipleShells) => (
            "indexed-multiple-shells",
            "indexed mesh must contain one edge-connected boundary shell for remeshing",
        ),
        Some(MultipleRegions) => (
            "indexed-multiple-regions",
            "indexed mesh contains multiple tetrahedral regions",
        ),
        Some(BoundaryLabels) => (
            "indexed-boundary-labels",
            "discrete volume meshing cannot preserve the indexed mesh's boundary labels",
        ),
        Some(InvalidBoundary) => (
            "indexed-invalid-boundary",
            "indexed mesh has an invalid boundary for remeshing",
        ),
        None => (
            "indexed-unverified",
            "the indexed mesh source could not be verified for remeshing",
        ),
    };
    MeshGeneration::Blocked { code, detail }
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
            !mesh_source(
                record,
                mesh_assets.get(&record.mesh_asset_id),
                volumes.get(part.as_str()).into_iter().flatten().copied(),
            )
            .can_select_solid_3d()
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
    pub(super) fn resolved_mesh_source(
        &self,
        state: &ProjectState,
        record: &ImportRecord,
        source: Option<&MeshAssetRef>,
        verified: Option<&MeshAsset>,
    ) -> MeshSource {
        let legacy_remesh = source.and_then(|asset| match verified {
            Some(verified) => self.legacy_remesh.resolve(state, asset, Some(verified)),
            None => self.legacy_remesh.get(asset),
        });
        mesh_source_with_remesh(record, source, state.mesh_assets.values(), legacy_remesh)
    }

    pub(super) fn require_volume_mesh_source(
        &self,
        state: &ProjectState,
        record: &ImportRecord,
        source: &MeshAssetRef,
    ) -> Result<(), ProjectError> {
        let legacy_remesh = self.legacy_remesh.resolve(state, source, None);
        match mesh_generation(record, source, legacy_remesh) {
            MeshGeneration::Available => Ok(()),
            MeshGeneration::Blocked { detail, .. } => {
                Err(ProjectError::CommandInvalid(detail.to_owned()))
            }
            MeshGeneration::Unsupported => Err(ProjectError::CommandInvalid(
                "volume mesh generation is unavailable for this source".to_owned(),
            )),
        }
    }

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
            &self.legacy_remesh,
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
    cache: &LegacyRemeshCache,
    expected_path: &Path,
    expected_revision: u64,
    import_id: &str,
    mesh_type: &str,
) -> Result<ProjectState, ProjectError> {
    let record = validate_plan_target(state, expected_path, expected_revision, import_id)?;
    let unavailable = || {
        ProjectError::CommandInvalid("analysis mesh type is unavailable for this part".to_owned())
    };
    if mesh_type != SOLID_3D_MESH_TYPE {
        return Err(unavailable());
    }
    let source = state.mesh_assets.get(&record.mesh_asset_id);
    let legacy_remesh = source.and_then(|asset| cache.resolve(state, asset, None));
    if !mesh_source_with_remesh(record, source, state.mesh_assets.values(), legacy_remesh)
        .can_select_solid_3d()
        && !has_repair_geometry(import_id, &state.geometry_repairs)
    {
        return Err(unavailable());
    }
    let kind = AnalysisMeshType::Solid3d;
    let mut candidate = state.clone();
    if state.analysis_mesh_types.get(import_id) != Some(&kind) {
        if let Some(legacy_remesh) = legacy_remesh
            && let Some(indexed) = candidate
                .mesh_assets
                .get_mut(&record.mesh_asset_id)
                .and_then(|asset| asset.indexed_import.as_mut())
        {
            indexed.remesh = Some(legacy_remesh);
        }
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
