//! 当前导入件的来源、分析和结果能力投影。

use super::analysis_mesh_type::{self, MeshSource};
use super::mesh_assets;
use super::mesh_results::MeshResultField;
use super::model::MeshAssetRef;
use super::{ImportRecord, ProjectError, ProjectService, ProjectState};
use panta_file_exchange::import::ImportFormat;
use panta_mesh::{IndexedCell, MeshAsset};
use std::collections::HashMap;
use std::path::Path;

/// 来源几何的精确表示；显示三角面可能是嵌入来源表示，也可能是独立剖分。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceGeometryCapability {
    None,
    PreciseCad,
    PreciseCadWithEmbeddedTriangles,
    TessellatedCad,
    TriangleSurface,
}

/// 来源网格的实际拓扑，不从导入记录的显示分类推断。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMeshCapability {
    None,
    Tri3,
    Tet4SingleRegion,
    Tet4MultiRegion,
    Mixed,
    Other,
}

/// 来源表面可用于显示；是否已有可用缓存由查询时的 sidecar 校验决定。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayCapability {
    pub available: bool,
    pub asset_id: String,
    pub revision: u64,
}

/// 一个分析体网格修订，身份由资产 ID 和资产修订共同确定。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisMeshRevisionCapability {
    pub asset_id: String,
    pub revision: u64,
    pub original_import: bool,
    pub generated: bool,
    pub bound: bool,
    /// 对应资产可由工程服务完整读取为有效体网格。
    pub available: bool,
}

/// 绑定到导入的原始索引拓扑的一个结果字段。
#[derive(Debug, Clone, PartialEq)]
pub struct ResultFieldCapability {
    pub source_asset_id: String,
    pub source_asset_revision: u64,
    pub frame: usize,
    pub time_s: Option<f64>,
    pub field: MeshResultField,
}

/// 与指定网格资产修订绑定的已归档 Fill 作业摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillJobCapability {
    pub asset_id: String,
    pub mesh_revision: u64,
    /// 与历史运行及日志控制器相同的完整作业目录身份。
    pub directory: String,
    /// 对应资产可由工程服务完整读取为有效体网格。
    pub mesh_available: bool,
}

/// 工程内单个导入件的统一能力快照。查询会验证来源网格及显式关联的体网格。
#[derive(Debug, Clone, PartialEq)]
pub struct AssetCapabilities {
    pub import_id: String,
    pub source_asset_id: String,
    pub source_asset_revision: u64,
    pub source_geometry: SourceGeometryCapability,
    pub source_mesh: SourceMeshCapability,
    pub source_region_count: Option<u32>,
    pub display: DisplayCapability,
    pub analysis_mesh_type: String,
    pub can_select_solid_3d: bool,
    pub can_generate_volume_mesh: bool,
    pub can_reuse_original_tet: bool,
    pub analysis_meshes: Vec<AnalysisMeshRevisionCapability>,
    pub result_fields: Vec<ResultFieldCapability>,
    pub fill_jobs: Vec<FillJobCapability>,
}

impl ProjectService {
    /// 返回指定导入件的能力投影。读取来源及关联体网格，GUI 应在后台调用。
    /// 体网格读取失败时保留资产和作业身份，并标记不可用。
    ///
    /// # Errors
    ///
    /// 来源网格 sidecar、拓扑或其路径无效时返回工程错误。
    pub fn asset_capabilities(
        &self,
        import_id: &str,
    ) -> Result<Option<AssetCapabilities>, ProjectError> {
        let Some(state) = self.current.as_ref() else {
            return Ok(None);
        };
        let Some(record) = state.imports.iter().find(|item| item.id == import_id) else {
            return Ok(None);
        };
        project_capabilities(self, state, record)
    }
}

