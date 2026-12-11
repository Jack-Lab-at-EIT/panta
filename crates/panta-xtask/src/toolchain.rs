//! 实际编译器、SDK、缓存及编译数据库核验。

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::{native_build_dir, repository_root, target_root};
use yuki_platform::host::{HOST_ARCH, HOST_OS, HOST_OS_NAME, HostOs};

#[path = "../../../tests/support/rust/temp_directory.rs"]
mod temp_directory;

pub(super) fn run(arguments: Vec<String>) -> Result<(), Box<dyn Error>> {
    match arguments.split_first() {
        Some((command, args)) if command == "hyperfine" => run_hyperfine(args),
        Some((command, [])) if command == "windows-check" => verify_windows_cargo(),
        Some((command, [])) if command == "--coverage" => {
            verify_toolchain_in(&target_root().join("native/debug-coverage"))
        }
        Some((command, _)) => Err(format!("未知 toolchain 命令：{command}").into()),
        None => verify_toolchain(),
    }
}

fn windows_clang_cl() -> Result<PathBuf, Box<dyn Error>> {
    if env!("PANTA_TEST_HOST") != "x86_64-pc-windows-msvc" {
        return Err("Windows 编译环境需要 x86_64-pc-windows-msvc Rust 工具链".into());
    }
    let llvm = panta_build::resolve_llvm_compilers(target_root())?;
    let compiler = llvm.clang_cl.ok_or("LLVM 缺少 clang-cl")?;
    Ok(std::path::absolute(compiler)?)
}

fn cargo_with_compilers(clang_cl: Option<&Path>) -> Command {
    let mut command = Command::new(env!("CARGO"));
    if let Some(compiler) = clang_cl {
        // cc-rs 优先读取 target 专用变量，路径作为单个环境变量值传入。
        command
            .env("CC_x86_64-pc-windows-msvc", compiler)
            .env("CXX_x86_64-pc-windows-msvc", compiler);
    }
    command
}

pub(super) fn run_cargo(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), Box<dyn Error>> {
    let compiler = (HOST_OS == HostOs::Windows)
        .then(windows_clang_cl)
        .transpose()?;
    let mut command = cargo_with_compilers(compiler.as_deref());
    command.args(arguments);
    let status = yuki_platform::process::exec_or_wait(&mut command)
        .map_err(|error| format!("Cargo 启动失败：{error}"))?;
    std::process::exit(status.code().unwrap_or(1))
}

fn verify_windows_cargo() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let compiler = windows_clang_cl()?;
    // 每次验证都需要真实源码编译，Cargo 缓存命中时不会打印编译命令。
    let build = temp_directory::Fixture::new()?;
    let output = cargo_with_compilers(Some(&compiler))
        .args([
            "check",
            "--locked",
            "--color",
            "never",
            "-p",
            "panta-ffi",
            "-vv",
            "--target-dir",
        ])
        .arg(&build.root)
        .current_dir(root)
        .env(
            "PANTA_TOOLCHAIN_ROOT",
            std::path::absolute(panta_build::toolchain_root(target_root()))?,
        )
        .env("CC_ENABLE_DEBUG_OUTPUT", "1")
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let log = target_root().join("windows-cargo-compilers.log");
    fs::write(&log, format!("{stdout}\n{stderr}"))?;
    if !output.status.success() {
        let recent: Vec<_> = stderr.lines().rev().take(100).collect();
        for line in recent.into_iter().rev() {
            eprintln!("{line}");
        }
        return Err(format!(
            "Cargo 依赖编译失败（{}），见 {}",
            output.status,
            log.display()
        )
        .into());
    }
    for package in ["link-cplusplus", "zstd-sys"] {
        let count = check_windows_compile_commands(
            stdout.lines().chain(stderr.lines()),
            package,
            &compiler,
        )
        .map_err(|error| format!("{error}，见 {}", log.display()))?;
        println!("{package} 的 {count} 条编译命令使用 {}", compiler.display());
    }
    Ok(())
}

