//! Solid 3D 作业的 CXX DTO 与所有者适配。

use crate::{bridge, step_mesh::mesh_cli_open_project};
use panta_core::solver::{
    FillHistoryRun, FillPlanSnapshot, FillStage, FillUpdate, find_gate_candidates, save_gate,
};
use std::io;
use std::path::Path;

pub(super) struct FillRun(panta_core::solver::FillRun);

pub(super) fn fill_load_mesh_plan(
    project_path: &str,
    part: &str,
    profile: &str,
) -> io::Result<bridge::FillMeshPlan> {
    let plan = FillPlanSnapshot::load(Path::new(project_path), part, Path::new(profile))?;
    Ok(bridge::FillMeshPlan {
        gate_ready: plan.gate_ready,
        mesh_available: plan.mesh_available,
        runtime_available: plan.runtime_available,
        has_gate: plan.gate.is_some(),
        gate: plan.gate.map_or_else(
            || gate_point([0.0; 3], [0.0; 3], 0.0, 0.0, false),
            |gate| {
                gate_point(
                    gate.center_mm,
                    gate.normal,
                    gate.diameter_mm.unwrap_or(0.0),
                    gate.area_mm2,
                    gate.generated,
                )
            },
        ),
        asset: plan.asset,
        mesh_revision: plan.mesh_revision.unwrap_or_default(),
    })
}

fn gate_point(
    [x, y, z]: [f64; 3],
    [nx, ny, nz]: [f64; 3],
    diameter: f64,
    area: f64,
    generated: bool,
) -> bridge::FillGatePoint {
    bridge::FillGatePoint {
        x,
        y,
        z,
        nx,
        ny,
        nz,
        diameter,
        area,
        generated,
    }
}

pub(super) fn fill_generate_gate_candidates(
    project: &str,
    part: &str,
    asset: &str,
) -> io::Result<Vec<bridge::FillGatePoint>> {
    let project = mesh_cli_open_project(project).map_err(io::Error::other)?;
    find_gate_candidates(&project.service, part, asset).map(|patches| {
        patches
            .into_iter()
            .map(|patch| gate_point(patch.center_mm, patch.normal, 0.0, patch.area_mm2, true))
            .collect()
    })
}

pub(super) fn fill_confirm_gate(
    project: &str,
    part: &str,
    asset: &str,
    point: bridge::FillGatePoint,
) -> io::Result<()> {
    let project = mesh_cli_open_project(project).map_err(io::Error::other)?;
    save_gate(
        &project.service,
        part,
        asset,
        [point.x, point.y, point.z],
        (point.diameter != 0.0).then_some(point.diameter),
        point.generated,
    )?;
    Ok(())
}

pub(super) fn fill_start(
    profile: &str,
    mesh_project: &str,
    part: &str,
    mesh_id: &str,
    process: bridge::FillOverrides,
) -> io::Result<Box<FillRun>> {
    panta_core::solver::FillRun::start(
        profile.into(),
        mesh_project.into(),
        part.to_owned(),
        mesh_id.to_owned(),
        process
            .enabled
            .then_some(panta_core::solver::FillProcessOverrides {
                mold_celsius: process.mold_celsius,
                melt_celsius: process.melt_celsius,
                flow_cm3_s: process.flow_cm3_s,
                target_percent: process.target_percent,
            }),
    )
    .map(|run| Box::new(FillRun(run)))
}

pub(super) fn fill_poll(run: &FillRun) -> bridge::FillPoll {
    fill_update(run.0.snapshot())
}

pub(super) fn fill_load_history(project: &str, part: &str) -> io::Result<Vec<bridge::FillHistory>> {
    Ok(FillHistoryRun::load(Path::new(project), part)?
        .into_iter()
        .map(|run| bridge::FillHistory {
            started_ms: run.started_ms,
            finished_ms: run.finished_ms,
            mesh_revision: run.mesh_revision.unwrap_or_default(),
            unavailable_reason: run.unavailable_reason.unwrap_or_default(),
            update: fill_update(run.update),
        })
        .collect())
}

