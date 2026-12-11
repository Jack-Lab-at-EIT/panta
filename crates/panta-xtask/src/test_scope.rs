//! PR 与本地共用的受影响测试规划和分层执行。

use std::collections::BTreeSet;
use std::error::Error;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use yuki_xtask::metadata::{WorkspaceMetadata, load_resolved_locked, parse_workspace_metadata};
use yuki_xtask::paths::Project as CargoProject;

const NATIVE_LABELS: &[(&str, &[&str])] = &[
    ("foundation", &["foundation", "ffi", "bridge", "app", "qml"]),
    ("i18n", &["i18n", "qt-adapter", "bridge", "app", "qml"]),
    (
        "geometry",
        &[
            "geometry", "mesh", "ffi", "bridge", "app", "mesh-cli", "qml",
        ],
    ),
    (
        "mesh",
        &[
            "geometry", "mesh", "ffi", "bridge", "app", "mesh-cli", "qml",
        ],
    ),
    ("qt-adapter", &["qt-adapter", "bridge", "app", "qml"]),
    (
        "vtk-io",
        &["vtk-io", "visualization", "bridge", "app", "qml"],
    ),
    ("visualization", &["visualization", "bridge", "app", "qml"]),
    ("bridge", &["bridge", "app", "qml"]),
    ("app", &["app", "mesh-cli", "qml"]),
    ("ffi", &["ffi", "bridge", "app", "mesh-cli", "qml"]),
];

// Rust package 的直接消费端可能跨过 CXX/构建脚本进入 native 测试。
// 新增此类边时同步扩展此表和下面的回归用例。
const RUST_NATIVE_LABELS: &[(&str, &[&str])] = &[
    (
        "panta-dsl-core",
        &["i18n", "qt-adapter", "bridge", "app", "mesh-cli", "qml"],
    ),
    (
        "panta-mesh",
        &["mesh", "ffi", "bridge", "app", "mesh-cli", "qml"],
    ),
    (
        "panta-ffi",
        &["mesh", "ffi", "bridge", "app", "mesh-cli", "qml"],
    ),
    (
        "panta-file-exchange",
        &["mesh", "ffi", "bridge", "app", "mesh-cli", "qml"],
    ),
    (
        "panta-core",
        &["mesh", "ffi", "bridge", "app", "mesh-cli", "qml"],
    ),
    (
        "panta-launcher",
        &["i18n", "qt-adapter", "app", "mesh-cli", "qml"],
    ),
];

#[derive(Debug, Default)]
struct Plan {
    code: bool,
    cargo_deps: bool,
    rust: bool,
    runner_tests: bool,
    windows_cargo_compilers: bool,
    cpp: bool,
    cpp_lint: bool,
    cpp_lint_all: bool,
    cpp_format_all: bool,
    cmake: bool,
    cmake_lint_all: bool,
    cmake_format_all: bool,
    layering: bool,
    native: bool,
    qml: bool,
    qml_lint: bool,
    rust_lint_packages: BTreeSet<String>,
    rust_format_packages: BTreeSet<String>,
    packages_l1: BTreeSet<String>,
    packages_l2: BTreeSet<String>,
    native_labels: BTreeSet<String>,
    full: bool,
}

impl Plan {
    fn packages(&self) -> BTreeSet<String> {
        self.packages_l1.union(&self.packages_l2).cloned().collect()
    }

    fn print_github_outputs(&self) -> Result<(), serde_json::Error> {
        let packages = json_array(&self.packages())?;
        let packages_l1 = json_array(&self.packages_l1)?;
        let packages_l2 = json_array(&self.packages_l2)?;
        let native_labels = json_array(&self.native_labels)?;
        println!("code={}", self.code);
        println!("cargo_deps={}", self.cargo_deps);
        println!("rust={}", self.rust);
        println!(
            "rust_lint_packages={}",
            json_array(&self.rust_lint_packages)?
        );
        println!("runner_tests={}", self.runner_tests);
        println!("windows_cargo_compilers={}", self.windows_cargo_compilers);
        println!("cpp={}", self.cpp);
        println!("cpp_lint={}", self.cpp_lint);
        println!("cpp_lint_all={}", self.cpp_lint_all);
        println!("cpp_format_all={}", self.cpp_format_all);
        println!("cmake={}", self.cmake);
        println!("cmake_lint_all={}", self.cmake_lint_all);
        println!("cmake_format_all={}", self.cmake_format_all);
        println!("layering={}", self.layering);
        println!("native={}", self.native);
        println!("qml={}", self.qml);
        println!("qml_lint={}", self.qml_lint);
        println!(
            "rust_format_packages={}",
            json_array(&self.rust_format_packages)?
        );
        println!("test_packages={packages}");
        println!("test_packages_l1={packages_l1}");
        println!("test_packages_l2={packages_l2}");
        println!("native_labels={native_labels}");
        println!("full_tests={}", self.full);
        Ok(())
    }
}

