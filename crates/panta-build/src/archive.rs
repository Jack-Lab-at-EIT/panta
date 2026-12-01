//! 归档下载、解包与 SHA256；限制安装子进程墙钟时间并回收超时进程。

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::assets::{SEVEN_ZIP_PAYLOAD_OFFSET, Tool, ToolAsset};

const SEVEN_ZIP_SIGNATURE: &[u8; 6] = b"7z\xbc\xaf\x27\x1c";

pub(super) fn download(
    asset: &ToolAsset,
    destination: &Path,
    name: &str,
    version: &str,
) -> Result<(), String> {
    let mut command = Command::new("curl");
    command
        // 速度护栏针对 CI 实测的传输停滞：60 秒均值低于 1 KiB/s 即中止并
        // 随 --retry 重试。curl 的 --max-time 会在每次重试时重置，
        // 因而额外用父进程限制整个下载（包括重试）最多 30 分钟。
        .args([
            "-fSL",
            "--retry",
            "3",
            "--retry-delay",
            "5",
            "--connect-timeout",
            "30",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
            "--max-time",
            "1800",
            "--create-dirs",
            "-o",
        ])
        .arg(destination)
        .arg(asset.url);
    run_tool_command(
        &mut command,
        &format!("下载 {name} {version}：{}", asset.url),
        Duration::from_secs(30 * 60),
    )
}

pub(super) fn extract(
    tool: Tool,
    archive: &Path,
    destination: &Path,
    cmake: Option<&Path>,
) -> Result<(), String> {
    let mut command = match tool {
        // CMake 压缩包由平台自带 tar 解开（macOS/Windows 为 bsdtar，可直接
        // 读 zip；Linux 为 GNU tar，自动识别 gzip）。
        Tool::Cmake | Tool::Llvm | Tool::Uv | Tool::Hyperfine => {
            let mut command = Command::new("tar");
            command.arg("-xf").arg(archive).arg("-C").arg(destination);
            command
        }
        Tool::SevenZip => return extract_seven_zip(archive, destination),
        Tool::Ninja => {
            let Some(cmake) = cmake else {
                return Err("内部错误：解包 Ninja 需要 cmake 路径".to_owned());
            };
            let mut command = Command::new(cmake);
            command
                .args(["-E", "tar", "xf"])
                .arg(archive)
                .current_dir(destination);
            command
        }
    };
    run_tool_command(
        &mut command,
        &format!("解包 {}：{}", tool.name(), archive.display()),
        Duration::from_secs(20 * 60),
    )
}

fn seven_zip_payload(sfx: &[u8]) -> Result<&[u8], String> {
    sfx.get(SEVEN_ZIP_PAYLOAD_OFFSET..)
        .filter(|bytes| bytes.starts_with(SEVEN_ZIP_SIGNATURE))
        .ok_or_else(|| "固定 7-Zip 自解包文件的归档签名或起始位置不符".to_owned())
}

fn extract_seven_zip(archive: &Path, destination: &Path) -> Result<(), String> {
    // 已校验的自解包文件带有普通 7z 载荷，仅把载荷交给 Windows 内置 bsdtar。
    let sfx = fs::read(archive).map_err(|error| format!("读取 {}：{error}", archive.display()))?;
    let payload = destination.join("payload.7z");
    fs::write(&payload, seven_zip_payload(&sfx)?)
        .map_err(|error| format!("写入 {}：{error}", payload.display()))?;
    let system_root =
        std::env::var_os("SystemRoot").ok_or("解包托管 7-Zip 需要 Windows SystemRoot")?;
    let tar = PathBuf::from(system_root).join("System32").join("tar.exe");
    let mut command = Command::new(tar);
    command
        .arg("-xf")
        .arg(&payload)
        .arg("-C")
        .arg(destination)
        .args(["7z.exe", "7z.dll", "License.txt", "readme.txt"]);
    run_tool_command(
        &mut command,
        &format!("解包托管 7-Zip：{}", archive.display()),
        Duration::from_secs(20 * 60),
    )?;
    fs::remove_file(&payload).map_err(|error| format!("清理 {}：{error}", payload.display()))
}

fn llvm_nsis_command(seven_zip: &Path, archive: &Path, destination: &Path) -> Command {
    let mut output = OsString::from("-o");
    output.push(destination);
    let mut command = Command::new(seven_zip);
    command
        .args(["x", "-tNsis", "-y", "-bso0", "-bsp0"])
        .arg(archive)
        .arg(output)
        .args(["-x!$PLUGINSDIR/*", "-x!Uninstall.exe"]);
    command
}

pub(super) fn extract_llvm_nsis(
    seven_zip: &Path,
    archive: &Path,
    destination: &Path,
) -> Result<(), String> {
    // LLVM 的 NSIS 初始化可能调用系统 LLVM 的卸载器。只提取有效载荷。
    run_tool_command(
        &mut llvm_nsis_command(seven_zip, archive, destination),
        &format!("解包 LLVM {}：{}", Tool::Llvm.version(), archive.display()),
        Duration::from_secs(20 * 60),
    )
}

