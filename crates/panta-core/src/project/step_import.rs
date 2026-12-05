//! STEP 来源快照以及工程几何的版本、引用和持久化。

use super::mesh_assets::{self, MeshAssetPublication};
use super::native_import::{NativeImportScope, NativeImportSource};
use super::{ImportRecord, ProjectError, ProjectService, import, resolve_asset_path};
use panta_file_exchange::import::{ImportFormat, SourceSnapshot, source_digest};
use panta_mesh::{SurfaceMesh, SurfaceSummary};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

const FORMAT_VERSION: u32 = 1;
const PARSER_VERSION: u32 = 1;
// pbrep v1 carries millimetre coordinates and an OCCT BinTools v4 model.
const SIGNATURE: &[u8] = b"PANTABREP\x01";

pub struct StepImportInput {
    pub mesh: SurfaceMesh,
    pub brep: Vec<u8>,
    pub embedded_triangle_count: u64,
    pub can_mesh_solid: bool,
    pub source_units: String,
}

pub struct PreparedStepImport {
    scope: NativeImportScope,
    source: SourceSnapshot,
    input: StepImportInput,
    summary: SurfaceSummary,
}

impl NativeImportSource {
    pub fn prepare(self, input: StepImportInput) -> Result<PreparedStepImport, ProjectError> {
        if self.scope.cancellation().is_cancelled() {
            return Err(import::import_cancelled());
        }
        if self.snapshot.format != ImportFormat::Step {
            return Err(ProjectError::ImportInvalidFile(
                self.snapshot.path.display().to_string(),
            ));
        }
        let summary = input.mesh.summary();
        if summary.triangle_count == 0
            || input.embedded_triangle_count > summary.triangle_count
            || (input.brep.is_empty()
                && (input.can_mesh_solid
                    || input.embedded_triangle_count != summary.triangle_count))
            || summary.dimensions.iter().any(|value| !value.is_finite())
        {
            return Err(ProjectError::ImportParseFailed(
                "invalid STEP geometry or surface".to_owned(),
            ));
        }
        Ok(PreparedStepImport {
            scope: self.scope,
            source: self.snapshot,
            input,
            summary,
        })
    }
}

impl PreparedStepImport {
    pub fn name(&self) -> &str {
        &self.source.source_name
    }

    pub fn summary(&self) -> &SurfaceSummary {
        &self.summary
    }

    pub fn has_brep(&self) -> bool {
        !self.input.brep.is_empty()
    }

    pub fn has_embedded_mesh(&self) -> bool {
        self.input.embedded_triangle_count != 0
    }

    pub fn source_units(&self) -> &str {
        &self.input.source_units
    }

    pub(super) fn verify_scope(&self, service: &ProjectService) -> Result<(), ProjectError> {
        self.scope.verify(service)
    }

    pub(super) fn prepare_commit(
        self,
        import_number: usize,
        show_import_log: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<(ImportRecord, SurfaceMesh, Option<GeometryPayload>), ProjectError> {
        super::native_import::verify_source(&self.source, cancelled)?;
        let extension = self
            .source
            .path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("step");
        let record = ImportRecord {
            record_version: panta_file_exchange::import::IMPORT_RECORD_VERSION,
            parser_version: PARSER_VERSION,
            id: format!("import-{import_number}"),
            display_name: panta_file_exchange::import::default_display_name(self.name(), extension),
            source_name: self.source.source_name,
            source_path: self.source.path.to_string_lossy().into_owned(),
            source_digest: Some(source_digest(&self.source.bytes)),
            source_size_bytes: self.source.bytes.len() as u64,
            source_modified_unix_ms: self.source.modified_unix_ms,
            mesh_asset_id: format!("mesh-import-{import_number}"),
            format: "step".to_owned(),
            mesh_type: if self.input.can_mesh_solid {
                "solid-3d"
            } else {
                "surface-3d"
            }
            .to_owned(),
            units: self.input.source_units,
            show_import_log,
            triangle_count: self.summary.triangle_count,
            dimensions: self.summary.dimensions,
        };
        let geometry = (!self.input.brep.is_empty()).then_some(GeometryPayload {
            brep: self.input.brep,
            embedded_triangle_count: self.input.embedded_triangle_count,
        });
        Ok((record, self.input.mesh, geometry))
    }
}

pub(super) struct GeometryPayload {
    brep: Vec<u8>,
    embedded_triangle_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct StepGeometry {
    pub(super) id: String,
    pub(super) format_version: u32,
    pub(super) relative_path: String,
    pub(super) digest: String,
    pub(super) embedded_triangle_count: u64,
}

impl GeometryPayload {
    pub(super) fn publish(
        self,
        root: &Path,
        linked_mesh: &str,
    ) -> Result<(StepGeometry, MeshAssetPublication), ProjectError> {
        let mut bytes = SIGNATURE.to_vec();
        bytes.extend_from_slice(&self.brep);
        let digest = source_digest(&bytes);
        let id = format!("geometry-{linked_mesh}");
        let relative_path = format!("assets/geometry/{id}-r1-{}.pbrep", &digest[7..]);
        let path = resolve_asset_path(root, &relative_path)?;
        let created = mesh_assets::write_mesh_bytes_or_reuse(&path, &bytes)
            .map_err(|error| ProjectError::ImportAssetWriteFailed(error.to_string()))?
            .ok_or_else(|| {
                ProjectError::ImportAssetWriteFailed("geometry asset digest collision".to_owned())
            })?;
        let reference = StepGeometry {
            id,
            format_version: FORMAT_VERSION,
            relative_path,
            digest,
            embedded_triangle_count: self.embedded_triangle_count,
        };
        Ok((
            reference,
            MeshAssetPublication {
                path,
                created,
                committed: false,
            },
        ))
    }
}

impl StepGeometry {
    pub(super) fn is_valid(&self, record: &ImportRecord) -> bool {
        record.format == "step"
            && self.format_version == FORMAT_VERSION
            && self.id == format!("geometry-{}", record.mesh_asset_id)
            && Path::new(&self.relative_path)
                .extension()
                .is_some_and(|extension| extension == "pbrep")
            && self.embedded_triangle_count <= record.triangle_count
            && super::service::is_sha256_digest(&self.digest)
    }

    pub(super) fn read(&self, root: &Path) -> Result<Vec<u8>, ProjectError> {
        let path = resolve_asset_path(root, &self.relative_path)?;
        let mut bytes = fs::read(&path)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
        if source_digest(&bytes) != self.digest
            || !bytes.starts_with(SIGNATURE)
            || bytes.len() == SIGNATURE.len()
        {
            return Err(ProjectError::ManifestInvalid(format!(
                "invalid geometry asset {}",
                self.id
            )));
        }
        bytes.drain(..SIGNATURE.len());
        Ok(bytes)
    }
}