#[derive(Debug)]
struct CargoGraph {
    root: PathBuf,
    workspace: WorkspaceMetadata,
    resolved: Value,
}

/// 共享头、构建或生成输入改变时扫描全部消费者；纯源文件只扫描自身。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NativeLintScope {
    All,
    Sources(BTreeSet<String>),
}

impl NativeLintScope {
    pub(super) fn is_empty(&self) -> bool {
        matches!(self, Self::Sources(sources) if sources.is_empty())
    }
}

pub(super) fn native_lint_scope() -> Result<NativeLintScope, Box<dyn Error>> {
    if force_full_scope() {
        return Ok(NativeLintScope::All);
    }
    let root = repository_root()?;
    let paths = changed_paths()?;
    if make_plan(&paths, &root)?.cpp_lint_all {
        return Ok(NativeLintScope::All);
    }
    Ok(native_scope_for_paths(&paths))
}

fn native_scope_for_paths(paths: &[String]) -> NativeLintScope {
    let shared_input = paths.iter().any(|path| {
        let source = Path::new(path);
        is_cmake_path(path)
            || is_workspace_build_input(path)
            || panta_build::database::is_header(source)
            || path.starts_with("crates/panta-build/")
            || path.starts_with("crates/launcher/")
            || (path.starts_with("crates/panta-ffi/")
                && (path.ends_with(".rs") || path.ends_with("/Cargo.toml")))
    });
    if shared_input {
        NativeLintScope::All
    } else {
        NativeLintScope::Sources(
            paths
                .iter()
                .filter(|path| panta_build::database::is_source(Path::new(path)))
                .cloned()
                .collect(),
        )
    }
}

pub(super) fn is_cmake_path(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .is_some_and(|name| name == "CMakeLists.txt")
        || path.ends_with(".cmake")
}

fn is_workspace_build_input(path: &str) -> bool {
    // 网格配方同时为 Rust worker 协议及 CMake SDK 供给提供输入。
    matches!(
        path,
        "Cargo.toml" | "Cargo.lock" | "rust-toolchain.toml" | "native/mesh/gmsh-recipe.json"
    ) || path.starts_with(".cargo/")
}

pub(super) fn is_empty_local_change_set(paths: &[String], explicit_path_source: bool) -> bool {
    paths.is_empty() && !explicit_path_source
}

pub(super) fn print_plan(arguments: Vec<String>) -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let ci_input = arguments.as_slice() == ["--ci"];
    if !ci_input && !arguments.is_empty() {
        return Err("用法：cargo test-plan [--ci]；默认比较 origin/main 与当前工作树".into());
    }
    let paths = if ci_input {
        let mut input = String::new();
        io::stdin().read_to_string(&mut input)?;
        input.lines().map(str::to_owned).collect::<Vec<_>>()
    } else {
        local_changed_paths(&root, "origin/main")?
    };
    let plan = if paths.is_empty() && !ci_input {
        Plan::default()
    } else {
        make_plan(&paths, &root)?
    };
    plan.print_github_outputs()?;
    println!("changed_paths={}", serde_json::to_string(&paths)?);
    eprintln!(
        "测试选择：L1={}；L2={}；CTest labels={}；完整回退={}",
        display_set(&plan.packages_l1),
        display_set(&plan.packages_l2),
        display_set(&plan.native_labels),
        plan.full
    );
    Ok(())
}

/// Returns changed paths from CI's shared selector output or the local Git diff.
pub(super) fn changed_paths() -> Result<Vec<String>, Box<dyn Error>> {
    if let Some(paths) = std::env::var_os("PANTA_CHANGED_PATHS_JSON") {
        let paths: Vec<String> = serde_json::from_str(&paths.to_string_lossy())?;
        if paths.iter().any(|path| path.is_empty()) {
            return Err("变更路径列表包含空路径".into());
        }
        return Ok(paths);
    }
    local_changed_paths(&repository_root()?, "origin/main")
}

pub(super) fn qml_lint_needed() -> Result<bool, Box<dyn Error>> {
    if force_full_scope() {
        return Ok(true);
    }
    let root = repository_root()?;
    Ok(make_plan(&changed_paths()?, &root)?.qml_lint)
}

