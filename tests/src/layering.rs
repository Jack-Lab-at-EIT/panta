//! Rust 与 CMake 仓库内依赖边的架构 lint。

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::process::Command;

use serde_json::Value;

use crate::build::prepare_native_quality;
use crate::command::run;
use crate::paths::{repository_root, target_root};

const ALLOWED_RUST_EDGES: &[(&str, &[&str])] = &[
    ("yuki-platform", &[]),
    ("panta-build", &["yuki-platform"]),
    ("panta-dsl-core", &[]),
    ("panta-mesh", &[]),
    ("panta-file-exchange", &["panta-mesh", "yuki-platform"]),
    ("panta-dslc", &["panta-dsl-core"]),
    (
        "panta-core",
        &[
            "panta-file-exchange",
            "panta-mesh",
            "panta-dsl-core",
            "yuki-platform",
        ],
    ),
    (
        "panta-ffi",
        &["panta-core", "panta-mesh", "panta-build", "yuki-platform"],
    ),
    (
        "panta-launcher",
        &[
            "panta-ffi",
            "panta-build",
            "panta-dsl-core",
            "yuki-platform",
        ],
    ),
    ("panta-cli", &["panta-core"]),
    ("panta-tests", &["panta-build", "yuki-platform"]),
];

pub(super) fn run_lint() -> Result<(), Box<dyn Error>> {
    check()?;
    prepare_native_quality()?;
    Ok(())
}

pub(super) fn check() -> Result<(), Box<dyn Error>> {
    check_cargo_graph()?;
    check_cmake_fixture()?;
    Ok(())
}

pub(super) fn check_cargo_graph() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let output = Command::new("cargo")
        .args(["metadata", "--locked", "--format-version", "1", "--no-deps"])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata 失败（{}）：{}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let edges = validate_cargo_metadata(&metadata)
        .map_err(|error| format!("Cargo 分层检查失败：{error}"))?;
    for (source, dependency) in edges {
        println!("Cargo 允许依赖：{source} -> {dependency}");
    }
    Ok(())
}

fn validate_cargo_metadata(metadata: &Value) -> Result<BTreeSet<(String, String)>, String> {
    let member_ids = metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .ok_or_else(|| "metadata 缺少 workspace_members 数组".to_owned())?
        .iter()
        .map(|id| {
            id.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "workspace member id 不是字符串".to_owned())
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let packages = metadata
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| "metadata 缺少 packages 数组".to_owned())?;

    let mut package_names = BTreeMap::new();
    for package in packages {
        let id = required_string(package, "id")?;
        if !member_ids.contains(id) {
            continue;
        }
        let name = required_string(package, "name")?;
        package_names.insert(id.to_owned(), name.to_owned());
    }
    for name in package_names.values() {
        if !name.starts_with("yuki-") && !name.starts_with("panta-") {
            return Err(format!(
                "workspace crate 名必须属于 yuki-* 或 panta-*：{name}"
            ));
        }
    }
    if let Some(missing) = member_ids
        .iter()
        .find(|id| !package_names.contains_key(*id))
    {
        return Err(format!("workspace member 在 packages 中缺失：{missing}"));
    }
    let workspace_names = package_names.values().cloned().collect::<BTreeSet<_>>();
    let mut edges = BTreeSet::new();

    for package in packages {
        let id = required_string(package, "id")?;
        let Some(source) = package_names.get(id) else {
            continue;
        };
        let allowed = ALLOWED_RUST_EDGES
            .iter()
            .find_map(|(name, edges)| (*name == source).then_some(*edges))
            .ok_or_else(|| format!("workspace crate 未登记分层：{source}"))?;
        let dependencies = package
            .get("dependencies")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{source} 缺少 dependencies 数组"))?;
        for dependency in dependencies {
            let destination = required_string(dependency, "name")?;
            let kind = dependency
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("normal");
            if source.starts_with("yuki-") && destination.starts_with("panta-") {
                return Err(format!(
                    "平台 crate 不允许依赖领域 crate：{source} -> {destination}（{kind}）"
                ));
            }
            if matches!(
                source.as_str(),
                "panta-core" | "panta-file-exchange" | "panta-mesh" | "panta-dsl-core"
            ) && matches!(destination, "cxx" | "cxx-build")
            {
                return Err(format!(
                    "纯 Rust crate 不允许依赖 CXX：{source} -> {destination}（{kind}）"
                ));
            }
            if !workspace_names.contains(destination) {
                continue;
            }
            if !allowed.contains(&destination) {
                return Err(format!(
                    "禁止的 workspace 依赖边：{source} -> {destination}（{kind}）"
                ));
            }
            edges.insert((source.to_owned(), destination.to_owned()));
        }
    }
    Ok(edges)
}

fn required_string<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("metadata 字段 {key} 缺失或不是字符串"))
}

