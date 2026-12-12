//! Persisted per-part geometry repair revisions and frozen worker inputs.

use super::mesh_assets::{self, MeshAssetPublication};
use super::model::{self, MeshAssetRef, next_revision};
use super::repository::WriteLease;
use super::{
    ImportRecord, ProjectError, ProjectOperationCompletion, ProjectService, ProjectState,
    resolve_asset_path,
};
use panta_file_exchange::import::source_digest as hash_source;
use panta_mesh::{MeshAsset, MeshAssetRef as MeshPayloadRef, SurfaceMesh, encode_mesh_asset_ref};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

const REPAIR_BREP_SIGNATURE: &[u8] = b"PANTABREP\x01";
const MAX_REPAIR_ORDINALS: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct GeometryRepairRef {
    pub(super) ordinal: u32,
    #[serde(default)]
    pub(super) source_ordinal: u32,
    pub(super) source_asset_id: String,
    pub(super) source_digest: String,
    pub(super) geometry_identity: String,
    pub(super) brep_relative_path: String,
    pub(super) brep_digest: String,
    pub(super) surface_asset_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) tolerance_mm: Option<f64>,
}

/// Frozen source identity and immutable asset references for a repair worker.
#[derive(Debug, Clone)]
pub struct GeometryRepairSource {
    activation: Arc<crate::fsm::open_saved_stl::ActivationCoordinator>,
    activation_generation: u64,
    project_path: std::path::PathBuf,
    project_revision: u64,
    part: String,
    ordinal: u32,
    name: String,
    format: String,
    triangle_count: u64,
    original_surface: MeshAssetRef,
    original_geometry: Option<super::geometry_import::GeometryAsset>,
    repair: Option<GeometryRepairRef>,
    repair_surface: Option<MeshAssetRef>,
}

impl GeometryRepairSource {
    pub fn source_name(&self) -> &str {
        &self.name
    }
    pub fn format(&self) -> &str {
        &self.format
    }

    pub fn triangle_count(&self) -> u64 {
        self.triangle_count
    }

    pub fn read_brep(&self) -> Result<Option<Vec<u8>>, ProjectError> {
        if let Some(repair) = &self.repair {
            return read_repair_brep(self.root()?, repair).map(Some);
        }
        self.original_geometry
            .as_ref()
            .map(|geometry| geometry.read(self.root()?))
            .transpose()
    }

    pub fn read_surface(&self) -> Result<SurfaceMesh, ProjectError> {
        let asset = self
            .repair_surface
            .as_ref()
            .unwrap_or(&self.original_surface);
        let path = resolve_asset_path(self.root()?, &asset.relative_path)?;
        match mesh_assets::read_verified_mesh(&path, &asset.digest)? {
            MeshAsset::Surface(mesh) => Ok(mesh),
            _ => Err(ProjectError::ManifestInvalid(format!(
                "geometry repair source {} is not a surface",
                asset.id
            ))),
        }
    }

    fn root(&self) -> Result<&Path, ProjectError> {
        self.project_path
            .parent()
            .ok_or_else(|| ProjectError::Io("project has no package directory".to_owned()))
    }
}

pub(super) fn read_repair_brep(
    root: &Path,
    repair: &GeometryRepairRef,
) -> Result<Vec<u8>, ProjectError> {
    let path = resolve_asset_path(root, &repair.brep_relative_path)?;
    let mut bytes = fs::read(&path)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
    if hash_source(&bytes) != repair.brep_digest
        || !bytes.starts_with(REPAIR_BREP_SIGNATURE)
        || bytes.len() == REPAIR_BREP_SIGNATURE.len()
    {
        return Err(ProjectError::ManifestInvalid(format!(
            "invalid repaired geometry asset {}",
            repair.geometry_identity
        )));
    }
    drop(bytes.drain(..REPAIR_BREP_SIGNATURE.len()));
    Ok(bytes)
}

