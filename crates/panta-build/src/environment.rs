//! 平台 SDK、native 子进程环境与 Cargo 输出目录；不维护第二份资产清单。

use std::fs;
use std::path::{Path, PathBuf};
use yuki_platform::host::{HOST_OS, HostOs};
use yuki_platform::sdk;

use crate::paths::toolchain_root;

const MACOS_DEPLOYMENT_TARGET: &str = "14.4";
const WINDOWS_RUNTIME_DIRS_FILE: &str = "panta-runtime-dependency-dirs.txt";

/// 解析 Cargo 的 macOS 部署目标。CXX 与 CMake 共用托管 Qt 的最低版本。
pub fn macos_deployment_target() -> Result<String, String> {
    let version = match std::env::var("MACOSX_DEPLOYMENT_TARGET") {
        Ok(version) => version,
        Err(std::env::VarError::NotPresent) => return Ok(MACOS_DEPLOYMENT_TARGET.to_owned()),
        Err(error) => return Err(format!("读取 MACOSX_DEPLOYMENT_TARGET：{error}")),
    };
    let parsed = macos_version(&version)
        .ok_or_else(|| format!("无效的 MACOSX_DEPLOYMENT_TARGET={version}"))?;
    if Some(parsed) < macos_version(MACOS_DEPLOYMENT_TARGET) {
        return Err(format!(
            "MACOSX_DEPLOYMENT_TARGET={version} 低于托管 Qt 的最低部署版本 {MACOS_DEPLOYMENT_TARGET}"
        ));
    }
    Ok(version)
}

fn macos_version(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

pub fn use_system_tools() -> bool {
    matches!(
        std::env::var("PANTA_USE_SYSTEM_TOOLS").as_deref(),
        Ok("1" | "true" | "yes")
    )
}

/// 解析 Qt 安装根。外部根必须是完整的 Qt 6 安装；未设置时返回托管 staging
/// 路径，由 native configure 或 qmlformat 调用方按需执行现有供给流程。
pub fn qt_root(target_root: &Path) -> Result<PathBuf, String> {
    let Some(value) = std::env::var_os("PANTA_QT_ROOT") else {
        return Ok(toolchain_root(target_root).join("deps/qt/staging"));
    };
    if value.is_empty() {
        return Ok(toolchain_root(target_root).join("deps/qt/staging"));
    }
    validate_qt_root(&PathBuf::from(value))
}

fn validate_qt_root(root: &Path) -> Result<PathBuf, String> {
    if !root.is_absolute() {
        return Err(format!("PANTA_QT_ROOT 必须是绝对路径：{}", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("PANTA_QT_ROOT 目录不存在：{}", root.display()));
    }
    let config = root.join("lib/cmake/Qt6/Qt6Config.cmake");
    if !config.is_file() {
        return Err(format!(
            "PANTA_QT_ROOT 缺少 Qt6Config.cmake：{}",
            config.display()
        ));
    }
    let bin = root.join("bin");
    if !bin.is_dir() {
        return Err(format!("PANTA_QT_ROOT 缺少 bin 目录：{}", bin.display()));
    }
    Ok(root.to_path_buf())
}

/// 将目录前置到环境变量列表的 PATH（大小写不敏感识别既有 PATH；列表缺失
/// 时回退进程 PATH），整体替换后下发。测试子进程与构建脚本共用。
pub fn prepend_path(
    mut environment: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    directories: Vec<PathBuf>,
) -> Result<Vec<(std::ffi::OsString, std::ffi::OsString)>, String> {
    let inherited = environment
        .iter()
        .find(|(key, _)| env_key_eq(key, "PATH"))
        .map(|(_, value)| value.clone())
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default();
    let mut paths = directories;
    paths.extend(std::env::split_paths(&inherited));
    let path = std::env::join_paths(paths).map_err(|error| format!("拼接 PATH：{error}"))?;
    environment.retain(|(key, _)| !env_key_eq(key, "PATH"));
    environment.push((std::ffi::OsString::from("PATH"), path));
    Ok(environment)
}

/// 为 native 构建与 CTest 补齐托管运行库的搜索路径。Windows 的 CTest
/// 在读取测试清单时也会启动 GoogleTest 程序，枚举与执行使用同一环境。
///
/// Windows 的 PATH 组成：托管 Qt runtime 与 SDK 运行库 bin（含嵌套布局，
/// 如 VTK 的 `bin/`、OCCT 8 的 `win64/vc14/bin/`；macOS/Linux 经构建 rpath
/// 解析无此需求）前置到继承的 PATH 之前，整体替换后下发。
pub fn native_test_env(
    target_root: &Path,
    target: &str,
    native_binary_dir: &Path,
) -> Result<Vec<(std::ffi::OsString, std::ffi::OsString)>, String> {
    let environment = sdk::msvc_environment(target)?;
    let qt_root = qt_root(target_root)?;
    if HOST_OS != HostOs::Windows {
        return Ok(environment);
    }

    let qt_bin = qt_root.join("bin");
    if !qt_bin.is_dir() {
        return Err(format!("托管 Qt 运行库目录不存在：{}", qt_bin.display()));
    }
    let mut paths = vec![qt_bin];
    paths.extend(windows_sdk_dll_dirs(native_binary_dir)?);
    prepend_path(environment, paths)
}

/// 读取当前 CMake 构建树导出的 SDK DLL 搜索目录。空文件是合法的（配置无需
/// SDK DLL）；缺失文件、无效 UTF-8、空白条目或不存在的目录均须显式报错。
fn windows_sdk_dll_dirs(native_binary_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let file = native_binary_dir.join(WINDOWS_RUNTIME_DIRS_FILE);
    let contents = fs::read_to_string(&file).map_err(|error| {
        format!(
            "读取 Windows SDK 运行库目录清单 {}：{error}",
            file.display()
        )
    })?;
    let mut dirs = Vec::new();
    for (index, line) in contents.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            return Err(format!(
                "Windows SDK 运行库目录清单 {} 第 {} 行为空",
                file.display(),
                index + 1
            ));
        }
        let dir = PathBuf::from(line);
        if !dir.is_absolute() || !dir.is_dir() {
            return Err(format!(
                "Windows SDK 运行库目录清单 {} 第 {} 行不是现存绝对目录：{}",
                file.display(),
                index + 1,
                line
            ));
        }
        dirs.push(dir);
    }
    Ok(dirs)
}

