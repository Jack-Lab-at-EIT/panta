//! 构建与质量工具的入口定位；托管安装和显式系统旁路共用公开契约。

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::assets::{LLVM_VERSION, Tool};
use crate::environment::use_system_tools;
use crate::install::ensure_tool;
use crate::paths::{find_on_path, set_executable};
use yuki_platform::host::{HOST_OS, HostOs, executable_name};

/// 两条 C++ 构建链必须消费同一份 LLVM 目录中的工具。
#[derive(Clone, Debug)]
pub struct LlvmCompilers {
    pub root: PathBuf,
    pub clang: PathBuf,
    pub clangxx: PathBuf,
    pub clang_cl: Option<PathBuf>,
    pub clang_format: PathBuf,
    pub uses_system_llvm: bool,
}

impl LlvmCompilers {
    /// 查找同一安装根中的配套 LLVM 工具。
    pub fn tool(&self, name: &str) -> Option<PathBuf> {
        llvm_tool(&self.root, name)
    }
}

/// 解析 Cargo CXX 与 CMake 共用的固定 LLVM 工具链。
pub fn resolve_llvm_compilers(target_root: &Path) -> Result<LlvmCompilers, String> {
    if let Some(root) = explicit_llvm_root()? {
        return resolve_llvm_root(&root, "PANTA_LLVM_ROOT", false);
    }
    if use_system_tools() {
        return resolve_system_llvm();
    }

    let primary = ensure_tool(Tool::Llvm, target_root, None)?;
    let bin_dir = primary
        .parent()
        .ok_or_else(|| format!("LLVM 编译器路径没有父目录：{}", primary.display()))?;
    let root = bin_dir
        .parent()
        .ok_or_else(|| format!("LLVM bin 目录没有安装根：{}", bin_dir.display()))?
        .to_path_buf();
    resolve_llvm_root(&root, &format!("LLVM {LLVM_VERSION}"), true)
}

fn explicit_llvm_root() -> Result<Option<PathBuf>, String> {
    let Some(value) = std::env::var_os("PANTA_LLVM_ROOT") else {
        return Ok(None);
    };
    if value.is_empty() {
        return Ok(None);
    }
    let root = PathBuf::from(value);
    if !root.is_absolute() {
        return Err(format!(
            "PANTA_LLVM_ROOT 必须是绝对路径：{}",
            root.display()
        ));
    }
    if !root.is_dir() {
        return Err(format!("PANTA_LLVM_ROOT 目录不存在：{}", root.display()));
    }
    Ok(Some(root))
}

fn llvm_tool(root: &Path, name: &str) -> Option<PathBuf> {
    let path = root.join("bin").join(executable_name(name));
    path.is_file().then_some(path)
}

fn resolve_llvm_root(root: &Path, source: &str, managed: bool) -> Result<LlvmCompilers, String> {
    let clang = llvm_tool(root, "clang")
        .ok_or_else(|| format!("{source} 缺少 clang：{}", root.display()))?;
    let clangxx = llvm_tool(root, "clang++")
        .ok_or_else(|| format!("{source} 缺少 clang++：{}", root.display()))?;
    let clang_format = llvm_tool(root, "clang-format")
        .ok_or_else(|| format!("{source} 缺少 clang-format：{}", root.display()))?;
    let clang_cl = llvm_tool(root, "clang-cl");
    if HOST_OS == HostOs::Windows && clang_cl.is_none() {
        return Err(format!("{source} 缺少 clang-cl：{}", root.display()));
    }
    let required = [&clang, &clangxx, &clang_format];
    for path in required.into_iter().chain(clang_cl.iter()) {
        if managed {
            set_executable(path)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let metadata = path
                .metadata()
                .map_err(|error| format!("读取 {}：{error}", path.display()))?;
            if metadata.permissions().mode() & 0o111 == 0 {
                return Err(format!("{source} 工具没有可执行位：{}", path.display()));
            }
        }
    }
    Ok(LlvmCompilers {
        root: root.to_path_buf(),
        clang,
        clangxx,
        clang_cl,
        clang_format,
        uses_system_llvm: false,
    })
}

fn resolve_system_llvm() -> Result<LlvmCompilers, String> {
    let cxx_name = if HOST_OS == HostOs::Windows {
        "clang-cl"
    } else {
        "clang++"
    };
    let c_name = if HOST_OS == HostOs::Windows {
        "clang-cl"
    } else {
        "clang"
    };
    let clangxx = env_or_path("CXX", cxx_name)?;
    let clang = env_or_path("CC", c_name)?;
    let clang_format = env_or_path("CLANG_FORMAT", "clang-format")?;
    let root = clangxx
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let clang_cl = (HOST_OS == HostOs::Windows).then_some(clangxx.clone());
    Ok(LlvmCompilers {
        root,
        clang,
        clangxx,
        clang_cl,
        clang_format,
        uses_system_llvm: true,
    })
}