fn project_capabilities(
    service: &ProjectService,
    state: &ProjectState,
    record: &ImportRecord,
) -> Result<Option<AssetCapabilities>, ProjectError> {
    let Some(source) = state.mesh_assets.get(&record.mesh_asset_id) else {
        return Ok(None);
    };
    let root = mesh_assets::project_root(state)?;
    let (source_mesh, source_region_count) = source_mesh(root, source)?;
    let source_geometry = source_geometry(&record.format, source);
    let mut eligibility =
        analysis_mesh_type::mesh_source(record, Some(source), state.mesh_assets.values());
    if eligibility == MeshSource::DisplayOnly
        && analysis_mesh_type::has_repair_geometry(&record.id, &state.geometry_repairs)
    {
        eligibility = MeshSource::Generatable;
    }
    let mut analysis_meshes = Vec::new();
    let mut volume_mesh_availability = HashMap::new();
    for asset in state.mesh_assets.values().filter(|asset| {
        asset.kind == "volume"
            && asset
                .volume_import
                .as_ref()
                .is_some_and(|origin| origin.import_id == record.id)
    }) {
        let original_import = asset
            .volume_import
            .as_ref()
            .is_some_and(|origin| origin.reuses_indexed_source());
        analysis_meshes.push(AnalysisMeshRevisionCapability {
            asset_id: asset.id.clone(),
            revision: asset.revision,
            original_import,
            generated: !original_import,
            bound: false,
            available: volume_mesh_available(service, &asset.id, &mut volume_mesh_availability),
        });
    }
    let bound_asset = crate::solver::FillMeshPlan::available_for_part(service, &record.id)
        .ok()
        .flatten()
        .map(|plan| plan.asset);
    let can_use_bound_mesh =
        service.analysis_mesh_type(&record.id) == Some(super::SOLID_3D_MESH_TYPE);
    if let Some(asset_id) = &bound_asset
        && !analysis_meshes
            .iter()
            .any(|entry| &entry.asset_id == asset_id)
        && let Some(revision) = service.volume_asset_revision(asset_id)
    {
        analysis_meshes.push(AnalysisMeshRevisionCapability {
            asset_id: asset_id.clone(),
            revision,
            original_import: false,
            generated: true,
            bound: can_use_bound_mesh,
            available: volume_mesh_available(service, asset_id, &mut volume_mesh_availability),
        });
    }
    if let Some(bound_asset) = &bound_asset
        && can_use_bound_mesh
    {
        for entry in &mut analysis_meshes {
            entry.bound = &entry.asset_id == bound_asset;
        }
    }
    analysis_meshes.sort_by(|a, b| {
        b.revision
            .cmp(&a.revision)
            .then_with(|| b.asset_id.cmp(&a.asset_id))
    });
    let result_fields = result_fields_for(source);
    Ok(Some(AssetCapabilities {
        import_id: record.id.clone(),
        source_asset_id: source.id.clone(),
        source_asset_revision: source.revision,
        source_geometry,
        source_mesh,
        source_region_count,
        display: DisplayCapability {
            available: source.kind == "surface" || source.kind == "indexed",
            asset_id: source.id.clone(),
            revision: source.revision,
        },
        analysis_mesh_type: service
            .analysis_mesh_type(&record.id)
            .unwrap_or_default()
            .to_owned(),
        can_select_solid_3d: eligibility != MeshSource::DisplayOnly,
        can_generate_volume_mesh: eligibility == MeshSource::Generatable,
        can_reuse_original_tet: analysis_meshes.iter().any(|mesh| mesh.original_import)
            && eligibility == MeshSource::ImportedVolume,
        analysis_meshes,
        result_fields,
        fill_jobs: crate::solver::FillHistoryRun::capability_jobs(service, &record.id)
            .into_iter()
            .map(|(asset_id, mesh_revision, directory)| {
                let mesh_available =
                    volume_mesh_available(service, &asset_id, &mut volume_mesh_availability);
                FillJobCapability {
                    asset_id,
                    mesh_revision,
                    directory,
                    mesh_available,
                }
            })
            .collect(),
    }))
}

fn volume_mesh_available(
    service: &ProjectService,
    asset_id: &str,
    availability: &mut HashMap<String, bool>,
) -> bool {
    *availability
        .entry(asset_id.to_owned())
        .or_insert_with(|| service.read_generated_volume_mesh(asset_id).is_ok())
}