fn env_key_eq(key: &std::ffi::OsStr, expected: &str) -> bool {
    key.to_string_lossy().eq_ignore_ascii_case(expected)
}

/// 从 Cargo 的编译单元 OUT_DIR 定位构建根。显式主机目标可以增加 triple 层。
/// 拒绝非主机目标和无法识别的 Cargo 目录布局。
pub fn target_root(out: &Path) -> Result<PathBuf, String> {
    let host = std::env::var("HOST").map_err(|e| e.to_string())?;
    let target = std::env::var("TARGET").map_err(|e| e.to_string())?;
    output_root(out, &host, &target)
}

fn output_root(out: &Path, host: &str, target: &str) -> Result<PathBuf, String> {
    if host != target {
        return Err(format!("尚未支持交叉编译：{host} -> {target}"));
    }
    // Cargo 1.100 的编译单元路径为 <profile>/build/<package>/<unit>/out。
    let build = out
        .ancestors()
        .nth(3)
        .filter(|path| out.ends_with("out") && path.ends_with("build"))
        .ok_or("无法解析 OUT_DIR")?;
    let mut root = build
        .parent()
        .and_then(Path::parent)
        .ok_or("无法解析 OUT_DIR")?;
    if root.file_name().is_some_and(|name| name == target) {
        root = root.parent().ok_or("target 根缺失")?;
    }
    Ok(root.to_path_buf())
}

