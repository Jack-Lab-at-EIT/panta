//! Rust 与 CMake 仓库内依赖边的架构 lint。

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::process::Command;

use yuki_xtask::metadata::WorkspaceMetadata;
use yuki_xtask::paths::Project;

use crate::build::prepare_native_quality;
use crate::command::run;
use crate::paths::{repository_root, target_root};

const ALLOWED_RUST_EDGES: &[(&str, &[&str])] = &[
    ("panta-build", &[]),
    ("panta-dsl-core", &[]),
    ("panta-mesh", &[]),
    ("panta-file-exchange", &["panta-mesh"]),
    ("panta-dslc", &["panta-dsl-core"]),
    (
        "panta-core",
        &["panta-file-exchange", "panta-mesh", "panta-dsl-core"],
    ),
    ("panta-ffi", &["panta-core", "panta-mesh", "panta-build"]),
    (
        "panta-launcher",
        &["panta-ffi", "panta-build", "panta-dsl-core"],
    ),
    ("panta-cli", &["panta-core"]),
    ("panta-tests", &["panta-build"]),
    ("panta-xtask", &["panta-build"]),
];

const EXTERNAL_PRODUCT_EDGES: &[(&str, &[&str])] = &[
    (
        "yuki-platform",
        &[
            "panta-build",
            "panta-file-exchange",
            "panta-core",
            "panta-ffi",
            "panta-launcher",
            "panta-xtask",
        ],
    ),
    ("yuki-xtask", &["panta-build", "panta-xtask"]),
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
    let project = Project::from_root(root.to_path_buf())?;
    // 完成锁定的全特性解析后，再解析工作区成员。
    let metadata = WorkspaceMetadata::load_no_deps_locked(&project)?;
    let edges = validate_workspace_metadata(&metadata)
        .map_err(|error| format!("Cargo 分层检查失败：{error}"))?;
    for (source, dependency) in edges {
        println!("Cargo 允许依赖：{source} -> {dependency}");
    }
    Ok(())
}

