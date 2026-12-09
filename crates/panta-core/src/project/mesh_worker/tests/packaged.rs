//! 以已安装程序验证网格子进程协议和 OCCT/Netgen 的运行时装载。

use super::*;
use std::error::Error;
use yuki_platform::host::{HOST_OS, HostOs, executable_name};

const WORKER_FIXTURE: &[u8] =
    include_bytes!("../../../../../../tests/fixtures/geometry/box_mm_worker.brep");
const PACKAGE_TEST_TIMEOUT: Duration = Duration::from_secs(60);

#[test]
#[ignore = "requires a Panta installation; run panta-tests package-mesh-worker"]
fn installed_worker_handles_frozen_geometry() -> Result<(), Box<dyn Error>> {
    let package = PathBuf::from(
        std::env::var_os("PANTA_PACKAGE_MESH_TEST_DIR").ok_or("missing Panta installation path")?,
    );
    let executable = if HOST_OS == HostOs::Macos {
        package.join("panta.app/Contents/MacOS/panta")
    } else {
        package.join("bin").join(executable_name("panta"))
    };
    let cancelled = AtomicBool::new(false);
    let mut success = Stage::create()?;
    write_new(&success.path.join(BREP_FILE), WORKER_FIXTURE)?;
    let mut command = installed_command(&executable, &success.path);
    let mesh = compute(
        &mut success,
        SourceKind::Brep,
        8.0,
        &mut command,
        &cancelled,
        PACKAGE_TEST_TIMEOUT,
    )
    .map_err(|failure| failure.error)?;
    let validation = panta_mesh::validate_tet_mesh(&mesh);
    assert!(validation.issues.is_empty(), "{:?}", validation.issues);
    assert_eq!(mesh.region_count, 1);
    assert_eq!(mesh.boundary_group_count, 6);
    assert!((validation.volume_mm3 - 6_000.0).abs() < 1e-6);

    let mut invalid = Stage::create()?;
    write_new(&invalid.path.join(BREP_FILE), b"invalid BREP")?;
    let mut command = installed_command(&executable, &invalid.path);
    let Err(failure) = compute(
        &mut invalid,
        SourceKind::Brep,
        8.0,
        &mut command,
        &cancelled,
        PACKAGE_TEST_TIMEOUT,
    ) else {
        return Err("installed mesh worker accepted invalid B-rep geometry".into());
    };
    assert!(
        failure.error.detail().contains("BREP restore:")
            && invalid.path.join(RECEIPT_FILE).is_file(),
        "{:?}",
        failure.error
    );
    assert!(!invalid.path.join(MESH_FILE).exists());

    let mut malformed = Stage::create()?;
    write_new(&malformed.path.join(REQUEST_FILE), b"{}")?;
    let stderr_path = malformed.path.join(STDERR_FILE);
    let mut command = installed_command(&executable, &malformed.path);
    command
        .current_dir(&malformed.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&stderr_path)?);
    let child = spawn_background(&mut command)?;
    let status = wait_for_worker(child, &mut malformed, &cancelled, PACKAGE_TEST_TIMEOUT)
        .map_err(|failure| failure.error)?;
    assert_eq!(status.code(), Some(2));
    assert!(last_diagnostic(&stderr_path).contains("mesh worker"));

    for stage in [&success, &invalid, &malformed] {
        for entry in stage.path.read_dir()? {
            assert!(
                !entry?
                    .file_name()
                    .to_string_lossy()
                    .starts_with("panta-native-crash-"),
                "worker retained a desktop crash log in {}",
                stage.path.display()
            );
        }
    }
    Ok(())
}

fn installed_command(executable: &Path, directory: &Path) -> Command {
    let mut command = Command::new(executable);
    command.arg(WORKER_ARGUMENT);
    // Cargo 给测试进程添加本机库路径。安装包须从自身布局和系统默认路径加载。
    for variable in [
        "PATH",
        "LD_LIBRARY_PATH",
        "LD_PRELOAD",
        "DYLD_LIBRARY_PATH",
        "DYLD_FALLBACK_LIBRARY_PATH",
        "DYLD_FRAMEWORK_PATH",
        "DYLD_FALLBACK_FRAMEWORK_PATH",
        "DYLD_INSERT_LIBRARIES",
    ] {
        command.env_remove(variable);
    }
    for variable in ["TMPDIR", "TMP", "TEMP"] {
        command.env(variable, directory);
    }
    command
}
