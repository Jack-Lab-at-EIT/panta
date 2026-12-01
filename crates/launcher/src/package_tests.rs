//! 使用合成运行包和实际 CMake 安装脚本检查打包策略。

use crate::temp_directory::Fixture;
use crate::{SOLVER_BUNDLE_ENV, install_package_from};
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

const FIXTURE_ENV: &str = "PANTA_LAUNCHER_TEST_PACKAGE_ROOT";
const INSTALL_SCRIPT: &[u8] = include_bytes!("../../../native/cmake/install-local-solver.cmake");
const SOLVER_FILE: &str = if cfg!(windows) {
    "solver.exe"
} else {
    "solver"
};
const SOLVER_INSTALL_DIR: &str = if cfg!(target_os = "macos") {
    "panta.app/Contents/Resources/solver/solid-3d"
} else {
    "bin/solver/solid-3d"
};

#[test]
fn local_solver_opt_in_and_retry_use_the_real_install_script() -> Result<(), Box<dyn Error>> {
    // 子测试进程携带独立的继承环境，避免并行测试修改父进程环境。
    if let Some(root) = env::var_os(FIXTURE_ENV) {
        return check_installations(Path::new(&root));
    }

    let fixture = Fixture::new()?;
    let root = &fixture.root;
    fs::write(root.join("cmake_install.cmake"), INSTALL_SCRIPT)?;
    let bundle = root.join("solver bundle");
    fs::create_dir_all(bundle.join("licenses"))?;
    fs::write(bundle.join(SOLVER_FILE), b"synthetic solver")?;
    fs::write(
        bundle.join("solver.json"),
        format!(r#"{{"version":1,"executable":"{SOLVER_FILE}","summary_schema":"fixture.v1"}}"#),
    )?;
    fs::write(bundle.join("licenses/fixture.txt"), b"synthetic license")?;
    fs::write(bundle.join("extra-file"), b"unlisted file")?;

    let child = Command::new(env::current_exe()?)
        .args([
            "--exact",
            "package_tests::local_solver_opt_in_and_retry_use_the_real_install_script",
            "--nocapture",
        ])
        .env(FIXTURE_ENV, root)
        .env(SOLVER_BUNDLE_ENV, &bundle)
        .env_remove("DESTDIR")
        .output()?;
    assert!(
        child.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr),
    );
    Ok(())
}

fn check_installations(root: &Path) -> Result<(), Box<dyn Error>> {
    let cmake = Path::new(option_env!("PANTA_CMAKE_EXECUTABLE").ok_or("missing CMake path")?);
    let bundle = root.join("solver bundle");
    assert_eq!(
        env::var_os(SOLVER_BUNDLE_ENV).as_deref(),
        Some(bundle.as_os_str())
    );
    let public = root.join("public");
    assert_eq!(
        install_package_from(&[], cmake, root, "Release", Some(&public))?,
        ExitCode::SUCCESS,
    );
    assert!(!public.join(SOLVER_INSTALL_DIR).exists());

    let private = root.join("internal output");
    let arguments = [
        private.clone().into_os_string(),
        OsString::from("--solid-3d-solver"),
        bundle.clone().into_os_string(),
    ];
    let destination = private.join(SOLVER_INSTALL_DIR);
    let template = bundle.join("fill-input.json");
    fs::create_dir(&template)?;
    assert_ne!(
        install_package_from(&arguments, cmake, root, "Release", None)?,
        ExitCode::SUCCESS,
    );
    assert!(!destination.exists());

    fs::remove_dir(&template)?;
    fs::write(
        &template,
        br#"{"version":1,"mesh_schema":"fixture.v1","case_template":{}}"#,
    )?;
    assert_eq!(
        install_package_from(&arguments, cmake, root, "Release", None)?,
        ExitCode::SUCCESS,
    );
    assert_eq!(
        fs::read(destination.join(SOLVER_FILE))?,
        b"synthetic solver"
    );
    assert_eq!(
        fs::read(destination.join("solver.json"))?,
        fs::read(bundle.join("solver.json"))?
    );
    assert_eq!(
        fs::read(destination.join("fill-input.json"))?,
        fs::read(&template)?
    );
    assert!(destination.join("licenses/fixture.txt").is_file());
    assert!(!destination.join("extra-file").exists());
    Ok(())
}