pub(super) fn cpp_lint_needed() -> Result<bool, Box<dyn Error>> {
    if force_full_scope() {
        return Ok(true);
    }
    let root = repository_root()?;
    Ok(make_plan(&changed_paths()?, &root)?.cpp_lint)
}

pub(super) fn cmake_lint_all() -> Result<bool, Box<dyn Error>> {
    let root = repository_root()?;
    Ok(make_plan(&changed_paths()?, &root)?.cmake_lint_all)
}

pub(super) fn cpp_format_all() -> Result<bool, Box<dyn Error>> {
    let root = repository_root()?;
    Ok(make_plan(&changed_paths()?, &root)?.cpp_format_all)
}

pub(super) fn cmake_format_all() -> Result<bool, Box<dyn Error>> {
    let root = repository_root()?;
    Ok(make_plan(&changed_paths()?, &root)?.cmake_format_all)
}

pub(super) fn layering_needed() -> Result<bool, Box<dyn Error>> {
    if force_full_scope() {
        return Ok(true);
    }
    let root = repository_root()?;
    Ok(make_plan(&changed_paths()?, &root)?.layering)
}

pub(super) fn force_full_scope() -> bool {
    std::env::var("PANTA_FORCE_FULL").is_ok_and(|value| value.eq_ignore_ascii_case("true"))
}

/// Returns the Cargo package closure affected by changed Rust code.
pub(super) fn changed_lint_packages() -> Result<BTreeSet<String>, Box<dyn Error>> {
    let root = repository_root()?;
    let paths = changed_paths()?;
    if force_full_scope() {
        return Ok(cargo_graph(&root)?.package_names());
    }
    Ok(make_plan(&paths, &root)?.rust_lint_packages)
}

/// Returns directly changed Cargo packages for source-only formatting.
pub(super) fn changed_format_packages() -> Result<BTreeSet<String>, Box<dyn Error>> {
    let root = repository_root()?;
    let paths = changed_paths()?;
    if force_full_scope() {
        return Ok(cargo_graph(&root)?.package_names());
    }
    Ok(make_plan(&paths, &root)?.rust_format_packages)
}

#[cfg(test)]
fn is_rust_package_path(path: &str) -> bool {
    path.starts_with("crates/")
        || path.starts_with("tests/rust/")
        || path.starts_with("tests/integration/")
        || (path.starts_with("tests/performance/cpu/") && path.ends_with(".rs"))
        || matches!(
            path,
            "Cargo.toml" | "Cargo.lock" | "rust-toolchain.toml" | "rustfmt.toml" | ".rustfmt.toml"
        )
        || path.starts_with(".cargo/")
        || path.ends_with("/Cargo.toml")
}

pub(super) fn run_scope(arguments: Vec<String>) -> Result<(), Box<dyn Error>> {
    let (scope, base) = parse_scope_args(arguments)?;
    let root = repository_root()?;
    let paths = local_changed_paths(&root, &base)?;
    if paths.is_empty() {
        println!("本地测试范围：{scope}\n没有变更文件");
        return Ok(());
    }
    let plan = make_plan(&paths, &root)?;
    println!("本地测试范围：{scope}\n变更路径：{}", paths.len());
    plan.print_github_outputs()?;

    let selected = selected_packages(&scope, &plan)?;
    let mut tested_xtask = false;
    for package in selected {
        if package == "panta-tests" {
            // panta-tests 只含 native 集成测试，由下方按 CTest 标签选择。
            continue;
        } else {
            tested_xtask |= package == "panta-xtask";
            run_package_test(&package)?;
        }
    }
    if !tested_xtask && plan.runner_tests {
        run_package_test("panta-xtask")?;
    }

    let run_native = scope_runs_native(&scope, &plan);
    if run_native {
        run_cargo(["build", "--locked", "--package", "panta-launcher"])?;
        let mut command = cargo_command([
            "test",
            "--locked",
            "--package",
            "panta-tests",
            "--test",
            "native",
        ])?;
        if !plan.full && !plan.native_labels.is_empty() {
            command.env("PANTA_TEST_CTEST_LABELS", label_regex(&plan.native_labels));
        }
        command.status_checked("受影响的 native/QML 测试")?;
    }
    Ok(())
}

