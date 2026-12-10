//! 工程树的体网格查询，只读取分析修订的计数前缀，历史载荷在预览时读取。

use super::FillMeshPlan;
use crate::project::{ProjectError, ProjectService, SOLID_3D_MESH_TYPE};
use std::io;

/// 一个 Solid 3D 零件的修订。绑定或计数失败时仍可浏览已知历史。
pub struct PartVolumeMeshes {
    pub part: String,
    pub versions: Vec<VolumeMeshVersion>,
    pub diagnostic: Option<io::Error>,
}

/// 可用表示旁置文件存在且非空。未读取或读取失败的单元数量为空。
pub struct VolumeMeshVersion {
    pub asset: String,
    pub revision: u64,
    pub analysis: bool,
    pub available: bool,
    pub tetrahedra: Option<u64>,
}

/// 查询已打开工程的目录。单个零件的错误保存在该零件的结果中。
pub fn volume_mesh_catalog(
    project: &ProjectService,
) -> Result<Vec<PartVolumeMeshes>, ProjectError> {
    let mut catalog = Vec::new();
    for entry in project.part_volume_revisions()? {
        let part = entry.part;
        let mut versions = entry.versions;
        let (bound, mut diagnostic) = match FillMeshPlan::available_with_generated(
            project,
            part,
            project.generated_volume_for_import(part),
        ) {
            Ok(plan) => (plan.map(|plan| plan.asset), None),
            Err(error) => (None, Some(error)),
        };
        if let Some(asset) = &bound
            && !versions.iter().any(|(id, _)| id == asset)
        {
            // 手动绑定的 STEP 资产可以没有 STL 来源修订。
            if let Some(revision) = project.volume_asset_revision(asset) {
                versions.insert(0, (asset.clone(), revision));
            } else {
                diagnostic = Some(io::Error::other("The volume mesh revision is missing."));
            }
        }
        let solid = project.analysis_mesh_type(part) == Some(SOLID_3D_MESH_TYPE);
        let mut rows = Vec::with_capacity(versions.len());
        for (asset, revision) in versions {
            let is_bound = bound.as_ref() == Some(&asset);
            let available = project.require_generated_volume_mesh_file(&asset).is_ok();
            let tetrahedra = if is_bound && available {
                match project.generated_volume_mesh_counts(&asset) {
                    Ok(counts) => Some(counts.tet_count),
                    Err(error) => {
                        diagnostic = Some(io::Error::other(error));
                        None
                    }
                }
            } else {
                None
            };
            rows.push(VolumeMeshVersion {
                asset,
                revision,
                analysis: solid && is_bound,
                available,
                tetrahedra,
            });
        }
        catalog.push(PartVolumeMeshes {
            part: part.to_owned(),
            versions: rows,
            diagnostic,
        });
    }
    Ok(catalog)
}

/// 空选择使用可用的体网格绑定。显式修订须来自本零件，或是其手动绑定的资产。
pub fn resolve_volume_mesh(
    project: &ProjectService,
    part: &str,
    selected: &str,
) -> io::Result<(String, u64)> {
    if !selected.is_empty()
        && let Some(version) = project
            .volume_mesh_versions_for_import(part)
            .into_iter()
            .find(|(asset, _)| asset == selected)
    {
        return Ok(version);
    }
    let binding = FillMeshPlan::available_for_part(project, part)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Generate a volume mesh first."))?;
    if !selected.is_empty() && selected != binding.asset {
        return Err(io::Error::other(
            "The volume mesh belongs to a different part.",
        ));
    }
    let revision = project
        .volume_asset_revision(&binding.asset)
        .ok_or_else(|| io::Error::other("The volume mesh revision is missing."))?;
    Ok((binding.asset, revision))
}