/// Owns the candidate state and sidecars until the write lease publishes them.
#[derive(Debug)]
pub struct PreparedGeometryRepairCommit {
    identity: Arc<()>,
    candidate: ProjectState,
    part: String,
    ordinal: u32,
    source_ordinal: u32,
    source_asset_id: String,
    source_digest: String,
    geometry_identity: String,
    brep: Vec<u8>,
    surface: SurfaceMesh,
    tolerance_mm: Option<f64>,
}

impl PreparedGeometryRepairCommit {
    pub fn cancel(self) -> ProjectOperationCompletion {
        ProjectOperationCompletion::update(self.identity, Err(ProjectError::VolumeMeshCancelled))
    }

    pub fn finish(self) -> ProjectOperationCompletion {
        let Self {
            identity,
            mut candidate,
            part,
            ordinal,
            source_ordinal,
            source_asset_id,
            source_digest,
            geometry_identity,
            brep,
            surface,
            tolerance_mm,
        } = self;
        let result = (|| {
            let lease = WriteLease::acquire(&candidate)?;
            let root = mesh_assets::project_root(&candidate)?;
            let mut brep_bytes = REPAIR_BREP_SIGNATURE.to_vec();
            brep_bytes.extend_from_slice(&brep);
            let brep_digest = hash_source(&brep_bytes);
            let brep_relative_path = format!(
                "assets/geometry/{geometry_identity}-{}.pbrep",
                &brep_digest[7..]
            );
            let brep_path = resolve_asset_path(root, &brep_relative_path)?;
            let brep_created = mesh_assets::write_mesh_bytes_or_reuse(&brep_path, &brep_bytes)?
                .ok_or_else(|| {
                    ProjectError::ImportAssetWriteFailed(
                        "repair geometry asset path collision".to_owned(),
                    )
                })?;
            let mut brep_publication = MeshAssetPublication {
                path: brep_path.clone(),
                created: brep_created,
                receipt_digest: brep_created.then_some(brep_digest.clone()),
                committed: false,
            };
            let (surface_bytes, surface_digest) =
                encode_mesh_asset_ref(MeshPayloadRef::Surface(&surface)).map_err(|error| {
                    ProjectError::CommandInvalid(format!("invalid repaired surface mesh: {error}"))
                })?;
            let surface_id = format!("mesh-repair-{part}-r{ordinal}");
            let surface_relative =
                format!("assets/meshes/{surface_id}-{}.pmesh", &surface_digest[7..]);
            let surface_path = resolve_asset_path(root, &surface_relative)?;
            let surface_created =
                mesh_assets::write_mesh_bytes_or_reuse(&surface_path, &surface_bytes)?.ok_or_else(
                    || {
                        ProjectError::ImportAssetWriteFailed(
                            "repair surface asset path collision".to_owned(),
                        )
                    },
                )?;
            let mut surface_publication = MeshAssetPublication {
                path: surface_path,
                created: surface_created,
                receipt_digest: surface_created.then_some(surface_digest.clone()),
                committed: false,
            };
            let surface_asset = MeshAssetRef {
                id: surface_id.clone(),
                revision: next_revision(candidate.revision)?,
                format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
                kind: "surface".to_owned(),
                relative_path: surface_relative,
                digest: surface_digest,
                units: "millimeters".to_owned(),
                source_revision: Some(source_digest.clone()),
                step_generation: None,
                volume_import: None,
                geometry: None,
                indexed_import: None,
            };
            let brep_relative_path = relative_to_project(&candidate, &brep_path)?;
            candidate
                .mesh_assets
                .insert(surface_id.clone(), surface_asset);
            candidate
                .geometry_repairs
                .entry(part.clone())
                .or_default()
                .insert(
                    ordinal,
                    GeometryRepairRef {
                        ordinal,
                        source_ordinal,
                        source_asset_id,
                        source_digest,
                        geometry_identity,
                        brep_relative_path,
                        brep_digest,
                        surface_asset_id: surface_id,
                        tolerance_mm,
                    },
                );
            candidate.revision = next_revision(candidate.revision)?;
            candidate.dirty = false;
            // These are immutable content-addressed sidecars. Preserve them if
            // manifest replacement reports an uncertain result; reopening can
            // then verify the manifest's exact references.
            brep_publication.committed = true;
            surface_publication.committed = true;
            lease.commit_with_before_replace(&mut candidate, || Ok(()))?;
            Ok(candidate)
        })();
        ProjectOperationCompletion::update(identity, result)
    }
}

