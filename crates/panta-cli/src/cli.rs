//! `panta-cli` 进程入口、命令分发与终端输出。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use panta_core::project::{ProjectService, ProjectSnapshot};
use panta_core::solver::{
    FillInputProfile, FillMeshPlan, SolverAdapter, SolverResult, SolverStatus,
};

mod project;
mod stl;

const EXIT_COMMAND_FAILED: u8 = 2;
const EXIT_SOLVER_INCOMPLETE: u8 = 3;
const USAGE: &str = concat!(
    "用法：panta-cli ",
    "project inspect <工程文件.panta> | ",
    "project create <父目录> <工程名> | ",
    "stl inspect <文件.stl> | ",
    "stl import <工程文件.panta> <文件.stl> ",
    "[--units <unit>] | ",
    "solver <check|run> <求解器描述.json> <输入文件> <新作业目录> | ",
    "solver bind-mesh <工程文件.panta> <导入ID> <体网格资产ID> | ",
    "solver prepare <工程文件.panta> <网格资产ID> <入口组编号> <输入配置.json> <新输入目录>"
);

enum CommandOutput {
    ProjectInspect {
        snapshot: ProjectSnapshot,
        imports: Vec<panta_core::project::ImportRecord>,
    },
    ProjectCreate(ProjectSnapshot),
    StlInspect(panta_core::project::StlImportPreview),
    StlImport(Box<panta_core::project::ImportRecord>),
    Solver(SolverResult),
    WrittenPath(PathBuf),
}

pub fn run_process() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&arguments) {
        Ok(CommandOutput::ProjectInspect { snapshot, imports }) => {
            println!("Project: {}", snapshot.name);
            println!("Path: {}", snapshot.path.display());
            println!("Revision: {}", snapshot.revision);
            println!("Imported assets: {}", imports.len());
            for record in imports {
                println!(
                    "Asset: {} | Import ID: {} | Mesh asset ID: {}",
                    record.display_name, record.id, record.mesh_asset_id
                );
                println!(
                    "Source: {} | Format: {} | Size: {} bytes | SHA-256: {}",
                    record.source_name,
                    record.format,
                    record.source_size_bytes,
                    record.source_digest.as_deref().unwrap_or("unavailable")
                );
            }
            ExitCode::SUCCESS
        }
        Ok(CommandOutput::ProjectCreate(project)) => {
            println!("Project: {}", project.name);
            println!("Path: {}", project.path.display());
            println!("Revision: {}", project.revision);
            ExitCode::SUCCESS
        }
        Ok(CommandOutput::StlInspect(preview)) => {
            println!("STL: {}", preview.source_name);
            println!("Triangles: {}", preview.triangle_count);
            println!(
                "Dimensions: {} × {} × {}",
                preview.dimensions[0], preview.dimensions[1], preview.dimensions[2]
            );
            println!(
                "Note: STL does not encode units; dimensions use source coordinates. Parsing does not assess mesh quality."
            );
            ExitCode::SUCCESS
        }
        Ok(CommandOutput::StlImport(record)) => {
            println!("Imported: {}", record.display_name);
            println!("Import ID: {}", record.id);
            println!("Mesh asset ID: {}", record.mesh_asset_id);
            println!(
                "Source: {} ({} bytes, {})",
                record.source_name,
                record.source_size_bytes,
                record
                    .source_digest
                    .as_deref()
                    .unwrap_or("SHA-256 unavailable")
            );
            ExitCode::SUCCESS
        }
        Ok(CommandOutput::Solver(result)) => {
            let status = match result.status {
                SolverStatus::InputChecked => "input_checked",
                SolverStatus::Completed => "completed",
                SolverStatus::CompletedWithWarnings => "completed_with_warnings",
                SolverStatus::Incomplete => "incomplete",
                SolverStatus::Cancelled => "cancelled",
            };
            println!("Status: {status}");
            println!("Job directory: {}", result.job_directory.display());
            if let Some(time) = result.final_time_s {
                println!("Simulation time (s): {time}");
            }
            if let Some(fill) = result.fill_fraction {
                println!("Fill fraction: {fill}");
            }
            if let Some(frame) = result.final_frame {
                println!("Final frame: {}", frame.display());
            }
            if result.status == SolverStatus::Incomplete {
                ExitCode::from(EXIT_SOLVER_INCOMPLETE)
            } else {
                ExitCode::SUCCESS
            }
        }
        Ok(CommandOutput::WrittenPath(path)) => {
            println!("{}", path.display());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("panta-cli: {message}");
            ExitCode::from(EXIT_COMMAND_FAILED)
        }
    }
}