fn parse_scope_args(arguments: Vec<String>) -> Result<(String, String), Box<dyn Error>> {
    let mut args = arguments.into_iter();
    let scope = args
        .next()
        .ok_or("用法：cargo test-scope <l1|l2|all> [--base <ref>]")?;
    if !matches!(scope.as_str(), "l1" | "l2" | "all") {
        return Err("范围须为 l1、l2 或 all".into());
    }
    let mut base = "origin/main".to_owned();
    while let Some(argument) = args.next() {
        if argument == "--base" {
            base = args.next().ok_or("--base 后缺少 Git ref")?;
        } else {
            return Err(format!("未知 test-scope 参数：{argument}").into());
        }
    }
    Ok((scope, base))
}

fn selected_packages(scope: &str, plan: &Plan) -> Result<BTreeSet<String>, Box<dyn Error>> {
    if plan.full {
        return Ok(plan.packages());
    }
    match scope {
        "l1" => Ok(plan.packages_l1.clone()),
        "l2" => Ok(plan.packages_l2.clone()),
        "all" => Ok(plan.packages()),
        _ => Err("范围须为 l1、l2 或 all".into()),
    }
}

fn run_package_test(package: &str) -> Result<(), Box<dyn Error>> {
    cargo_command(["test", "--locked", "--package", package])?.status_checked("Cargo 测试")
}

fn scope_runs_native(scope: &str, plan: &Plan) -> bool {
    plan.full || (scope != "l1" && (plan.native || plan.qml))
}

fn local_changed_paths(root: &Path, base: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let merge_base = git_output(root, ["merge-base", base, "HEAD"])?;
    let mut paths = BTreeSet::new();
    for args in [
        vec![
            "diff",
            "--no-renames",
            "--name-only",
            merge_base.trim(),
            "HEAD",
        ],
        vec!["diff", "--no-renames", "--name-only", "HEAD"],
        vec!["diff", "--cached", "--no-renames", "--name-only"],
        vec!["ls-files", "--others", "--exclude-standard"],
    ] {
        let output = git_output_vec(root, args.into_iter().map(str::to_owned).collect())?;
        paths.extend(
            output
                .lines()
                .filter(|path| !path.is_empty())
                .map(str::to_owned),
        );
    }
    Ok(paths.into_iter().collect())
}