fn check_windows_compile_commands<'a>(
    lines: impl Iterator<Item = &'a str>,
    package: &str,
    compiler: &Path,
) -> Result<usize, String> {
    let prefix = format!("[{package} ");
    let compiler_arg = format!("{compiler:?}");
    let mut count = 0;
    for line in lines.filter(|line| line.starts_with(&prefix)) {
        let Some((_, command)) = line.split_once("] running: ") else {
            continue;
        };
        let Some((_, arguments)) = command.split_once(" \"-c\" ") else {
            continue;
        };
        // cc-rs 在 clang-cl 源码路径前插入 --，避免把绝对路径当成参数。
        let source = arguments
            .strip_prefix("\"--\" ")
            .unwrap_or(arguments)
            .strip_prefix('"')
            .and_then(|source| source.split_once('"'))
            .map_or(String::new(), |(source, _)| source.replace("\\\\", "/"));
        let is_source = match package {
            "link-cplusplus" => source.rsplit('/').next() == Some("dummy.cc"),
            "zstd-sys" => source.contains("zstd/lib/") && source.ends_with(".c"),
            _ => false,
        };
        if is_source {
            if !command.contains(&compiler_arg) {
                return Err(format!("{package} 的源码编译命令未使用托管 clang-cl"));
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err(format!("缺少 {package} 的源码编译命令"));
    }
    Ok(count)
}

fn run_hyperfine(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let binary = panta_build::resolve_hyperfine(target_root())?;
    let status = Command::new(&binary).args(arguments).status()?;
    if !status.success() {
        return Err(format!("hyperfine 退出失败：{status}").into());
    }
    Ok(())
}

pub(super) fn verify_toolchain() -> Result<(), Box<dyn Error>> {
    verify_toolchain_in(native_build_dir())
}

fn verify_toolchain_in(native_dir: &Path) -> Result<(), Box<dyn Error>> {
    let target_root = target_root();
    let cmake = panta_build::resolve_cmake(target_root)?;
    let llvm = panta_build::resolve_llvm_compilers(target_root)?;
    let clang_format = &llvm.clang_format;
    let llvm_root = &llvm.root;
    let llvm_version = panta_build::LLVM_VERSION;
    let toolchain_root = panta_build::toolchain_root(target_root);
    let managed_root = toolchain_root.join("tools");
    let managed_cmake = managed_root.join("cmake");
    let managed_llvm = managed_root.join("llvm");
    let explicit_llvm = std::env::var_os("PANTA_LLVM_ROOT").is_some_and(|value| !value.is_empty());
    let ninja = panta_build::resolve_ninja(target_root, &cmake)?;
    let qt_root = panta_build::qt_root(target_root)?;
    let qt_bin = qt_root.join("bin");
    let googletest_triple = match (HOST_OS, HOST_ARCH) {
        (HostOs::Macos, "aarch64") => "macos-arm64",
        (HostOs::Linux, "x86_64") => "linux-x86_64",
        (HostOs::Windows, "x86_64") => "windows-x86_64",
        _ => {
            return Err(format!("不支持的 GoogleTest SDK 平台：{HOST_OS_NAME}/{HOST_ARCH}").into());
        }
    };
    let googletest = toolchain_root
        .join("deps/sdk/googletest/1.18.0")
        .join(googletest_triple)
        .join("lib/cmake/GTest/GTestConfig.cmake");
    let compile_database = native_dir.join("compile_commands.json");

    require_file("托管 CMake", &cmake)?;
    require_file("托管 Ninja", &ninja)?;
    require_file("LLVM clang-format", clang_format)?;
    require_file("LLVM clang", &llvm.clang)?;
    require_file("LLVM clang++", &llvm.clangxx)?;
    let version_binary = if HOST_OS == HostOs::Windows {
        llvm.clang_cl.as_deref().ok_or("LLVM 缺少 clang-cl")?
    } else {
        llvm.clangxx.as_path()
    };
    if HOST_OS == HostOs::Windows {
        require_file("LLVM clang-cl", version_binary)?;
    }
    require_tool_version(version_binary, llvm_version)?;
    require_file(
        "Qt qmlformat",
        &qt_bin.join(yuki_platform::host::executable_name("qmlformat")),
    )?;
    require_file(
        "Qt qmllint",
        &qt_bin.join(yuki_platform::host::executable_name("qmllint")),
    )?;
    require_file("GoogleTest SDK", &googletest)?;
    require_file("native compile_commands.json", &compile_database)?;
    if !cmake.starts_with(&managed_cmake) {
        return Err(format!(
            "CMake 未使用 Cargo 托管资产：{}（期望位于 {}）",
            cmake.display(),
            managed_cmake.display()
        )
        .into());
    }
    if !explicit_llvm
        && (!llvm_root.starts_with(&managed_llvm) || !clang_format.starts_with(&managed_llvm))
    {
        return Err(format!(
            "LLVM 工具未使用 Cargo 托管资产：root={} clang-format={}（期望位于 {}）",
            llvm_root.display(),
            clang_format.display(),
            managed_llvm.display()
        )
        .into());
    }
    for tool in ["clang-tidy", "llvm-cov", "llvm-profdata"] {
        let path = llvm
            .tool(tool)
            .ok_or_else(|| format!("LLVM 安装缺少 {tool}：{}", llvm.root.display()))?;
        require_file(tool, &path)?;
        require_tool_version(&path, llvm_version)?;
    }
    let cache = fs::read_to_string(native_dir.join("CMakeCache.txt"))?;
    let expected_qt_root = qt_root.canonicalize()?;
    let expected_qt_cmake_root = qt_root.join("lib/cmake").canonicalize()?;
    let expected_qt_dir = qt_root.join("lib/cmake/Qt6").canonicalize()?;
    let actual_qt_root =
        cache_value(&cache, "PANTA_QT_ROOT").ok_or("CMakeCache 缺少 PANTA_QT_ROOT")?;
    let requested_qt_root = std::env::var("PANTA_QT_ROOT").unwrap_or_default();
    if requested_qt_root.is_empty() {
        if !actual_qt_root.is_empty() {
            return Err(format!("CMakeCache PANTA_QT_ROOT 残留外部路径：{actual_qt_root}").into());
        }
    } else if Path::new(actual_qt_root).canonicalize()? != expected_qt_root {
        return Err(format!(
            "CMakeCache PANTA_QT_ROOT 实际为 {actual_qt_root}，期望 {}",
            qt_root.display()
        )
        .into());
    }
    let actual_qt_dir = cache_value(&cache, "Qt6_DIR").ok_or("CMakeCache 缺少 Qt6_DIR")?;
    if Path::new(actual_qt_dir).canonicalize()? != expected_qt_dir {
        return Err(format!(
            "CMakeCache Qt6_DIR 实际为 {actual_qt_dir}，期望 {}",
            qt_root.join("lib/cmake/Qt6").display()
        )
        .into());
    }
    for line in cache.lines() {
        let Some((key_type, value)) = line.split_once('=') else {
            continue;
        };
        let Some((key, _)) = key_type.split_once(':') else {
            continue;
        };
        if key.starts_with("Qt6")
            && key.ends_with("_DIR")
            && !value.is_empty()
            && !value.ends_with("-NOTFOUND")
        {
            let component_dir = Path::new(value)
                .canonicalize()
                .map_err(|error| format!("读取 Qt 缓存组件 {key}：{value}：{error}"))?;
            if !component_dir.starts_with(&expected_qt_cmake_root) {
                return Err(format!(
                    "Qt 缓存组件 {key} 指向另一套 Qt：{}（当前根 {}）",
                    component_dir.display(),
                    qt_root.display()
                )
                .into());
            }
        }
    }
    for (key, expected) in [
        ("CMAKE_CXX_COMPILER", version_binary),
        (
            "CMAKE_C_COMPILER",
            if HOST_OS == HostOs::Windows {
                version_binary
            } else {
                llvm.clang.as_path()
            },
        ),
        ("CMAKE_COMMAND", cmake.as_path()),
        ("CMAKE_MAKE_PROGRAM", ninja.as_path()),
    ] {
        let actual = cache
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once('=')?;
                (name.split_once(':')?.0 == key).then_some(value)
            })
            .ok_or_else(|| format!("CMakeCache 缺少 {key}"))?;
        if Path::new(actual).canonicalize()? != expected.canonicalize()? {
            return Err(format!("{key} 实际使用 {actual}，期望 {}", expected.display()).into());
        }
    }
    let commands = panta_build::database::read(&native_dir.join("quality/compile_commands.json"))?;
    panta_build::database::verify(&commands, version_binary)?;
    if !commands.iter().any(|entry| {
        panta_build::database::source(entry).ends_with("crates/panta-ffi/src/ffi_support.cc")
    }) {
        return Err("编译数据库缺少手写 CXX adapter".into());
    }
    println!(
        "Cargo 工具链已就绪：LLVM={} CMake={} Ninja={} Qt={} GoogleTest={} compile_commands={}",
        llvm_root.display(),
        cmake.display(),
        ninja.display(),
        qt_bin.display(),
        googletest.display(),
        compile_database.display()
    );
    Ok(())
}