fn check_cmake_fixture() -> Result<(), Box<dyn Error>> {
    let cmake = panta_build::resolve_cmake(target_root())?;
    let script = repository_root()?.join("native/cmake/tests/check-layering.cmake");
    if !script.is_file() {
        return Err(format!("CMake layering fixture 不存在：{}", script.display()).into());
    }
    let mut command = Command::new(&cmake);
    command
        .arg(format!("-DCMAKE_COMMAND={}", cmake.display()))
        .arg(format!(
            "-DPANTA_FIXTURE_ROOT={}",
            target_root().join("panta-layering-fixtures").display()
        ))
        .arg("-P")
        .arg(&script)
        .current_dir(repository_root()?);
    run("CMake layering fixture", command)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::validate_cargo_metadata;

    #[test]
    fn accepts_registered_workspace_edges_and_ignores_external_dependencies() {
        let metadata = json!({
            "workspace_members": ["core-id", "mesh-id"],
            "packages": [
                {"id": "core-id", "name": "panta-core", "dependencies": [
                    {"name": "panta-mesh", "kind": null},
                    {"name": "serde", "kind": null}
                ]},
                {"id": "mesh-id", "name": "panta-mesh", "dependencies": []}
            ]
        });
        let result = validate_cargo_metadata(&metadata);
        assert!(
            result.is_ok(),
            "expected registered graph to pass: {result:?}"
        );
    }

    #[test]
    fn rejects_forbidden_workspace_edge_with_source_and_kind()
    -> Result<(), Box<dyn std::error::Error>> {
        let metadata = json!({
            "workspace_members": ["mesh-id", "core-id"],
            "packages": [
                {"id": "mesh-id", "name": "panta-mesh", "dependencies": [
                    {"name": "panta-core", "kind": "build"}
                ]},
                {"id": "core-id", "name": "panta-core", "dependencies": []}
            ]
        });
        let error = validate_cargo_metadata(&metadata);
        assert!(
            error.is_err(),
            "forbidden architecture edge unexpectedly passed"
        );
        let message = error.err().ok_or("expected forbidden architecture edge")?;
        assert!(message.contains("panta-mesh -> panta-core"));
        assert!(message.contains("build"));
        Ok(())
    }

    #[test]
    fn rejects_workspace_crate_missing_from_allowed_layer_table()
    -> Result<(), Box<dyn std::error::Error>> {
        let metadata = json!({
            "workspace_members": ["unknown-id"],
            "packages": [{"id": "unknown-id", "name": "panta-new-crate", "dependencies": []}]
        });
        let error = validate_cargo_metadata(&metadata);
        assert!(
            error.is_err(),
            "unregistered workspace crate unexpectedly passed"
        );
        let message = error.err().ok_or("expected unknown workspace crate")?;
        assert!(message.contains("panta-new-crate"));
        Ok(())
    }

    #[test]
    fn accepts_platform_external_dependencies_and_rejects_domain_dependencies()
    -> Result<(), Box<dyn std::error::Error>> {
        let valid = json!({"workspace_members":["platform","core","exchange"],"packages":[
            {"id":"platform","name":"yuki-platform","dependencies":[
                {"name":"rustix","kind":null,"optional":true},
                {"name":"windows-sys","kind":null,"optional":true,"target":"cfg(windows)"},
                {"name":"serde","kind":"build","target":"cfg(unix)"}
            ]},
            {"id":"core","name":"panta-core","dependencies":[{"name":"yuki-platform","kind":null}]},
            {"id":"exchange","name":"panta-file-exchange","dependencies":[{"name":"yuki-platform","kind":null}]}
        ]});
        validate_cargo_metadata(&valid).map_err(|error| error.to_owned())?;
        for dependency in [
            json!({"name":"panta-outside","kind":null}),
            json!({"name":"panta-outside","kind":"build"}),
            json!({"name":"panta-outside","kind":"dev"}),
            json!({"name":"panta-outside","kind":null,"optional":true}),
            json!({"name":"panta-outside","kind":null,"target":"cfg(unix)"}),
            json!({"name":"panta-outside","kind":"build","rename":"alias"}),
        ] {
            let invalid = json!({"workspace_members":["platform"],"packages":[{"id":"platform","name":"yuki-platform","dependencies":[dependency]}]});
            let error = match validate_cargo_metadata(&invalid) {
                Ok(_) => return Err("yuki-platform unexpectedly accepted a dependency".into()),
                Err(error) => error,
            };
            assert!(error.contains("yuki-platform -> panta-outside"), "{error}");
        }
        Ok(())
    }

    #[test]
    fn pure_rust_domains_reject_cxx_but_ffi_may_use_it() -> Result<(), Box<dyn std::error::Error>> {
        for source in [
            "panta-core",
            "panta-file-exchange",
            "panta-mesh",
            "panta-dsl-core",
        ] {
            let metadata = json!({"workspace_members":["source"],"packages":[{"id":"source","name":source,"dependencies":[{"name":"cxx-build","kind":"build"}]}]});
            let error = match validate_cargo_metadata(&metadata) {
                Ok(_) => return Err(format!("{source} unexpectedly accepted cxx-build").into()),
                Err(error) => error,
            };
            assert!(
                error.contains(source) && error.contains("cxx-build"),
                "{error}"
            );
        }
        let ffi = json!({"workspace_members":["ffi"],"packages":[{"id":"ffi","name":"panta-ffi","dependencies":[{"name":"cxx-build","kind":"build"}]}]});
        validate_cargo_metadata(&ffi).map_err(|error| error.to_owned())?;
        Ok(())
    }

    #[test]
    fn rejects_workspace_member_outside_reserved_namespaces()
    -> Result<(), Box<dyn std::error::Error>> {
        let metadata = json!({"workspace_members":["other"],"packages":[{"id":"other","name":"third-party","dependencies":[]}]});
        let error = match validate_cargo_metadata(&metadata) {
            Ok(_) => return Err("unexpectedly accepted unnamespaced workspace member".into()),
            Err(error) => error,
        };
        assert!(error.contains("third-party"));
        Ok(())
    }
}