/// 保留工具实时输出，并限制整个子进程的墙钟时间；超时后终止并回收子进程。
fn run_tool_command(command: &mut Command, stage: &str, timeout: Duration) -> Result<(), String> {
    eprintln!("[panta-tools] {stage}：开始（上限 {timeout:?}）");
    let started = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .spawn()
        .map_err(|error| format!("{stage}：无法启动 {:?}：{error}", command.get_program()))?;
    let mut next_progress = Duration::from_secs(30);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    eprintln!("[panta-tools] {stage}：完成（{:?}）", started.elapsed());
                    return Ok(());
                }
                return Err(format!("{stage}：失败（{status}）"));
            }
            Ok(None) => {}
            Err(error) => {
                if child.kill().is_ok() {
                    let _ = child.wait();
                }
                return Err(format!("{stage}：无法查询子进程状态：{error}"));
            }
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            child.kill().map_err(|error| {
                format!(
                    "{stage}：超时（上限 {timeout:?}），无法终止 PID {}：{error}",
                    child.id()
                )
            })?;
            let status = child
                .wait()
                .map_err(|error| format!("{stage}：超时后无法回收子进程：{error}"))?;
            return Err(format!(
                "{stage}：超时（上限 {timeout:?}），子进程已终止并回收（{status}）"
            ));
        }
        if elapsed >= next_progress {
            eprintln!(
                "[panta-tools] {stage}：仍在运行（{elapsed:?}，PID {}）",
                child.id()
            );
            next_progress = elapsed + Duration::from_secs(30);
        }
        std::thread::sleep(Duration::from_millis(100).min(timeout - elapsed));
    }
}

pub(super) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        fs::File::open(path).map_err(|error| format!("打开 {} 失败：{error}", path.display()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)
        .map_err(|error| format!("读取 {} 失败：{error}", path.display()))?;
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seven_zip_uses_the_locked_payload_offset_and_signature() -> Result<(), String> {
        let mut sfx = vec![0; SEVEN_ZIP_PAYLOAD_OFFSET];
        sfx[32..38].copy_from_slice(SEVEN_ZIP_SIGNATURE);
        assert!(seven_zip_payload(&sfx).is_err());
        sfx.extend_from_slice(SEVEN_ZIP_SIGNATURE);
        sfx.extend_from_slice(b"payload");
        assert_eq!(seven_zip_payload(&sfx)?, &sfx[SEVEN_ZIP_PAYLOAD_OFFSET..]);
        sfx[SEVEN_ZIP_PAYLOAD_OFFSET] = 0;
        assert!(seven_zip_payload(&sfx).is_err());
        Ok(())
    }

    #[test]
    fn llvm_nsis_archive_is_data_and_output_path_is_one_argument() {
        let seven_zip = Path::new(r"C:\托管工具链\7z.exe");
        let archive = Path::new(r"C:\LLVM cache\LLVM.exe");
        let destination = Path::new(r"C:\LLVM cache\解包目录");
        let command = llvm_nsis_command(seven_zip, archive, destination);
        assert_eq!(command.get_program(), seven_zip);
        assert!(command.get_envs().next().is_none());
        let args: Vec<_> = command.get_args().collect();
        assert!(args.contains(&archive.as_os_str()));
        assert!(args.contains(&std::ffi::OsStr::new(r"-oC:\LLVM cache\解包目录")));
        assert!(args.contains(&std::ffi::OsStr::new("-x!Uninstall.exe")));
    }

    #[test]
    fn tool_process_fixture() {
        match std::env::var("PANTA_TEST_TOOL_PROCESS").as_deref() {
            Ok("fail") => std::process::exit(23),
            Ok("stall") => std::thread::sleep(std::time::Duration::from_secs(60)),
            _ => {}
        }
    }

    #[test]
    fn tool_process_propagates_failure_and_terminates_stalls() -> Result<(), String> {
        use std::process::Command;
        use std::time::{Duration, Instant};
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = |mode| {
            let mut command = Command::new(&executable);
            command
                .args(["--exact", "archive::tests::tool_process_fixture"])
                .env("PANTA_TEST_TOOL_PROCESS", mode);
            command
        };
        super::run_tool_command(&mut command("success"), "fixture", Duration::from_secs(10))?;
        let error = super::run_tool_command(
            &mut command("fail"),
            "fixture failure",
            Duration::from_secs(10),
        )
        .err()
        .ok_or("非零退出应失败")?;
        assert!(
            error.contains("fixture failure") && error.contains("23"),
            "{error}"
        );
        let started = Instant::now();
        let error = super::run_tool_command(
            &mut command("stall"),
            "fixture timeout",
            Duration::from_millis(300),
        )
        .err()
        .ok_or("停滞进程应超时")?;
        assert!(
            error.contains("fixture timeout") && error.contains("已终止并回收"),
            "{error}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        let error = super::run_tool_command(
            &mut Command::new(executable.join("missing")),
            "fixture missing",
            Duration::from_secs(10),
        )
        .err()
        .ok_or("缺少可执行文件应失败")?;
        assert!(
            error.contains("fixture missing") && error.contains("无法启动"),
            "{error}"
        );
        Ok(())
    }

    #[test]
    fn hex_encodes_lowercase_fixed_width() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x0f, 0xa0]), "0fa0");
        assert_eq!(hex(&[255; 32]).len(), 64);
    }

    #[test]
    fn sha256_file_matches_known_vector() {
        let dir = std::env::temp_dir().join(format!("panta-provision-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("mkdir failed: {error}"));
        let file = dir.join("sample.txt");
        fs::write(&file, b"panta").unwrap_or_else(|error| panic!("write failed: {error}"));
        // printf 'panta' | shasum -a 256
        assert_eq!(
            sha256_file(&file).unwrap_or_else(|error| panic!("hash failed: {error}")),
            "40fb6f5cbab6a2ac4a8da4171e991f5b3474b296a259d78fb12111ffce243d56"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
