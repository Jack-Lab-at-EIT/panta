//! 精确几何导入以及工程几何的版本、引用和持久化。

use super::compute_budget::{AdmissionError, budget, resolve_thread_preference};
use super::mesh_assets::{self, MeshAssetPublication};
use super::native_import::{NativeImportScope, NativeImportSource};
use super::{ImportRecord, ProjectError, ProjectService, resolve_asset_path};
use panta_file_exchange::import::{ImportFormat, ImportInput, SourceSnapshot, source_digest};
use panta_file_exchange::parser::geometry::GeometryImportInput;
use panta_mesh::{SurfaceMesh, SurfaceSummary};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

const FORMAT_VERSION: u32 = 1;
const PARSER_VERSION: u32 = 1;
// pbrep v1 carries millimetre coordinates and an OCCT BinTools v4 model.
const SIGNATURE: &[u8] = b"PANTABREP\x01";

pub struct PreparedGeometryImport {
    scope: NativeImportScope,
    source: SourceSnapshot,
    input: GeometryImportInput,
    summary: SurfaceSummary,
}

/// 返回 OCCT 预览支持的线程上限及 Auto 档位。
pub fn occt_preview_thread_limits() -> (u32, u32) {
    let maximum = budget().limit().min(2);
    let automatic = crate::settings::cpu_thread_preset().occt_preview.get();
    (maximum, maximum.min(automatic))
}

impl NativeImportSource {
    /// 在后台解码冻结的 STEP 或 IGES 快照，并为调用及 OCCT 内部线程持有额度。
    /// 回调只在本次调用中借用快照，返回或失败后归还额度。
    ///
    /// # Errors
    ///
    /// 来源格式不支持、等待额度时取消、额度不可用或解码失败时返回诊断。
    pub fn decode_geometry<T>(
        &self,
        preference: u32,
        decode: impl FnOnce(ImportFormat, &[u8], u32) -> Result<T, ProjectError>,
    ) -> Result<T, ProjectError> {
        let format = self.format();
        if !matches!(format, ImportFormat::Step | ImportFormat::Iges) {
            return Err(ProjectError::ImportInvalidFile(
                self.snapshot.path.display().to_string(),
            ));
        }
        let cancellation = self.scope.cancellation();
        let cpu = budget();
        let (limit, automatic) = occt_preview_thread_limits();
        let preferred = resolve_thread_preference(preference, limit, automatic);
        let permit = cpu
            .reserve(1, preferred, || cancellation.is_cancelled())
            .map_err(|error| match error {
                AdmissionError::Cancelled => super::import::import_cancelled(),
                _ => ProjectError::ImportParseFailed(format!("OCCT CPU budget: {error}")),
            })?;
        decode(format, self.bytes(), permit.threads())
    }

    pub fn prepare_geometry(
        self,
        input: GeometryImportInput,
    ) -> Result<PreparedGeometryImport, ProjectError> {
        let summary = self.parsed_summary(ImportInput::Geometry(&input))?;
        Ok(PreparedGeometryImport {
            scope: self.scope,
            source: self.snapshot,
            input,
            summary,
        })
    }
}

impl PreparedGeometryImport {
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

    pub(super) fn matches_preview(&self, scope: &NativeImportScope, source: &Path) -> bool {
        self.source.path == source && self.scope.same_request(scope)
    }

    pub(super) fn prepare_commit(
        self,
        import_number: usize,
        show_import_log: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<(ImportRecord, SurfaceMesh, Option<GeometryPayload>), ProjectError> {
        super::native_import::verify_source(&self.source, cancelled)?;
        let format = self.source.format().id();
        let extension = self
            .source
            .path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or(format);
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
            format: format.to_owned(),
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
            geometry_layers: if self.input.layers.is_empty() {
                Default::default()
            } else {
                self.input.layers.into()
            },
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
pub(super) struct GeometryAsset {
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
    ) -> Result<(GeometryAsset, MeshAssetPublication), ProjectError> {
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
        let reference = GeometryAsset {
            id,
            format_version: FORMAT_VERSION,
            relative_path,
            digest: digest.clone(),
            embedded_triangle_count: self.embedded_triangle_count,
        };
        Ok((
            reference,
            MeshAssetPublication {
                path,
                created,
                receipt_digest: created.then_some(digest),
                committed: false,
            },
        ))
    }
}

impl GeometryAsset {
    pub(super) fn is_valid(&self, record: &ImportRecord) -> bool {
        ImportFormat::is_geometry_id(&record.format)
            && self.format_version == FORMAT_VERSION
            && self.id == format!("geometry-{}", record.mesh_asset_id)
            && Path::new(&self.relative_path)
                .extension()
                .is_some_and(|extension| extension == "pbrep")
            && self.embedded_triangle_count <= record.triangle_count
            && super::model::is_sha256_digest(&self.digest)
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