fn make_plan(paths: &[String], root: &Path) -> Result<Plan, Box<dyn Error>> {
    let mut plan = Plan::default();
    if !paths.is_empty() && paths.iter().all(|path| is_document_path(path)) {
        return Ok(plan);
    }

    let graph = cargo_graph(root)?;
    let all_packages = graph.package_names();
    let mut changed_packages = BTreeSet::new();
    let mut rust_source_packages = BTreeSet::new();
    let mut native_dependency_changed = false;
    let all_native_labels = all_native_labels();
    plan.full = paths.is_empty();
    plan.windows_cargo_compilers = paths.is_empty();
    if paths.is_empty() {
        plan.cargo_deps = true;
        plan.rust = true;
        plan.cpp = true;
        plan.cpp_lint = true;
        plan.cpp_lint_all = true;
        plan.cpp_format_all = true;
        plan.cmake = true;
        plan.cmake_lint_all = true;
        plan.cmake_format_all = true;
        plan.layering = true;
        plan.native = true;
        plan.qml = true;
        plan.qml_lint = true;
    }

    for path in paths {
        if is_document_path(path) {
            continue;
        }
        let source = Path::new(path);
        let cpp_input =
            panta_build::database::is_source(source) || panta_build::database::is_header(source);
        plan.cpp |= cpp_input;
        plan.cpp_lint |= cpp_input;
        plan.windows_cargo_compilers |= windows_cargo_compiler_input(path);
        match Path::new(path).file_name().and_then(|name| name.to_str()) {
            Some(".clang-format") => {
                plan.cpp = true;
                plan.cpp_format_all = true;
                continue;
            }
            Some(".clang-tidy") => {
                plan.cpp = true;
                plan.cpp_lint = true;
                plan.cpp_lint_all = true;
                continue;
            }
            Some(".cmake-format.py") => {
                plan.cmake = true;
                plan.cmake_lint_all = true;
                plan.cmake_format_all = true;
                plan.layering = true;
                continue;
            }
            _ => {}
        }
        if matches!(
            path.as_str(),
            ".github/workflows/ci.yml" | ".github/actions/changed-paths/action.yml"
        ) {
            plan.runner_tests = true;
            continue;
        }
        if is_workspace_build_input(path) {
            plan.full = true;
            plan.rust = true;
            plan.cpp = true;
            plan.cmake = true;
            plan.layering = true;
            plan.cargo_deps = true;
            changed_packages.extend(all_packages.iter().cloned());
            rust_source_packages.extend(all_packages.iter().cloned());
            continue;
        }
        if path == "deny.toml" {
            plan.cargo_deps = true;
            continue;
        }
        if path == "tests/Cargo.toml" {
            plan.cargo_deps = true;
            plan.rust = true;
            plan.layering = true;
            plan.native = true;
            plan.native_labels.extend(all_native_labels.iter().cloned());
            if let Some(package) = package_for_path(path, &graph) {
                rust_source_packages.insert(package.clone());
                changed_packages.insert(package);
            } else {
                plan.full = true;
                changed_packages.extend(all_packages.iter().cloned());
                rust_source_packages.extend(all_packages.iter().cloned());
            }
            continue;
        }
        if path.ends_with("/Cargo.toml") {
            plan.cargo_deps = true;
            plan.rust = true;
            plan.layering = true;
            if let Some(package) = package_for_path(path, &graph) {
                plan.qml_lint |= package_path_affects_qml_bridge(&package, path);
                plan.cpp |= package == "panta-ffi"
                    || package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                plan.cpp_lint |= package == "panta-ffi"
                    || package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                plan.cmake |= package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                native_dependency_changed |= package_requires_native_tests(&package);
                plan.runner_tests |= package == "panta-xtask";
                rust_source_packages.insert(package.clone());
                changed_packages.insert(package);
            } else {
                plan.full = true;
                plan.cpp = true;
                plan.cmake = true;
                changed_packages.extend(all_packages.iter().cloned());
                rust_source_packages.extend(all_packages.iter().cloned());
            }
            continue;
        }
        if path.starts_with("crates/") || path.starts_with("tests/rust/") {
            plan.rust = true;
            if let Some(package) = package_for_path(path, &graph) {
                plan.layering |=
                    package != "panta-xtask" || path == "crates/panta-xtask/src/layering.rs";
                plan.qml_lint |= package_path_affects_qml_bridge(&package, path);
                plan.cpp |= package == "panta-ffi"
                    || package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                plan.cpp_lint |= package == "panta-ffi"
                    || package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                plan.cmake |= package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                native_dependency_changed |= package_requires_native_tests(&package);
                plan.runner_tests |= package == "panta-xtask";
                if path == "crates/panta-xtask/src/build.rs" {
                    plan.native = true;
                    plan.native_labels.extend(all_native_labels.iter().cloned());
                }
                rust_source_packages.insert(package.clone());
                changed_packages.insert(package);
            } else {
                plan.full = true;
                plan.cpp = true;
                plan.cmake = true;
                changed_packages.extend(all_packages.iter().cloned());
                rust_source_packages.extend(all_packages.iter().cloned());
            }
            continue;
        }
        if path.starts_with("tests/performance/cpu/") && path.ends_with(".rs") {
            plan.rust = true;
            plan.layering = true;
            if let Some(package) = package_for_path(path, &graph) {
                plan.qml_lint |= package_path_affects_qml_bridge(&package, path);
                plan.cpp |= package == "panta-ffi"
                    || package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                plan.cpp_lint |= package == "panta-ffi"
                    || package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                plan.cmake |= package == "panta-build"
                    || (package == "panta-launcher" && path.ends_with("/build.rs"));
                native_dependency_changed |= package_requires_native_tests(&package);
                rust_source_packages.insert(package.clone());
                changed_packages.insert(package);
            } else {
                plan.full = true;
                plan.cpp = true;
                plan.cmake = true;
                changed_packages.extend(all_packages.iter().cloned());
                rust_source_packages.extend(all_packages.iter().cloned());
            }
            continue;
        }
        if path.starts_with("tests/integration/") {
            plan.rust = true;
            plan.native = true;
            if let Some(package) = package_for_path(path, &graph) {
                rust_source_packages.insert(package.clone());
                changed_packages.insert(package);
            } else {
                plan.full = true;
                plan.qml = true;
                plan.qml_lint = true;
                changed_packages.extend(all_packages.iter().cloned());
                rust_source_packages.extend(all_packages.iter().cloned());
            }
            plan.native_labels.extend(all_native_labels.iter().cloned());
            continue;
        }
        if path.starts_with("tests/cpp/") || path.starts_with("native/") {
            plan.native = true;
            plan.cpp = true;
            let cmake_changed = is_cmake_path(path);
            plan.cmake |= cmake_changed;
            plan.layering |= cmake_changed;
            if cmake_changed {
                plan.cpp_lint = true;
                plan.cpp_lint_all = true;
            }
            let parts = Path::new(path)
                .components()
                .filter_map(|part| part.as_os_str().to_str())
                .collect::<Vec<_>>();
            if parts.len() >= 3 && parts[0] == "native" {
                if parts[1] == "performance" {
                    plan.full = true;
                    plan.native_labels.extend(all_native_labels.iter().cloned());
                } else if let Some((_, labels)) =
                    NATIVE_LABELS.iter().find(|(module, _)| *module == parts[1])
                {
                    plan.native_labels
                        .extend(labels.iter().map(|label| (*label).to_owned()));
                    plan.qml_lint |= native_header_affects_qml_typeinfo(path);
                } else {
                    plan.full = true;
                    plan.cpp_lint_all = true;
                    plan.qml_lint = true;
                    plan.native_labels.extend(all_native_labels.iter().cloned());
                }
            } else if path.starts_with("native/") {
                plan.full = true;
                plan.cmake = true;
                plan.native_labels.extend(all_native_labels.iter().cloned());
            } else if path.starts_with("tests/cpp/") {
                let module = parts.get(2).copied().unwrap_or_default();
                if let Some((_, labels)) = NATIVE_LABELS.iter().find(|(known, _)| *known == module)
                {
                    plan.native_labels
                        .extend(labels.iter().map(|label| (*label).to_owned()));
                    plan.qml_lint |= native_header_affects_qml_typeinfo(path);
                } else {
                    plan.full = true;
                    plan.cpp_lint_all = true;
                    plan.qml_lint = true;
                    plan.native_labels.extend(all_native_labels.iter().cloned());
                }
            }
            continue;
        }
        if path.starts_with("tests/fixtures/vtk-io/")
            && (path == "tests/fixtures/vtk-io/README.md"
                || matches!(
                    Path::new(path).extension().and_then(|ext| ext.to_str()),
                    Some("vtp" | "vtu" | "pvtp" | "pvtu")
                ))
            && let Some((_, labels)) = NATIVE_LABELS.iter().find(|(module, _)| *module == "vtk-io")
        {
            plan.native = true;
            plan.native_labels
                .extend(labels.iter().map(|label| (*label).to_owned()));
            continue;
        }
        if path.starts_with("tests/fixtures/") || path.starts_with("tests/support/") {
            plan.full = true;
            plan.rust = true;
            plan.native = true;
            plan.qml = true;
            plan.qml_lint |= path.ends_with(".qml");
            let cmake_changed = is_cmake_path(path);
            plan.cmake |= cmake_changed;
            if cmake_changed {
                plan.cpp_lint = true;
                plan.cpp_lint_all = true;
                plan.layering = true;
            }
            changed_packages.extend(all_packages.iter().cloned());
            rust_source_packages.extend(all_packages.iter().cloned());
            plan.native_labels.extend(all_native_labels.iter().cloned());
            continue;
        }
        if path.starts_with("qml/Themes/") && path.ends_with(".pa") {
            plan.rust = true;
            changed_packages.insert("panta-core".into());
            rust_source_packages.insert("panta-core".into());
            plan.qml = true;
            plan.native = true;
            plan.native_labels
                .extend(["bridge".to_owned(), "qml".to_owned()]);
            continue;
        }
        if path.starts_with("qml/")
            || path.starts_with("tests/qml/")
            || path.starts_with("prototypes/shell/")
        {
            plan.qml = true;
            plan.qml_lint = true;
            let cmake_changed = is_cmake_path(path);
            plan.cmake |= cmake_changed;
            plan.layering |= cmake_changed;
            plan.cpp |= cmake_changed;
            if cmake_changed {
                plan.cpp_lint = true;
                plan.cpp_lint_all = true;
            }
            plan.native = true;
            plan.native_labels
                .extend(["qml".to_owned(), "bridge".to_owned()]);
            continue;
        }
        if path.starts_with("resources/") {
            plan.full = true;
            plan.rust = true;
            plan.native = true;
            plan.qml = true;
            changed_packages.extend(all_packages.iter().cloned());
            rust_source_packages.extend(all_packages.iter().cloned());
            plan.native_labels.extend(all_native_labels.iter().cloned());
            continue;
        }
        // 新增/未登记路径保守回退，避免选择器落后时 CI 假绿。
        plan.full = true;
        plan.qml_lint = true;
        plan.rust = true;
        plan.cpp = true;
        plan.cpp_lint = true;
        plan.cpp_lint_all = true;
        plan.cmake = true;
        plan.cmake_lint_all = true;
        plan.cpp_format_all = true;
        plan.cmake_format_all = true;
        plan.layering = true;
        plan.native = true;
        plan.qml = true;
        plan.cargo_deps = true;
        changed_packages.extend(all_packages.iter().cloned());
        rust_source_packages.extend(all_packages.iter().cloned());
        plan.native_labels.extend(all_native_labels.iter().cloned());
    }

    if plan.full {
        plan.packages_l2 = all_packages.clone();
        plan.native_labels = all_native_labels;
    } else {
        plan.packages_l1 = changed_packages.clone();
        let affected = graph.consumer_closure(&changed_packages)?;
        if !affected.is_empty() {
            plan.rust = true;
        }
        if native_dependency_changed {
            for (package, labels) in RUST_NATIVE_LABELS {
                if affected.contains(*package) {
                    plan.native = true;
                    plan.qml |= labels.contains(&"qml");
                    plan.native_labels
                        .extend(labels.iter().map(|label| (*label).to_owned()));
                }
            }
        }
        if changed_packages
            .iter()
            .any(|name| matches!(name.as_str(), "panta-build" | "panta-launcher"))
        {
            plan.full = true;
            plan.cpp = true;
            plan.cmake = true;
            plan.layering = true;
            plan.native = true;
            plan.qml = true;
            plan.qml_lint = changed_packages.contains("panta-build");
            plan.packages_l1.clear();
            plan.packages_l2 = all_packages.clone();
            plan.native_labels = all_native_labels;
        } else {
            plan.packages_l2 = affected.difference(&plan.packages_l1).cloned().collect();
        }
    }
    if plan.full {
        // 完整回退必须同步唤起每个域对应的 CI job，不能只扩大测试列表。
        plan.cargo_deps = true;
        plan.rust = true;
        plan.layering = true;
        plan.native = true;
        plan.qml = true;
        if paths.is_empty() || paths.iter().any(|path| is_workspace_build_input(path)) {
            plan.cpp = true;
            plan.cmake = true;
            plan.cpp_lint = true;
            plan.cpp_lint_all = true;
            plan.cmake_lint_all = true;
            plan.cpp_format_all = true;
            plan.cmake_format_all = true;
            plan.qml_lint = true;
            changed_packages.extend(all_packages.iter().cloned());
            rust_source_packages.extend(all_packages.iter().cloned());
        }
    }
    if paths.is_empty() {
        rust_source_packages.extend(all_packages);
    }
    plan.rust_lint_packages = graph.consumer_closure(&rust_source_packages)?;
    plan.rust_format_packages = rust_source_packages;
    plan.code = plan.rust || plan.cpp || plan.cmake || plan.native || plan.qml;
    Ok(plan)
}