fn run(arguments: &[OsString]) -> Result<CommandOutput, String> {
    let current_directory =
        std::env::current_dir().map_err(|error| format!("无法读取当前目录：{error}"))?;
    let mut service = ProjectService::new();
    match arguments {
        [command, operation, path] if command == "project" && operation == "inspect" => {
            let path = resolve_project_path(PathBuf::from(path), &current_directory);
            project::inspect(&mut service, path)
                .map(|(snapshot, imports)| CommandOutput::ProjectInspect { snapshot, imports })
        }
        [command, operation, location, name] if command == "project" && operation == "create" => {
            let location = resolve_project_path(PathBuf::from(location), &current_directory);
            let name = name
                .to_str()
                .ok_or_else(|| "工程名必须是有效 UTF-8".to_owned())?;
            project::create(&mut service, location, name).map(CommandOutput::ProjectCreate)
        }
        [command, operation, path] if command == "stl" && operation == "inspect" => {
            let path = resolve_project_path(PathBuf::from(path), &current_directory);
            stl::inspect(&mut service, path).map(CommandOutput::StlInspect)
        }
        [command, operation, project_path, source_path, options @ ..]
            if command == "stl" && operation == "import" =>
        {
            let options = stl::parse_import_options(options)?;
            let project_path =
                resolve_project_path(PathBuf::from(project_path), &current_directory);
            let source_path = resolve_project_path(PathBuf::from(source_path), &current_directory);
            stl::import(&mut service, project_path, source_path, options)
                .map(Box::new)
                .map(CommandOutput::StlImport)
        }
        [command, operation, project, part, asset]
            if command == "solver" && operation == "bind-mesh" =>
        {
            let part = part
                .to_str()
                .ok_or_else(|| "导入 ID 必须是有效 UTF-8".to_owned())?;
            let asset = asset
                .to_str()
                .ok_or_else(|| "网格资产 ID 必须是有效 UTF-8".to_owned())?;
            service
                .open_published(&resolve_project_path(
                    PathBuf::from(project),
                    &current_directory,
                ))
                .map_err(|error| error.to_string())?;
            FillMeshPlan::bind(&service, part, asset)
                .map(CommandOutput::WrittenPath)
                .map_err(|error| error.to_string())
        }
        [command, operation, profile, input, job]
            if command == "solver" && (operation == "check" || operation == "run") =>
        {
            let adapter =
                SolverAdapter::load(Path::new(profile)).map_err(|error| error.to_string())?;
            let input = Path::new(input);
            let job = Path::new(job);
            let result = match operation.to_str() {
                Some("check") => adapter.check_input(input, job),
                Some("run") => adapter.run(input, job),
                _ => return Err(USAGE.to_owned()),
            };
            result
                .map(CommandOutput::Solver)
                .map_err(|error| error.to_string())
        }
        [
            command,
            operation,
            project,
            asset,
            group,
            profile,
            directory,
        ] if command == "solver" && operation == "prepare" => {
            let asset = asset
                .to_str()
                .ok_or_else(|| "网格资产 ID 必须是有效 UTF-8".to_owned())?;
            let group = group
                .to_str()
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(|| "入口组必须是从 0 开始的编号".to_owned())?;
            service
                .open_published(&resolve_project_path(
                    PathBuf::from(project),
                    &current_directory,
                ))
                .map_err(|error| error.to_string())?;
            let (_, mesh) = service
                .read_generated_step_mesh(asset)
                .map_err(|error| error.to_string())?;
            FillInputProfile::load(Path::new(profile))
                .and_then(|profile| profile.prepare(&mesh, group, Path::new(directory)))
                .map(CommandOutput::WrittenPath)
                .map_err(|error| error.to_string())
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn resolve_project_path(path: PathBuf, current_directory: &Path) -> PathBuf {
    if path.is_absolute() {
        return path;
    }
    current_directory.join(path)
}

#[cfg(test)]
#[path = "../../../tests/support/rust/temp_directory.rs"]
mod temp_directory;

#[cfg(test)]
mod tests {
    use super::temp_directory;
    use super::{CommandOutput, resolve_project_path, run};
    use panta_core::project::ProjectService;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    #[test]
    fn inspect_uses_the_shared_project_open_command() -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let mut creator = ProjectService::new();
        let created = creator.create(&fixture.root, "CLI inspection")?;
        let arguments = [
            OsString::from("project"),
            OsString::from("inspect"),
            created.path.as_os_str().to_owned(),
        ];

        let CommandOutput::ProjectInspect { snapshot, imports } = run(&arguments)? else {
            return Err("project inspect returned an unexpected output".into());
        };

        assert_eq!(snapshot.path, created.path);
        assert_eq!(snapshot.name, "CLI inspection");
        assert_eq!(snapshot.revision, created.revision);
        assert!(!snapshot.dirty);
        assert!(imports.is_empty());
        Ok(())
    }

    #[test]
    fn inspect_reports_invalid_project_files_with_core_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let invalid = fixture.root.join("broken.panta");
        std::fs::write(&invalid, b"not a Panta project")?;
        let arguments = [
            OsString::from("project"),
            OsString::from("inspect"),
            invalid.into_os_string(),
        ];

        let error = run(&arguments)
            .err()
            .ok_or("invalid project was accepted")?;

        assert!(error.contains("project.manifest_invalid"));
        Ok(())
    }

    #[test]
    fn inspect_leaves_an_import_receipt_for_explicit_open() -> Result<(), Box<dyn std::error::Error>>
    {
        let fixture = temp_directory::Fixture::new()?;
        let mut service = ProjectService::new();
        let project = service.create(&fixture.root, "CLI recovery")?;
        let receipt = project.path.with_extension("panta.import-recovery.json");
        std::fs::write(&receipt, b"invalid receipt")?;
        let arguments = [
            OsString::from("project"),
            OsString::from("inspect"),
            project.path.as_os_str().to_owned(),
        ];
        let inspected = run(&arguments)
            .err()
            .ok_or("inspect accepted the receipt")?;
        let explicit = service
            .open(&project.path)
            .err()
            .ok_or("invalid receipt was accepted")?;
        assert!(inspected.contains("project.import_recovery_required"));
        assert_ne!(inspected, explicit.to_string());
        assert_eq!(std::fs::read(receipt)?, b"invalid receipt");
        Ok(())
    }

    #[test]
    fn relative_path_is_resolved_against_the_cli_working_directory() {
        let current = Path::new("/workspace");
        let path = resolve_project_path(PathBuf::from("projects/demo.panta"), current);
        assert_eq!(path, current.join("projects/demo.panta"));
    }

    #[test]
    fn absolute_paths_are_preserved() -> Result<(), Box<dyn std::error::Error>> {
        let current = std::env::current_dir()?;
        let path = current.join("data/projects/demo");
        assert_eq!(resolve_project_path(path.clone(), &current), path);
        Ok(())
    }
}
