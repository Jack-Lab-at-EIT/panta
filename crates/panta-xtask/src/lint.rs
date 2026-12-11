//! 各质量工具执行顺序、检查 / 修复模式及扫描诊断。

use std::error::Error;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::build::{build_launcher, native_quality_dir, prepare_native_quality, run_qmllint};
use crate::command::{cargo_command, cargo_scanner, run, run_scanner};
use crate::format::run_cmake_tool;
use crate::paths::{native_build_dir, repository_root, target_root};
use crate::test_scope::{NativeLintScope, is_cmake_path};
use yuki_platform::host::{HOST_OS, HostOs};

#[derive(Clone, Copy)]
enum LlvmChecks {
    Full,
    WithoutAnalyzer,
    IncludesOnly,
}

pub(super) fn lint(
    tool: Option<&str>,
    check: bool,
    changed: bool,
    arguments: &[String],
) -> Result<(), Box<dyn Error>> {
    let objcxx_only = match (tool, arguments) {
        (_, []) => false,
        (Some("clang-tidy" | "includes"), [argument])
            if HOST_OS == HostOs::Macos && argument == "--objcxx-only" =>
        {
            true
        }
        _ => {
            return Err(
                "--objcxx-only 仅用于 macOS 的 clang-tidy/includes；其他工具不接受额外参数".into(),
            );
        }
    };
    match tool {
        None if changed => lint_changed(check),
        None => lint_all(check, true),
        Some("clippy") if changed => run_changed_clippy(check),
        Some("clippy") if check => run_clippy(
            [
                "--locked",
                "--workspace",
                "--all-targets",
                "--target-dir",
                "--",
                "-D",
                "warnings",
            ],
        ),
        // 修复模式先应用机器可修复建议，再落回检查模式确认剩余问题。
        Some("clippy") => {
            run_clippy(
                [
                    "--fix",
                    "--locked",
                    "--workspace",
                    "--all-targets",
                    "--allow-dirty",
                ],
            )?;
            lint(Some("clippy"), true, false, &[])
        }
        Some("machete") => cargo_scanner("machete", []),
        Some("cmake") if changed => run_changed_cmake_lint(),
        Some("cmake") => run_cmake_lint(),
        Some("layering") => crate::layering::run_lint(),
        Some("layering-fixtures") if check => crate::layering::check(),
        Some("qmllint") => {
            build_launcher()?;
            run_qmllint()
        }
        Some("clang-tidy") => run_clang_tidy(LlvmChecks::Full, check, changed, objcxx_only),
        Some("includes") => run_clang_tidy(LlvmChecks::IncludesOnly, check, changed, objcxx_only),
        Some("native") if check => run_native_lint(changed),
        Some("cppcheck") => run_cppcheck(changed),
        Some(other) => Err(format!(
            "未知 lint 工具 '{other}'；可用：clippy、machete、cmake、layering、qmllint、clang-tidy、\
             includes、cppcheck、native --check、layering-fixtures --check；--check 只检查不修复"
        )
        .into()),
    }
}

pub(super) fn lint_all(check: bool, qmllint: bool) -> Result<(), Box<dyn Error>> {
    eprintln!("cargo lint: Rust Clippy");
    lint(Some("clippy"), check, false, &[])?;
    eprintln!("cargo lint: unused Cargo dependencies");
    lint(Some("machete"), check, false, &[])?;
    eprintln!("cargo lint: CMake format and lint");
    lint(Some("cmake"), check, false, &[])?;
    eprintln!("cargo lint: Rust/CMake layering");
    crate::layering::check()?;
    prepare_native_quality()?;
    eprintln!("cargo lint: clang-tidy");
    scan_clang_tidy(
        &native_quality_dir(),
        LlvmChecks::Full,
        check,
        &NativeLintScope::All,
        false,
    )?;
    eprintln!("cargo lint: cppcheck");
    scan_cppcheck()?;
    if qmllint {
        eprintln!("cargo lint: qmllint");
        lint(Some("qmllint"), check, false, &[])?;
    }
    Ok(())
}