fn windows_cargo_compiler_input(path: &str) -> bool {
    path.starts_with("crates/panta-build/")
        || matches!(
            path,
            ".cargo/config.toml"
                | ".github/actions/changed-paths/action.yml"
                | ".github/actions/panta-toolchain/action.yml"
                | ".github/workflows/ci.yml"
                | "Cargo.toml"
                | "Cargo.lock"
                | "crates/panta-ffi/build.rs"
                | "crates/panta-ffi/Cargo.toml"
                | "crates/panta-mesh/Cargo.toml"
                | "rust-toolchain.toml"
                | "tests/build.rs"
                | "tests/Cargo.toml"
                | "crates/panta-xtask/Cargo.toml"
                | "crates/panta-xtask/build.rs"
                | "crates/panta-xtask/src/main.rs"
                | "crates/panta-xtask/src/test_scope.rs"
                | "crates/panta-xtask/src/toolchain.rs"
        )
}

fn package_path_affects_qml_bridge(package: &str, path: &str) -> bool {
    match package {
        "panta-ffi" | "panta-build" => true,
        "panta-launcher" => path.ends_with("/build.rs"),
        "panta-core" => matches!(
            path,
            "crates/panta-core/src/theme.rs" | "crates/panta-core/src/theme_schema.rs"
        ),
        _ => false,
    }
}