fn env_or_path(variable: &str, name: &str) -> Result<PathBuf, String> {
    if let Some(value) = std::env::var_os(variable) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "{variable} 环境变量指向的编译器不存在：{}",
            path.display()
        ));
    }
    find_on_path(name).ok_or_else(|| format!("系统工具旁路需要 {variable} 或 PATH 中的 {name}"))
}

/// 解析 CMake：仅在显式开启系统工具旁路后读取 `CMAKE`/PATH。
pub fn resolve_cmake(target_root: &Path) -> Result<PathBuf, String> {
    if use_system_tools() {
        if let Some(path) = std::env::var_os("CMAKE") {
            let path = PathBuf::from(path);
            if path.is_file() {
                return Ok(path);
            }
            return Err(format!(
                "CMAKE 环境变量指向的可执行文件不存在：{}",
                path.display()
            ));
        }
        if let Some(path) = find_on_path("cmake") {
            return Ok(path);
        }
    }
    ensure_tool(Tool::Cmake, target_root, None)
}

/// 解析 Ninja：默认使用托管缓存/下载。Ninja zip 需要 libarchive 解包，
/// 复用上一步解析到的 cmake（系统或托管）。只有显式开启系统工具旁路，
/// 才读取 PATH。
pub fn resolve_ninja(target_root: &Path, cmake: &Path) -> Result<PathBuf, String> {
    if use_system_tools()
        && let Some(path) = find_on_path("ninja")
    {
        return Ok(path);
    }
    ensure_tool(Tool::Ninja, target_root, Some(cmake))
}

/// Windows sanitizer 的 compiler-rt 运行库目录（`<资源目录>/lib/windows`）：
/// 动态 ASan 的 DLL 在此，测试环境必须能解析；链接期导入库由 CMake 侧按
/// clang 驱动器的注入序列显式消费（native/cmake/build-policy.cmake）。
/// 非 Windows 的 sanitizer 运行库随驱动器静态注入，无此目录需求。
pub fn compiler_rt_dll_dir(llvm: &LlvmCompilers) -> Result<PathBuf, String> {
    let output = Command::new(&llvm.clangxx)
        .arg("-print-resource-dir")
        .output()
        .map_err(|error| format!("执行 clang -print-resource-dir：{error}"))?;
    if !output.status.success() {
        return Err("clang -print-resource-dir 失败".into());
    }
    let resource = String::from_utf8_lossy(&output.stdout);
    let runtime = PathBuf::from(resource.trim()).join("lib").join("windows");
    if !runtime.is_dir() {
        return Err(format!("ASan 运行库目录不存在：{}", runtime.display()));
    }
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_llvm_root_resolves_required_tools_and_rejects_missing_tools() -> Result<(), String>
    {
        let root = std::env::temp_dir().join(format!("panta-llvm-root-{}", std::process::id()));
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).map_err(|error| error.to_string())?;
        for name in ["clang", "clang++", "clang-format", "clang-cl"] {
            let path = bin.join(executable_name(name));
            std::fs::write(&path, b"").map_err(|error| error.to_string())?;
            set_executable(&path)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let clang = bin.join(executable_name("clang"));
            std::fs::set_permissions(&clang, std::fs::Permissions::from_mode(0o555))
                .map_err(|error| error.to_string())?;
            resolve_llvm_root(&root, "PANTA_LLVM_ROOT", false)?;
            assert_eq!(
                clang
                    .metadata()
                    .map_err(|error| error.to_string())?
                    .permissions()
                    .mode()
                    & 0o777,
                0o555
            );
        }
        let resolved = resolve_llvm_root(&root, "PANTA_LLVM_ROOT", false)?;
        assert_eq!(resolved.root, root);
        assert!(
            resolved
                .clang
                .ends_with(yuki_platform::host::executable_name("clang"))
        );
        let nested_bin = root.join("nested/bin");
        std::fs::create_dir_all(&nested_bin).map_err(|error| error.to_string())?;
        std::fs::rename(
            &resolved.clang_format,
            nested_bin.join(executable_name("clang-format")),
        )
        .map_err(|error| error.to_string())?;
        assert!(
            resolve_llvm_root(&root, "PANTA_LLVM_ROOT", false)
                .is_err_and(|error| error.contains("clang-format"))
        );
        let _ = std::fs::remove_dir_all(root);
        Ok(())
    }
}
