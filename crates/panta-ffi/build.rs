use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use panta_build as provision;

fn main() -> Result<(), io::Error> {
    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=src/platform_bridge.rs");
    println!("cargo:rerun-if-changed=src/mesh_bridge.rs");
    println!("cargo:rerun-if-changed=src/export_bridge.rs");
    println!("cargo:rerun-if-changed=src/fill_bridge.rs");
    println!("cargo:rerun-if-changed=src/step_mesh_bridge.rs");
    println!("cargo:rerun-if-changed=src/ffi_support.cc");
    println!("cargo:rerun-if-changed=include/panta/ffi.hpp");
    println!("cargo:rerun-if-env-changed=PANTA_USE_SYSTEM_TOOLS");
    println!("cargo:rerun-if-env-changed=PANTA_TOOLCHAIN_ROOT");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rerun-if-env-changed=CLANG_FORMAT");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");

    let out_dir = PathBuf::from(
        env::var_os("OUT_DIR")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Cargo 必须设置 OUT_DIR"))?,
    );
    let target_root = provision::target_root(&out_dir).map_err(io::Error::other)?;
    let llvm = provision::resolve_llvm_compilers(&target_root).map_err(io::Error::other)?;
    let compiler = match (
        env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc"),
        llvm.clang_cl.as_ref(),
    ) {
        (true, Some(path)) => path,
        _ => &llvm.clangxx,
    };

    let mut builder = cxx_build::bridges([
        "src/lib.rs",
        "src/platform_bridge.rs",
        "src/mesh_bridge.rs",
        "src/export_bridge.rs",
        "src/fill_bridge.rs",
        "src/step_mesh_bridge.rs",
    ]);
    let cxx_standard_flag = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        "/std:c++20"
    } else {
        "-std=c++20"
    };
    let cxx_exception_flag =
        (env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")).then_some("/EHsc");
    let sdk_env = provision::windows_sdk_env(&env::var("TARGET").map_err(io::Error::other)?)
        .map_err(io::Error::other)?;
    for (key, value) in sdk_env {
        builder.env(key, value);
    }
    if let Some(sdk) = provision::macos_sdk().map_err(io::Error::other)? {
        let deployment = provision::macos_deployment_target().map_err(io::Error::other)?;
        builder
            .flag("-isysroot")
            .flag(sdk.as_os_str())
            .flag(format!("-mmacosx-version-min={deployment}"))
            .flag("-nostdinc++")
            .flag("-isystem")
            .flag(sdk.join("usr/include/c++/v1").as_os_str());
    }
    builder
        .compiler(compiler)
        .file("src/ffi_support.cc")
        .include("include")
        .flag_if_supported(cxx_standard_flag);
    if let Some(flag) = cxx_exception_flag {
        // cxx 生成的错误边界通过 C++ exception 抛出 rust::Error；clang-cl
        // 默认关闭异常，必须显式启用与 MSVC ABI 一致的同步展开语义。
        builder.flag(flag);
    }
    builder.compile("panta_ffi_bridge");

    // 从实际 cc 配置导出参数，保留 CXX 生成头路径、宏及 ABI 选项。
    let tool = builder.get_compiler();
    let directory = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| io::Error::other("Cargo 未设置 CARGO_MANIFEST_DIR"))?,
    );
    let commands = builder
        .get_files()
        .map(|file| {
            let mut arguments = vec![tool.path().to_string_lossy().into_owned()];
            arguments.extend(
                tool.args()
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned()),
            );
            arguments.push(if tool.is_like_msvc() { "/c" } else { "-c" }.into());
            arguments.push(file.to_string_lossy().into_owned());
            provision::database::CompileCommand {
                directory: directory.clone(),
                file: file.to_path_buf(),
                arguments: Some(arguments),
                command: None,
            }
        })
        .collect::<Vec<_>>();
    let database = out_dir.join("compile_commands.json");
    provision::database::write(&database, &commands).map_err(io::Error::other)?;

    let cxx_include = out_dir.join("cxxbridge/include");
    let generated_include = cxx_include.join(env!("CARGO_PKG_NAME")).join("src");
    for (generated, published) in [
        ("lib.rs.h", "panta_ffi.h"),
        ("platform_bridge.rs.h", "panta_platform_ffi.h"),
        ("mesh_bridge.rs.h", "panta_mesh_ffi.h"),
        ("export_bridge.rs.h", "panta_export_ffi.h"),
        ("fill_bridge.rs.h", "panta_fill_ffi.h"),
        ("step_mesh_bridge.rs.h", "panta_step_mesh_ffi.h"),
    ] {
        publish_header(
            &generated_include.join(generated),
            &cxx_include.join(published),
        )?;
    }

    Ok(())
}

fn publish_header(generated: &Path, published: &Path) -> io::Result<()> {
    let contents = fs::read(generated).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("read generated CXX header {}: {error}", generated.display()),
        )
    })?;
    // Ninja 按生成头的修改时间判断是否重编译，内容相同则保留原文件。
    if fs::read(published).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    fs::write(published, contents).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "publish generated CXX header {}: {error}",
                published.display()
            ),
        )
    })
}
