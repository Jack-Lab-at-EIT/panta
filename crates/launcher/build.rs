//! Cargo→CMake 调度（任务 004）：以与 native presets 相同的有效配置构建
//! native 树，并把可执行产物路径在编译期注入 launcher（PANTA_NATIVE_BIN）。
//!
//! 图约束：Cargo → 本脚本 → CMake/Ninja → native targets；CMake 侧不回调
//! Cargo，无递归。未来 C++ 消费 Rust 库时，接入点是 CMake 侧导入 Rust 产物
//! （任务 006 定），不得从本脚本再次触发 Cargo。
//!
//! 产物和依赖缓存位于 Cargo target；原生诊断继承到 Cargo 输出。

use panta_build as provision;
use panta_dsl_core::{
    ArtifactSource, MAX_ARTIFACT_BYTES, MAX_ARTIFACT_SOURCES, MAX_SOURCE_BYTES, parse_artifacts,
};

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use yuki_platform::host::{HOST_OS, HostOs, executable_name};
use yuki_platform::sdk::{macos_sdk_path, msvc_environment};

/// Cargo 递归追踪源码目录；第三方与生成文件不在监听范围内。
const RERUN_PATHS: &[&str] = &[
    "build.rs",
    "../../native",
    "../../tests/cpp",
    "../../tests/qml",
    "../panta-ffi",
    "../panta-core",
    "../panta-file-exchange",
    "../panta-mesh",
    "../../Cargo.lock",
    "../../qml",
    "../../prototypes/shell",
    "../../resources/i18n",
];

/// 影响配置结果的环境变量，变更即重建。系统工具旁路必须显式开启。
const RERUN_ENVS: &[&str] = &[
    "CMAKE",
    "PANTA_USE_SYSTEM_TOOLS",
    "PANTA_TOOLCHAIN_ROOT",
    "PANTA_LLVM_ROOT",
    "PANTA_QT_ROOT",
    "PANTA_QT_MIRROR",
    "CC",
    "CXX",
    "CLANG_FORMAT",
    "CMAKE_GENERATOR",
    "CMAKE_GENERATOR_PLATFORM",
    "CMAKE_PREFIX_PATH",
    "CMAKE_C_COMPILER_LAUNCHER",
    "CMAKE_CXX_COMPILER_LAUNCHER",
    "CMAKE_OBJCXX_COMPILER_LAUNCHER",
    "PANTA_NATIVE_QUALITY",
    "PANTA_NATIVE_COVERAGE",
    "PANTA_NATIVE_SANITIZER",
    "DEVELOPER_DIR",
    "MACOSX_DEPLOYMENT_TARGET",
];

fn main() -> ExitCode {
    for path in RERUN_PATHS {
        println!("cargo:rerun-if-changed={path}");
    }
    for key in RERUN_ENVS {
        println!("cargo:rerun-if-env-changed={key}");
    }

    match orchestrate() {
        Ok(product) => {
            println!("cargo:rustc-env=PANTA_NATIVE_BIN={}", product.display());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("panta-launcher 构建脚本失败：{message}");
            ExitCode::FAILURE
        }
    }
}

fn native_toolchain_changed(build_dir: &Path, c: &Path, cxx: &Path, qt: &Path) -> bool {
    let Ok(cache) = std::fs::read_to_string(build_dir.join("CMakeCache.txt")) else {
        return false;
    };
    cache.lines().any(|line| {
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        let expected = match key.split_once(':').map(|(name, _)| name) {
            Some("CMAKE_C_COMPILER") => c,
            Some("CMAKE_CXX_COMPILER") => cxx,
            Some("Qt6_DIR") => qt,
            _ => return false,
        };
        Path::new(value) != expected
    })
}

