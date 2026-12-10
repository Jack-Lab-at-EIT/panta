//! Fill 求解网格绑定计划与磁盘方案快照。

use super::{INPUT_PROFILE, open_project};
use crate::project::{ProjectService, SOLID_3D_MESH_TYPE};
use crate::solver::gate::{fill_directory, load_gate};
use crate::solver::{GateDefinition, invalid, publish_metadata, read_metadata};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// 当前工程内绑定到零件的不可变体网格资产及其入口。
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FillMeshPlan {
    version: u32,
    pub asset: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project_revision: Option<u64>,
}

impl FillMeshPlan {
    pub fn bind(project: &ProjectService, part: &str, asset: &str) -> io::Result<PathBuf> {
        Self::require_solid_3d(project, part)?;
        if project
            .volume_asset_import_id(asset)
            .is_some_and(|owner| owner != part)
        {
            return Err(invalid("The volume mesh belongs to a different part."));
        }
        project
            .read_generated_volume_mesh(asset)
            .map_err(io::Error::other)?;
        let directory = fill_directory(project, part)?;
        let plan = Self {
            version: 2,
            asset: asset.to_owned(),
            project_revision: Some(project.current().map_err(io::Error::other)?.revision),
        };
        let path = directory.join("mesh-plan.json");
        project.publish_project_sidecar(|| publish_metadata(&path, &plan))?;
        Ok(path)
    }

    /// 只有显式选择 Solid 3D 的方案可使用体网格开始分析。
    pub fn for_part(project: &ProjectService, part: &str) -> io::Result<Option<Self>> {
        if project.analysis_mesh_type(part) != Some(SOLID_3D_MESH_TYPE) {
            return Ok(None);
        }
        Self::available_for_part(project, part)
    }

    /// 查询既有体网格，供预览、导出和历史浏览使用。
    /// 没有显式绑定时优先沿用导入的体网格，否则使用最新生成资产。
    pub fn available_for_part(project: &ProjectService, part: &str) -> io::Result<Option<Self>> {
        Self::available_with_default(
            project,
            part,
            project.default_analysis_volume_for_import(part),
        )
    }

    pub(crate) fn available_with_default(
        project: &ProjectService,
        part: &str,
        default_analysis: Option<(String, u64)>,
    ) -> io::Result<Option<Self>> {
        if let Some(manual) = Self::manual_for_part(project, part)? {
            return Ok(Some(manual));
        }
        Ok(default_analysis.map(|(asset, revision)| Self {
            version: 2,
            asset,
            project_revision: Some(revision),
        }))
    }

    pub(crate) fn manual_for_part(
        project: &ProjectService,
        part: &str,
    ) -> io::Result<Option<Self>> {
        let directory = fill_directory(project, part)?;
        let manual = Self::load(&directory)?;
        if manual.as_ref().is_some_and(|plan| {
            project
                .volume_asset_import_id(&plan.asset)
                .is_some_and(|owner| owner != part)
        }) {
            return Err(invalid("The volume mesh belongs to a different part."));
        }
        Ok(manual)
    }

    pub(crate) fn require_solid_3d(project: &ProjectService, part: &str) -> io::Result<()> {
        if project.analysis_mesh_type(part) != Some(SOLID_3D_MESH_TYPE) {
            return Err(invalid(
                "Choose Solid 3D in Mesh before starting an analysis.",
            ));
        }
        Ok(())
    }

    fn load(directory: &Path) -> io::Result<Option<Self>> {
        let path = directory.join("mesh-plan.json");
        let state: Self = match read_metadata(&path, 64 * 1024) {
            Ok(state) => state,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        state.validate()?;
        Ok(Some(state))
    }

    fn validate(&self) -> io::Result<()> {
        if self.version != 2 || self.asset.is_empty() {
            return Err(invalid("充填网格计划无效"));
        }
        Ok(())
    }
}

/// 从磁盘取得当前零件的方案投影。调用方负责在后台读取并拒绝过期请求。
pub struct FillPlanSnapshot {
    pub asset: String,
    pub mesh_revision: Option<u64>,
    pub mesh_reuses_source: bool,
    pub mesh_available: bool,
    pub gate: Option<GateDefinition>,
    pub gate_ready: bool,
    pub runtime_available: bool,
}

impl FillPlanSnapshot {
    /// 读取已提交的工程、绑定与浇口信息。运行配置的完整校验在作业准备时执行。
    pub fn load(project_path: &Path, part: &str, solver: &Path) -> io::Result<Self> {
        let project = open_project(project_path)?;
        let asset = FillMeshPlan::for_part(&project, part)?
            .map_or_else(String::new, |binding| binding.asset);
        let mesh_available =
            !asset.is_empty() && project.require_generated_volume_mesh_file(&asset).is_ok();
        let mesh_revision = project.volume_asset_revision(&asset);
        let gate = load_gate(&fill_directory(&project, part)?)?;
        let gate_ready = mesh_available
            && gate
                .as_ref()
                .is_some_and(|gate| gate.matches_mesh(&project, part, &asset));
        Ok(Self {
            mesh_reuses_source: project.volume_mesh_reuses_source(&asset),
            asset,
            mesh_revision,
            mesh_available,
            gate,
            gate_ready,
            runtime_available: solver.is_file() && solver.with_file_name(INPUT_PROFILE).is_file(),
        })
    }
}
