//! Raw child-process bootstrap for solver_cli integration tests.

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [check, case, input, output, directory]
            if check == "--check-input" && case == "--case" && output == "--output" =>
        {
            run(Path::new(input), Path::new(directory), true)
        }
        [case, input, output, directory] if case == "--case" && output == "--output" => {
            run(Path::new(input), Path::new(directory), false)
        }
        _ => Err("invalid synthetic solver arguments".into()),
    }
}

fn run(input: &Path, output: &Path, check: bool) -> Result<ExitCode, Box<dyn Error>> {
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