fn orchestrate() -> Result<PathBuf, String> {
    let manifest_dir = required_var("CARGO_MANIFEST_DIR")?;
    let out_dir = required_var("OUT_DIR")?;
    let profile = required_var("PROFILE")?;

    let build_type = match profile.as_str() {
        "debug" => "Debug",
        "release" => "Release",
        other => return Err(format!("未知 PROFILE '{other}'，无法映射 CMAKE_BUILD_TYPE")),
    };

    // 路径可能含空格，全程走参数数组；CMake 在读取 -S 时消解 `..`。
    let native_dir = PathBuf::from(&manifest_dir).join("../../native");
    if !native_dir.is_dir() {
        return Err(format!("native 目录不可达：{}", native_dir.display()));
    }
    let target_root = provision::target_root(Path::new(&out_dir))?;
    // 覆盖率与 sanitizer（任务 042）各自使用独立构建树，避免插桩产物与
    // 普通产物互相覆盖；组合非法由 build-policy.cmake 在 configure 期拒绝。
    let quality_only = std::env::var("PANTA_NATIVE_QUALITY").as_deref() == Ok("1");
    let coverage = !quality_only && std::env::var("PANTA_NATIVE_COVERAGE").as_deref() == Ok("1");
    let sanitizer = if quality_only {
        String::new()
    } else {
        std::env::var("PANTA_NATIVE_SANITIZER").unwrap_or_default()
    };
    let mut native_profile = if quality_only {
        format!("{profile}-quality")
    } else if coverage {
        format!("{profile}-coverage")
    } else {
        profile.clone()
    };
    if !sanitizer.is_empty() {
        native_profile = format!("{native_profile}-sanitizer-{}", sanitizer.replace(',', "-"));
    }
    let binary_dir = target_root.join("native").join(&native_profile);
    let deps_root = provision::toolchain_root(&target_root).join("deps");

    // i18n（任务 034）：解析 resources/i18n/*.pa 并把语言字典写成构建树
    // TS，供 CMake 侧锁定 lrelease 编 QM。解析失败立即终止构建，旧 TS 保持
    // 不动；与 panta-dslc CLI 共享 panta-dsl-core，无第二套 parser。
    let i18n_dir = PathBuf::from(&manifest_dir).join("../../resources/i18n");
    // TS 是 CMake i18n 子目录的输入；必须与该子目录的 QM、qrc 和对象产物分开，
    // 否则替换 TS 集合时会清掉 CMake 的增量构建状态。
    let ts_dir = binary_dir.join("generated/i18n-ts");
    emit_translation_sources(&i18n_dir, &ts_dir)?;
    // 托管引导（任务 020）：定位 → 缺失时按固定资产下载并校验。
    let cmake = provision::resolve_cmake(&target_root)?;
    let llvm = provision::resolve_llvm_compilers(&target_root)?;
    let selected_qt_root = provision::qt_root(&target_root)?;
    let qt_override = match std::env::var_os("PANTA_QT_ROOT") {
        Some(value) if !value.is_empty() => selected_qt_root
            .to_str()
            .ok_or("PANTA_QT_ROOT 路径无法表示为 CMake 参数")?,
        _ => "",
    };
    if std::env::var("CMAKE_GENERATOR").is_ok_and(|value| value != "Ninja") {
        return Err("统一构建仅支持 Ninja，以保证三平台导出真实 compile_commands.json".into());
    }
    let ninja = provision::resolve_ninja(&target_root, &cmake)?;
    let target_triple = required_var("TARGET")?;
    let sdk_env = msvc_environment(&target_triple)?;

    // Cargo 的默认 feature 是唯一用户入口；把 feature 状态转换成 CMake
    // 选项，避免开发者在日常命令中重复维护两套开关。
    let bridge_module = if std::env::var_os("CARGO_FEATURE_BRIDGE_MODULE").is_some() {
        "ON"
    } else {
        "OFF"
    };
    let ffi_out = Path::new(panta_ffi::CXX_OUT_DIR);
    let ffi_include = ffi_out.join("cxxbridge/include");
    let ffi_database = ffi_out.join("compile_commands.json");
    for header in [
        "panta_ffi.h",
        "panta_platform_ffi.h",
        "panta_export_ffi.h",
        "panta_fill_ffi.h",
        "panta_step_mesh_ffi.h",
    ] {
        let ffi_header = ffi_include.join(header);
        if !ffi_header.is_file() {
            return Err(format!("panta-ffi 生成头不存在：{}", ffi_header.display()));
        }
        println!("cargo:rerun-if-changed={}", ffi_header.display());
    }
    let build_script =
        std::env::current_exe().map_err(|error| format!("无法定位 launcher 构建脚本：{error}"))?;
    let ffi_staticlib = provision::panta_ffi_staticlib(&build_script)?;
    println!("cargo:rerun-if-changed={}", ffi_database.display());
    println!("cargo:rerun-if-changed={}", ffi_staticlib.display());

    // 有效配置与 native/CMakePresets.json 一致：差异项只有构建类型，
    // 其余默认值（安装前缀、compile_commands 导出）由 native/CMakeLists.txt 统一。
    let mut configure = Command::new(&cmake);
    configure
        .arg("-S")
        .arg(&native_dir)
        .arg("-B")
        .arg(&binary_dir)
        .arg("-G")
        .arg("Ninja")
        .arg(format!("-DCMAKE_BUILD_TYPE={build_type}"))
        .arg(format!(
            "-DPANTA_QUALITY_ONLY={}",
            if quality_only { "ON" } else { "OFF" }
        ))
        .arg(format!("-DPANTA_ENABLE_BRIDGE_MODULE={bridge_module}"))
        .arg(format!("-DPANTA_QT_ROOT={qt_override}"))
        .arg("-DPANTA_ENABLE_FFI_TEST=ON")
        .arg(format!("-DPANTA_FFI_INCLUDE_DIR={}", ffi_include.display()))
        .arg(format!(
            "-DPANTA_FFI_STATIC_LIB={}",
            ffi_staticlib.display()
        ))
        .arg(format!(
            "-DQT_PROVISION_DIR={}",
            deps_root.join("qt").display()
        ))
        // 预编译 SDK 缓存根（任务 031）：与 Qt 一样跨 profile 共享；presets
        // 直接 configure 时默认构建树内。
        .arg(format!(
            "-DPANTA_SDK_PROVISION_DIR={}",
            deps_root.join("sdk").display()
        ))
        .arg(format!("-DPANTA_I18N_TS_DIR={}", ts_dir.display()));
    let cxx_compiler = if matches!(HOST_OS, HostOs::Windows) {
        llvm.clang_cl.as_ref().ok_or("LLVM 缺少 clang-cl")?
    } else {
        &llvm.clangxx
    };
    let c_compiler = if matches!(HOST_OS, HostOs::Windows) {
        cxx_compiler
    } else {
        &llvm.clang
    };
    let qt_package_dir = selected_qt_root.join("lib/cmake/Qt6");
    if native_toolchain_changed(&binary_dir, c_compiler, cxx_compiler, &qt_package_dir) {
        // 编译器变更由 CMake 自行重置时会丢失其他 -D 参数；Qt 包也会缓存宿主工具。
        run_step(
            "reset toolchain cache",
            Command::new(&cmake)
                .args(["-E", "rm", "-rf"])
                .arg(binary_dir.join("CMakeCache.txt"))
                .arg(binary_dir.join("CMakeFiles")),
        )?;
    }
    configure
        .envs(sdk_env.clone())
        .arg(format!("-DCMAKE_C_COMPILER={}", c_compiler.display()))
        .arg(format!("-DCMAKE_CXX_COMPILER={}", cxx_compiler.display()))
        .arg(format!("-DCMAKE_MAKE_PROGRAM={}", ninja.display()))
        .arg(format!("-DPANTA_LLVM_VERSION={}", provision::LLVM_VERSION))
        // 每次显式传 ON/OFF，避免上次覆盖率或系统旁路污染 CMakeCache。
        .arg(format!(
            "-DPANTA_USE_SYSTEM_TOOLS={}",
            if provision::use_system_tools() {
                "ON"
            } else {
                "OFF"
            }
        ))
        .arg(format!(
            "-DPANTA_ENABLE_COVERAGE={}",
            if coverage { "ON" } else { "OFF" }
        ))
        // 每次显式传 sanitizer 组合（可为空），避免上次插桩配置残留 CMakeCache。
        .arg(format!("-DPANTA_SANITIZER={sanitizer}"));
    for language in ["C", "CXX", "OBJCXX"] {
        if language == "OBJCXX" && !matches!(HOST_OS, HostOs::Macos) {
            continue;
        }
        let key = format!("CMAKE_{language}_COMPILER_LAUNCHER");
        let value = std::env::var(&key).unwrap_or_default();
        configure.arg(format!("-D{key}={value}"));
    }
    if matches!(HOST_OS, HostOs::Windows) {
        let embedded =
            std::env::var_os("CMAKE_CXX_COMPILER_LAUNCHER").is_some_and(|value| !value.is_empty());
        let format = if embedded {
            "Embedded"
        } else {
            "ProgramDatabase"
        };
        configure.arg(format!(
            "-DCMAKE_MSVC_DEBUG_INFORMATION_FORMAT=$<$<CONFIG:Debug,RelWithDebInfo>:{format}>"
        ));
    }
    if let Some(sdk) = macos_sdk_path()? {
        configure.arg(format!("-DCMAKE_OSX_SYSROOT={}", sdk.display()));
        let deployment = provision::macos_deployment_target()?;
        configure.arg(format!("-DCMAKE_OSX_DEPLOYMENT_TARGET={deployment}"));
    }
    run_step("configure", &mut configure)?;

    let mut build = Command::new(&cmake);
    build
        .envs(provision::native_test_env(
            &target_root,
            &target_triple,
            &binary_dir,
        )?)
        .arg("--build")
        .arg(&binary_dir)
        .arg("--config")
        .arg(build_type);
    if quality_only {
        build.args(["--target", "panta_quality_prereqs"]);
    }
    run_step("build", &mut build)?;

    let mut commands = provision::database::read(&binary_dir.join("compile_commands.json"))?;
    commands.extend(provision::database::read(&ffi_database)?);
    let root = PathBuf::from(&manifest_dir)
        .parent()
        .and_then(Path::parent)
        .ok_or("launcher 必须位于 crates/launcher")?
        .to_path_buf();
    let quality_dir = binary_dir.join("quality");
    fs::create_dir_all(&quality_dir).map_err(|e| e.to_string())?;
    let owned = provision::database::owned(commands.clone(), &root);
    provision::database::write(&quality_dir.join("compile_commands.json"), &owned)?;
    // 未使用函数分析需要看到 moc/CXX 生成的调用边；生成代码本身不作为告警对象。
    // Cppcheck 不解析 Objective-C++；这些平台单元由 macOS LLVM 检查覆盖。
    let ffi_sources = ffi_out.join("cxxbridge/sources");
    let mut cppcheck: Vec<_> = owned
        .into_iter()
        .filter(|entry| {
            provision::database::source(entry)
                .extension()
                .is_none_or(|ext| ext != "mm")
        })
        .collect();
    cppcheck.extend(commands.into_iter().filter(|entry| {
        entry.file.starts_with(&ffi_sources)
            || entry
                .file
                .file_name()
                .is_some_and(|name| name == "mocs_compilation.cpp")
    }));
    provision::database::write(&quality_dir.join("cppcheck.json"), &cppcheck)?;

    let package_prefix = target_root.join("package").join(&native_profile);
    println!("cargo:rustc-env=PANTA_CMAKE_EXECUTABLE={}", cmake.display());
    println!(
        "cargo:rustc-env=PANTA_NATIVE_BUILD_DIR={}",
        binary_dir.display()
    );
    println!(
        "cargo:rustc-env=PANTA_PACKAGE_PREFIX={}",
        package_prefix.display()
    );
    println!("cargo:rustc-env=PANTA_NATIVE_BUILD_TYPE={build_type}");

    if quality_only {
        // 这个模式只由 cargo check / clippy 调用，不生成可执行的 launcher。
        return Ok(binary_dir.join("panta"));
    }
    let exe_name = executable_name("panta");
    locate_product(&binary_dir, build_type, &exe_name)
}

