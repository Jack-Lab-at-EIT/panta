//! 原子发布与有界读取通用旁置元数据。

use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

pub(crate) fn publish_metadata(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| invalid("Missing metadata directory."))?;
    fs::create_dir_all(directory)?;
    let bytes = serde_json::to_vec(value)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let pending = directory.join(format!("metadata-{}-{stamp}.pending", std::process::id()));
    let mut file = File::create_new(&pending)?;
    let prepared = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = prepared.and_then(|()| fs::rename(&pending, path));
    if result.is_err() {
        let _ = fs::remove_file(pending);
    }
    result
}

pub(crate) fn read_metadata<T: DeserializeOwned>(path: &Path, limit: u64) -> io::Result<T> {
    require_file(path)?;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|error| at_path("无法读取求解元数据", path, error))?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!(
            "求解元数据超出大小限制：{}",
            path.display()
        )));
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| invalid(format!("求解元数据无效：{}：{error}", path.display())))
}

pub(crate) fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub(crate) fn require_file(path: &Path) -> io::Result<()> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| at_path("无法读取文件", path, error))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(invalid(format!("需要非空的普通文件：{}", path.display())));
    }
    Ok(())
}

pub(crate) fn at_path(operation: &str, path: &Path, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{operation}：{}：{error}", path.display()),
    )
}
