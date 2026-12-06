//! 平台 SDK、native 子进程环境与 Cargo 输出目录；不维护第二份资产清单。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::toolchain_root;

const MACOS_DEPLOYMENT_TARGET: &str = "14.4";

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

/// Ninja 使用 Visual Studio 的 SDK/CRT 搜索环境，但编译器始终显式指定托管 clang-cl。
pub fn windows_sdk_env(
    target: &str,
) -> Result<Vec<(std::ffi::OsString, std::ffi::OsString)>, String> {
    if !target.contains("windows-msvc") {
        return Ok(Vec::new());
    }
    cc::windows_registry::find_tool(target, "cl.exe")
        .map(|tool| tool.env().to_vec())
        .ok_or_else(|| "未找到 MSVC Build Tools / Windows SDK；请安装平台 SDK 后重试".to_owned())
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
) -> Result<Vec<(std::ffi::OsString, std::ffi::OsString)>, String> {
    let environment = windows_sdk_env(target)?;
    if !cfg!(windows) {
        return Ok(environment);
    }

    let deps = toolchain_root(target_root).join("deps");
    let qt_bin = deps.join("qt").join("staging").join("bin");
    if !qt_bin.is_dir() {
        return Err(format!("托管 Qt 运行库目录不存在：{}", qt_bin.display()));
    }
    let mut paths = vec![qt_bin];
    paths.extend(windows_sdk_dll_dirs(&deps));
    prepend_path(environment, paths)
}

/// SDK 缓存（`<deps>/sdk/<name>/<version>/<triple>/`）里 Windows triple 的
/// 运行库目录：顶层 `bin/` 与嵌套布局（OCCT 8 为 `win64/vc14/bin/`）都收集；
/// triple 目录不存在或无 bin 时跳过，保持幂等。
fn windows_sdk_dll_dirs(deps: &Path) -> Vec<PathBuf> {
    let sdk_root = deps.join("sdk");
    let mut dirs = Vec::new();
    let Ok(names) = fs::read_dir(&sdk_root) else {
        return dirs;
    };
    for name in names.flatten() {
        let Ok(versions) = fs::read_dir(name.path()) else {
            continue;
        };
        for version in versions.flatten() {
            let Ok(triples) = fs::read_dir(version.path()) else {
                continue;
            };
            for triple in triples.flatten() {
                if !triple.file_name().to_string_lossy().starts_with("windows") {
                    continue;
                }
                collect_dll_dirs(&triple.path(), 0, &mut dirs);
            }
        }
    }
    dirs.sort();
    dirs
}

/// 递归收集 `bin` 命名的目录（其余子目录继续下探）；深度上限按现有制品
/// 最深布局（2 层）取 4，防御异常树形导致无限递归。
fn collect_dll_dirs(dir: &Path, depth: u8, dirs: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if path.file_name().is_some_and(|name| name == "bin") {
            dirs.push(path);
        } else {
            collect_dll_dirs(&path, depth + 1, dirs);
        }
    }
}

fn env_key_eq(key: &std::ffi::OsStr, expected: &str) -> bool {
    key.to_string_lossy().eq_ignore_ascii_case(expected)
}

/// 官方 LLVM 不替代 Apple SDK；显式 sysroot 保证 CXX 和 CMake 使用同一套平台头文件。
pub fn macos_sdk() -> Result<Option<PathBuf>, String> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let output = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .map_err(|e| format!("无法定位 Apple SDK：{e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    if !path.is_dir() {
        return Err(format!("Apple SDK 不存在：{}", path.display()));
    }
    Ok(Some(path))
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
    fn windows_sdk_dll_dirs_only_keeps_windows_triples_with_bin() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("panta-sdk-dll-{}", std::process::id()));
        let sdk = root.join(".toolchain/deps/sdk");
        // 正常布局：sdk/<name>/<version>/<triple>/[bin|lib]。
        let vtk = sdk.join("vtk/9.7.0");
        for triple in ["windows-x86_64", "linux-x86_64", "macos-arm64"] {
            fs::create_dir_all(vtk.join(triple).join("lib")).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(vtk.join("windows-x86_64/bin")).map_err(|e| e.to_string())?;
        // 另一 SDK 同布局；windows triple 缺 bin 时不收录。
        fs::create_dir_all(sdk.join("dawn/1.0.0/windows-x86_64/bin")).map_err(|e| e.to_string())?;
        fs::create_dir_all(sdk.join("dawn/1.0.0/macos-arm64/bin")).map_err(|e| e.to_string())?;
        // 嵌套布局（OCCT 8：win64/vc14/bin）；非 bin 中间目录照常下探。
        let occt = sdk.join("occt/8.0.1/windows-x86_64");
        fs::create_dir_all(occt.join("win64/vc14/bin")).map_err(|e| e.to_string())?;
        let dirs = windows_sdk_dll_dirs(&root.join(".toolchain/deps"));
        let expected = vec![
            sdk.join("dawn/1.0.0/windows-x86_64/bin"),
            occt.join("win64/vc14/bin"),
            vtk.join("windows-x86_64/bin"),
        ];
        assert_eq!(dirs, expected);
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
