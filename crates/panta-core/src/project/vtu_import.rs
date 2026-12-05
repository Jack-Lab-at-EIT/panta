//! 原始 VTU 索引网格、关联字段及工程内发布。显示和求解使用各自的派生表示。

use super::mesh_assets::{self, MeshAssetPublication};
use super::model::MeshAssetRef;
use super::native_import::NativeImportSource;
use super::{ImportRecord, ProjectError, ProjectService, import, resolve_asset_path};
use panta_file_exchange::import::{ImportFormat, source_digest};
use panta_file_exchange::vtu::{VtuAssociation, VtuCell, VtuDataset, VtuField, VtuTopology};
use panta_mesh::{SurfaceMesh, SurfaceSummary, TetMesh};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, path::Path};

const FORMAT_VERSION: u32 = 1;

pub struct PreparedVtuImport {
    source: NativeImportSource,
    data: VtuDataset,
    summary: SurfaceSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedVtuField {
    pub name: String,
    pub units: String,
    pub association: VtuAssociation,
}

impl From<&VtuField> for ImportedVtuField {
    fn from(field: &VtuField) -> Self {
        Self {
            name: field.name.clone(),
            units: field.units.clone(),
            association: field.association,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct VtuAssetRefs {
    grid: PayloadRef,
    results: Option<PayloadRef>,
    pub(super) fields: Vec<ImportedVtuField>,
    coordinate_scale_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PayloadRef {
    relative_path: String,
    digest: String,
}

#[derive(Serialize, Deserialize)]
struct GridArchive {
    version: u32,
    topology: VtuTopology,
}

#[derive(Serialize, Deserialize)]
struct ResultsArchive {
    version: u32,
    mesh: String,
    revision: u64,
    surface_digest: String,
    grid_digest: String,
    fields: Vec<VtuField>,
    skipped_arrays: Vec<String>,
    time: Option<f64>,
}

pub(super) struct VtuPayload {
    data: VtuDataset,
    volume: Option<TetMesh>,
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

    pub fn fields(&self) -> impl Iterator<Item = ImportedVtuField> + '_ {
        self.data.fields.iter().map(ImportedVtuField::from)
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
                volume,
                coordinate_scale_mm,
            },
        ))
    }
}

impl VtuPayload {
    pub(super) fn publish(
        self,
        root: &Path,
        surface: &mut MeshAssetRef,
        record: &ImportRecord,
        revision: u64,
    ) -> Result<(Vec<MeshAssetPublication>, Option<MeshAssetRef>), ProjectError> {
        let mut publications = Vec::new();
        let (grid, publication) = publish_payload(
            root,
            &surface.id,
            "pgrid",
            &GridArchive {
                version: FORMAT_VERSION,
                topology: self.data.topology,
            },
        )?;
        publications.push(publication);
        let fields: Vec<_> = self
            .data
            .fields
            .iter()
            .map(ImportedVtuField::from)
            .collect();
        let results =
            if fields.is_empty() && self.data.skipped_arrays.is_empty() && self.data.time.is_none()
            {
                None
            } else {
                let (reference, publication) = publish_payload(
                    root,
                    &surface.id,
                    "presult",
                    &ResultsArchive {
                        version: FORMAT_VERSION,
                        mesh: surface.id.clone(),
                        revision: surface.revision,
                        surface_digest: surface.digest.clone(),
                        grid_digest: grid.digest.clone(),
                        fields: self.data.fields,
                        skipped_arrays: self.data.skipped_arrays,
                        time: self.data.time,
                    },
                )?;
                publications.push(publication);
                Some(reference)
            };
        surface.vtu_assets = Some(VtuAssetRefs {
            grid,
            results,
            fields,
            coordinate_scale_mm: self.coordinate_scale_mm,
        });
        let volume = if let Some(mesh) = self.volume.filter(|mesh| mesh.region_count == 1) {
            let (asset, publication) = publish_volume(root, surface, record, revision, &mesh)?;
            publications.push(publication);
            Some(asset)
        } else {
            None
        };
        Ok((publications, volume))
    }
}

fn publish_volume(
    root: &Path,
    surface: &MeshAssetRef,
    record: &ImportRecord,
    revision: u64,
    mesh: &TetMesh,
) -> Result<(MeshAssetRef, MeshAssetPublication), ProjectError> {
    let id = format!("mesh-vtu-r{revision}");
    let (bytes, digest) = panta_mesh::encode_mesh_asset_ref(panta_mesh::MeshAssetRef::Volume(mesh))
        .map_err(|error| ProjectError::ImportAssetWriteFailed(error.to_string()))?;
    let relative_path = format!("assets/meshes/{id}-{}.pmesh", &digest[7..]);
    let publication = publish_checked(root, &relative_path, &bytes)?;
    Ok((
        MeshAssetRef {
            id,
            revision,
            relative_path,
            digest,
            format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
            kind: "volume".to_owned(),
            units: "millimeters".to_owned(),
            source_revision: Some(surface.digest.clone()),
            step_generation: None,
            volume_import: Some(super::import_volume_mesh::VolumeImport::imported_vtu(
                record, surface,
            )),
            step_geometry: None,
            vtu_assets: None,
        },
        publication,
    ))
}

fn publish_payload(
    root: &Path,
    mesh: &str,
    extension: &str,
    payload: &impl Serialize,
) -> Result<(PayloadRef, MeshAssetPublication), ProjectError> {
    let bytes = serde_json::to_vec(payload)
        .map_err(|error| ProjectError::ImportAssetWriteFailed(error.to_string()))?;
    let digest = source_digest(&bytes);
    let relative_path = format!("assets/vtu/{mesh}-{}.{}", &digest[7..], extension);
    let publication = publish_checked(root, &relative_path, &bytes)?;
    Ok((
        PayloadRef {
            relative_path,
            digest,
        },
        publication,
    ))
}

fn publish_checked(
    root: &Path,
    relative_path: &str,
    bytes: &[u8],
) -> Result<MeshAssetPublication, ProjectError> {
    let path = resolve_asset_path(root, relative_path)?;
    let created = mesh_assets::write_mesh_bytes_or_reuse(&path, bytes)
        .map_err(|error| ProjectError::ImportAssetWriteFailed(error.to_string()))?
        .ok_or_else(|| {
            ProjectError::ImportAssetWriteFailed("VTU asset digest collision".to_owned())
        })?;
    Ok(MeshAssetPublication {
        path,
        created,
        committed: false,
    })
}

impl VtuAssetRefs {
    pub(super) fn validate(&self, root: &Path) -> Result<(), ProjectError> {
        self.grid.validate(root, "pgrid")?;
        if let Some(results) = &self.results {
            results.validate(root, "presult")?;
        } else if !self.fields.is_empty() {
            return Err(invalid("VTU fields have no result asset"));
        }
        if !self.coordinate_scale_mm.is_finite() || self.coordinate_scale_mm <= 0.0 {
            return Err(invalid("invalid VTU coordinate units"));
        }
        Ok(())
    }
}

impl PayloadRef {
    fn validate(&self, root: &Path, extension: &str) -> Result<(), ProjectError> {
        if !super::service::is_sha256_digest(&self.digest)
            || Path::new(&self.relative_path)
                .extension()
                .is_none_or(|value| value != extension)
        {
            return Err(invalid("invalid VTU asset reference"));
        }
        resolve_asset_path(root, &self.relative_path)?;
        Ok(())
    }

