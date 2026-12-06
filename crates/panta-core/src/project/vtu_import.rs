//! VTU 导入的网格事务、结果绑定及工程内读取。

use super::mesh_assets::{self, MeshAssetPublication};
use super::mesh_results::{self, IndexedImport, MeshResultField};
use super::model::MeshAssetRef;
use super::native_import::NativeImportSource;
use super::{ImportRecord, ProjectError, ProjectService, resolve_asset_path};
use panta_file_exchange::import::{ImportFormat, ImportInput, ParsedImport, source_digest};
use panta_file_exchange::parser::grid::{GridDataset, validate_surface_summary};
use panta_file_exchange::parser::vtu::{VtuAssociation, VtuCell};
use panta_mesh::{
    IndexedMesh, IndexedSurface, IndexedSurfaceProjection, MeshAsset, SurfaceMesh, SurfaceSummary,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FORMAT_VERSION: u32 = 1;
const VTU_DISPLAY_CACHE_BYTES: usize = 96 * 1024 * 1024;

pub struct PreparedVtuImport {
    source: NativeImportSource,
    data: GridDataset,
    summary: SurfaceSummary,
}

pub(super) struct VtuPayload {
    data: GridDataset,
    coordinate_scale_mm: f64,
}

/// 一次字段读取持有共享的显示几何和独立的标量值。
pub struct ImportedVtuDisplay {
    projection: Arc<IndexedSurfaceProjection>,
    pub values: Vec<f64>,
    pub association: VtuAssociation,
    pub range: [f64; 2],
    pub revision: u64,
}

impl ImportedVtuDisplay {
    pub fn mesh(&self) -> &IndexedSurface {
        self.projection.surface()
    }
}

/// 会话捕获的结果读取请求。后台可处理它，且只共享当前会话专属的显示缓存。
pub struct VtuDisplayInput {
    root: PathBuf,
    asset: MeshAssetRef,
    field: usize,
    cache: Arc<VtuDisplayCache>,
}

#[derive(Debug, Default)]
pub(super) struct VtuDisplayCache {
    latest: Mutex<Option<(MeshAssetRef, Arc<IndexedSurfaceProjection>)>>,
}

impl VtuDisplayCache {
    fn projection(
        &self,
        root: &Path,
        asset: &MeshAssetRef,
    ) -> Result<Arc<IndexedSurfaceProjection>, ProjectError> {
        {
            let cached = self
                .latest
                .lock()
                .map_err(|_| invalid("VTU display cache is unavailable"))?;
            if let Some((key, projection)) = cached.as_ref()
                && key == asset
            {
                return Ok(Arc::clone(projection));
            }
        }
        // 磁盘读取与体网格表面投影在锁外执行，避免阻塞其他缓存查询。
        let mut projection = read_topology(root, asset)?
            .surface_projection()
            .map_err(ProjectError::ManifestInvalid)?;
        let cacheable = projection.fit_in_budget(VTU_DISPLAY_CACHE_BYTES);
        let projection = Arc::new(projection);
        let mut cached = self
            .latest
            .lock()
            .map_err(|_| invalid("VTU display cache is unavailable"))?;
        *cached = cacheable.then(|| (asset.clone(), Arc::clone(&projection)));
        Ok(projection)
    }
}

impl NativeImportSource {
    /// 准备与 VTU 共用工程存储的 Legacy 网格预览。
    ///
    /// # Errors
    /// 来源格式不匹配、索引网格无效或预览取消时返回诊断。
    pub fn prepare_vtk(self) -> Result<PreparedVtuImport, ProjectError> {
        let ParsedImport::Vtk(data, summary) = self.parse(ImportInput::Vtk)? else {
            unreachable!("Legacy VTK parses into an indexed dataset");
        };
        Ok(PreparedVtuImport {
            source: self,
            data,
            summary,
        })
    }

    pub fn prepare_vtu(self, data: GridDataset) -> Result<PreparedVtuImport, ProjectError> {
        let summary = self.parsed_summary(ImportInput::Vtu(&data))?;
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
        let format = match self.source.format() {
            ImportFormat::Vtu => "vtu",
            ImportFormat::Vtk => "vtk",
            _ => unreachable!("Only indexed grid formats reach this commit path"),
        };
        let source = self.source.snapshot;
        super::native_import::verify_source(&source, cancelled)?;
        let coordinate_scale_mm = self
            .data
            .normalize_coordinates(requested_scale)
            .map_err(ProjectError::ImportUnsupportedUnits)?;
        let (mesh, volume) = self
            .data
            .topology
            .surface_and_volume()
            .map_err(ProjectError::ImportParseFailed)?;
        let summary = validate_surface_summary(mesh.summary())
            .map_err(ProjectError::ImportUnsupportedUnits)?;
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
                format,
            ),
            source_name: source.source_name,
            source_path: source.path.to_string_lossy().into_owned(),
            source_digest: Some(source_digest(&source.bytes)),
            source_size_bytes: source.bytes.len() as u64,
            source_modified_unix_ms: source.modified_unix_ms,
            mesh_asset_id: format!("mesh-import-{import_number}"),
            format: format.to_owned(),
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
        let GridDataset {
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
        self.vtu_display_input(part, field)?.read()
    }

    /// 捕获已提交网格的身份和所选字段；文件读取和投影留给后台执行。
    pub fn vtu_display_input(
        &self,
        part: &str,
        field: usize,
    ) -> Result<VtuDisplayInput, ProjectError> {
        let (root, asset, refs) = self.vtu_part(part)?;
        if field >= refs.fields.len() {
            return Err(invalid("unknown VTU scalar field"));
        }
        Ok(VtuDisplayInput {
            root: root.to_path_buf(),
            asset: asset.clone(),
            field,
            cache: Arc::clone(&self.vtu_display_cache),
        })
    }

    pub(super) fn read_imported_vtu_dataset(
        &self,
        part: &str,
        include_results: bool,
    ) -> Result<(u64, GridDataset), ProjectError> {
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
            GridDataset {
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

impl VtuDisplayInput {
    /// 读取和验证单个字段，复用会话内已验证的同一网格投影。
    ///
    /// # Errors
    ///
    /// 资产、字段块或拓扑校验失败，以及读取出错时返回工程诊断。
    pub fn read(self) -> Result<ImportedVtuDisplay, ProjectError> {
        let refs = self
            .asset
            .indexed_import
            .as_ref()
            .ok_or_else(|| invalid("missing VTU asset references"))?;
        let results = refs
            .results
            .as_ref()
            .ok_or_else(|| invalid("no VTU results"))?;
        let projection = self.cache.projection(&self.root, &self.asset)?;
        let association = refs.fields[self.field].association;
        let source = results
            .open(&self.root, &self.asset, &refs.fields)?
            .read_display_field(self.field, projection.value_count(association))?;
        let (values, range) = projection
            .project_display_values(association, source)
            .map_err(ProjectError::ManifestInvalid)?;
        let range = range.ok_or_else(|| {
            ProjectError::CommandInvalid("the selected VTU field has no visible values".to_owned())
        })?;
        Ok(ImportedVtuDisplay {
            projection,
            values,
            association,
            range,
            revision: self.asset.revision,
        })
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
