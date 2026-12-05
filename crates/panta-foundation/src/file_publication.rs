//! 发布同目录的完整临时文件并拒绝替换目标。

#[cfg(not(windows))]
use std::fs;
use std::path::Path;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    match renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP | rustix::io::Errno::INVAL) => {
            fs::hard_link(source, target)
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let source = wide(source);
    let target = wide(target);
    // SAFETY: 两个缓冲区均以 NUL 结尾且在调用期间存活。零标志禁止替换现有文件。
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    fs::hard_link(source, target)
}