    fn read<T: DeserializeOwned>(&self, root: &Path) -> Result<T, ProjectError> {
        let path = resolve_asset_path(root, &self.relative_path)?;
        let bytes = fs::read(&path)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
        if source_digest(&bytes) != self.digest {
            return Err(invalid("VTU asset digest does not match the manifest"));
        }
        serde_json::from_slice(&bytes)
            .map_err(|error| ProjectError::ManifestInvalid(error.to_string()))
    }
}

impl ProjectService {
    pub fn imported_vtu_fields(&self, part: &str) -> Vec<ImportedVtuField> {
        self.vtu_part(part)
            .ok()
            .map_or_else(Vec::new, |(_, _, refs)| refs.fields.clone())
    }

    pub fn read_imported_vtu_display(
        &self,
        part: &str,
        field: usize,
    ) -> Result<ImportedVtuDisplay, ProjectError> {
        let (revision, dataset) = self.read_imported_vtu_dataset(part, true)?;
        let field = dataset
            .fields
            .get(field)
            .ok_or_else(|| invalid("unknown VTU scalar field"))?;
        let point_values = dataset
            .topology
            .surface_values(field)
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
            mesh: dataset
                .topology
                .surface()
                .map_err(ProjectError::ManifestInvalid)?,
            point_values,
            range: [minimum, maximum],
            revision,
        })
    }

    pub(super) fn read_imported_vtu_dataset(
        &self,
        part: &str,
        include_results: bool,
    ) -> Result<(u64, VtuDataset), ProjectError> {
        let (root, mesh, assets) = self.vtu_part(part)?;
        let grid: GridArchive = assets.grid.read(root)?;
        if grid.version != FORMAT_VERSION {
            return Err(invalid("unsupported VTU grid version"));
        }
        let (fields, skipped_arrays, time) = if include_results {
            let results: ResultsArchive = assets
                .results
                .as_ref()
                .ok_or_else(|| invalid("no VTU results"))?
                .read(root)?;
            if results.version != FORMAT_VERSION
                || results.mesh != mesh.id
                || results.revision != mesh.revision
                || results.surface_digest != mesh.digest
                || results.grid_digest != assets.grid.digest
                || !results
                    .fields
                    .iter()
                    .map(ImportedVtuField::from)
                    .eq(assets.fields.iter().cloned())
            {
                return Err(invalid(
                    "VTU result is bound to a different mesh or field catalog",
                ));
            }
            (results.fields, results.skipped_arrays, results.time)
        } else {
            (Vec::new(), Vec::new(), None)
        };
        let dataset = VtuDataset {
            topology: grid.topology,
            fields,
            skipped_arrays,
            time,
            millimetres_per_unit: Some(1.0),
        };
        dataset.validate().map_err(ProjectError::ManifestInvalid)?;
        Ok((mesh.revision, dataset))
    }

    fn vtu_part(&self, part: &str) -> Result<(&Path, &MeshAssetRef, &VtuAssetRefs), ProjectError> {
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
            .vtu_assets
            .as_ref()
            .ok_or_else(|| invalid("missing VTU asset references"))?;
        Ok((mesh_assets::project_root(state)?, mesh, refs))
    }
}

fn invalid(detail: &str) -> ProjectError {
    ProjectError::ManifestInvalid(detail.to_owned())
}