fn lint_changed(check: bool) -> Result<(), Box<dyn Error>> {
    if crate::test_scope::force_full_scope() {
        return lint(None, check, false, &[]);
    }
    let paths = crate::test_scope::changed_paths()?;
    if crate::test_scope::is_empty_local_change_set(
        &paths,
        std::env::var_os("PANTA_CHANGED_PATHS_JSON").is_some(),
    ) {
        println!("变更 lint：没有变更文件");
        return Ok(());
    }
    let rust_packages = crate::test_scope::changed_lint_packages()?;
    if !rust_packages.is_empty() {
        run_changed_clippy(check)?;
        lint(Some("machete"), check, false, &[])?;
    }

    if crate::test_scope::layering_needed()? {
        if paths.iter().any(|path| is_cmake_path(path))
            || crate::test_scope::cmake_lint_all()?
            || paths.is_empty()
        {
            run_changed_cmake_lint()?;
        }
        crate::layering::check()?;
    }

    let native_scope = active_native_scope(crate::test_scope::native_lint_scope()?, false);
    let qml_changed = crate::test_scope::qml_lint_needed()?;
    let cpp_lint = crate::test_scope::cpp_lint_needed()?;

    if cpp_lint && !native_scope.is_empty() {
        prepare_native_quality()?;
        scan_clang_tidy(
            &native_quality_dir(),
            LlvmChecks::Full,
            check,
            &native_scope,
            false,
        )?;
        // unusedFunction 依赖跨翻译单元信息，源文件集合或共享输入变化均完整检查。
        scan_cppcheck()?;
    }

    if qml_changed {
        lint(Some("qmllint"), check, false, &[])?;
    }
    Ok(())
}

fn run_clippy(args: impl IntoIterator<Item = &'static str>) -> Result<(), Box<dyn Error>> {
    let (description, mut command) = cargo_command("clippy", args)?;
    command.env("PANTA_NATIVE_QUALITY", "1");
    run(&description, command)
}

fn run_changed_clippy(check: bool) -> Result<(), Box<dyn Error>> {
    let packages = crate::test_scope::changed_lint_packages()?;
    if packages.is_empty() {
        println!("Clippy 变更检查：没有受影响的 Rust package");
        return Ok(());
    }

    let (_, mut command) = cargo_command("clippy", ["--locked", "--all-targets"])?;
    command.env("PANTA_NATIVE_QUALITY", "1");
    if !check {
        command.args(["--fix", "--allow-dirty"]);
    }
    for package in &packages {
        command.arg("--package").arg(package);
    }
    if check {
        command.args(["--", "-D", "warnings"]);
    }
    let label = packages.iter().cloned().collect::<Vec<_>>().join(", ");
    run(&format!("Clippy 变更包（{label}）"), command)?;
    if !check {
        run_changed_clippy(true)?;
    }
    Ok(())
}

fn run_cmake_lint() -> Result<(), Box<dyn Error>> {
    run_cmake_tool("cmake-lint", &[])
}

fn run_changed_cmake_lint() -> Result<(), Box<dyn Error>> {
    if crate::test_scope::force_full_scope() || crate::test_scope::cmake_lint_all()? {
        return run_cmake_lint();
    }
    let root = repository_root()?;
    let files = crate::test_scope::changed_paths()?
        .iter()
        .map(|path| root.join(path))
        .filter(|path| {
            path.is_file()
                && (path
                    .file_name()
                    .is_some_and(|name| name == "CMakeLists.txt")
                    || path
                        .extension()
                        .is_some_and(|extension| extension == "cmake"))
                && ["native", "qml"]
                    .iter()
                    .any(|directory| path.starts_with(root.join(directory)))
        })
        .collect::<Vec<_>>();
    if files.is_empty() {
        println!("cmake-lint 变更检查：没有修改的 CMake 文件");
        return Ok(());
    }
    let mut command = panta_build::python::command(target_root(), root, "cmake-lint")?;
    command.args(&files);
    run_scanner("cmake-lint 变更文件", command)
}

fn active_native_scope(mut scope: NativeLintScope, objcxx_only: bool) -> NativeLintScope {
    if let NativeLintScope::Sources(sources) = &mut scope {
        sources.retain(|source| {
            let objcxx = Path::new(source).extension().is_some_and(|ext| ext == "mm");
            if objcxx_only {
                objcxx
            } else {
                !objcxx || HOST_OS == HostOs::Macos
            }
        });
    }
    scope
}

fn run_clang_tidy(
    checks: LlvmChecks,
    check: bool,
    changed: bool,
    objcxx_only: bool,
) -> Result<(), Box<dyn Error>> {
    let scope = active_native_scope(
        if changed {
            crate::test_scope::native_lint_scope()?
        } else {
            NativeLintScope::All
        },
        objcxx_only,
    );
    if scope.is_empty() {
        println!("LLVM 变更检查：没有当前平台的静态分析输入，跳过构建");
        return Ok(());
    }
    if objcxx_only {
        // Nightly 在 workspace 测试之后复用应用及平台测试的编译数据库。
        build_launcher()?;
        return scan_clang_tidy(native_build_dir(), checks, check, &scope, true);
    }
    prepare_native_quality()?;
    scan_clang_tidy(&native_quality_dir(), checks, check, &scope, false)
}

