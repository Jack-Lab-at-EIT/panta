//! VTU 导入的网格事务、结果绑定及工程内读取。

use super::mesh_assets::{self, MeshAssetPublication};
use super::mesh_results::{self, IndexedImport, MeshResultField};
use super::model::MeshAssetRef;
use super::native_import::NativeImportSource;
use super::{ImportRecord, ProjectError, ProjectService, import, resolve_asset_path};
use panta_file_exchange::import::{ImportFormat, source_digest};
use panta_file_exchange::vtu::{VtuAssociation, VtuCell, VtuDataset};
use panta_mesh::{IndexedMesh, MeshAsset, SurfaceMesh, SurfaceSummary};
use std::path::Path;

const FORMAT_VERSION: u32 = 1;

pub struct PreparedVtuImport {
    source: NativeImportSource,
    data: VtuDataset,
    summary: SurfaceSummary,
}

pub(super) struct VtuPayload {
    data: VtuDataset,
    coordinate_scale_mm: f64,
}

pub struct ImportedVtuDisplay {
    pub mesh: SurfaceMesh,
    pub point_values: Vec<f64>,
    pub range: [f64; 2],
    pub revision: u64,
}

impl NativeImportSource {
    pub fn prepare_vtu(self, data: VtuDataset) -> Result<PreparedVtuImport, ProjectError> {
        if self.snapshot.format != ImportFormat::Vtu {
            return Err(ProjectError::ImportInvalidFile(
                self.snapshot.path.display().to_string(),
            ));
        }
        if self.scope.cancellation().is_cancelled() {
            return Err(import::import_cancelled());
        }
        data.validate().map_err(ProjectError::ImportParseFailed)?;
        let summary = data
            .topology
            .surface()
            .map_err(ProjectError::ImportParseFailed)?
            .summary();
        if summary.triangle_count == 0 || summary.dimensions.iter().any(|size| !size.is_finite()) {
            return Err(ProjectError::ImportParseFailed(
                "invalid VTU surface bounds".to_owned(),
            ));
        }
        Ok(PreparedVtuImport {
            source: self,
            data,
            summary,
        })
    }
}

impl PreparedVtuImport {
    pub fn name(&self) -> &str {
        &self.source.snapshot.source_name
    }

    pub fn summary(&self) -> SurfaceSummary {
        self.summary
    }

    pub fn tetrahedra(&self) -> usize {
        self.data
            .topology
            .cells
            .iter()
            .filter(|cell| matches!(cell, VtuCell::Tetrahedron(_)))
            .count()
    }

    pub fn fields(&self) -> impl Iterator<Item = MeshResultField> + '_ {
        self.data.fields.iter().map(MeshResultField::from)
    }

    pub fn skipped_arrays(&self) -> &[String] {
        &self.data.skipped_arrays
    }

    pub fn coordinate_scale_mm(&self) -> Option<f64> {
        self.data.millimetres_per_unit
    }

    pub(super) fn verify_scope(&self, service: &ProjectService) -> Result<(), ProjectError> {
        self.source.scope.verify(service)
    }

    pub(super) fn prepare_commit(
        mut self,
        import_number: usize,
        show_import_log: bool,
        requested_scale: Option<f64>,
        cancelled: impl Fn() -> bool,
    ) -> Result<(ImportRecord, SurfaceMesh, VtuPayload), ProjectError> {
        let source = self.source.snapshot;
        super::native_import::verify_source(&source, cancelled)?;
        let coordinate_scale_mm = self
            .data
            .normalize_coordinates(requested_scale)
            .map_err(ProjectError::ImportUnsupportedUnits)?;
        let volume = self
            .data
            .topology
            .volume()
            .map_err(ProjectError::ImportParseFailed)?;
        let mesh = self
            .data
            .topology
            .surface()
            .map_err(ProjectError::ImportParseFailed)?;
        let summary = mesh.summary();
        let mesh_type = if volume.as_ref().is_some_and(|mesh| mesh.region_count == 1) {
            "solid-3d"
        } else {
            "surface-3d"
        };
        let record = ImportRecord {
            record_version: panta_file_exchange::import::IMPORT_RECORD_VERSION,
            parser_version: FORMAT_VERSION,
            id: format!("import-{import_number}"),
            display_name: panta_file_exchange::import::default_display_name(
                &source.source_name,
                "vtu",
            ),
            source_name: source.source_name,
            source_path: source.path.to_string_lossy().into_owned(),
            source_digest: Some(source_digest(&source.bytes)),
            source_size_bytes: source.bytes.len() as u64,
            source_modified_unix_ms: source.modified_unix_ms,
            mesh_asset_id: format!("mesh-import-{import_number}"),
            format: "vtu".to_owned(),
            mesh_type: mesh_type.to_owned(),
            units: "millimeters".to_owned(),
            show_import_log,
            triangle_count: summary.triangle_count,
            dimensions: summary.dimensions,
        };
        Ok((
            record,
            mesh,
            VtuPayload {
                data: self.data,
                coordinate_scale_mm,
            },
        ))
    }
}

impl VtuPayload {
    pub(super) fn topology(&self) -> &IndexedMesh {
        &self.data.topology
    }

