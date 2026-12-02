//! 先在系统临时目录完成 Qt 部署，再发布经过 CMake 校验的应用包。

use std::env;
use std::fs::{self, DirBuilder, File};
use std::io::{self, ErrorKind};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicU64, Ordering};

const APP: &str = "panta.app";
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

pub(super) fn install(command: &mut Command, prefix: &Path) -> Result<ExitStatus, String> {
    let prefix = std::path::absolute(prefix)
        .map_err(|error| format!("无法解析安装目录 {}：{error}", prefix.display()))?;
    let mut destination = env::var_os("DESTDIR").unwrap_or_default();
    destination.push(prefix.as_os_str());
    let destination = Path::new(&destination);
    let deployed = Stage::new(&env::temp_dir(), "panta-package")?;
    let status = command
        .env_remove("DESTDIR")
        .arg(&deployed.path)
        .status()
        .map_err(|error| format!("无法启动 CMake install：{error}"))?;
    if status.success() {
        let app = deployed.path.join(APP);
        if !app.is_dir() {
            return Err(format!("CMake 未生成应用包：{}", app.display()));
        }
        publish(&app, destination)?;
    }
    Ok(status)
}

fn publish(deployed: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("创建安装目录 {}：{error}", destination.display()))?;
    let mut stage = Stage::new(destination, ".panta-package")?;
    let candidate = stage.path.join(APP);
    match fs::rename(deployed, &candidate) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {
            // ditto 在跨卷时保留 Framework symlink 和应用包的 macOS 元数据。
            let status = Command::new("/usr/bin/ditto")
                .arg(deployed)
                .arg(&candidate)
                .status()
                .map_err(|error| format!("无法启动 ditto：{error}"))?;
            if !status.success() {
                return Err(format!(
                    "复制应用包到 {} 失败：{status}",
                    candidate.display()
                ));
            }
        }
        Err(error) => {
            return Err(format!("暂存应用包到 {}：{error}", candidate.display()));
        }
    }

    let lock_path = destination.join(".panta-package.lock");
    let lock = File::options()
        .append(true)
        .create(true)
        .open(&lock_path)
        .map_err(|error| format!("打开发布锁 {}：{error}", lock_path.display()))?;
    lock.lock()
        .map_err(|error| format!("锁定安装目录 {}：{error}", destination.display()))?;
    let installed = destination.join(APP);
    let backup = stage.path.join("previous.app");
    let had_previous = match fs::symlink_metadata(&installed) {
        Ok(metadata) if metadata.is_dir() || metadata.is_symlink() => {
            fs::rename(&installed, &backup)
                .map_err(|error| format!("暂存旧应用包 {}：{error}", installed.display()))?;
            true
        }
        Ok(_) => return Err(format!("应用包路径已被文件占用：{}", installed.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(format!("读取现有应用包 {}：{error}", installed.display())),
    };
    if let Err(error) = fs::rename(&candidate, &installed) {
        if had_previous && let Err(restore_error) = fs::rename(&backup, &installed) {
            stage.keep = true;
            return Err(format!(
                "发布应用包 {} 失败：{error}。恢复失败：{restore_error}。旧包位于 {}",
                installed.display(),
                backup.display()
            ));
        }
        return Err(format!("发布应用包 {} 失败：{error}", installed.display()));
    }
    Ok(())
}

struct Stage {
    path: PathBuf,
    keep: bool,
}

impl Stage {
    fn new(parent: &Path, stem: &str) -> Result<Self, String> {
        loop {
            let id = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("{stem}-{}-{id}", std::process::id()));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self { path, keep: false }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("创建暂存目录 {}：{error}", path.display())),
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.keep
            && let Err(error) = fs::remove_dir_all(&self.path)
        {
            eprintln!("清理暂存目录 {}：{error}", self.path.display());
        }
    }
}
