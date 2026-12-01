//! 合成求解进程的 CLI 测试。将当前测试程序复制为子进程，无需 shell 或外部制品。

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, ExitCode, Output};
use std::time::{Duration, Instant};

use panta_core::solver::SolverAdapter;

#[path = "../support/rust/temp_directory.rs"]
mod temp_directory;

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
            check_cli()?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn mock_solver(input: &Path, output: &Path, check: bool) -> Result<ExitCode, Box<dyn Error>> {
    let mode = fs::read_to_string(input)?;
    fs::create_dir(output)?;
    println!("synthetic stdout");
    if mode == "blocking" {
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
    Ok(ExitCode::from(code))
}

fn check_cli() -> Result<(), Box<dyn Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let root = fixture.root.join("算例与作业 space");
    fs::create_dir(&root)?;
    let program = if cfg!(windows) {
        "solver.exe"
    } else {
        "solver"
    };
    fs::copy(std::env::current_exe()?, root.join(program))?;
    fs::write(
        root.join("solver.json"),
        format!(r#"{{"version":1,"executable":"{program}","summary_schema":"example.result.v1"}}"#),
    )?;

    let run = |operation: &str, directory: &str| -> io::Result<Output> {
        Command::new(env!("CARGO_BIN_EXE_panta-cli"))
            .current_dir(&root)
            .args(["solver", operation, "solver.json", "输入.txt", directory])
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
    let adapter = SolverAdapter::load(&root.join("solver.json"))?;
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

    fs::write(
        root.join("solver.json"),
        r#"{"version":1,"executable":"../solver","summary_schema":"example.result.v1"}"#,
    )?;
    let rejected = run("check", "bad-profile")?;
    assert_eq!(rejected.status.code(), Some(2));
    assert!(!root.join("bad-profile").exists());
    Ok(())
}