/// 输入已由共享影响规则分类；已有源码无法映射到编译图时保守扩大扫描。
fn select_native_commands(
    mut commands: Vec<panta_build::database::CompileCommand>,
    scope: &NativeLintScope,
    root: &Path,
    objcxx_only: bool,
) -> Result<Vec<panta_build::database::CompileCommand>, Box<dyn Error>> {
    if commands.is_empty() {
        return Err("clang-tidy 翻译单元清单为空".into());
    }
    if objcxx_only {
        commands.retain(|entry| {
            panta_build::database::source(entry)
                .extension()
                .is_some_and(|ext| ext == "mm")
        });
        if commands.is_empty() {
            return Err("Objective-C++ 翻译单元清单为空".into());
        }
    }
    if let NativeLintScope::Sources(sources) = scope {
        let selected = sources
            .iter()
            .map(|source| root.join(source))
            .filter(|source| source.is_file())
            .map(|source| source.canonicalize().unwrap_or(source))
            .collect::<std::collections::BTreeSet<_>>();
        let registered = commands
            .iter()
            .map(|entry| {
                let source = panta_build::database::source(entry);
                source.canonicalize().unwrap_or(source)
            })
            .collect::<std::collections::BTreeSet<_>>();
        if selected.is_subset(&registered) {
            commands.retain(|entry| {
                let source = panta_build::database::source(entry);
                selected.contains(&source.canonicalize().unwrap_or(source))
            });
        } else {
            println!("变更源码未完整登记在编译图中，扩大到当前平台完整 LLVM 扫描");
        }
    }
    Ok(commands)
}

fn scan_clang_tidy(
    native_dir: &Path,
    checks: LlvmChecks,
    check: bool,
    scope: &NativeLintScope,
    objcxx_only: bool,
) -> Result<(), Box<dyn Error>> {
    let directory = native_dir.join("quality");
    let commands = select_native_commands(
        panta_build::database::read(&directory.join("compile_commands.json"))?,
        scope,
        repository_root()?,
        objcxx_only,
    )?;
    if commands.is_empty() {
        println!("LLVM 变更检查：已删除的源码不在当前编译图中");
        return Ok(());
    }
    println!("LLVM 检查：{} 个自有翻译单元", commands.len());
    let llvm = panta_build::resolve_llvm_compilers(target_root())?;
    let tool = llvm
        .root
        .join("bin")
        .join(yuki_platform::host::executable_name("clang-tidy"));
    let env = panta_build::native_test_env(target_root(), env!("PANTA_TEST_HOST"), native_dir)?;
    // 翻译单元的分析耗时不同，按完成顺序领取下一项。修复可能写入共用头文件。
    let workers = if check {
        std::thread::available_parallelism()
            .map_or(1, std::num::NonZero::get)
            .clamp(1, 8)
    } else {
        1
    };
    let next = AtomicUsize::new(0);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.min(commands.len()))
            .map(|_| {
                scope.spawn(|| -> Vec<String> {
                    let mut local = Vec::new();
                    while let Some(entry) = commands.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let file = panta_build::database::source(entry);
                        let mut command = Command::new(&tool);
                        command.envs(env.iter().map(|(key, value)| (key, value)));
                        command.arg("-p").arg(&directory).arg("-quiet");
                        match checks {
                            LlvmChecks::Full => {}
                            LlvmChecks::WithoutAnalyzer => {
                                command.arg("--checks=-clang-analyzer-*");
                            }
                            LlvmChecks::IncludesOnly => {
                                command.arg("--checks=-*,misc-include-cleaner");
                            }
                        }
                        if !check {
                            command.arg("--fix");
                        }
                        command.arg(&file);
                        if let Err(error) =
                            run_scanner(&format!("clang-tidy {}", file.display()), command)
                        {
                            local.push(error.to_string());
                        }
                    }
                    local
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| vec!["clang-tidy 工作线程异常退出".to_owned()])
            })
            .collect()
    });
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n").into())
    }
}

fn run_cppcheck(changed: bool) -> Result<(), Box<dyn Error>> {
    if changed && active_native_scope(crate::test_scope::native_lint_scope()?, false).is_empty() {
        println!("Cppcheck 变更检查：没有静态分析输入，跳过构建");
        return Ok(());
    }
    prepare_native_quality()?;
    scan_cppcheck()
}

fn run_native_lint(changed: bool) -> Result<(), Box<dyn Error>> {
    let scope = if changed {
        active_native_scope(crate::test_scope::native_lint_scope()?, false)
    } else {
        NativeLintScope::All
    };
    if scope.is_empty() {
        println!("C++ 变更检查：没有当前平台的静态分析输入，跳过构建");
        return Ok(());
    }
    prepare_native_quality()?;
    scan_clang_tidy(
        &native_quality_dir(),
        LlvmChecks::WithoutAnalyzer,
        true,
        &scope,
        false,
    )?;
    scan_cppcheck()
}

