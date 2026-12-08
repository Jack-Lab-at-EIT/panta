//! 从 Cargo 构建依赖的指纹记录解析 CMake 需要的静态归档。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use yuki_platform::host::HOST_USES_MSVC_ABI;

use serde::Deserialize;

#[derive(Deserialize)]
struct BuildScriptFingerprint {
    deps: Vec<(u64, String, bool, u64)>,
}

/// 解析正在执行的 launcher 构建脚本所链接的 `panta-ffi` 编译单元的静态库。
/// Cargo 尚无稳定的 artifact dependency 接口，此处使用仓库锁定的 Cargo 指纹布局。
/// 指纹缺失、格式不符、匹配不唯一或归档缺失时返回带路径的错误。
pub fn panta_ffi_staticlib(build_script: &Path) -> Result<PathBuf, String> {
    let layout_error = || format!("无法识别 Cargo 构建脚本路径：{}", build_script.display());
    let launcher_unit = build_script
        .parent()
        .filter(|path| path.ends_with("out"))
        .and_then(Path::parent)
        .ok_or_else(layout_error)?;
    // 显式 --target 时，构建脚本和构建依赖仍使用主机的 profile。
    let build = launcher_unit
        .ancestors()
        .nth(2)
        .filter(|path| path.ends_with("build"))
        .ok_or_else(layout_error)?;
    let ffi_units = build.join("panta-ffi");
    let script_fingerprint = launcher_unit.join("fingerprint/build-script-build-script-build.json");
    let script_bytes = fs::read(&script_fingerprint)
        .map_err(|error| format!("读取 Cargo 指纹 {}：{error}", script_fingerprint.display()))?;
    let script: BuildScriptFingerprint = serde_json::from_slice(&script_bytes)
        .map_err(|error| format!("解析 Cargo 指纹 {}：{error}", script_fingerprint.display()))?;
    let ffi_dependencies: Vec<_> = script
        .deps
        .iter()
        .filter(|(_, name, _, _)| name == "panta_ffi")
        .collect();
    let [(_, _, _, fingerprint)] = ffi_dependencies.as_slice() else {
        return Err(format!(
            "Cargo 指纹 {} 中应有一个 panta_ffi 构建依赖，找到 {} 个",
            script_fingerprint.display(),
            ffi_dependencies.len()
        ));
    };
    // Cargo 将依赖指纹的 u64 按小端字节顺序写为十六进制文本。
    let expected = format!("{:016x}", fingerprint.swap_bytes());
    let directory_error = |error| format!("读取 Cargo 指纹目录 {}：{error}", ffi_units.display());
    let entries = fs::read_dir(&ffi_units).map_err(directory_error)?;
    let mut archives = Vec::new();
    for entry in entries {
        let entry = entry.map_err(directory_error)?;
        let name = entry.file_name();
        let Some(hash) = name.to_str() else {
            continue;
        };
        let unit = entry.path();
        let file = unit.join("fingerprint/lib-panta_ffi");
        let contents = match fs::read_to_string(&file) {
            Ok(contents) => contents,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("读取 Cargo 指纹 {}：{error}", file.display())),
        };
        if contents != expected {
            continue;
        }
        let filename = ffi_archive_filename(hash, HOST_USES_MSVC_ABI);
        archives.push(unit.join("out").join(filename));
    }
    let [archive] = archives.as_slice() else {
        return Err(format!(
            "Cargo panta_ffi 构建依赖指纹 {expected} 在 {} 应匹配一个编译单元，匹配路径为 {archives:?}",
            ffi_units.display()
        ));
    };
    if !archive.is_file() {
        return Err(format!(
            "Cargo panta_ffi 构建依赖指纹 {expected} 的静态库不存在：{}",
            archive.display()
        ));
    }
    Ok(archive.clone())
}

fn ffi_archive_filename(hash: &str, msvc_abi: bool) -> String {
    if msvc_abi {
        format!("panta_ffi-{hash}.lib")
    } else {
        format!("libpanta_ffi-{hash}.a")
    }
}

#[cfg(test)]
#[path = "../../../tests/support/rust/temp_directory.rs"]
mod temp_directory;

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;
    use std::fs::FileTimes;
    use std::io;
    use std::time::{Duration, SystemTime};

    use temp_directory::Fixture;

    #[test]
    fn static_archive_suffix_tracks_the_abi() {
        assert_eq!(ffi_archive_filename("abcd", true), "panta_ffi-abcd.lib");
        assert_eq!(ffi_archive_filename("abcd", false), "libpanta_ffi-abcd.a");
    }

    fn launcher_fingerprint(profile: &Path) -> Result<PathBuf, io::Error> {
        let unit = profile
            .join("build")
            .join("panta-launcher")
            .join("acdeabcdef012345");
        let directory = unit.join("fingerprint");
        fs::create_dir_all(&directory)?;
        fs::write(
            directory.join("build-script-build-script-build.json"),
            r#"{"deps":[[1,"panta_build",false,99],[2,"panta_ffi",false,81985529216486895]]}"#,
        )?;
        Ok(unit.join("out").join("build_script_build"))
    }

    fn ffi_archive(profile: &Path, unit: &str, fingerprint: &str) -> Result<PathBuf, io::Error> {
        let unit_dir = profile.join("build").join("panta-ffi").join(unit);
        let directory = unit_dir.join("fingerprint");
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("lib-panta_ffi"), fingerprint)?;
        let out = unit_dir.join("out");
        fs::create_dir_all(&out)?;
        let archive = out.join(ffi_archive_filename(unit, HOST_USES_MSVC_ABI));
        fs::write(&archive, [])?;
        Ok(archive)
    }

    #[test]
    fn resolves_build_dependency_even_if_another_archive_is_newer() -> Result<(), Box<dyn Error>> {
        let fixture = Fixture::new()?;
        for name in ["debug", "release"] {
            let profile = fixture.root.join(name);
            let script = launcher_fingerprint(&profile)?;
            let exact = ffi_archive(&profile, "1111111111111111", "efcdab8967452301")?;
            let wrong = ffi_archive(&profile, "2222222222222222", "0123456789abcdef")?;
            let older = SystemTime::now() - Duration::from_secs(60);
            fs::set_times(&exact, FileTimes::new().set_modified(older))?;
            assert!(fs::metadata(&exact)?.modified()? < fs::metadata(&wrong)?.modified()?);
            assert_eq!(
                panta_ffi_staticlib(&script).map_err(io::Error::other)?,
                exact
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_missing_or_ambiguous_dependency_artifacts() -> Result<(), Box<dyn Error>> {
        let fixture = Fixture::new()?;
        let script = launcher_fingerprint(&fixture.root)?;
        let wrong = ffi_archive(&fixture.root, "1111111111111111", "0123456789abcdef")?;
        let error = panta_ffi_staticlib(&script)
            .err()
            .ok_or("选择了错误的静态库")?;
        assert!(error.contains("匹配路径为 []"));
        let exact = ffi_archive(&fixture.root, "2222222222222222", "efcdab8967452301")?;
        fs::remove_file(&exact)?;
        let error = panta_ffi_staticlib(&script)
            .err()
            .ok_or("选择了缺失的静态库")?;
        assert!(error.contains(&exact.display().to_string()));
        let duplicate = ffi_archive(&fixture.root, "3333333333333333", "efcdab8967452301")?;
        let error = panta_ffi_staticlib(&script)
            .err()
            .ok_or("选择有歧义的静态库")?;
        assert!(error.contains("2222222222222222"));
        assert!(error.contains("3333333333333333"));
        assert!(wrong.is_file());
        assert!(duplicate.is_file());
        Ok(())
    }
}
