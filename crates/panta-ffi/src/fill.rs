//! Solid 3D 作业的 CXX DTO 与所有者适配。

use crate::{bridge, step_mesh::mesh_cli_open_project};
use panta_core::solver::{FillMeshPlan, find_gate_candidates, load_gate, save_gate};
use std::io;
use std::path::Path;

pub(super) struct FillRun(panta_core::solver::FillRun);

pub(super) fn fill_load_mesh_plan(
    project_path: &str,
    part: &str,
    directory: &str,
) -> io::Result<bridge::FillMeshPlan> {
    let directory = Path::new(directory);
    let project = mesh_cli_open_project(project_path).map_err(io::Error::other)?;
    let asset = FillMeshPlan::for_part(&project.service, part)?
        .map_or_else(String::new, |binding| binding.asset);
    let mesh_available = !asset.is_empty()
        && project
            .service
            .require_generated_volume_mesh_file(&asset)
            .is_ok();
    let gate = load_gate(directory)?;
    Ok(bridge::FillMeshPlan {
        gate_ready: mesh_available && gate.as_ref().is_some_and(|gate| gate.maps_to(&asset)),
        mesh_available,
        has_gate: gate.is_some(),
        gate: gate.map_or_else(
            || gate_point([0.0; 3], [0.0; 3], 4.0, 0.0, false),
            |gate| {
                gate_point(
                    gate.center_mm,
                    gate.normal,
                    gate.diameter_mm,
                    gate.area_mm2,
                    gate.generated,
                )
            },
        ),
        asset,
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
    diameter: f64,
) -> io::Result<Vec<bridge::FillGatePoint>> {
    let project = mesh_cli_open_project(project).map_err(io::Error::other)?;
    find_gate_candidates(&project.service, part, asset, diameter).map(|patches| {
        patches
            .into_iter()
            .map(|patch| {
                gate_point(
                    patch.center_mm,
                    patch.normal,
                    diameter,
                    patch.area_mm2,
                    true,
                )
            })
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
        point.diameter,
        point.generated,
    )?;
    Ok(())
}

pub(super) fn fill_start(
    profile: &str,
    mesh_project: &str,
    mesh_id: &str,
    directory: &str,
    process: bridge::FillOverrides,
) -> io::Result<Box<FillRun>> {
    panta_core::solver::FillRun::start(
        profile.into(),
        mesh_project.into(),
        mesh_id.to_owned(),
        directory.into(),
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
    let update = run.0.snapshot();
    bridge::FillPoll {
        stage: update.stage,
        detail: update.detail,
        log: update.log,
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

pub(super) fn fill_cancel(run: &FillRun) {
    run.0.cancel();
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
            directory.to_str().ok_or("gate path is not Unicode")?,
        )?;
        assert!(plan.has_gate);
        assert!(!plan.mesh_available);
        assert!(!plan.gate_ready);
        Ok(())
    }
}