fn native_header_affects_qml_typeinfo(path: &str) -> bool {
    // Keep this list aligned with QML_ELEMENT/QML_NAMED_ELEMENT/QML_ANONYMOUS declarations.
    matches!(
        path,
        "native/app/edit_command_router.hpp"
            | "native/app/platform_fonts.hpp"
            | "native/app/theme_view_model.hpp"
            | "native/app/window_chrome_metrics.hpp"
            | "native/bridge/src/project_view_model.hpp"
            | "native/bridge/src/fill_controller.hpp"
            | "native/bridge/src/file_export_controller.hpp"
            | "native/bridge/src/settings.hpp"
            | "native/bridge/src/import_interaction_controller.hpp"
            | "native/bridge/src/vtu_result_controller.hpp"
            | "native/visualization/include/panta/visualization/cae_viewport.hpp"
    )
}

fn package_requires_native_tests(package: &str) -> bool {
    matches!(
        package,
        "panta-dsl-core"
            | "panta-mesh"
            | "panta-ffi"
            | "panta-file-exchange"
            | "panta-core"
            | "panta-build"
            | "panta-launcher"
    )
}

impl CargoGraph {
    fn package_names(&self) -> BTreeSet<String> {
        self.workspace
            .packages
            .iter()
            .map(|package| package.name.clone())
            .collect()
    }

