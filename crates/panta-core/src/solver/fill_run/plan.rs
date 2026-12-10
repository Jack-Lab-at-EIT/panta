//! Fill 求解网格绑定计划与磁盘方案快照。

use super::{INPUT_PROFILE, open_project};
use crate::project::fill_directory;
use crate::solver::GateDefinition;
use crate::solver::gate::load_gate;
use std::io;
use std::path::Path;

pub use crate::project::MeshBindingPlan as FillMeshPlan;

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
