//! 索引网格的导入事务、结果绑定及工程内读取。

use super::mesh_assets::{self, MeshAssetPublication};
use super::mesh_results::{
    self, IndexedImport, IndexedResultFrame, MeshResultField, ResultRef, SeriesResultFrame,
};
use super::model::MeshAssetRef;
use super::native_import::NativeImportSource;
use super::parallel_import::ParallelSources;
use super::series_import::{PreparedSeriesImport, SeriesFramePayload};
use super::{ImportRecord, ProjectError, ProjectService, resolve_asset_path};
use panta_file_exchange::import::{ImportInput, ParsedImport, source_digest};
use panta_file_exchange::parser::grid::{GridDataset, validate_surface_summary};
use panta_file_exchange::parser::vtu::{VtuAssociation, VtuCell};
use panta_mesh::{
    IndexedMesh, IndexedRemeshCapability, IndexedSurface, IndexedSurfaceProjection, MeshAsset,
    SurfaceMesh, SurfaceSummary, indexed_remesh_capability,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FORMAT_VERSION: u32 = 1;
const VTU_DISPLAY_CACHE_BYTES: usize = 96 * 1024 * 1024;

pub struct PreparedIndexedImport {
    pub(super) source: NativeImportSource,
    pub(super) data: GridDataset,
    pub(super) summary: SurfaceSummary,
    pub(super) series: Option<PreparedSeriesImport>,
    pub(super) parallel: Option<ParallelSources>,
}

pub(super) struct IndexedPayload {
    data: GridDataset,
    coordinate_scale_mm: f64,
    remesh: IndexedRemeshCapability,
    series: Option<Vec<SeriesFramePayload>>,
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
    results: ResultRef,
    fields: Vec<MeshResultField>,
    time: Option<f64>,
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
    /// 准备 Legacy VTK 索引网格预览。
    ///
    /// # Errors
    /// 来源格式不匹配、索引网格无效或预览取消时返回诊断。
    pub fn prepare_vtk(self) -> Result<PreparedIndexedImport, ProjectError> {
        let ParsedImport::Vtk(data, summary) = self.parse(ImportInput::Vtk)? else {
            unreachable!("Legacy VTK parses into an indexed dataset");
        };
        Ok(PreparedIndexedImport {
            source: self,
            data,
            summary,
            series: None,
            parallel: None,
        })
    }

    /// 复核原生解码得到的 VTU 或 VTP 数据，准备索引网格预览。
    pub fn prepare_xml_grid(
        self,
        data: GridDataset,
    ) -> Result<PreparedIndexedImport, ProjectError> {
        let summary = self.parsed_summary(ImportInput::XmlGrid(&data))?;
        Ok(PreparedIndexedImport {
            source: self,
            data,
            summary,
            series: None,
            parallel: None,
        })
    }
}

impl PreparedIndexedImport {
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
        if self
            .series
            .as_ref()
            .is_some_and(PreparedSeriesImport::requires_coordinate_scale)
        {
            None
        } else {
            self.data.millimetres_per_unit
        }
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
    ) -> Result<(ImportRecord, SurfaceMesh, IndexedPayload), ProjectError> {
        let format = self.source.format().id();
        let source = self.source.snapshot;
        super::native_import::verify_source(&source, &cancelled)?;
        if let Some(references) = &self.parallel {
            references.verify(&source.path, &cancelled)?;
        }
        let coordinate_scale_mm =
            self.data
                .normalize_coordinates(requested_scale)
                .map_err(|error| match &self.series {
                    Some(series) => series.first_units_error(&error),
                    None => ProjectError::ImportUnsupportedUnits(error),
                })?;
        let series = self
            .series
            .take()
            .map(|series| {
                series.prepare_commit(
                    &source.path,
                    &self.data.topology,
                    requested_scale,
                    &cancelled,
                )
            })
            .transpose()?;
        let (mesh, volume) = self
            .data
            .topology
            .surface_and_volume()
            .map_err(ProjectError::ImportParseFailed)?;
        let summary = validate_surface_summary(mesh.summary())
            .map_err(ProjectError::ImportUnsupportedUnits)?;
        if cancelled() {
            return Err(super::import::import_cancelled());
        }
        let remesh = indexed_remesh_capability(&self.data.topology, Some(&mesh));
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
            geometry_layers: Default::default(),
        };
        Ok((
            record,
            mesh,
            IndexedPayload {
                data: self.data,
                coordinate_scale_mm,
                remesh,
                series,
            },
        ))
    }
}

impl IndexedPayload {
    pub(super) fn topology(&self) -> &IndexedMesh {
        &self.data.topology
    }