    fn consumer_closure(
        &self,
        changed: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, Box<dyn Error>> {
        self.workspace
            .consumer_closure_with_resolved(changed.iter().map(String::as_str), &self.resolved)
            .map_err(io::Error::other)
            .map_err(Into::into)
    }
}

fn cargo_graph(root: &Path) -> Result<CargoGraph, Box<dyn Error>> {
    let project = CargoProject::from_root(root.to_path_buf())?;
    let resolved = load_resolved_locked(&project)?;
    let workspace = parse_workspace_metadata(&resolved).map_err(io::Error::other)?;
    Ok(CargoGraph {
        root: root.to_path_buf(),
        workspace,
        resolved,
    })
}

fn package_for_path(path: &str, graph: &CargoGraph) -> Option<String> {
    let resolved = yuki_xtask::paths::normalize_path(&graph.root.join(path));
    if let Some(owner) = graph.workspace.packages.iter().find(|package| {
        package
            .targets
            .iter()
            .any(|target| yuki_xtask::paths::normalize_path(target) == resolved)
    }) {
        return Some(owner.name.clone());
    }
    graph
        .workspace
        .package_for_path(&resolved)
        .map(|package| package.name.clone())
}

fn is_document_path(path: &str) -> bool {
    if ["crates/", "tests/", "native/", "qml/", "resources/"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
    {
        return false;
    }
    path.ends_with(".md") || matches!(path, "LICENSE" | ".gitignore")
}

fn all_native_labels() -> BTreeSet<String> {
    NATIVE_LABELS
        .iter()
        .flat_map(|(_, labels)| labels.iter().map(|label| (*label).to_owned()))
        .chain(["build".into()])
        .collect()
}

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .ok_or_else(|| "panta-xtask 必须位于仓库的 crates/ 目录下".into())
}

fn git_output<const N: usize>(root: &Path, arguments: [&str; N]) -> Result<String, Box<dyn Error>> {
    git_output_vec(root, arguments.into_iter().map(str::to_owned).collect())
}

fn git_output_vec(root: &Path, arguments: Vec<String>) -> Result<String, Box<dyn Error>> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(format!("git 命令失败：{}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn run_cargo<const N: usize>(arguments: [&str; N]) -> Result<(), Box<dyn Error>> {
    cargo_command(arguments)?.status_checked("Cargo 测试")
}

fn cargo_command<const N: usize>(arguments: [&str; N]) -> Result<Command, Box<dyn Error>> {
    let mut command = Command::new("cargo");
    command.args(arguments).current_dir(repository_root()?);
    Ok(command)
}

trait CheckedStatus {
    fn status_checked(&mut self, description: &str) -> Result<(), Box<dyn Error>>;
}

impl CheckedStatus for Command {
    fn status_checked(&mut self, description: &str) -> Result<(), Box<dyn Error>> {
        let status = self.status()?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{description}失败（退出码 {:?}）", status.code()).into())
        }
    }
}

fn json_array(values: &BTreeSet<String>) -> Result<String, serde_json::Error> {
    serde_json::to_string(&values.iter().collect::<Vec<_>>())
}

fn display_set(values: &BTreeSet<String>) -> String {
    if values.is_empty() {
        "无".into()
    } else {
        values.iter().cloned().collect::<Vec<_>>().join(",")
    }
}

fn label_regex(labels: &BTreeSet<String>) -> String {
    format!(
        "^({})$",
        labels.iter().cloned().collect::<Vec<_>>().join("|")
    )
}

#[cfg(test)]
mod tests;