fn cache_value<'a>(cache: &'a str, key: &str) -> Option<&'a str> {
    cache.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.split_once(':')?.0 == key).then_some(value)
    })
}

fn require_tool_version(path: &Path, expected: &str) -> Result<(), Box<dyn Error>> {
    let output = Command::new(path)
        .arg("--version")
        .output()
        .map_err(|error| format!("运行 {} 失败：{error}", path.display()))?;
    if !output.status.success() {
        return Err(format!("{} --version 失败：{}", path.display(), output.status).into());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stdout.contains(expected) && !stderr.contains(expected) {
        return Err(format!(
            "{} 版本不匹配：期望 LLVM {}，实际 {}{}",
            path.display(),
            expected,
            stdout.trim(),
            stderr.trim()
        )
        .into());
    }
    Ok(())
}

fn require_file(label: &str, path: &Path) -> Result<(), Box<dyn Error>> {
    if path.is_file() {
        Ok(())
    } else {
        Err(format!("{label} 不存在：{}", path.display()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_cargo_receives_exact_compiler_paths_and_accepts_application_arguments()
    -> Result<(), Box<dyn Error>> {
        let fixture = temp_directory::Fixture::new()?;
        let root = &fixture.root;
        fs::create_dir(root.join("src"))?;
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"compiler-probe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )?;
        fs::write(
            root.join("src/main.rs"),
            r#"fn main() {
                for name in ["CC_x86_64-pc-windows-msvc", "CXX_x86_64-pc-windows-msvc"] {
                    println!("{}", std::env::var(name).unwrap_or_default());
                }
                for arg in std::env::args().skip(1) {
                    println!("{arg}");
                }
            }"#,
        )?;
        let probe = |compiler: Option<&Path>| -> Result<String, Box<dyn Error>> {
            let argument = "工程 文件.panta";
            let output = cargo_with_compilers(compiler)
                .args(["run", "--offline", "--quiet", "--target-dir"])
                .arg(root.join("target"))
                .args(["--", argument])
                .current_dir(root)
                .output()?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
            }
            Ok(String::from_utf8(output.stdout)?)
        };
        assert_eq!(cargo_with_compilers(None).get_envs().count(), 0);
        for path in [
            r"C:\工具与 LLVM\clang-cl.exe",
            r"D:\Next version\clang-cl.exe",
        ] {
            assert_eq!(
                probe(Some(Path::new(path)))?.lines().collect::<Vec<_>>(),
                [path, path, "工程 文件.panta"]
            );
        }
        Ok(())
    }

    #[test]
    fn compiler_verification_requires_source_compiles_and_rejects_mixed_compilers() {
        let compiler = Path::new(r"C:\Managed LLVM\clang-cl.exe");
        let matching = format!(
            r#"[zstd-sys 2.1.2+zstd.1.5.7] running: "sccache.exe" {compiler:?} "-c" "--" "zstd/lib/common\\debug.c""#
        );
        let probe = format!(
            r#"[zstd-sys 2.1.2+zstd.1.5.7] running: {compiler:?} "-E" "detect_compiler_family.c""#
        );
        let wrong = r#"[zstd-sys 2.1.2+zstd.1.5.7] running: "cl.exe" "-c" "zstd/lib/common\\error_private.c""#;
        assert_eq!(
            check_windows_compile_commands(
                [probe.as_str(), matching.as_str()].into_iter(),
                "zstd-sys",
                compiler
            ),
            Ok(1)
        );
        assert!(
            check_windows_compile_commands([probe.as_str()].into_iter(), "zstd-sys", compiler)
                .is_err()
        );
        assert!(
            check_windows_compile_commands(
                [matching.as_str(), wrong].into_iter(),
                "zstd-sys",
                compiler
            )
            .is_err()
        );
        let cxx = format!(
            r#"[link-cplusplus 1.0.12] running: {compiler:?} "-c" "--" "C:\\cargo cache\\src\\dummy.cc""#
        );
        assert_eq!(
            check_windows_compile_commands([cxx.as_str()].into_iter(), "link-cplusplus", compiler),
            Ok(1)
        );
    }
}