fn locate_product(binary_dir: &Path, build_type: &str, exe_name: &str) -> Result<PathBuf, String> {
    let app_dir = binary_dir.join("app");
    // Ninja 等单配置生成器通常把产物放在 app/；多配置生成器可能使用
    // app/<Config>/ 或 <Config>/；部分 clang-cl/Ninja 组合直接写入构建树根部。
    // 所有候选都在 target/native/<profile> 下，不能把系统目录当作回退位置。
    let candidates = [
        app_dir
            .join("panta.app")
            .join("Contents")
            .join("MacOS")
            .join(exe_name),
        app_dir.join(exe_name),
        app_dir.join(build_type).join(exe_name),
        binary_dir.join(build_type).join(exe_name),
        binary_dir.join(exe_name),
    ];
    candidates
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| {
            let expected = candidates
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(" 或 ");
            format!(
                "CMake 构建成功但未找到产物（尝试：{expected}）；检查 native/app 的 OUTPUT_NAME 与生成器配置"
            )
        })
}

fn emit_translation_sources(i18n_dir: &Path, ts_dir: &Path) -> Result<(), String> {
    let entries = fs::read_dir(i18n_dir)
        .map_err(|error| format!("读取 i18n 目录 {} 失败：{error}", i18n_dir.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|error| format!("读取 i18n 目录项失败：{error}"))?
            .path();
        if path.is_file() && path.extension().is_some_and(|extension| extension == "pa") {
            if paths.len() == MAX_ARTIFACT_SOURCES {
                return Err(format!(
                    "{} 下的 .pa 文件超过来源上限 {MAX_ARTIFACT_SOURCES}",
                    i18n_dir.display()
                ));
            }
            paths.push(path);
        }
    }
    paths.sort();
    if paths.is_empty() {
        return Err(format!(
            "{} 下没有 .pa 字典；语言字典缺失时构建不支持继续",
            i18n_dir.display()
        ));
    }
    let mut loaded = Vec::with_capacity(paths.len());
    let mut total_bytes = 0usize;
    for path in paths {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("字典文件名不是有效 UTF-8：{}", path.display()))?;
        let remaining_bytes = MAX_ARTIFACT_BYTES - total_bytes;
        let mut bytes = Vec::new();
        File::open(&path)
            .map_err(|error| format!("打开 {} 失败：{error}", path.display()))?
            .take(remaining_bytes.min(MAX_SOURCE_BYTES) as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("读取 {} 失败：{error}", path.display()))?;
        if bytes.len() > MAX_SOURCE_BYTES {
            return Err(format!(
                "pa.source_too_large: {} 超过单文件上限 {MAX_SOURCE_BYTES} 字节",
                path.display()
            ));
        }
        if bytes.len() > remaining_bytes {
            return Err(format!(
                "i18n 字典总字节数超过上限 {MAX_ARTIFACT_BYTES}（读取 {} 时）",
                path.display()
            ));
        }
        total_bytes += bytes.len();
        let source = String::from_utf8(bytes).map_err(|error| {
            format!(
                "pa.invalid_utf8 at byte {} in {}",
                error.utf8_error().valid_up_to(),
                path.display()
            )
        })?;
        loaded.push((format!("resources/i18n/{file_name}"), source));
    }

    let snapshot = parse_artifacts(
        loaded
            .iter()
            .map(|(source_id, source)| ArtifactSource { source_id, source }),
    )
    .map_err(|error| error.to_string())?;
    let generated = snapshot
        .emit_translation_sources()
        .map_err(|error| error.to_string())?;
    let mut files = BTreeMap::new();
    for output in generated {
        if files
            .insert(
                output.file_name().to_owned(),
                output.contents().as_bytes().to_vec(),
            )
            .is_some()
        {
            return Err(format!(
                "多个语言 Artifact 输出同名 TS：{}",
                output.file_name()
            ));
        }
    }
    provision::replace_directory_with_files(ts_dir, &files)
}

fn run_step(name: &str, command: &mut Command) -> Result<(), String> {
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(match status.code() {
            Some(code) => format!("CMake {name} 失败（退出码 {code}），诊断见上方输出"),
            None => format!("CMake {name} 被信号终止，诊断见上方输出"),
        }),
        // program not found 等启动错误在此浮出，并给出可定位的处置指引。
        Err(error) => Err(format!(
            "无法执行 {:?}：{error}。请检查托管工具缓存与平台 SDK；参见 ai-docs/standards/dependency-acquisition.md",
            command.get_program()
        )),
    }
}

fn required_var(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("Cargo 未提供环境变量 {name}，构建脚本运行环境异常"))
}
