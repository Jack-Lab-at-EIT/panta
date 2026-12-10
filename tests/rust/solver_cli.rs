//! 合成求解进程的 CLI 测试。将当前测试程序复制为子进程，无需 shell 或外部制品。

use std::cell::Cell;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};
use std::time::{Duration, Instant};

use panta_core::project::{
    ExportDestination, ExportKind, ExportSelection, GridDataset, NativeEncoder, NativeImportSource,
    ProjectCommand, ProjectError, ProjectService, SOLID_3D_MESH_TYPE, VtuAssociation, VtuCell,
    VtuField, VtuTopology,
};
use panta_core::solver::{
    FillHistoryRun, FillMeshPlan, FillPlanSnapshot, FillProcessOverrides, FillRun, FillStage,
    FillUpdate, SolverAdapter, find_gate_candidates, save_gate,
};

#[path = "../support/rust/temp_directory.rs"]
mod temp_directory;

#[path = "../support/rust/test_native_encoder.rs"]
mod test_native_encoder;
use test_native_encoder::TestNativeEncoder;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [check, case, input, output, directory]
            if check == "--check-input" && case == "--case" && output == "--output" =>
        {
            mock_solver(Path::new(input), Path::new(directory), true)
        }
        [case, input, output, directory] if case == "--case" && output == "--output" => {
            mock_solver(Path::new(input), Path::new(directory), false)
        }
        _ => {
            let fixture = temp_directory::Fixture::new()?;
            let root = fixture.root.join("算例与作业 space");
            fs::create_dir(&root)?;
            let profile = write_solver_profile(&root)?;
            check_cli(&root, &profile)?;
            check_fill_workflow(&root, &profile)?;
            check_oversized_fill_mesh(&root, &profile)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn mock_solver(input: &Path, output: &Path, check: bool) -> Result<ExitCode, Box<dyn Error>> {
    let mode = fs::read_to_string(input)?;
    fs::create_dir(output)?;
    println!("synthetic stdout");
    if check && input.file_name().is_some_and(|name| name == "case.json") {
        return Err("desktop Fill started a separate preflight".into());
    }
    if mode == "blocking" || mode.contains("\"mode\":\"wait-for-stop\"") {
        fs::write(output.join("child-started"), b"")?;
        std::thread::sleep(Duration::from_secs(30));
        return Ok(ExitCode::from(1));
    }
    if mode == "failed" {
        eprintln!("synthetic failure");
        return Ok(ExitCode::from(1));
    }
    if check {
        let steps = u8::from(mode == "advanced");
        fs::write(
            output.join("run-summary.json"),
            format!(
                r#"{{"status":"input_initialized","completed":false,"time_advancement_calls":{steps}}}"#
            ),
        )?;
        return Ok(ExitCode::SUCCESS);
    }

    let (status, completed, converged, code) = match mode.as_str() {
        "warning" => ("completed_with_iteration_limits", true, false, 0),
        "incomplete" => ("short_shot", false, true, 2),
        "bad-exit" => ("completed", true, true, 2),
        _ => ("completed", true, true, 0),
    };
    let version = if mode == "bad-schema" { 2 } else { 1 };
    fs::write(
        output.join("run-summary.json"),
        format!(
            r#"{{"schema":"example.result.v{version}","status":"{status}","completed":{completed},"all_accepted_steps_converged":{converged},"final":{{"time_s":1.5,"geometric_fill_fraction":0.75}}}}"#
        ),
    )?;
    if !matches!(mode.as_str(), "missing-frame" | "incomplete") {
        fs::write(output.join("final.vtu"), b"synthetic frame")?;
    }
    if input.file_name().is_some_and(|name| name == "case.json") {
        fs::write(output.join("initial.vtu"), b"initial frame")?;
        fs::write(output.join("mid.vtu"), b"intermediate frame")?;
        fs::write(
            output.join("frames.jsonl"),
            b"{\"file\":\"mid.vtu\",\"time_s\":0.5}\n",
        )?;
        fs::write(
            output.join("history.jsonl"),
            concat!(
                "{\"accepted\":true,\"physical_fields\":{\"time_s\":0.5,\"geometric_fill_fraction\":0.25}}\n",
                "{\"accepted\":false,\"physical_fields\":{\"time_s\":1.0,\"geometric_fill_fraction\":0.5}}\n",
            ),
        )?;
        eprintln!("synthetic solver diagnostic");
    }
    Ok(ExitCode::from(code))
}

fn write_solver_profile(root: &Path) -> io::Result<PathBuf> {
    let program = if cfg!(windows) {
        "solver.exe"
    } else {
        "solver"
    };
    fs::copy(std::env::current_exe()?, root.join(program))?;
    let profile = root.join("solver.json");
    fs::write(
        &profile,
        format!(r#"{{"version":1,"executable":"{program}","summary_schema":"example.result.v1"}}"#),
    )?;
    Ok(profile)
}

fn check_cli(root: &Path, profile: &Path) -> Result<(), Box<dyn Error>> {
    let run = |operation: &str, directory: &str| -> io::Result<Output> {
        Command::new(env!("CARGO_BIN_EXE_panta-cli"))
            .current_dir(root)
            .args(["solver", operation])
            .arg(profile)
            .args(["输入.txt", directory])
            .output()
    };
    for (operation, mode, exit, message) in [
        ("check", "valid", 0, "input_checked"),
        ("check", "advanced", 2, "退出状态和摘要不一致"),
        ("run", "completed", 0, "completed"),
        ("run", "warning", 0, "completed_with_warnings"),
        ("run", "incomplete", 3, "incomplete"),
        ("run", "failed", 2, "stderr.log"),
        ("run", "bad-schema", 2, "schema"),
        ("run", "bad-exit", 2, "退出状态和摘要不一致"),
        ("run", "missing-frame", 2, "final.vtu"),
    ] {
        fs::write(root.join("输入.txt"), mode)?;
        let output = run(operation, mode)?;
        assert_eq!(output.status.code(), Some(exit), "{mode}: {output:?}");
        let stream = if exit == 2 {
            output.stderr
        } else {
            output.stdout
        };
        let text = String::from_utf8(stream)?;
        if exit == 2 {
            assert!(text.contains(message), "{mode}: {text}");
        } else {
            let status = text.lines().find_map(|line| line.strip_prefix("Status: "));
            assert_eq!(status, Some(message), "{mode}: {text}");
        }
        assert_eq!(
            fs::read_to_string(root.join(mode).join("stdout.log"))?.trim_end(),
            "synthetic stdout",
        );
    }
    assert_eq!(
        fs::read_to_string(root.join("failed/stderr.log"))?.trim_end(),
        "synthetic failure",
    );
    assert_eq!(run("run", "completed")?.status.code(), Some(2));
    assert_eq!(
        fs::read(root.join("completed/results/final.vtu"))?,
        b"synthetic frame",
    );

    let source = root.join("输入.txt");
    fs::write(&source, "blocking")?;
    let adapter = SolverAdapter::load(profile)?;
    let mut job = adapter.start(&source, &root.join("cancelled"))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "synthetic solver did not start");
        if fs::metadata(root.join("cancelled/stdout.log"))?.len() > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    job.cancel()?;
    let cancelled = loop {
        if let Some(result) = job.poll()? {
            break result;
        }
        assert!(Instant::now() < deadline, "synthetic solver did not stop");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(
        cancelled.status,
        panta_core::solver::SolverStatus::Cancelled
    );
    assert!(cancelled.final_frame.is_none());

    let invalid_profile = root.join("invalid-solver.json");
    fs::write(
        &invalid_profile,
        r#"{"version":1,"executable":"../solver","summary_schema":"example.result.v1"}"#,
    )?;
    let rejected = Command::new(env!("CARGO_BIN_EXE_panta-cli"))
        .current_dir(root)
        .args(["solver", "check"])
        .arg(&invalid_profile)
        .args(["输入.txt", "bad-profile"])
        .output()?;
    assert_eq!(rejected.status.code(), Some(2));
    assert!(!root.join("bad-profile").exists());
    Ok(())
}

fn await_fill(run: &FillRun, target: impl Fn(FillStage) -> bool) -> FillUpdate {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let update = run.snapshot();
        if target(update.stage) || update.stage.is_terminal() {
            return update;
        }
        assert!(
            Instant::now() < deadline,
            "Fill timed out at {:?}",
            update.stage
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn publish_solver_grid(
    project: &mut ProjectService,
    vtu: &Path,
    dataset: GridDataset,
) -> Result<String, Box<dyn Error>> {
    fs::write(vtu, b"synthetic native-reader input")?;
    let input =
        NativeImportSource::read(project.native_import_scope()?, vtu)?.prepare_xml_grid(dataset)?;
    let pending = project.begin_indexed_import(input, false, None)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(record) = project.finish_import(pending)? {
            fs::remove_file(vtu)?;
            return Ok(record.id);
        }
        assert!(Instant::now() < deadline, "cavity import timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn check_oversized_fill_mesh(root: &Path, profile: &Path) -> Result<(), Box<dyn Error>> {
    let mut project = ProjectService::new();
    let path = project.create(root, "Oversized Fill project")?.path;
    let mut points = vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    points.resize(1_000_001, [0.0; 3]);
    let part = publish_solver_grid(
        &mut project,
        &root.join("oversized.vtu"),
        GridDataset {
            topology: VtuTopology {
                points,
                cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
                labels: Vec::new(),
            },
            fields: Vec::new(),
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: Some(1.0),
        },
    )?;
    project.set_analysis_mesh_type(
        &path,
        project.current()?.revision,
        &part,
        SOLID_3D_MESH_TYPE,
    )?;
    let asset = FillMeshPlan::for_part(&project, &part)?
        .ok_or("missing oversized mesh binding")?
        .asset;
    save_gate(&project, &part, &asset, [0.25, 0.25, 0.0], None, false)?;

    // 保持计数前缀可读，破坏载荷尾部以区分前置拦截和完整读取后的拒绝。
    let mesh_path = path
        .parent()
        .ok_or("missing project directory")?
        .join(project.mesh_asset_path_for_import(&part)?);
    let mut bytes = fs::read(&mesh_path)?;
    *bytes.last_mut().ok_or("missing mesh payload")? ^= 1;
    fs::write(mesh_path, bytes)?;
    assert_eq!(
        project.generated_volume_mesh_counts(&asset)?.node_count,
        1_000_001
    );
    assert!(project.read_generated_volume_mesh(&asset).is_err());

    let run = FillRun::start(
        profile.to_path_buf(),
        path.clone(),
        part.clone(),
        asset,
        None,
    )?;
    let rejected = await_fill(&run, FillStage::is_terminal);
    assert_eq!(rejected.stage, FillStage::Failed);
    assert!(
        rejected.detail.contains("节点 1000001，体单元 1"),
        "{}",
        rejected.detail
    );
    assert!(rejected.directory.is_none());
    assert!(FillHistoryRun::load(&path, &part)?.is_empty());
    Ok(())
}

fn check_fill_workflow(root: &Path, profile: &Path) -> Result<(), Box<dyn Error>> {
    fs::write(
        root.join("fill-input.json"),
        br#"{"version":1,"mesh_schema":"example.mesh.v1","case_template":{"process":{"nominal_filling_time_s":2}}}"#,
    )?;
    let mut project = ProjectService::new();
    let project_path = project.create(root, "Fill project")?.path;
    let part = publish_solver_grid(
        &mut project,
        &root.join("cavity.vtu"),
        GridDataset {
            topology: VtuTopology {
                points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
                labels: Vec::new(),
            },
            fields: vec![VtuField {
                association: VtuAssociation::Point,
                name: "Temperature & melt".to_owned(),
                units: "K".to_owned(),
                values: vec![Some(300.0), None, Some(320.0), Some(335.0)],
            }],
            skipped_arrays: Vec::new(),
            time: Some(0.25),
            millimetres_per_unit: Some(1.0),
        },
    )?;
    let revision = project.current()?.revision;
    project.set_analysis_mesh_type(&project_path, revision, &part, SOLID_3D_MESH_TYPE)?;
    let asset = FillMeshPlan::for_part(&project, &part)?
        .ok_or("missing volume binding")?
        .asset;
    check_mesh_exports(root, &project_path, &project, &part, &asset)?;
    assert!(FillHistoryRun::load(&project_path, &part)?.is_empty());
    FillMeshPlan::bind(&project, &part, &asset)?;
    let candidate = find_gate_candidates(&project, &part, &asset)?
        .into_iter()
        .next()
        .ok_or("expected inlet candidate")?;
    assert!(
        save_gate(
            &project,
            &part,
            "stale-asset",
            candidate.center_mm,
            None,
            true
        )
        .is_err()
    );
    assert!(!FillPlanSnapshot::load(&project_path, &part, profile)?.gate_ready);

    let mut stale = ProjectService::new();
    stale.open(&project_path)?;
    project.execute(ProjectCommand::Rename {
        name: "Revised Fill project".to_owned(),
    })?;
    project.save()?;
    let gate = save_gate(&project, &part, &asset, candidate.center_mm, None, true)?;
    assert_eq!(gate.center_mm, candidate.center_mm);
    assert!(gate.area_mm2 > 0.0);
    let Err(rejected) = save_gate(&stale, &part, &asset, candidate.center_mm, None, false) else {
        return Err("an older project revision unexpectedly replaced the confirmed gate".into());
    };
    assert!(matches!(
        rejected.get_ref().and_then(|error| error.downcast_ref::<ProjectError>()),
        Some(ProjectError::CommandInvalid(detail)) if detail == "project changed on disk"
    ));
    let plan = FillPlanSnapshot::load(&project_path, &part, profile)?;
    assert!(plan.mesh_available && plan.gate_ready && plan.runtime_available);
    assert!(plan.gate.as_ref().is_some_and(|gate| gate.generated));

    let start = || {
        FillRun::start(
            profile.to_path_buf(),
            project_path.clone(),
            part.clone(),
            asset.clone(),
            Some(FillProcessOverrides {
                mold_celsius: 60.0,
                melt_celsius: 240.0,
                flow_cm3_s: 10.0,
                target_percent: 75.0,
            }),
        )
    };
    let run = start()?;
    let awaiting = await_fill(&run, |stage| stage == FillStage::Validating);
    assert_eq!(awaiting.stage, FillStage::Validating, "{}", awaiting.detail);
    assert!(!awaiting.archived);
    assert_eq!(
        awaiting
            .frames
            .iter()
            .map(|frame| frame.time_s)
            .collect::<Vec<_>>(),
        [0.0, 0.5, 1.5]
    );
    assert_eq!(
        awaiting.progress.map(|value| value.fill_fraction),
        Some(0.75)
    );
    assert_eq!(awaiting.parameters.target_fill, Some(0.75));
    assert_eq!(awaiting.parameters.nominal_fill_time_s, None);
    assert_eq!(awaiting.recent_progress, "0.500 s · 25.0%");
    assert!(awaiting.diagnostics.contains("synthetic solver diagnostic"));
    run.complete_validation(Ok(()));
    let completed = await_fill(&run, FillStage::is_terminal);
    assert_eq!(
        completed.stage,
        FillStage::Completed,
        "{}",
        completed.detail
    );
    assert!(completed.archived);
    assert!(!run.cancel());
    let history = FillHistoryRun::load(&project_path, &part)?;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].update.stage, FillStage::Completed);
    assert_eq!(history[0].mesh_revision, plan.mesh_revision);
    assert!(history[0].unavailable_reason.is_none());
    assert_eq!(history[0].update.parameters, awaiting.parameters);

    let run_key = completed
        .directory
        .as_deref()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .ok_or("missing archived run directory")?;
    // 目录枚举应只依赖已打开的工程快照和磁盘上的归档。
    let moved_manifest = project_path.with_extension("renamed");
    fs::rename(&project_path, &moved_manifest)?;
    let result_choices = project.export_choices(true);
    fs::rename(moved_manifest, &project_path)?;
    let result_choices = result_choices?;
    let selected_run = result_choices
        .iter()
        .find(|row| row.kind == ExportKind::FillFrame && row.key == run_key)
        .ok_or("validated run absent from result export choices")?;
    assert_eq!(selected_run.times, [0.0, 0.5, 1.5]);
    let destination = root.join("exported-frame.vtu");
    let job = project.prepare_export(
        ExportSelection {
            kind: ExportKind::FillFrame,
            part: &part,
            key: run_key,
            frame: 1,
        },
        ExportDestination::capture(&project_path, ExportKind::FillFrame, &destination)?,
        false,
        || false,
    )?;
    let encoder = TestNativeEncoder {
        fill_vtu: Some(&|bytes, time_s, mesh_revision| {
            assert_eq!(bytes, b"intermediate frame");
            assert_eq!(time_s, 0.5);
            assert_eq!(Some(mesh_revision), plan.mesh_revision);
            Ok(b"converted frame")
        }),
        ..Default::default()
    };
    job.publish(&encoder, || false)?;
    assert_eq!(fs::read(destination)?, b"converted frame");
    assert_eq!(selected_run.extensions(), ["vtu", "pvd"]);
    check_fill_series_exports(
        root,
        &project_path,
        &project,
        &part,
        run_key,
        plan.mesh_revision.ok_or("missing mesh revision")?,
    )?;

    let cancelled = start()?;
    let awaiting = await_fill(&cancelled, |stage| stage == FillStage::Validating);
    assert_eq!(awaiting.stage, FillStage::Validating, "{}", awaiting.detail);
    assert!(cancelled.cancel());
    let cancelled = await_fill(&cancelled, FillStage::is_terminal);
    assert_eq!(cancelled.stage, FillStage::Cancelled);
    assert!(cancelled.archived && cancelled.frames.is_empty());

    let directory = completed
        .directory
        .ok_or("completed run needs a directory")?;
    fs::write(
        directory.join("run/results/frames.jsonl"),
        b"{\"file\":\"../mid.vtu\",\"time_s\":0.5}\n",
    )?;
    let history = FillHistoryRun::load(&project_path, &part)?;
    assert_eq!(history.len(), 2);
    let damaged = history
        .iter()
        .find(|entry| entry.update.stage == FillStage::Completed)
        .ok_or("damaged run disappeared")?;
    assert!(damaged.update.frames.is_empty());
    assert!(
        damaged
            .unavailable_reason
            .as_ref()
            .is_some_and(|reason| reason.contains("索引路径"))
    );
    let cancelled = history
        .iter()
        .find(|entry| entry.update.stage == FillStage::Cancelled)
        .ok_or("cancelled run disappeared")?;
    assert!(cancelled.update.frames.is_empty() && cancelled.unavailable_reason.is_none());
    assert!(
        project
            .export_choices(true)?
            .iter()
            .all(|choice| choice.kind != ExportKind::FillFrame)
    );

    fs::write(
        root.join("fill-input.json"),
        br#"{"version":1,"mesh_schema":"example.mesh.v1","case_template":{"mode":"wait-for-stop","process":{}}}"#,
    )?;
    let active = start()?;
    let running = await_fill(&active, |stage| stage == FillStage::Running);
    assert_eq!(running.stage, FillStage::Running, "{}", running.detail);
    let directory = running.directory.ok_or("missing running job directory")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !directory.join("run/results/child-started").is_file() {
        assert!(Instant::now() < deadline, "solver child did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!directory.join("check").exists());
    assert!(active.cancel());
    let stopped = await_fill(&active, FillStage::is_terminal);
    assert_eq!(stopped.stage, FillStage::Cancelled);
    assert!(stopped.archived && stopped.frames.is_empty());
    Ok(())
}

fn check_fill_series_exports(
    root: &Path,
    project_path: &Path,
    project: &ProjectService,
    part: &str,
    run: &str,
    revision: u64,
) -> Result<(), Box<dyn Error>> {
    let directory = root.join("pending export");
    fs::create_dir(&directory)?;
    let output = directory.join("history.pvd");
    let prepare = |overwrite| {
        project.prepare_export(
            ExportSelection {
                kind: ExportKind::FillFrame,
                part,
                key: run,
                frame: usize::MAX,
            },
            ExportDestination::capture(project_path, ExportKind::FillFrame, &output)?,
            overwrite,
            || false,
        )
    };
    let encode = |bytes: &[u8], time_s, mesh_revision| -> io::Result<&'static [u8]> {
        assert_eq!(mesh_revision, revision);
        assert!(
            !output.exists(),
            "index was visible during frame conversion"
        );
        Ok(match (bytes, time_s) {
            (b"initial frame", 0.0) => b"encoded initial",
            (b"intermediate frame", 0.5) => b"encoded intermediate",
            (b"synthetic frame", 1.5) => b"encoded final",
            _ => panic!("unexpected Fill source or time: {bytes:?}, {time_s}"),
        })
    };
    prepare(false)?.publish(
        &TestNativeEncoder {
            fill_vtu: Some(&encode),
            ..Default::default()
        },
        || false,
    )?;
    let valid_index = fs::read_to_string(&output)?;
    let mut indexed_files = Vec::new();
    for (line, (time, bytes)) in valid_index
        .lines()
        .filter(|line| line.contains("<DataSet "))
        .zip([
            ("0", b"encoded initial".as_slice()),
            ("0.5", b"encoded intermediate".as_slice()),
            ("1.5", b"encoded final".as_slice()),
        ])
    {
        assert!(line.contains(&format!("timestep=\"{time}\"")));
        let (_, attribute) = line.split_once("file=\"").ok_or("missing frame path")?;
        let (name, _) = attribute.split_once('"').ok_or("invalid frame path")?;
        let relative = Path::new(name);
        assert!(relative.is_relative());
        indexed_files.push((relative, bytes));
    }
    assert_eq!(valid_index.matches("<DataSet ").count(), 3);
    assert_eq!(indexed_files.len(), 3);

    let failure = TestNativeEncoder {
        fill_vtu: Some(&|_, time_s, _| {
            if time_s > 0.0 {
                return Err(io::Error::other("simulated failure after the initial VTU"));
            }
            Ok(b"replacement frame")
        }),
        ..Default::default()
    };
    let error = prepare(true)?
        .publish(&failure, || false)
        .err()
        .ok_or("failing encoder published a PVD")?;
    assert!(error.to_string().contains("simulated failure"));
    assert_eq!(fs::read_to_string(&output)?, valid_index);
    assert_eq!(fs::read_dir(&directory)?.count(), 2);

    let cancelled = Cell::new(false);
    let cancellation = TestNativeEncoder {
        fill_vtu: Some(&|_, time_s, _| {
            if time_s > 0.0 {
                cancelled.set(true);
            }
            Ok(b"replacement frame")
        }),
        ..Default::default()
    };
    assert!(
        prepare(true)?
            .publish(&cancellation, || cancelled.get())
            .is_err()
    );
    assert!(cancelled.get());
    assert_eq!(fs::read_to_string(&output)?, valid_index);
    assert_eq!(fs::read_dir(&directory)?.count(), 2);

    let moved = root.join("moved export");
    fs::rename(directory, &moved)?;
    assert_eq!(fs::read_to_string(moved.join("history.pvd"))?, valid_index);
    for (file, bytes) in indexed_files {
        assert_eq!(fs::read(moved.join(file))?, bytes);
    }
    Ok(())
}

fn check_mesh_exports(
    root: &Path,
    project_path: &Path,
    project: &ProjectService,
    part: &str,
    asset: &str,
) -> Result<(), Box<dyn Error>> {
    let export = |kind, key, name| -> Result<String, Box<dyn Error>> {
        let output = root.join(name);
        let job = project.prepare_export(
            ExportSelection {
                kind,
                part,
                key,
                frame: 0,
            },
            ExportDestination::capture(project_path, kind, &output)?,
            false,
            || false,
        )?;
        job.publish(&TestNativeEncoder::default(), || false)?;
        Ok(fs::read_to_string(output)?)
    };
    let grid = export(ExportKind::Grid, "", "grid.vtu")?;
    assert!(grid.contains(r#"NumberOfPoints="4" NumberOfCells="1""#));
    assert!(!grid.contains("Temperature"));
    let result = export(ExportKind::ImportedResult, "", "result.vtu")?;
    let point_data = result
        .split_once("<PointData>")
        .ok_or("missing PointData")?
        .1;
    assert!(point_data.starts_with("\n<DataArray type=\"Float64\" Name=\"Temperature &amp; melt\" format=\"ascii\">\n300\nNaN\n320\n335\n"));
    assert!(result.contains("Name=\"TimeValue\" format=\"ascii\" NumberOfTuples=\"1\">\n0.25\n"));

    let volume = export(ExportKind::Volume, asset, "volume.vtu")?;
    assert!(volume.contains(r#"NumberOfPoints="4" NumberOfCells="5""#));
    assert!(volume.contains("Name=\"types\" format=\"ascii\">\n10\n5\n5\n5\n5\n"));
    assert!(volume.contains("Name=\"panta_source_sha256\""));
    Ok(())
}