/// 将 Cargo 的目标、配置和构建路径提供给工程工具及集成测试。
///
/// # Errors
/// 缺少 Cargo 环境输入、路径推导失败或构建配置不支持时返回错误。
pub fn emit_validation_environment() -> Result<(), String> {
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = PathBuf::from(
        std::env::var_os("OUT_DIR").ok_or_else(|| "Cargo 未设置 OUT_DIR".to_string())?,
    );
    let target_root = target_root(&out_dir)?;
    let target = std::env::var("TARGET").map_err(|e| e.to_string())?;
    // 格式工具由 runner 通过显式 --target 构建，因此路径总带宿主 triple。
    let cargo_target_dir = target_root.join(&target);
    let profile =
        std::env::var("PROFILE").map_err(|error| format!("Cargo 未设置 PROFILE：{error}"))?;
    let build_type = match profile.as_str() {
        "debug" => "Debug",
        "release" => "Release",
        other => return Err(format!("未知 PROFILE '{other}'，无法映射 CMAKE_BUILD_TYPE")),
    };

    let native_dir = target_root.join("native").join(&profile);

    println!(
        "cargo:rustc-env=PANTA_TEST_TARGET_DIR={}",
        target_root.display()
    );
    println!(
        "cargo:rustc-env=PANTA_TEST_CARGO_TARGET_DIR={}",
        cargo_target_dir.display()
    );
    println!(
        "cargo:rustc-env=PANTA_TEST_NATIVE_DIR={}",
        native_dir.display()
    );
    println!("cargo:rustc-env=PANTA_TEST_BUILD_TYPE={build_type}");
    println!("cargo:rustc-env=PANTA_TEST_HOST={target}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_version_orders_deployment_components_numerically() {
        let minimum = macos_version(MACOS_DEPLOYMENT_TARGET);
        assert_eq!(minimum, Some((14, 4, 0)));
        assert!(macos_version("14.3.9") < minimum);
        assert_eq!(macos_version("14.4.0"), minimum);
        assert!(macos_version("14.10") > minimum);
        assert!(macos_version("15") > minimum);
        assert_eq!(macos_version("14.4beta"), None);
        assert_eq!(macos_version("14.4.0.0"), None);
    }

    #[test]
    fn qt_root_requires_an_absolute_complete_installation() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("panta-qt-root-{}", std::process::id()));
        let config = root.join("lib/cmake/Qt6/Qt6Config.cmake");
        let bin = root.join("bin");
        fs::create_dir_all(config.parent().ok_or("Qt config parent missing")?)
            .map_err(|error| error.to_string())?;
        fs::create_dir_all(&bin).map_err(|error| error.to_string())?;
        fs::write(&config, "").map_err(|error| error.to_string())?;
        assert_eq!(validate_qt_root(&root)?, root);
        assert!(validate_qt_root(Path::new("relative/qt")).is_err());
        fs::remove_file(&config).map_err(|error| error.to_string())?;
        assert!(validate_qt_root(&root).is_err_and(|error| error.contains("Qt6Config.cmake")));
        let _ = fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn windows_sdk_dll_dirs_uses_only_configured_build_tree_entries() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("panta-sdk-dll-{}", std::process::id()));
        let sdk = root.join(".toolchain/deps/sdk");
        // 同一 SDK 的旧缓存和当前配置版本并存，清单只应包含 CMake 已选版本。
        let old = sdk.join("vtk/9.7.0/windows-x86_64/bin");
        let selected = sdk.join("vtk/9.7.2/windows-x86_64/bin");
        let occt = sdk.join("occt/8.0.1/windows-x86_64/win64/vc14/bin");
        for dir in [&old, &selected, &occt] {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let build = root.join("native/debug");
        fs::create_dir_all(&build).map_err(|e| e.to_string())?;
        fs::write(
            build.join(WINDOWS_RUNTIME_DIRS_FILE),
            format!("{}\n{}", selected.display(), occt.display()),
        )
        .map_err(|e| e.to_string())?;
        let dirs = windows_sdk_dll_dirs(&build)?;
        assert_eq!(dirs, vec![selected, occt]);
        assert!(!dirs.contains(&old));
        fs::remove_dir_all(&root).map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn windows_sdk_dll_dirs_accepts_empty_manifest_and_reports_invalid_entries()
    -> Result<(), String> {
        let root =
            std::env::temp_dir().join(format!("panta-sdk-dll-invalid-{}", std::process::id()));
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let file = root.join(WINDOWS_RUNTIME_DIRS_FILE);
        assert!(windows_sdk_dll_dirs(&root).is_err());
        fs::write(&file, "").map_err(|e| e.to_string())?;
        assert!(windows_sdk_dll_dirs(&root)?.is_empty());
        fs::write(&file, "relative/bin").map_err(|e| e.to_string())?;
        assert!(windows_sdk_dll_dirs(&root).is_err());
        fs::remove_dir_all(&root).map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn environment_keys_are_case_insensitive() {
        assert!(env_key_eq(std::ffi::OsStr::new("PATH"), "Path"));
        assert!(env_key_eq(std::ffi::OsStr::new("Path"), "PATH"));
        assert!(!env_key_eq(std::ffi::OsStr::new("PATHEXT"), "PATH"));
    }

    #[test]
    fn path_prepend_replaces_case_variants_and_keeps_other_environment() -> Result<(), String> {
        let base = std::env::temp_dir();
        let first = base.join("first dir");
        let inherited = base.join("inherited");
        let discarded = base.join("discarded");
        let environment = vec![
            (
                "Path".into(),
                std::env::join_paths([&inherited]).map_err(|e| e.to_string())?,
            ),
            (
                "PATH".into(),
                std::env::join_paths([&discarded]).map_err(|e| e.to_string())?,
            ),
            ("KEEP".into(), "value".into()),
        ];
        let result = prepend_path(environment, vec![first.clone()])?;
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], ("KEEP".into(), "value".into()));
        assert_eq!(result[1].0, std::ffi::OsString::from("PATH"));
        assert_eq!(
            std::env::split_paths(&result[1].1).collect::<Vec<_>>(),
            vec![first, inherited]
        );
        Ok(())
    }

    #[test]
    fn cargo_output_root_handles_explicit_target_and_rejects_cross_builds() -> Result<(), String> {
        let root = PathBuf::from("workspace").join("target");
        let host = "fixture-host";
        for out in [
            root.join("release/build/panta-ffi/hash/out"),
            root.join(host).join("debug/build/panta-tests/hash/out"),
        ] {
            assert_eq!(output_root(&out, host, host)?, root);
        }
        assert_eq!(
            output_root(Path::new("out"), host, host),
            Err("无法解析 OUT_DIR".to_owned())
        );
        assert_eq!(
            output_root(&root.join("debug/cache/pkg/hash/out"), host, host),
            Err("无法解析 OUT_DIR".to_owned())
        );
        assert_eq!(
            output_root(Path::new("out"), host, "other"),
            Err("尚未支持交叉编译：fixture-host -> other".to_owned())
        );
        Ok(())
    }
}