    pub(super) fn publish(
        self,
        root: &Path,
        surface: &mut MeshAssetRef,
        record: &ImportRecord,
        revision: u64,
    ) -> Result<(Vec<MeshAssetPublication>, Option<MeshAssetRef>), ProjectError> {
        let VtuDataset {
            topology,
            fields,
            skipped_arrays,
            time,
            ..
        } = self.data;
        drop(topology);
        let mut publications = Vec::new();
        let results = if fields.is_empty() && skipped_arrays.is_empty() && time.is_none() {
            None
        } else {
            let (reference, publication) =
                mesh_results::publish(root, surface, &fields, &skipped_arrays, time)?;
            publications.push(publication);
            Some(reference)
        };
        surface.indexed_import = Some(IndexedImport {
            results,
            fields: fields.iter().map(MeshResultField::from).collect(),
            coordinate_scale_mm: self.coordinate_scale_mm,
        });
        // 导入的分析入口与零件共用索引网格载荷，保留各自的工程身份。
        let volume = (record.mesh_type == "solid-3d").then(|| MeshAssetRef {
            id: format!("mesh-vtu-r{revision}"),
            revision,
            kind: "volume".to_owned(),
            source_revision: Some(surface.digest.clone()),
            volume_import: Some(
                super::import_volume_mesh::VolumeImport::from_indexed_source(record, surface),
            ),
            indexed_import: None,
            ..surface.clone()
        });
        Ok((publications, volume))
    }
}

impl ProjectService {
    pub fn imported_vtu_fields(&self, part: &str) -> Vec<MeshResultField> {
        self.vtu_part(part)
            .ok()
            .map_or_else(Vec::new, |(_, _, refs)| refs.fields.clone())
    }

    pub fn read_imported_vtu_display(
        &self,
        part: &str,
        field: usize,
    ) -> Result<ImportedVtuDisplay, ProjectError> {
        let (root, asset, refs) = self.vtu_part(part)?;
        let info = refs
            .fields
            .get(field)
            .ok_or_else(|| invalid("unknown VTU scalar field"))?;
        let topology = read_topology(root, asset)?;
        let selected = refs
            .results
            .as_ref()
            .ok_or_else(|| invalid("no VTU results"))?
            .open(root, asset, &refs.fields)?
            .read_field(field, value_count(&topology, info.association))?;
        let (mesh, point_values) = topology
            .surface_and_values(&selected)
            .map_err(ProjectError::ManifestInvalid)?;
        let (minimum, maximum) = point_values
            .iter()
            .copied()
            .filter(|value| value.is_finite())
            .fold(
                (f64::INFINITY, f64::NEG_INFINITY),
                |(minimum, maximum), value| (minimum.min(value), maximum.max(value)),
            );
        if minimum > maximum {
            return Err(ProjectError::CommandInvalid(
                "the selected VTU field has no visible values".to_owned(),
            ));
        }
        Ok(ImportedVtuDisplay {
            mesh,
            point_values,
            range: [minimum, maximum],
            revision: asset.revision,
        })
    }

    pub(super) fn read_imported_vtu_dataset(
        &self,
        part: &str,
        include_results: bool,
    ) -> Result<(u64, VtuDataset), ProjectError> {
        let (root, mesh, assets) = self.vtu_part(part)?;
        let topology = read_topology(root, mesh)?;
        let (fields, skipped_arrays, time) = if include_results {
            let mut results = assets
                .results
                .as_ref()
                .ok_or_else(|| invalid("no VTU results"))?
                .open(root, mesh, &assets.fields)?;
            let fields = assets
                .fields
                .iter()
                .enumerate()
                .map(|(index, info)| {
                    results.read_field(index, value_count(&topology, info.association))
                })
                .collect::<Result<_, _>>()?;
            (fields, results.skipped_arrays, results.time)
        } else {
            (Vec::new(), Vec::new(), None)
        };
        Ok((
            mesh.revision,
            VtuDataset {
                topology,
                fields,
                skipped_arrays,
                time,
                millimetres_per_unit: Some(1.0),
            },
        ))
    }

    fn vtu_part(&self, part: &str) -> Result<(&Path, &MeshAssetRef, &IndexedImport), ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let record = state
            .imports
            .iter()
            .find(|record| record.id == part)
            .ok_or_else(|| ProjectError::ImportRecordMissing(part.to_owned()))?;
        let mesh = state
            .mesh_assets
            .get(&record.mesh_asset_id)
            .ok_or_else(|| invalid("missing VTU mesh"))?;
        let refs = mesh
            .indexed_import
            .as_ref()
            .ok_or_else(|| invalid("missing VTU asset references"))?;
        Ok((mesh_assets::project_root(state)?, mesh, refs))
    }
}

fn read_topology(root: &Path, asset: &MeshAssetRef) -> Result<IndexedMesh, ProjectError> {
    let path = resolve_asset_path(root, &asset.relative_path)?;
    match mesh_assets::read_verified_mesh(&path, &asset.digest)? {
        MeshAsset::Indexed(topology) => Ok(topology),
        _ => Err(invalid("VTU asset requires an indexed mesh")),
    }
}

fn value_count(topology: &IndexedMesh, association: VtuAssociation) -> usize {
    match association {
        VtuAssociation::Point => topology.points.len(),
        VtuAssociation::Cell => topology.cells.len(),
    }
}

fn invalid(detail: &str) -> ProjectError {
    ProjectError::ManifestInvalid(detail.to_owned())
}
