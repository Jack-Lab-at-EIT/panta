//! 常规构建与 native 测试编排；CMake 仍拥有 native 构建图。

use std::error::Error;
use std::path::Path;
use std::process::Command;

use crate::command::{cargo, cargo_command, run, run_scanner};
use crate::paths::{native_build_dir, target_root};

pub(super) fn test_all() -> Result<(), Box<dyn Error>> {
    cargo(
        "test",
        [
            "--locked",
            "--workspace",
            "--exclude",
            "panta-tests",
            "--target-dir",
        ],
    )?;
    build_launcher()?;
    run_qmllint_and_ctest()
}

pub(super) fn build_launcher() -> Result<(), Box<dyn Error>> {
    cargo("build", ["--locked", "-p", "panta-launcher"])
}

pub(super) fn verify_packaged_mesh_worker(
    mut arguments: impl Iterator<Item = std::ffi::OsString>,
) -> Result<(), Box<dyn Error>> {
    let Some(package_directory) = arguments.next().filter(|_| arguments.next().is_none()) else {
        return Err("用法：panta-xtask package-mesh-worker <安装目录>".into());
    };
    let package_directory = std::path::absolute(package_directory)?;
    let (_, mut command) = cargo_command(
        "test",
        [
            "--locked",
            "-p",
            "panta-core",
            "--lib",
            "project::mesh_worker::tests::packaged::installed_worker_handles_frozen_geometry",
            "--",
            "--exact",
            "--ignored",
            "--color",
            "never",
        ],
    )?;
    command.env("PANTA_PACKAGE_MESH_TEST_DIR", package_directory);
    let output = command.output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || !stdout.contains("test result: ok. 1 passed;") {
        return Err(format!(
            "安装包网格子进程检查失败（{}）\n{stdout}{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    print!("{stdout}");
    Ok(())
}

fn run_qmllint_and_ctest() -> Result<(), Box<dyn Error>> {
    run_qmllint()?;
    run_ctest(None)
}

/// 在指定 CMake 树执行完整 CTest；环境由调用方准备（常规树、覆盖率或
/// sanitizer 各有差异），参数与 `cargo coverage native` 保持一致。
pub(super) fn run_ctest_in(
    native_dir: &Path,
    envs: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    description: &str,
    configuration: Option<&str>,
    regex: Option<&str>,
    exclude: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let cmake = panta_build::resolve_cmake(target_root())?;
    let ctest = cmake.with_file_name(yuki_platform::host::executable_name("ctest"));
    if !ctest.is_file() {
        return Err(format!("ctest 不存在：{}", ctest.display()).into());
    }
    let mut test = Command::new(ctest);
    test.envs(envs);
    test.current_dir(native_dir)
        .args(["--output-on-failure", "--no-tests=error"]);
    if let Some(configuration) = configuration {
        test.args(["-C", configuration]);
    }
    if let Some(regex) = regex {
        test.args(["-R", regex]);
    }
    if let Some(exclude) = exclude {
        test.args(["-E", exclude]);
    }
    run(description, test)
}

pub(super) fn prepare_native_quality() -> Result<(), Box<dyn Error>> {
    let (description, mut command) = cargo_command("check", ["--locked", "-p", "panta-launcher"])?;
    command.env("PANTA_NATIVE_QUALITY", "1");
    run(&description, command)
}

pub(super) fn native_quality_dir() -> std::path::PathBuf {
    native_build_dir().with_file_name(if env!("PANTA_TEST_BUILD_TYPE") == "Release" {
        "release-quality"
    } else {
        "debug-quality"
    })
}

pub(super) fn cmake_build_command() -> Result<Command, Box<dyn Error>> {
    cmake_build_command_in(native_build_dir())
}

fn cmake_build_command_in(native_dir: &Path) -> Result<Command, Box<dyn Error>> {
    let mut command = Command::new(panta_build::resolve_cmake(target_root())?);
    command
        .envs(panta_build::native_test_env(
            target_root(),
            env!("PANTA_TEST_HOST"),
            native_dir,
        )?)
        .current_dir(native_dir)
        .args(["--build"])
        .arg(native_dir)
        .args(["--config", env!("PANTA_TEST_BUILD_TYPE")]);
    Ok(command)
}

pub(super) fn run_qmllint() -> Result<(), Box<dyn Error>> {
    qmllint_in(native_build_dir())
}

pub(super) fn qmllint_in(native_dir: &Path) -> Result<(), Box<dyn Error>> {
    let mut command = cmake_build_command_in(native_dir)?;
    command.args(["--target", "all_qmllint"]);
    // 通过时静默：Qt 生成的 no-op qmllint 目标会回显 "Nothing to do"，
    // 失败时原样转发全部输出（含 qmllint 诊断）。
    run_scanner("qmllint", command)
}

fn run_ctest(regex: Option<&str>) -> Result<(), Box<dyn Error>> {
    let native_dir = native_build_dir();
    let envs = panta_build::native_test_env(target_root(), env!("PANTA_TEST_HOST"), native_dir)?;
    run_ctest_in(
        native_dir,
        envs,
        "ctest",
        Some(env!("PANTA_TEST_BUILD_TYPE")),
        regex,
        None,
    )
}