fn scan_cppcheck() -> Result<(), Box<dyn Error>> {
    let database = native_quality_dir().join("quality/cppcheck.json");
    let mut entries = panta_build::database::read(&database)?;
    let root = repository_root()?;
    // Qt 的编译器宏超出 Cppcheck 解析能力，Cppcheck 使用 Qt 库模型，LLVM 检查真实头文件。
    for entry in &mut entries {
        panta_build::database::exclude_include_root(entry, &panta_build::qt_root(target_root())?)?;
    }
    let database = database.with_file_name("cppcheck-configured.json");
    panta_build::database::write(&database, &entries)?;
    let mut command = panta_build::python::command(target_root(), repository_root()?, "cppcheck")?;
    command
        .arg(format!("--project={}", database.display()))
        // 只补充跨翻译单元的未使用函数；常规诊断由 clang-tidy 负责。
        .args([
            "--enable=unusedFunction",
            "--error-exitcode=1",
            "--inline-suppr",
            "--quiet",
            "--check-level=exhaustive",
            "--suppress=missingIncludeSystem",
            // CXX 1.0.202 将 Slice 实现展开到平台桥接源中，同一迭代器构造
            // 被 Cppcheck 误判为无效访问。升级工具时复查这两个生成文件的规则。
            "--suppress=eraseDereference:*cxxbridge/include/rust/cxx.h",
            "--suppress=eraseDereference:*cxxbridge/sources/panta-ffi/src/platform_bridge.rs.cc",
            "--suppress=eraseDereference:*cxxbridge/sources/panta-ffi/src/export_bridge.rs.cc",
            "--suppress=eraseDereference:*cxxbridge/sources/panta-ffi/src/fill_bridge.rs.cc",
            "--suppress=eraseDereference:*cxxbridge/sources/panta-ffi/src/step_mesh_bridge.rs.cc",
        ]);
    command.arg(format!(
        "--library=qt,googletest,{}",
        root.join("tests/cppcheck-qt.cfg").display()
    ));
    command.arg(if HOST_OS == HostOs::Windows {
        "--platform=win64"
    } else {
        "--platform=unix64"
    });
    command.arg(format!(
        "--suppress=unusedFunction:{}/*",
        target_root().display()
    ));
    command.arg(format!(
        "--suppress-xml={}",
        repository_root()?
            .join("tests/cppcheck-suppressions.xml")
            .display()
    ));
    run_scanner("cppcheck", command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use panta_build::database::CompileCommand;
    use std::collections::BTreeSet;

    #[test]
    fn native_scan_preserves_shared_consumers_and_rejects_an_empty_platform_graph()
    -> Result<(), Box<dyn Error>> {
        let root = std::env::temp_dir().join(format!("panta-native-scope-{}", std::process::id()));
        std::fs::create_dir_all(&root)?;
        for source in ["a.cpp", "b.mm", "unregistered.cpp"] {
            std::fs::write(root.join(source), "")?;
        }
        let commands = ["a.cpp", "b.mm"]
            .map(|file| CompileCommand {
                directory: root.clone(),
                file: file.into(),
                arguments: Some(vec!["clang++".into()]),
                command: None,
                output: None,
            })
            .to_vec();
        let scope = |source: &str| NativeLintScope::Sources(BTreeSet::from([source.to_owned()]));
        let result = (|| -> Result<(), Box<dyn Error>> {
            let changed = select_native_commands(commands.clone(), &scope("a.cpp"), &root, false)?;
            assert_eq!(changed.len(), 1);
            assert!(panta_build::database::source(&changed[0]).ends_with("a.cpp"));
            assert_eq!(
                select_native_commands(commands.clone(), &NativeLintScope::All, &root, false)?
                    .len(),
                2
            );
            // 已存在但未登记的源文件不能成功筛空；删除的源文件则无需再分析。
            assert_eq!(
                select_native_commands(commands.clone(), &scope("unregistered.cpp"), &root, false)?
                    .len(),
                2
            );
            assert!(
                select_native_commands(commands.clone(), &scope("deleted.cpp"), &root, false)?
                    .is_empty()
            );
            let objcxx =
                select_native_commands(commands.clone(), &NativeLintScope::All, &root, true)?;
            assert_eq!(objcxx.len(), 1);
            assert!(panta_build::database::source(&objcxx[0]).ends_with("b.mm"));
            assert!(
                select_native_commands(
                    vec![commands[0].clone()],
                    &NativeLintScope::All,
                    &root,
                    true
                )
                .is_err()
            );
            assert!(select_native_commands(vec![], &NativeLintScope::All, &root, false).is_err());
            Ok(())
        })();
        std::fs::remove_dir_all(root)?;
        result
    }

    #[test]
    fn lint_rejects_unrecognized_options_without_running_tools() {
        assert!(lint(Some("clippy"), true, true, &["--unknown".into()]).is_err());
        assert!(lint(None, true, true, &["--objcxx-only".into()]).is_err());
    }
}