fn source_geometry(format: &str, source: &MeshAssetRef) -> SourceGeometryCapability {
    match (&source.geometry, ImportFormat::is_geometry_id(format)) {
        (Some(geometry), true) if geometry.embedded_triangle_count > 0 => {
            SourceGeometryCapability::PreciseCadWithEmbeddedTriangles
        }
        (Some(_), true) => SourceGeometryCapability::PreciseCad,
        (None, true) => SourceGeometryCapability::TessellatedCad,
        _ if source.kind == "surface" => SourceGeometryCapability::TriangleSurface,
        _ => SourceGeometryCapability::None,
    }
}

pub(super) fn result_fields_for(source: &MeshAssetRef) -> Vec<ResultFieldCapability> {
    let Some(indexed) = &source.indexed_import else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Some(frames) = &indexed.series {
        for frame in 0..frames.len() {
            rows.extend(result_fields_for_frame(source, frame));
        }
    } else {
        rows.extend(result_fields_for_frame(source, 0));
    }
    rows
}

pub(super) fn result_fields_for_frame(
    source: &MeshAssetRef,
    frame: usize,
) -> Vec<ResultFieldCapability> {
    let Some(indexed) = &source.indexed_import else {
        return Vec::new();
    };
    let (fields, time_s) = if let Some(frames) = &indexed.series {
        let Some(entry) = frames.get(frame) else {
            return Vec::new();
        };
        (entry.fields.as_slice(), Some(entry.time_s))
    } else if frame == 0 {
        (indexed.fields.as_slice(), None)
    } else {
        return Vec::new();
    };
    fields
        .iter()
        .cloned()
        .map(|field| ResultFieldCapability {
            source_asset_id: source.id.clone(),
            source_asset_revision: source.revision,
            frame,
            time_s,
            field,
        })
        .collect()
}

pub(super) fn result_times_for(source: &MeshAssetRef) -> Vec<f64> {
    source
        .indexed_import
        .as_ref()
        .and_then(|indexed| indexed.series.as_ref())
        .map_or_else(Vec::new, |frames| {
            frames.iter().map(|frame| frame.time_s).collect()
        })
}

fn source_mesh(
    root: &Path,
    asset: &MeshAssetRef,
) -> Result<(SourceMeshCapability, Option<u32>), ProjectError> {
    let path = super::resolve_asset_path(root, &asset.relative_path)?;
    match mesh_assets::read_verified_mesh(&path, &asset.digest)? {
        MeshAsset::Surface(_)
            if asset
                .geometry
                .as_ref()
                .is_some_and(|geometry| geometry.embedded_triangle_count == 0) =>
        {
            Ok((SourceMeshCapability::None, None))
        }
        MeshAsset::Surface(_) => Ok((SourceMeshCapability::Tri3, None)),
        MeshAsset::Indexed(topology) => {
            let triangles = topology
                .cells
                .iter()
                .filter(|cell| matches!(cell, IndexedCell::Triangle(_)))
                .count();
            let tetrahedra = topology
                .cells
                .iter()
                .filter(|cell| matches!(cell, IndexedCell::Tetrahedron(_)))
                .count();
            let region_count = (tetrahedra > 0).then(|| topology.tetrahedral_region_count());
            let kind = match (triangles, tetrahedra, region_count) {
                (n, m, _) if n > 0 && m > 0 => SourceMeshCapability::Mixed,
                (0, n, Some(1)) if n > 0 => SourceMeshCapability::Tet4SingleRegion,
                (0, n, Some(regions)) if n > 0 && regions > 1 => {
                    SourceMeshCapability::Tet4MultiRegion
                }
                (n, 0, _) if n > 0 => SourceMeshCapability::Tri3,
                _ => SourceMeshCapability::Other,
            };
            Ok((kind, region_count))
        }
        MeshAsset::Volume(_) => Ok((SourceMeshCapability::Other, None)),
    }
}

#[cfg(test)]
#[path = "asset_capabilities/tests.rs"]
mod tests;