impl ProjectService {
    pub fn geometry_repair_source(
        &self,
        part: &str,
        ordinal: u32,
    ) -> Result<GeometryRepairSource, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let record = state
            .imports
            .iter()
            .find(|record| record.id == part)
            .ok_or_else(|| ProjectError::ImportRecordMissing(part.to_owned()))?;
        let original_surface = state
            .mesh_assets
            .get(&record.mesh_asset_id)
            .cloned()
            .ok_or_else(|| {
                ProjectError::ManifestInvalid("import surface asset is missing".to_owned())
            })?;
        let repair = if ordinal == 0 {
            None
        } else {
            Some(
                state
                    .geometry_repairs
                    .get(part)
                    .and_then(|repairs| repairs.get(&ordinal))
                    .cloned()
                    .ok_or_else(|| {
                        ProjectError::CommandInvalid(format!(
                            "unknown geometry repair ordinal {ordinal}"
                        ))
                    })?,
            )
        };
        let repair_surface = repair
            .as_ref()
            .and_then(|entry| state.mesh_assets.get(&entry.surface_asset_id))
            .cloned();
        if repair.is_some() && repair_surface.is_none() {
            return Err(ProjectError::ManifestInvalid(
                "repaired surface asset is missing".to_owned(),
            ));
        }
        Ok(GeometryRepairSource {
            activation: Arc::clone(&self.activation),
            activation_generation: self.activation.generation(),
            project_path: state.path.clone(),
            project_revision: state.revision,
            part: part.to_owned(),
            ordinal,
            name: record.source_name.clone(),
            format: record.format.clone(),
            triangle_count: record.triangle_count,
            original_geometry: original_surface.geometry.clone(),
            original_surface,
            repair,
            repair_surface,
        })
    }

    pub fn geometry_repair_ordinals(&self, part: &str) -> Result<Vec<u32>, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        if !state.imports.iter().any(|record| record.id == part) {
            return Err(ProjectError::ImportRecordMissing(part.to_owned()));
        }
        Ok(repair_ordinals(state, part))
    }

    /// 按导入顺序返回来源序号，只读取当前工程的内存清单。
    pub fn geometry_repair_catalog(&self) -> Vec<(&str, Vec<u32>)> {
        let Some(state) = &self.current else {
            return Vec::new();
        };
        state
            .imports
            .iter()
            .map(|record| (record.id.as_str(), repair_ordinals(state, &record.id)))
            .collect()
    }

    pub fn begin_geometry_repair_commit(
        &mut self,
        source: &GeometryRepairSource,
        brep: Vec<u8>,
        surface: SurfaceMesh,
        tolerance_mm: Option<f64>,
    ) -> Result<PreparedGeometryRepairCommit, ProjectError> {
        self.ensure_project_writable()?;
        if !Arc::ptr_eq(&source.activation, &self.activation)
            || source.activation_generation != self.activation.generation()
        {
            return Err(ProjectError::CommandInvalid(
                "geometry repair source belongs to a stale activation".to_owned(),
            ));
        }
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        if state.path != source.project_path || state.revision != source.project_revision {
            return Err(ProjectError::CommandInvalid(
                "geometry repair source belongs to a stale project revision".to_owned(),
            ));
        }
        let record = state
            .imports
            .iter()
            .find(|record| record.id == source.part)
            .ok_or_else(|| ProjectError::ImportRecordMissing(source.part.clone()))?;
        let original = state
            .mesh_assets
            .get(&record.mesh_asset_id)
            .ok_or_else(|| {
                ProjectError::ManifestInvalid("import surface asset is missing".to_owned())
            })?;
        let current_repair = if source.ordinal == 0 {
            None
        } else {
            state
                .geometry_repairs
                .get(&source.part)
                .and_then(|entries| entries.get(&source.ordinal))
        };
        let source_still_matches = match (&source.repair, current_repair) {
            (None, None) => true,
            (Some(frozen), Some(current)) => {
                frozen == current
                    && source.repair_surface.as_ref().is_some_and(|surface| {
                        state.mesh_assets.get(&current.surface_asset_id) == Some(surface)
                    })
            }
            _ => false,
        };
        let tolerance_valid = match source.format.as_str() {
            "step" | "stp" => tolerance_mm
                .is_some_and(|value| value.is_finite() && (0.001..=0.10).contains(&value)),
            "stl" => tolerance_mm.is_none(),
            _ => false,
        };
        if original != &source.original_surface
            || !source_still_matches
            || source.ordinal != source.repair.as_ref().map_or(0, |repair| repair.ordinal)
            || brep.is_empty()
            || !tolerance_valid
        {
            return Err(ProjectError::CommandInvalid(
                "geometry repair source changed or output is empty".to_owned(),
            ));
        }
        let mut candidate = state.clone();
        let repairs = candidate
            .geometry_repairs
            .entry(source.part.clone())
            .or_default();
        if repairs.len() >= MAX_REPAIR_ORDINALS {
            return Err(ProjectError::CommandInvalid(
                "geometry repair ordinal limit reached".to_owned(),
            ));
        }
        let ordinal = repairs
            .keys()
            .next_back()
            .copied()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| {
                ProjectError::CommandInvalid("geometry repair ordinal exhausted".to_owned())
            })?;
        next_revision(state.revision)?;
        let geometry_identity = format!("geometry-repair-{}-r{ordinal}", source.part);
        let identity = Arc::new(());
        self.pending_project = Some(super::command_job::PendingProjectOperation {
            identity: Arc::clone(&identity),
            expected: Some(self.current()?),
        });
        candidate.revision = state.revision;
        Ok(PreparedGeometryRepairCommit {
            identity,
            candidate,
            part: source.part.clone(),
            ordinal,
            source_ordinal: source.ordinal,
            source_asset_id: original.id.clone(),
            source_digest: original.digest.clone(),
            geometry_identity,
            brep,
            surface,
            tolerance_mm,
        })
    }
}