fn validate_workspace_metadata(
    metadata: &WorkspaceMetadata,
) -> Result<BTreeSet<(String, String)>, String> {
    let package_names = metadata
        .packages
        .iter()
        .map(|package| (package.id.as_str(), package.name.as_str()))
        .collect::<BTreeMap<_, _>>();
    for name in package_names.values() {
        if !name.starts_with("yuki-") && !name.starts_with("panta-") {
            return Err(format!(
                "workspace crate 名必须属于 yuki-* 或 panta-*：{name}"
            ));
        }
    }
    let workspace_names = package_names.values().cloned().collect::<BTreeSet<_>>();
    let mut edges = BTreeSet::new();

    for package in &metadata.packages {
        let source = package.name.as_str();
        let allowed = ALLOWED_RUST_EDGES
            .iter()
            .find_map(|(name, edges)| (*name == source).then_some(*edges))
            .ok_or_else(|| format!("workspace crate 未登记分层：{source}"))?;
        for dependency in &package.dependencies {
            let destination = dependency.name.as_str();
            let kind = dependency.kind.as_deref().unwrap_or("normal");
            if source.starts_with("yuki-") && destination.starts_with("panta-") {
                return Err(format!(
                    "平台 crate 不允许依赖领域 crate：{source} -> {destination}（{kind}）"
                ));
            }
            if matches!(
                source,
                "panta-core" | "panta-file-exchange" | "panta-mesh" | "panta-dsl-core"
            ) && matches!(destination, "cxx" | "cxx-build")
            {
                return Err(format!(
                    "纯 Rust crate 不允许依赖 CXX：{source} -> {destination}（{kind}）"
                ));
            }
            if let Some(consumers) = EXTERNAL_PRODUCT_EDGES
                .iter()
                .find_map(|(name, consumers)| (*name == destination).then_some(*consumers))
            {
                if !consumers.contains(&source) {
                    return Err(format!(
                        "禁止的外部产品依赖：{source} -> {destination}（{kind}）"
                    ));
                }
                if dependency.path.is_some()
                    || !is_yuki_kit_git_source(dependency.source.as_deref())
                {
                    return Err(format!(
                        "外部产品依赖必须来自 yuki-kit Git 源：{source} -> {destination}"
                    ));
                }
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

fn is_yuki_kit_git_source(source: Option<&str>) -> bool {
    source.is_some_and(|source| {
        source
            .strip_prefix("git+https://github.com/Jack-Lab-at-EIT/yuki-kit?rev=")
            .is_some_and(|revision| {
                !revision
                    .split(['&', '#'])
                    .next()
                    .unwrap_or_default()
                    .is_empty()
            })
    })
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
    use yuki_xtask::metadata::parse_workspace_metadata;

    use super::validate_workspace_metadata;

    fn validate(metadata: &serde_json::Value) -> Result<(), String> {
        let mut metadata = metadata.clone();
        for package in metadata["packages"].as_array_mut().into_iter().flatten() {
            let id = package["id"].as_str().unwrap_or("member");
            package["manifest_path"] = format!("/workspace/{id}/Cargo.toml").into();
        }
        let parsed = parse_workspace_metadata(&metadata)?;
        validate_workspace_metadata(&parsed).map(|_| ())
    }

    fn rejected(
        metadata: &serde_json::Value,
        context: &str,
    ) -> Result<String, Box<dyn std::error::Error>> {
        match validate(metadata) {
            Ok(()) => Err(context.to_owned().into()),
            Err(error) => Ok(error),
        }
    }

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
        let result = validate(&metadata);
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
        let error = validate(&metadata);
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
        let error = validate(&metadata);
        assert!(
            error.is_err(),
            "unregistered workspace crate unexpectedly passed"
        );
        let message = error.err().ok_or("expected unknown workspace crate")?;
        assert!(message.contains("panta-new-crate"));
        Ok(())
    }

    #[test]
    fn accepts_only_allowlisted_yuki_kit_external_product_edges()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = "git+https://github.com/Jack-Lab-at-EIT/yuki-kit?rev=some-pin#resolved-commit";
        let valid = json!({"workspace_members":["core","exchange","build","xtask"],"packages":[
            {"id":"core","name":"panta-core","dependencies":[{"name":"yuki-platform","source":source,"kind":null}]},
            {"id":"exchange","name":"panta-file-exchange","dependencies":[{"name":"yuki-platform","source":source,"kind":null}]},
            {"id":"build","name":"panta-build","dependencies":[{"name":"yuki-xtask","source":source,"kind":null}]},
            {"id":"xtask","name":"panta-xtask","dependencies":[
                {"name":"yuki-platform","source":source,"kind":null},
                {"name":"yuki-xtask","source":source,"kind":null}
            ]}
        ]});
        validate(&valid).map_err(|error| error.to_owned())?;

        let forbidden_consumer = json!({"workspace_members":["core"],"packages":[
            {"id":"core","name":"panta-core","dependencies":[{"name":"yuki-xtask","source":source,"kind":"build"}]}
        ]});
        let error = rejected(
            &forbidden_consumer,
            "yuki-xtask must be limited to engineering tools",
        )?;
        assert!(error.contains("panta-core -> yuki-xtask"), "{error}");

        let forbidden_platform_consumer = json!({"workspace_members":["cli"],"packages":[
            {"id":"cli","name":"panta-cli","dependencies":[{"name":"yuki-platform","source":source,"kind":null}]}
        ]});
        let error = rejected(
            &forbidden_platform_consumer,
            "yuki-platform consumers must stay on the existing allowlist",
        )?;
        assert!(error.contains("panta-cli -> yuki-platform"), "{error}");

        let local_source = json!({"workspace_members":["xtask"],"packages":[
            {"id":"xtask","name":"panta-xtask","dependencies":[{"name":"yuki-xtask","path":"/workspace/yuki-kit","kind":null}]}
        ]});
        let error = rejected(
            &local_source,
            "external product edge must retain its Git source",
        )?;
        assert!(error.contains("yuki-kit Git 源"), "{error}");

        let unrelated_git_source = json!({"workspace_members":["xtask"],"packages":[
            {"id":"xtask","name":"panta-xtask","dependencies":[{"name":"yuki-xtask","source":"git+https://example.com/unrelated?rev=some-pin#resolved-commit","kind":null}]}
        ]});
        let error = rejected(
            &unrelated_git_source,
            "external product edge must come from the yuki-kit repository",
        )?;
        assert!(error.contains("yuki-kit Git 源"), "{error}");

        let alias = json!({"workspace_members":["xtask"],"packages":[
            {"id":"xtask","name":"panta-xtask","dependencies":[{"name":"serde","rename":"yuki-xtask","source":source,"kind":null}]}
        ]});
        validate(&alias).map_err(|error| error.to_owned())?;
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
            let error = match validate(&metadata) {
                Ok(_) => return Err(format!("{source} unexpectedly accepted cxx-build").into()),
                Err(error) => error,
            };
            assert!(
                error.contains(source) && error.contains("cxx-build"),
                "{error}"
            );
        }
        let ffi = json!({"workspace_members":["ffi"],"packages":[{"id":"ffi","name":"panta-ffi","dependencies":[{"name":"cxx-build","kind":"build"}]}]});
        validate(&ffi).map_err(|error| error.to_owned())?;
        Ok(())
    }

    #[test]
    fn rejects_workspace_member_outside_reserved_namespaces()
    -> Result<(), Box<dyn std::error::Error>> {
        let metadata = json!({"workspace_members":["other"],"packages":[{"id":"other","name":"third-party","dependencies":[]}]});
        let error = match validate(&metadata) {
            Ok(_) => return Err("unexpectedly accepted unnamespaced workspace member".into()),
            Err(error) => error,
        };
        assert!(error.contains("third-party"));
        Ok(())
    }
}