fn fill_update(update: FillUpdate) -> bridge::FillPoll {
    bridge::FillPoll {
        stage: match update.stage {
            FillStage::Preparing => bridge::FillStage::Preparing,
            FillStage::Checking => bridge::FillStage::Checking,
            FillStage::Running => bridge::FillStage::Running,
            FillStage::Validating => bridge::FillStage::Validating,
            FillStage::Finalizing => bridge::FillStage::Finalizing,
            FillStage::Stopping => bridge::FillStage::Stopping,
            FillStage::Cancelled => bridge::FillStage::Cancelled,
            FillStage::Completed => bridge::FillStage::Completed,
            FillStage::CompletedWithWarnings => bridge::FillStage::CompletedWithWarnings,
            FillStage::Incomplete => bridge::FillStage::Incomplete,
            FillStage::Failed => bridge::FillStage::Failed,
        },
        terminal: update.stage.is_terminal(),
        archived: update.archived,
        detail: update.detail,
        progress_text: update
            .progress
            .map_or_else(String::new, |step| step.log_line()),
        fill_fraction: update.progress.map_or(0.0, |step| step.fill_fraction),
        melt_temperature_k: update.parameters.melt_temperature_k.unwrap_or(0.0),
        mold_temperature_k: update.parameters.mold_temperature_k.unwrap_or(0.0),
        flow_m3_s: update.parameters.flow_m3_s.unwrap_or(0.0),
        nominal_fill_time_s: update.parameters.nominal_fill_time_s.unwrap_or(0.0),
        injection_limit_pa: update.parameters.injection_limit_pa.unwrap_or(0.0),
        wall_heat_transfer_w_m2k: update.parameters.wall_heat_transfer_w_m2k.unwrap_or(0.0),
        target_fill: update.parameters.target_fill.unwrap_or(0.0),
        recent_progress: update.recent_progress,
        diagnostics: update.diagnostics,
        directory: update.directory.map_or_else(String::new, |directory| {
            directory.to_string_lossy().into_owned()
        }),
        frames: update
            .frames
            .into_iter()
            .map(|frame| bridge::FillFrame {
                path: frame.path.to_string_lossy().into_owned(),
                time_s: frame.time_s,
            })
            .collect(),
    }
}

pub(super) fn fill_cancel(run: &FillRun) -> bool {
    run.0.cancel()
}

pub(super) fn fill_complete_validation(run: &FillRun, error: &str) {
    run.0.complete_validation(if error.is_empty() {
        Ok(())
    } else {
        Err(error.to_owned())
    });
}

#[cfg(test)]
mod tests {
    use super::fill_load_mesh_plan;
    use crate::temp_directory::Fixture;
    use panta_core::project::ProjectService;
    use std::fs;

    #[test]
    fn a_binding_and_gate_without_a_committed_mesh_are_not_ready()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new()?;
        let project = ProjectService::new()
            .create(&fixture.root, "Missing volume")?
            .path;
        let directory = fixture.root.join("Missing volume/runs/fill/import-1");
        fs::create_dir_all(&directory)?;
        fs::write(
            directory.join("mesh-plan.json"),
            br#"{"version":2,"asset":"mesh-step-r2"}"#,
        )?;
        fs::write(directory.join("gate.json"), br#"{"center_mm":[0,0,0],"normal":[0,0,1],"diameter_mm":4,"area_mm2":12,"generated":false,"source_digest":"synthetic","mapped_asset":"mesh-step-r2"}"#)?;
        let plan = fill_load_mesh_plan(
            project.to_str().ok_or("project path is not Unicode")?,
            "import-1",
            "",
        )?;
        assert!(plan.has_gate);
        assert!(!plan.mesh_available);
        assert!(!plan.gate_ready);
        Ok(())
    }
}