    pub(super) fn publish(
        self,
        root: &Path,
        surface: &mut MeshAssetRef,
        record: &ImportRecord,
        revision: u64,
        check_cancel: impl Fn() -> Result<(), ProjectError>,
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
        let (results, fields, series) = match self.series {
            Some(frames) => {
                let first = SeriesFramePayload {
                    time_s: time.ok_or_else(|| invalid("missing indexed mesh result time"))?,
                    fields,
                    skipped_arrays,
                };
                let results = std::iter::once(first)
                    .chain(frames)
                    .map(|frame| {
                        check_cancel()?;
                        let (results, publication) = mesh_results::publish(
                            root,
                            surface,
                            &frame.fields,
                            &frame.skipped_arrays,
                            Some(frame.time_s),
                        )?;
                        publications.push(publication);
                        Ok(SeriesResultFrame {
                            time_s: frame.time_s,
                            results,
                            fields: frame.fields.iter().map(MeshResultField::from).collect(),
                        })
                    })
                    .collect::<Result<_, ProjectError>>()?;
                (None, Vec::new(), Some(results))
            }
            None => {
                let results = if fields.is_empty() && skipped_arrays.is_empty() && time.is_none() {
                    None
                } else {
                    let (reference, publication) =
                        mesh_results::publish(root, surface, &fields, &skipped_arrays, time)?;
                    publications.push(publication);
                    Some(reference)
                };
                let fields = fields.iter().map(MeshResultField::from).collect();
                (results, fields, None)
            }
        };
        surface.indexed_import = Some(IndexedImport {
            results,
            fields,
            coordinate_scale_mm: self.coordinate_scale_mm,
            remesh: Some(self.remesh),
            series,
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

/// 使用调用方已核验的载荷，或按清单摘要读取一次旧索引来源。
pub(super) fn read_indexed_remesh(
    root: &Path,
    asset: &MeshAssetRef,
    verified: Option<&MeshAsset>,
) -> Option<IndexedRemeshCapability> {
    match verified {
        Some(MeshAsset::Indexed(topology)) => Some(indexed_remesh_capability(topology, None)),
        Some(_) => None,
        None => read_topology(root, asset)
            .ok()
            .map(|topology| indexed_remesh_capability(&topology, None)),
    }
}

impl ProjectService {
    pub fn imported_vtu_fields(&self, part: &str) -> Vec<MeshResultField> {
        self.imported_vtu_fields_at(part, 0)
    }

    /// 返回该零件 PVD 的时间轴，单位为秒。
    pub fn imported_vtu_times(&self, part: &str) -> Vec<f64> {
        self.vtu_part(part)
            .ok()
            .map(|(_, asset, _)| super::asset_capabilities::result_times_for(asset))
            .unwrap_or_default()
    }

    /// 读取指定零起帧的字段目录。已有的单文件结果使用帧零。
    pub fn imported_vtu_fields_at(&self, part: &str, frame: usize) -> Vec<MeshResultField> {
        self.vtu_part(part)
            .ok()
            .map(|(_, asset, _)| {
                super::asset_capabilities::result_fields_for_frame(asset, frame)
                    .into_iter()
                    .map(|field| field.field)
                    .collect()
            })
            .unwrap_or_default()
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
        self.vtu_display_input_at(part, 0, field)
    }

    /// 捕获所选零起帧和字段。读取请求只持有所选帧的结果引用及目录。
    pub fn vtu_display_input_at(
        &self,
        part: &str,
        frame: usize,
        field: usize,
    ) -> Result<VtuDisplayInput, ProjectError> {
        let (root, asset, refs) = self.vtu_part(part)?;
        let frame = refs.frame(frame)?;
        if field >= frame.fields.len() {
            return Err(invalid("unknown VTU scalar field"));
        }
        // 播放时每个请求只复制目标帧的目录和共享拓扑的身份。
        let asset = MeshAssetRef {
            id: asset.id.clone(),
            revision: asset.revision,
            format_version: asset.format_version,
            kind: asset.kind.clone(),
            relative_path: asset.relative_path.clone(),
            digest: asset.digest.clone(),
            units: asset.units.clone(),
            source_revision: asset.source_revision.clone(),
            step_generation: None,
            volume_import: None,
            geometry: None,
            indexed_import: None,
        };
        Ok(VtuDisplayInput {
            root: root.to_path_buf(),
            asset,
            results: frame
                .results
                .cloned()
                .ok_or_else(|| invalid("no VTU results"))?,
            fields: frame.fields.to_vec(),
            time: frame.time,
            field,
            cache: Arc::clone(&self.vtu_display_cache),
        })
    }

    pub(super) fn read_imported_vtu_dataset_frame(
        &self,
        part: &str,
        include_results: bool,
        frame: usize,
    ) -> Result<(u64, GridDataset), ProjectError> {
        let (root, mesh, assets) = self.vtu_part(part)?;
        let frame = assets.frame(frame)?;
        let topology = read_topology(root, mesh)?;
        let (fields, skipped_arrays, time) = if include_results {
            let mut results = frame.open(root, mesh)?;
            let fields = frame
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
        let mesh = state.import_source(state.import_record(part)?)?;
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
        let frame = IndexedResultFrame {
            results: Some(&self.results),
            fields: &self.fields,
            time: self.time,
        };
        let projection = self.cache.projection(&self.root, &self.asset)?;
        let association = self.fields[self.field].association;
        let source = frame
            .open(&self.root, &self.asset)?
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
