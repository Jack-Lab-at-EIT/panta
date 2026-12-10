//! Solid 3D 作业的 CXX DTO 与所有者适配。

use crate::{bridge, project::open_published_project};
use panta_core::solver::{
    FillHistoryRun, FillPlanSnapshot, FillStage, FillUpdate, find_gate_candidates, save_gate,
};
use std::io;
use std::path::Path;

pub(super) struct FillRun(panta_core::solver::FillRun);

// Qt 将 FillRun 的所有权移到后台线程，由该线程完成析构和求解器回收。
const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<FillRun>();
};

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
        mesh_reuses_source: plan.mesh_reuses_source,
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
    let project = open_published_project(project).map_err(io::Error::other)?;
    find_gate_candidates(&project, part, asset).map(|patches| {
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
    let project = open_published_project(project).map_err(io::Error::other)?;
    save_gate(
        &project,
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
            mesh_asset: run.mesh_asset.unwrap_or_default(),
            mesh_revision: run.mesh_revision.unwrap_or_default(),
            mesh_reuses_source: run.mesh_reuses_source,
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
        cancellable: update.cancellable,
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
    use super::*;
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

    #[test]
    fn fill_bridge_preserves_the_archived_mesh_identity_and_exports_selected_frame()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::file_export::{
            export_cancellation_new, export_catalog, export_destination, export_prepare,
        };
        use panta_core::project::{GridDataset, NativeImportSource, VtuCell, VtuTopology};
        use std::time::{Duration, Instant};

        let fixture = Fixture::new()?;
        let source = fixture.root.join("tet.vtu");
        fs::write(&source, b"decoded by the native reader")?;
        let mut service = ProjectService::new();
        service.create(&fixture.root, "Fill archive")?;
        let prepared = NativeImportSource::read(service.native_import_scope()?, &source)?
            .prepare_xml_grid(GridDataset {
                topology: VtuTopology {
                    points: vec![[0.; 3], [2., 0., 0.], [0., 2., 0.], [0., 0., 2.]],
                    cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
                    labels: Vec::new(),
                },
                fields: Vec::new(),
                skipped_arrays: Vec::new(),
                millimetres_per_unit: Some(1.),
                time: None,
            })?;
        let request = service.begin_indexed_import(prepared, false, None)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let part = loop {
            if let Some(record) = service.finish_import(request)? {
                break record.id;
            }
            assert!(Instant::now() < deadline, "volume import timed out");
            std::thread::sleep(Duration::from_millis(1));
        };
        let project = service.current()?;
        let project_path = project.path.to_str().ok_or("non-UTF-8 project path")?;
        service.set_analysis_mesh_type(&project.path, project.revision, &part, "solid-3d")?;
        let (asset, _) = service
            .generated_volume_for_import(&part)
            .ok_or("no volume mesh")?;
        let (revision, digest) = service
            .generated_volume_provenance(&asset)
            .ok_or("no mesh provenance")?;
        let candidates = fill_generate_gate_candidates(project_path, &part, &asset)?;
        let gate = candidates.into_iter().next().ok_or("no candidate")?;
        assert!(gate.generated && gate.area > 0.);
        let center = [gate.x, gate.y, gate.z];
        fill_confirm_gate(project_path, &part, &asset, gate)?;
        let plan = fill_load_mesh_plan(project_path, &part, "")?;
        assert!(plan.has_gate && plan.gate_ready && plan.mesh_available);
        assert_eq!(plan.asset, asset);
        assert_eq!(plan.mesh_revision, revision);
        assert_eq!([plan.gate.x, plan.gate.y, plan.gate.z], center);

        let run_name = "run-42-1234000000-0";
        let parent = project.path.parent().ok_or("no project directory")?;
        let archive = parent.join("runs/fill").join(&part).join(run_name);
        let results = archive.join("run/results");
        fs::create_dir_all(&results)?;
        fs::write(
            archive.join("mesh-provenance.json"),
            format!(
                r#"{{"asset_id":"{asset}","mesh_revision":{revision},"source_digest":"{digest}","requires_terminal_state":true}}"#
            ),
        )?;
        fs::write(
            archive.join("job-state.json"),
            br#"{"stage":"completed_with_warnings","detail":"Iteration limit","finished_ms":2000}"#,
        )?;
        fs::write(results.join("run-summary.json"), br#"{"schema":"test-fill","completed":true,"status":"completed_with_iteration_limits","all_accepted_steps_converged":false,"final":{"time_s":0.5,"geometric_fill_fraction":0.75}}"#)?;
        let final_frame = results.join("final.vtu");
        fs::write(&final_frame, b"frame supplied to native conversion")?;

        let history = fill_load_history(project_path, &part)?;
        assert_eq!(history.len(), 1);
        let entry = &history[0];
        assert_eq!(entry.started_ms, 1234);
        assert_eq!(entry.finished_ms, 2000);
        assert_eq!(entry.mesh_revision, revision);
        assert_eq!(entry.mesh_asset, asset);
        assert!(entry.unavailable_reason.is_empty());
        assert!(entry.update.terminal && entry.update.archived);
        assert!(entry.update.stage == bridge::FillStage::CompletedWithWarnings);
        assert_eq!(entry.update.detail, "Iteration limit");
        assert_eq!(entry.update.fill_fraction, 0.75);
        assert_eq!(entry.update.progress_text, "0.500 s · 75.0%");
        assert_eq!(Path::new(&entry.update.frames[0].path), final_frame);

        let catalog = export_catalog(project_path, true)?;
        let choice = &catalog[0];
        assert!(choice.selection.kind == bridge::ExportKind::FillFrame);
        assert_eq!(choice.selection.key, run_name);
        assert_eq!(choice.selection.part, part);
        assert_eq!(choice.revision, revision);
        assert_eq!(choice.times, [0.5]);
        let destination = fixture.root.join("frame.vtu");
        let target = export_destination(
            project_path,
            choice.selection.kind,
            destination.to_str().ok_or("non-UTF-8 output path")?,
        )?;
        let token = export_cancellation_new();
        let job = export_prepare(project_path, &choice.selection, target, false, &token)?;
        let encoder = crate::test_native_encoder::TestNativeEncoder {
            fill_vtu: Some(&|source, time_s, mesh_revision| {
                assert_eq!(source, b"frame supplied to native conversion");
                assert_eq!(mesh_revision, revision);
                assert_eq!(time_s, 0.5);
                Ok(b"exported frame with provenance")
            }),
            ..Default::default()
        };
        job.publish(&encoder, || false)?;
        assert_eq!(fs::read(destination)?, b"exported frame with provenance");
        Ok(())
    }

    #[test]
    fn rejected_fill_stays_terminal_across_polls() -> Result<(), Box<dyn std::error::Error>> {
        use std::time::{Duration, Instant};

        let fixture = Fixture::new()?;
        let project = ProjectService::new().create(&fixture.root, "Fill rejection")?;
        let run = fill_start(
            "",
            project.path.to_str().ok_or("non-UTF-8 project path")?,
            "unknown-part",
            "unknown-mesh",
            bridge::FillOverrides {
                enabled: false,
                mold_celsius: 0.,
                melt_celsius: 0.,
                flow_cm3_s: 0.,
                target_percent: 0.,
            },
        )?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let terminal = loop {
            let update = fill_poll(&run);
            if update.terminal {
                break update;
            }
            assert!(Instant::now() < deadline, "Fill validation timed out");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(terminal.stage == bridge::FillStage::Failed);
        assert!(terminal.detail.contains("Choose Solid 3D"));
        assert!(terminal.frames.is_empty());
        assert!(!terminal.archived);
        assert!(!fill_cancel(&run));
        assert_eq!(fill_poll(&run).detail, terminal.detail);
        Ok(())
    }
}