fn repair_ordinals(state: &ProjectState, part: &str) -> Vec<u32> {
    let mut ordinals = vec![0];
    if let Some(repairs) = state.geometry_repairs.get(part) {
        ordinals.extend(repairs.keys().copied());
    }
    ordinals
}

fn relative_to_project(state: &ProjectState, path: &Path) -> Result<String, ProjectError> {
    path.strip_prefix(mesh_assets::project_root(state)?)
        .map(|relative| {
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .map_err(|_| {
            ProjectError::ManifestInvalid("repair asset is outside project root".to_owned())
        })
}

pub(super) fn validate_geometry_repairs(
    imports: &[ImportRecord],
    assets: &BTreeMap<String, MeshAssetRef>,
    repairs: &BTreeMap<String, BTreeMap<u32, GeometryRepairRef>>,
) -> Result<(), ProjectError> {
    let records: BTreeMap<_, _> = imports
        .iter()
        .map(|record| (record.id.as_str(), record))
        .collect();
    let mut used_surfaces = BTreeSet::new();
    for (part, revisions) in repairs {
        let record = records.get(part.as_str()).ok_or_else(|| {
            ProjectError::ManifestInvalid("geometry repair references a missing import".to_owned())
        })?;
        let original = assets.get(&record.mesh_asset_id).ok_or_else(|| {
            ProjectError::ManifestInvalid("geometry repair original asset is missing".to_owned())
        })?;
        if revisions.is_empty() || revisions.len() > MAX_REPAIR_ORDINALS {
            return Err(ProjectError::ManifestInvalid(
                "geometry repair ordinal count is invalid".to_owned(),
            ));
        }
        for (ordinal, repair) in revisions {
            let surface = assets.get(&repair.surface_asset_id);
            let tolerance_valid = match record.format.as_str() {
                "step" | "stp" => repair
                    .tolerance_mm
                    .is_some_and(|value| value.is_finite() && (0.001..=0.10).contains(&value)),
                "stl" => repair.tolerance_mm.is_none(),
                _ => false,
            };
            if *ordinal == 0
                || *ordinal != repair.ordinal
                || repair.source_ordinal >= *ordinal
                || (repair.source_ordinal > 0 && !revisions.contains_key(&repair.source_ordinal))
                || repair.source_asset_id != original.id
                || repair.source_digest != original.digest
                || repair.geometry_identity != format!("geometry-repair-{part}-r{ordinal}")
                || !tolerance_valid
                || !model::is_sha256_digest(&repair.brep_digest)
                || Path::new(&repair.brep_relative_path)
                    .extension()
                    .is_none_or(|ext| ext != "pbrep")
                || !surface.is_some_and(|asset| {
                    asset.kind == "surface"
                        && asset.source_revision.as_ref() == Some(&original.digest)
                        && used_surfaces.insert(asset.id.as_str())
                })
            {
                return Err(ProjectError::ManifestInvalid(
                    "geometry repair index contains an invalid entry".to_owned(),
                ));
            }
        }
    }
    for origin in assets
        .values()
        .filter_map(|asset| asset.volume_import.as_ref())
        .filter(|origin| origin.geometry_repair_ordinal > 0)
    {
        if !repairs
            .get(&origin.import_id)
            .and_then(|entries| entries.get(&origin.geometry_repair_ordinal))
            .is_some_and(|repair| origin.matches_repair(repair))
        {
            return Err(ProjectError::ManifestInvalid(
                "volume mesh references a missing geometry repair".to_owned(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{GeometryImportInput, NativeImportSource, temp_directory};
    use std::time::{Duration, Instant};

    #[test]
    fn repair_queries_report_empty_state_without_an_open_project() {
        let service = ProjectService::new();
        assert!(service.geometry_repair_catalog().is_empty());
        assert!(matches!(
            service.geometry_repair_source("missing", 0),
            Err(ProjectError::NoProject)
        ));
        assert!(matches!(
            service.geometry_repair_ordinals("missing"),
            Err(ProjectError::NoProject)
        ));
    }

    fn surface() -> SurfaceMesh {
        SurfaceMesh {
            corner_normals: Vec::new(),
            triangles: vec![[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]],
        }
    }

    fn import_step(
        service: &mut ProjectService,
        root: &Path,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let source = root.join("part.step");
        fs::write(&source, b"step test source")?;
        let preview = NativeImportSource::read(service.native_import_scope()?, &source)?
            .prepare_geometry(GeometryImportInput {
                mesh: surface(),
                layers: Vec::new(),
                brep: b"original brep".to_vec(),
                embedded_triangle_count: 0,
                can_mesh_solid: true,
                source_units: "mm".to_owned(),
            })?;
        let request = service.begin_geometry_import(preview, false)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let record = loop {
            if let Some(record) = service.finish_import(request)? {
                break record;
            }
            assert!(Instant::now() < deadline, "geometry import timed out");
            std::thread::sleep(Duration::from_millis(1));
        };
        Ok(record.id)
    }

    fn finish_commit(
        service: &mut ProjectService,
        source: &GeometryRepairSource,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let prepared = service.begin_geometry_repair_commit(
            source,
            b"same repaired brep".to_vec(),
            surface(),
            (source.format() == "step").then_some(0.01),
        )?;
        service.finish_project_operation(prepared.finish())?;
        Ok(())
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "publishes compressed mesh sidecars through zstd native FFI"
    )]
    fn repair_revisions_reopen_and_same_brep_keeps_distinct_identity()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mut service = ProjectService::new();
        let project = service.create(&fixture.root, "Geometry repair")?;
        let part = import_step(&mut service, &fixture.root)?;
        let original = service.geometry_repair_source(&part, 0)?;
        assert_eq!(original.source_name(), "part.step");
        assert_eq!(original.format(), "step");
        finish_commit(&mut service, &original)?;
        let first = service.geometry_repair_source(&part, 1)?;
        finish_commit(&mut service, &first)?;
        assert_eq!(service.geometry_repair_ordinals(&part)?, vec![0, 1, 2]);
        drop(service);

        let mut reopened = ProjectService::new();
        reopened.open(&project.path)?;
        assert_eq!(reopened.geometry_repair_ordinals(&part)?, vec![0, 1, 2]);
        let first = reopened.geometry_repair_source(&part, 1)?;
        let second = reopened.geometry_repair_source(&part, 2)?;
        assert_eq!(
            first.read_brep()?.as_deref(),
            Some(&b"same repaired brep"[..])
        );
        assert_eq!(
            second.read_brep()?.as_deref(),
            Some(&b"same repaired brep"[..])
        );
        assert_ne!(
            first.repair.as_ref().map(|value| &value.geometry_identity),
            second.repair.as_ref().map(|value| &value.geometry_identity)
        );
        assert_eq!(first.read_surface()?.triangles.len(), 1);
        Ok(())
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "publishes compressed mesh sidecars through zstd native FFI"
    )]
    fn surface_only_stl_repair_uses_schema_six_and_promotes_trial_schema_five()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let source = fixture.root.join("part.stl");
        fs::write(
            &source,
            b"solid part\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendsolid part\n",
        )?;
        let mut service = ProjectService::new();
        let project = service.create(&fixture.root, "Surface repair")?;
        let record = service.import_stl(&source, "millimeters", false)?;
        let initial: serde_json::Value = serde_json::from_slice(&fs::read(&project.path)?)?;
        assert_eq!(initial["schema"], 5);
        assert!(initial["geometry_repairs"].is_null());

        let original = service.geometry_repair_source(&record.id, 0)?;
        assert!(original.original_geometry.is_none());
        finish_commit(&mut service, &original)?;
        let repaired: serde_json::Value = serde_json::from_slice(&fs::read(&project.path)?)?;
        assert_eq!(repaired["schema"], 6);
        assert_eq!(repaired["geometry_repairs"][&record.id]["1"]["ordinal"], 1);
        drop(service);

        // 模拟 schema 5 试验清单携带修复记录；读取保留记录，后续写入升级到 6。
        let mut trial = repaired;
        trial["schema"] = serde_json::json!(5);
        fs::write(&project.path, serde_json::to_vec_pretty(&trial)?)?;
        let mut reopened = ProjectService::new();
        reopened.open(&project.path)?;
        assert_eq!(reopened.geometry_repair_ordinals(&record.id)?, vec![0, 1]);
        reopened.execute(crate::project::ProjectCommand::Rename {
            name: "Surface repair renamed".to_owned(),
        })?;
        reopened.save()?;
        let promoted: serde_json::Value = serde_json::from_slice(&fs::read(&project.path)?)?;
        assert_eq!(promoted["schema"], 6);
        assert_eq!(promoted["geometry_repairs"][&record.id]["1"]["ordinal"], 1);
        Ok(())
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "publishes compressed mesh sidecars through zstd native FFI"
    )]
    fn repaired_unresolved_step_generates_per_ordinal_and_does_not_replace_original_binding()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::project::mesh_worker::{
            MeshSurfaceStrategy, MeshWorkerMetadata, MeshWorkerResult, recipe_id_for,
        };
        use panta_mesh::{SurfaceTriangle, TetMesh, Tetrahedron};
        let fixture = temp_directory::Fixture::new()?;
        let mut service = ProjectService::new();
        service.create(&fixture.root, "Repaired volume")?;
        let source_path = fixture.root.join("open.step");
        fs::write(&source_path, b"step test source")?;
        let preview = NativeImportSource::read(service.native_import_scope()?, &source_path)?
            .prepare_geometry(GeometryImportInput {
                mesh: surface(),
                layers: Vec::new(),
                brep: b"original brep".to_vec(),
                embedded_triangle_count: 0,
                can_mesh_solid: false,
                source_units: "mm".to_owned(),
            })?;
        let request = service.begin_geometry_import(preview, false)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let part = loop {
            if let Some(record) = service.finish_import(request)? {
                break record.id;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        let original = service.geometry_repair_source(&part, 0)?;
        finish_commit(&mut service, &original)?;
        let first_repair = service.geometry_repair_source(&part, 1)?;
        finish_commit(&mut service, &first_repair)?;
        let volume = TetMesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            tets: vec![Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: vec![
                SurfaceTriangle {
                    nodes: [1, 3, 2],
                    group: 0,
                },
                SurfaceTriangle {
                    nodes: [0, 2, 3],
                    group: 1,
                },
                SurfaceTriangle {
                    nodes: [0, 1, 3],
                    group: 2,
                },
                SurfaceTriangle {
                    nodes: [0, 2, 1],
                    group: 3,
                },
            ],
            region_count: 1,
            boundary_group_count: 4,
        };
        let mut assets = Vec::new();
        for ordinal in [1, 2] {
            let prepared =
                service.begin_import_volume_mesh_from_geometry(&part, ordinal, 1.5, 0)?;
            let recipe = recipe_id_for(prepared.allocation())?;
            let completion = prepared.finish_computed(Ok(MeshWorkerResult {
                mesh: volume.clone(),
                metadata: MeshWorkerMetadata {
                    recipe,
                    surface: MeshSurfaceStrategy::Cad,
                },
            }));
            service.finish_project_operation(completion)?;
            assets.push(
                service
                    .matching_import_volume_mesh(&part, ordinal, 1.5)
                    .ok_or("matching generated repair mesh missing")?
                    .0,
            );
        }
        assert_ne!(assets[0], assets[1]);
        assert_eq!(service.volume_mesh_generation(&assets[0]), Some((1, 1.5)));
        assert_eq!(service.volume_mesh_generation(&assets[1]), Some((2, 1.5)));
        assert_eq!(service.generated_volume_for_import(&part), None);
        let state = service.current.as_ref().ok_or("project missing")?;
        let asset = state
            .mesh_assets
            .get(&assets[1])
            .ok_or("generated volume missing")?;
        let removed = resolve_asset_path(mesh_assets::project_root(state)?, &asset.relative_path)?;
        fs::remove_file(removed)?;
        assert_eq!(service.matching_import_volume_mesh(&part, 2, 1.5), None);
        Ok(())
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "publishes compressed mesh sidecars through zstd native FFI"
    )]
    fn stale_source_missing_source_and_bad_tolerance_are_rejected()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mut service = ProjectService::new();
        service.create(&fixture.root, "Stale repair")?;
        let part = import_step(&mut service, &fixture.root)?;
        let stale = service.geometry_repair_source(&part, 0)?;
        service.execute(crate::project::ProjectCommand::Rename {
            name: "Renamed repair".to_owned(),
        })?;
        assert!(
            service
                .begin_geometry_repair_commit(&stale, b"repair".to_vec(), surface(), Some(0.01))
                .is_err()
        );
        let source = service.geometry_repair_source(&part, 0)?;
        assert!(
            service
                .begin_geometry_repair_commit(&source, b"repair".to_vec(), surface(), Some(0.11))
                .is_err()
        );
        assert!(service.geometry_repair_source(&part, 9).is_err());
        Ok(())
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "publishes a compressed surface mesh sidecar through zstd native FFI"
    )]
    fn cancelled_commit_releases_lease_and_does_not_consume_ordinal()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mut service = ProjectService::new();
        service.create(&fixture.root, "Cancelled repair")?;
        let part = import_step(&mut service, &fixture.root)?;
        let source = service.geometry_repair_source(&part, 0)?;
        let prepared = service.begin_geometry_repair_commit(
            &source,
            b"repair".to_vec(),
            surface(),
            Some(0.01),
        )?;
        assert!(service.finish_project_operation(prepared.cancel()).is_err());
        assert_eq!(service.geometry_repair_ordinals(&part)?, vec![0]);
        finish_commit(&mut service, &source)?;
        assert_eq!(service.geometry_repair_ordinals(&part)?, vec![0, 1]);
        let committed = service.geometry_repair_source(&part, 1)?;
        let repair = committed
            .repair
            .as_ref()
            .ok_or("repair reference missing")?;
        let sidecar = resolve_asset_path(committed.root()?, &repair.brep_relative_path)?;
        fs::remove_file(sidecar)?;
        assert!(committed.read_brep().is_err());
        Ok(())
    }
}
