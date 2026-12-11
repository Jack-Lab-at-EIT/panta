use super::*;

#[test]
fn resolved_workspace_scope_excludes_external_packages() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let graph = cargo_graph(&root)?;
    let packages = graph.package_names();
    assert!(packages.contains("panta-tests"));
    assert!(packages.contains("panta-xtask"));
    assert!(!packages.contains("yuki-platform"));
    assert!(!packages.contains("yuki-xtask"));

    let plan = make_plan(&["crates/panta-core/src/lib.rs".into()], &root)?;
    assert!(plan.packages().is_subset(&packages));
    assert!(plan.rust_lint_packages.is_subset(&packages));
    Ok(())
}

#[test]
fn cargo_source_updates_preserve_full_rust_native_and_windows_selection()
-> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let workspace_packages = cargo_graph(&root)?.package_names();
    for path in ["Cargo.toml", "Cargo.lock"] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(
            plan.full && plan.windows_cargo_compilers,
            "{path}: {plan:?}"
        );
        assert!(plan.rust && plan.native && plan.qml, "{path}: {plan:?}");
        assert_eq!(plan.packages_l2, workspace_packages, "{path}: {plan:?}");
        assert_eq!(
            plan.rust_lint_packages, workspace_packages,
            "{path}: {plan:?}"
        );
        assert_eq!(plan.native_labels, all_native_labels(), "{path}: {plan:?}");
    }
    Ok(())
}

#[test]
fn clean_local_scope_is_a_noop_but_explicit_empty_ci_scope_fails_closed()
-> Result<(), Box<dyn Error>> {
    assert!(is_empty_local_change_set(&[], false));
    assert!(!is_empty_local_change_set(&[], true));
    assert!(!is_empty_local_change_set(
        &["crates/panta-core/src/lib.rs".into()],
        false
    ));
    let root = repository_root()?;
    assert!(make_plan(&[], &root)?.full);
    Ok(())
}

#[test]
fn windows_cargo_compilers_run_on_toolchain_inputs() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for input in [
        ".cargo/config.toml",
        "Cargo.lock",
        "crates/panta-build/src/compiler.rs",
        "crates/panta-xtask/Cargo.toml",
        "crates/panta-xtask/src/main.rs",
        "crates/panta-xtask/src/toolchain.rs",
    ] {
        let plan = make_plan(&[input.into()], &root)?;
        assert!(plan.windows_cargo_compilers, "{input}");
        assert!(plan.runner_tests || plan.rust || plan.full, "{input}");
    }
    for input in ["README.md", "qml/App.qml", "crates/panta-core/src/lib.rs"] {
        let plan = make_plan(&[input.into()], &root)?;
        assert!(!plan.windows_cargo_compilers, "{input}");
    }
    assert!(make_plan(&[], &root)?.windows_cargo_compilers);
    Ok(())
}

#[test]
fn local_scope_escalates_to_full_suite_when_impact_is_unknown() -> Result<(), Box<dyn Error>> {
    let plan = Plan {
        packages_l2: BTreeSet::from(["panta-core".into(), "panta-tests".into()]),
        full: true,
        ..Plan::default()
    };
    for scope in ["l1", "l2", "all"] {
        assert_eq!(
            selected_packages(scope, &plan)?,
            plan.packages(),
            "{scope} must not become a false-green partial run"
        );
        assert!(scope_runs_native(scope, &plan));
    }
    Ok(())
}

#[test]
fn documents_are_recognized_only_outside_code_and_test_roots() {
    assert!(is_document_path("ai-docs/task/120.md"));
    assert!(is_document_path("README.md"));
    assert!(!is_document_path("tests/fixtures/readme.md"));
    assert!(!is_document_path("native/foundation/README.md"));
    assert!(!is_document_path("ai-docs/unregistered-input.js"));
}

#[test]
fn prototype_input_runs_qml_tests_and_unknown_document_inputs_fail_closed()
-> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for input in [
        "prototypes/shell/shell.js",
        "prototypes/shell/imported-project/analysis.js",
        "prototypes/shell/imported-project/mesh-tool.js",
        "prototypes/shell/imported-project/mesh-revisions.js",
        "prototypes/shell/imported-project/project-settings.js",
        "prototypes/shell/open-project/import.js",
    ] {
        let prototype = make_plan(&[input.into()], &root)?;
        assert!(
            prototype.code && prototype.native && prototype.qml,
            "{input}"
        );
        assert!(prototype.native_labels.contains("qml"), "{input}");
        assert!(!prototype.full, "{input}");
    }
    let unknown = make_plan(&["ai-docs/unregistered-input.js".into()], &root)?;
    assert!(unknown.full && unknown.qml_lint && unknown.cpp_lint_all);
    Ok(())
}

#[test]
fn project_boundary_modules_and_shared_qt_support_select_their_consumers()
-> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for input in [
        "crates/panta-core/src/project/command_job.rs",
        "crates/panta-core/src/project/activation_result.rs",
        "crates/panta-core/src/project/import_volume_mesh.rs",
        "crates/panta-ffi/src/project_operation.rs",
        "crates/panta-ffi/src/volume_mesh.rs",
        "crates/panta-ffi/src/display.rs",
        "crates/panta-ffi/src/native_import.rs",
        "crates/panta-ffi/src/step_import.rs",
    ] {
        let plan = make_plan(&[input.into()], &root)?;
        assert!(plan.rust && plan.native, "{input}");
        assert!(plan.native_labels.contains("bridge"), "{input}");
        assert!(plan.native_labels.contains("qml"), "{input}");
        assert!(plan.packages_l2.contains("panta-launcher"), "{input}");
    }
    for input in [
        "tests/support/qt/project_operation_helpers.hpp",
        "tests/support/qt/mesh_frame_tracker.hpp",
    ] {
        let support = make_plan(&[input.into()], &root)?;
        assert!(support.full && support.qml, "{input}");
        assert!(support.native_labels.contains("bridge"), "{input}");
        assert!(support.native_labels.contains("visualization"), "{input}");
    }
    Ok(())
}

#[test]
fn native_analysis_follows_build_and_generated_header_inputs() {
    for input in [
        "qml/CMakeLists.txt",
        "native/cmake/sdk-provision.cmake",
        "native/removed_header.hpp",
        "crates/panta-ffi/src/lib.rs",
        "crates/panta-ffi/src/platform_bridge.rs",
        "crates/panta-ffi/Cargo.toml",
        "crates/launcher/build.rs",
        "crates/panta-build/src/assets.rs",
    ] {
        let scope = native_scope_for_paths(&[input.into()]);
        if is_cmake_path(input) {
            assert!(
                scope == NativeLintScope::All,
                "CMake changes must lint every native translation unit: {input}"
            );
        } else {
            assert_eq!(scope, NativeLintScope::All, "{input}");
        }
    }
    let source = "native/qt-adapter/src/window_chrome_macos.mm";
    assert_eq!(
        native_scope_for_paths(&[source.into()]),
        NativeLintScope::Sources(BTreeSet::from([source.into()]))
    );
    assert!(native_scope_for_paths(&["crates/panta-core/src/project.rs".into()]).is_empty());
    assert!(native_scope_for_paths(&["qml/App.qml".into()]).is_empty());
}

#[test]
fn window_chrome_adapter_changes_select_qt_adapter_consumers() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for input in [
        "native/qt-adapter/src/window_chrome.cpp",
        "native/qt-adapter/src/window_chrome_macos.mm",
        "native/qt-adapter/include/panta/qt_adapter/window_chrome.hpp",
        "tests/cpp/qt-adapter/window_chrome_test.cpp",
    ] {
        let plan = make_plan(&[input.into()], &root)?;
        assert!(plan.native, "{input}: {plan:?}");
        assert!(
            plan.native_labels.contains("qt-adapter"),
            "{input}: {plan:?}"
        );
        assert!(plan.native_labels.contains("app"), "{input}: {plan:?}");
        assert!(!plan.full, "{input}: {plan:?}");
    }
    let cmake = make_plan(&["native/qt-adapter/CMakeLists.txt".into()], &root)?;
    assert!(
        cmake.cmake && cmake.layering && cmake.cpp_lint_all,
        "{cmake:?}"
    );
    assert!(cmake.native_labels.contains("qt-adapter"), "{cmake:?}");
    assert!(cmake.native_labels.contains("app"), "{cmake:?}");
    assert!(!cmake.full, "{cmake:?}");

    let layering = make_plan(&["native/cmake/layering.cmake".into()], &root)?;
    assert!(layering.cmake && layering.layering && layering.cpp_lint_all);
    assert!(
        layering.full,
        "shared CMake boundary must select the full native scope"
    );
    Ok(())
}

#[test]
fn label_regex_is_anchored_and_deterministic() {
    let labels = BTreeSet::from(["qml".into(), "bridge".into()]);
    assert_eq!(label_regex(&labels), "^(bridge|qml)$");
}

#[test]
fn retired_rust_foundation_path_falls_back_to_full_scope() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let plan = make_plan(&["crates/panta-foundation/Cargo.toml".into()], &root)?;
    assert!(plan.full);
    assert!(!plan.packages().contains("yuki-platform"));
    assert!(!plan.rust_lint_packages.contains("yuki-platform"));
    Ok(())
}

#[test]
fn removed_local_platform_paths_fall_back_conservatively() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "crates/yuki-platform/src/lib.rs",
        "crates/yuki-platform/Cargo.toml",
        "crates/yuki-platform/tests/crash_handler.rs",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(
            plan.full && plan.rust && plan.native && plan.qml,
            "{path}: {plan:?}"
        );
        assert!(
            !plan.packages().contains("yuki-platform"),
            "{path}: {plan:?}"
        );
    }
    Ok(())
}

#[test]
fn xtask_manifest_and_source_route_to_panta_xtask() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let native_manifest = make_plan(&["tests/Cargo.toml".into()], &root)?;
    assert!(!native_manifest.full);
    assert_eq!(
        native_manifest.packages_l1,
        BTreeSet::from(["panta-tests".into()])
    );
    assert!(native_manifest.native && native_manifest.rust);
    assert_eq!(native_manifest.native_labels, all_native_labels());

    let manifest = make_plan(&["crates/panta-xtask/Cargo.toml".into()], &root)?;
    assert!(!manifest.full);
    assert_eq!(manifest.packages_l1, BTreeSet::from(["panta-xtask".into()]));
    assert_eq!(manifest.rust_format_packages, manifest.packages_l1);
    assert!(manifest.layering && manifest.rust && manifest.runner_tests);

    let source = make_plan(&["crates/panta-xtask/src/toolchain.rs".into()], &root)?;
    assert!(!source.full);
    assert_eq!(source.packages_l1, BTreeSet::from(["panta-xtask".into()]));
    assert_eq!(source.rust_format_packages, source.packages_l1);
    assert!(source.runner_tests && source.rust);
    assert!(!source.layering);
    Ok(())
}

#[test]
fn file_exchange_rename_selects_consumers_and_retired_paths_fall_back() -> Result<(), Box<dyn Error>>
{
    let root = repository_root()?;
    for path in [
        "crates/panta-file-exchange/src/export/vtu.rs",
        "crates/panta-file-exchange/src/parser.rs",
        "crates/panta-file-exchange/src/import/stl.rs",
        "crates/panta-file-exchange/src/import/stl/tests.rs",
        "crates/panta-file-exchange/src/parser/stl.rs",
        "crates/panta-file-exchange/src/parser/step.rs",
        "crates/panta-file-exchange/src/parser/geometry.rs",
        "crates/panta-file-exchange/src/parser/vtu.rs",
        "crates/panta-file-exchange/src/import/parser/vtu.rs",
        "crates/panta-file-exchange/src/vtu.rs",
    ] {
        let new = make_plan(&[path.into()], &root)?;
        assert!(!new.full, "{path}");
        assert_eq!(
            new.packages_l1,
            BTreeSet::from(["panta-file-exchange".into()])
        );
        assert_eq!(new.rust_format_packages, new.packages_l1);
        for name in ["panta-core", "panta-ffi", "panta-launcher", "panta-cli"] {
            assert!(new.packages_l2.contains(name), "{path}: {name}");
            assert!(new.rust_lint_packages.contains(name), "{path}: {name}");
        }
        for label in ["bridge", "mesh-cli", "qml"] {
            assert!(new.native_labels.contains(label), "{path}: {label}");
        }
    }
    let deleted = make_plan(&["crates/panta-import/src/lib.rs".into()], &root)?;
    assert!(deleted.full);
    assert_eq!(deleted.native_labels, all_native_labels());

    let ui = make_plan(
        &["native/bridge/src/file_export_controller.hpp".into()],
        &root,
    )?;
    assert!(ui.qml_lint);
    assert!(ui.native_labels.contains("qml"));
    Ok(())
}

#[test]
fn cli_changes_select_the_cli_package_and_core_changes_select_cli_consumer()
-> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let cli = make_plan(&["crates/panta-cli/src/main.rs".into()], &root)?;
    assert!(cli.packages_l1.contains("panta-cli"));
    assert!(cli.packages_l2.is_empty());
    assert!(!cli.native);

    let cli_test = make_plan(&["tests/rust/cli.rs".into()], &root)?;
    assert!(cli_test.packages_l1.contains("panta-cli"), "{cli_test:?}");
    assert!(cli_test.packages_l2.is_empty());

    let core = make_plan(&["crates/panta-core/src/project/service.rs".into()], &root)?;
    assert!(core.packages_l1.contains("panta-core"));
    assert!(core.packages_l2.contains("panta-cli"));
    assert!(!core.full);
    Ok(())
}

#[test]
fn rust_performance_sources_select_their_registered_cargo_packages() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for (path, package) in [
        (
            "tests/performance/cpu/dsl_core_criterion.rs",
            "panta-dsl-core",
        ),
        (
            "tests/performance/cpu/core_workspace_criterion.rs",
            "panta-core",
        ),
        (
            "tests/performance/cpu/vtu_field_performance.rs",
            "panta-core",
        ),
        (
            "tests/performance/cpu/mesh_performance.rs",
            "panta-file-exchange",
        ),
    ] {
        assert!(is_rust_package_path(path), "{path}");
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.rust, "{path}");
        assert!(plan.packages_l1.contains(package), "{plan:?}");
        assert!(!plan.full, "{path} should stay package-scoped");
    }
    assert!(!is_rust_package_path("tests/performance/cpu/example.cpp"));
    Ok(())
}

#[test]
fn ffi_changes_select_mesh_consumers() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "crates/panta-ffi/Cargo.toml",
        "crates/panta-ffi/src/ffi_support.cc",
        "crates/panta-ffi/include/panta/ffi.hpp",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.packages_l1.contains("panta-ffi"), "{path}");
        assert!(plan.native, "{path}");
        assert!(plan.native_labels.contains("mesh"), "{path}");
    }
    Ok(())
}

#[test]
fn mesh_worker_changes_select_geometry_and_cli_tests() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let plan = make_plan(&["native/mesh/src/worker_entry.cpp".into()], &root)?;
    assert!(plan.native_labels.contains("geometry"), "{plan:?}");
    assert!(plan.native_labels.contains("mesh-cli"), "{plan:?}");
    assert!(!plan.full, "{plan:?}");
    Ok(())
}

#[test]
fn dsl_build_dependency_selects_native_translation_tests() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let plan = make_plan(&["crates/panta-dsl-core/Cargo.toml".into()], &root)?;
    assert!(plan.packages_l1.contains("panta-dsl-core"));
    assert!(plan.packages_l2.contains("panta-launcher"));
    assert!(plan.native_labels.contains("i18n"));
    assert!(plan.native_labels.contains("qt-adapter"));
    Ok(())
}

#[test]
fn theme_sources_select_core_consumers_and_qml_tests() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "qml/Themes/gui-default.pa",
        "qml/Themes/dark.pa",
        "qml/Themes/light.pa",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.rust, "{plan:?}");
        assert!(plan.packages_l1.contains("panta-core"), "{plan:?}");
        assert!(plan.packages_l2.contains("panta-ffi"), "{plan:?}");
        assert!(plan.native && plan.qml, "{plan:?}");
        assert!(plan.native_labels.contains("bridge"), "{plan:?}");
        assert!(plan.native_labels.contains("qml"), "{plan:?}");
        assert!(!plan.full, "{plan:?}");
    }
    Ok(())
}

#[test]
fn full_fallback_paths_schedule_every_domain() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        Some("native/CMakeLists.txt"),
        Some("unregistered/new-area/file.rs"),
        Some("crates/launcher/build.rs"),
        None,
    ] {
        let paths = path.map(|path| vec![path.into()]).unwrap_or_default();
        let plan = make_plan(&paths, &root)?;
        assert!(plan.full, "{path:?} must select the full suite");
        assert!(plan.code, "{path:?} must schedule code checks");
        assert!(plan.cargo_deps, "{path:?} must schedule dependency checks");
        assert!(
            plan.rust && plan.native && plan.qml,
            "{path:?} must schedule all domains"
        );
        assert_eq!(plan.packages_l1.len(), 0);
        assert_eq!(
            plan.packages_l2.len(),
            cargo_graph(&root)?.package_names().len()
        );
        assert_eq!(plan.native_labels, all_native_labels());
    }
    Ok(())
}

#[test]
fn public_rust_build_inputs_expand_quality_together_with_tests() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "crates/launcher/build.rs",
        "crates/panta-build/src/assets.rs",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.full, "{path}");
    }
    Ok(())
}

#[test]
fn gmsh_recipe_only_change_checks_rust_and_native_sdk_consumers() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let paths = ["native/mesh/gmsh-recipe.json".into()];
    let plan = make_plan(&paths, &root)?;
    assert!(plan.full && plan.rust && plan.cmake && plan.layering && plan.native);
    assert!(plan.rust_lint_packages.contains("panta-core"));
    assert!(plan.packages_l2.contains("panta-launcher"));
    assert!(plan.native_labels.contains("build"));
    assert!(plan.native_labels.contains("mesh-cli"));
    assert_eq!(native_scope_for_paths(&paths), NativeLintScope::All);
    Ok(())
}

#[test]
fn native_module_change_selects_registered_label_closure() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let plan = make_plan(&["native/geometry/src/adapter.cpp".into()], &root)?;
    assert!(!plan.full);
    assert_eq!(
        plan.native_labels,
        BTreeSet::from([
            "geometry".into(),
            "mesh".into(),
            "ffi".into(),
            "bridge".into(),
            "app".into(),
            "mesh-cli".into(),
            "qml".into(),
        ])
    );
    Ok(())
}

#[test]
fn step_mesh_changes_select_cli_round_trip() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "native/app/mesh_commands.cpp",
        "native/geometry/src/occt/step_reader.cpp",
        "native/geometry/src/occt/step_layers.cpp",
        "native/geometry/src/occt/geometry_asset.cpp",
        "native/geometry/src/occt/iges_reader.cpp",
        "native/geometry/src/occt/shape_repository.cpp",
        "native/mesh/src/worker_entry.cpp",
        "crates/panta-core/src/project/step_mesh.rs",
        "crates/panta-ffi/src/step_mesh.rs",
        "crates/panta-mesh/src/tet_quality.rs",
        "tests/cpp/app/mesh_commands_test.cpp",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.native_labels.contains("mesh-cli"), "{path}: {plan:?}");
    }
    Ok(())
}

#[test]
fn native_test_support_build_changes_select_cpp_and_qml_consumers() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for (path, labels) in [
        (
            "native/visualization/CMakeLists.txt",
            &["app", "bridge", "qml", "visualization"][..],
        ),
        ("native/bridge/CMakeLists.txt", &["app", "bridge", "qml"]),
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.cmake && plan.layering && plan.cpp_lint_all, "{path}");
        assert!(scope_runs_native("l2", &plan), "{path}");
        assert_eq!(
            plan.native_labels,
            labels.iter().map(|label| (*label).to_owned()).collect(),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn tool_configs_expand_only_their_own_quality_scope() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let clang_format = make_plan(&[".clang-format".into()], &root)?;
    assert!(!clang_format.full);
    assert!(clang_format.cpp_format_all);
    assert!(!clang_format.cpp_lint && !clang_format.qml_lint);

    let cmake = make_plan(&["native/CMakeLists.txt".into()], &root)?;
    assert!(cmake.cmake && cmake.layering);
    assert!(cmake.cpp_lint && cmake.cpp_lint_all);
    assert!(!cmake.qml_lint);

    for path in ["qml/CMakeLists.txt", "native/cmake/sdk-provision.cmake"] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.cmake && plan.layering, "{path}: {plan:?}");
        assert!(plan.cpp_lint && plan.cpp_lint_all, "{path}: {plan:?}");
    }

    for path in [".clang-tidy", "tests/cpp/geometry/.clang-tidy"] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.cpp_lint && plan.cpp_lint_all, "{path}: {plan:?}");
        assert!(!plan.full && !plan.qml_lint, "{path}: {plan:?}");
    }

    let cmake_format = make_plan(&[".cmake-format.py".into()], &root)?;
    assert!(cmake_format.cmake_lint_all && cmake_format.cmake_format_all);
    assert!(cmake_format.layering);
    assert!(!cmake_format.cpp_lint && !cmake_format.cpp_format_all);
    assert!(!cmake_format.full);

    let cargo_config = make_plan(&["Cargo.toml".into()], &root)?;
    assert!(cargo_config.full && cargo_config.cpp_lint_all && cargo_config.qml_lint);
    Ok(())
}

#[test]
fn runner_build_and_layering_inputs_select_only_their_required_checks() -> Result<(), Box<dyn Error>>
{
    let root = repository_root()?;

    let build_module = make_plan(&["crates/panta-xtask/src/build.rs".into()], &root)?;
    assert!(
        build_module.runner_tests && build_module.native,
        "{build_module:?}"
    );
    assert_eq!(
        build_module.packages_l1,
        BTreeSet::from(["panta-xtask".into()])
    );
    assert_eq!(build_module.native_labels, all_native_labels());
    assert!(!build_module.full, "{build_module:?}");

    let build = make_plan(&["crates/panta-xtask/build.rs".into()], &root)?;
    assert!(
        build.runner_tests && build.windows_cargo_compilers,
        "{build:?}"
    );
    assert_eq!(build.packages_l1, BTreeSet::from(["panta-xtask".into()]));
    assert!(build.packages_l2.is_empty());
    assert!(!build.full, "{build:?}");

    let layering = make_plan(&["crates/panta-xtask/src/layering.rs".into()], &root)?;
    assert!(layering.runner_tests && layering.layering, "{layering:?}");
    assert_eq!(layering.packages_l1, BTreeSet::from(["panta-xtask".into()]));
    assert!(layering.packages_l2.is_empty());
    assert!(!layering.native && !layering.full, "{layering:?}");
    Ok(())
}

#[test]
fn runner_and_ci_router_changes_do_not_expand_to_application_tests() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "crates/panta-xtask/src/test_scope.rs",
        "crates/panta-xtask/src/main.rs",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.rust && plan.runner_tests, "{path}: {plan:?}");
        assert!(plan.packages_l1.contains("panta-xtask"), "{path}: {plan:?}");
        assert!(plan.packages_l2.is_empty(), "{path}: {plan:?}");
        assert!(!plan.full && !plan.native && !plan.qml, "{path}: {plan:?}");
        assert_eq!(
            plan.rust_format_packages,
            BTreeSet::from(["panta-xtask".into()]),
            "{path}: {plan:?}"
        );
    }
    for path in [
        ".github/workflows/ci.yml",
        ".github/actions/changed-paths/action.yml",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(plan.runner_tests, "{path}: {plan:?}");
        assert!(!plan.code && !plan.rust && !plan.full, "{path}: {plan:?}");
        assert!(plan.rust_lint_packages.is_empty(), "{path}: {plan:?}");
    }
    Ok(())
}

#[test]
fn qml_test_sources_and_shared_headers_select_cpp_checks() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let source = "tests/qml/analysis_panel_test.cpp";
    for (path, scope) in [
        (
            source,
            NativeLintScope::Sources(BTreeSet::from([source.into()])),
        ),
        (
            "tests/qml/qml_component_test_helpers.hpp",
            NativeLintScope::All,
        ),
    ] {
        let paths = [path.to_owned()];
        let plan = make_plan(&paths, &root)?;
        assert!(plan.cpp && plan.cpp_lint, "{path}: {plan:?}");
        assert_eq!(native_scope_for_paths(&paths), scope);
        assert_eq!(
            plan.native_labels,
            BTreeSet::from(["bridge".into(), "qml".into()])
        );
    }
    let qml = make_plan(&["qml/App.qml".into()], &root)?;
    assert!(!qml.cpp && !qml.cpp_lint);
    Ok(())
}

#[test]
fn qml_lint_follows_qml_and_bridge_inputs_only() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    for path in [
        "qml/App.qml",
        "tests/qml/theme_component_test.qml",
        "prototypes/shell/shell.js",
        "crates/panta-ffi/src/lib.rs",
        "crates/panta-ffi/src/platform_bridge.rs",
        "crates/panta-core/src/theme_schema.rs",
        "native/app/theme_view_model.hpp",
        "native/app/edit_command_router.hpp",
        "native/bridge/src/project_view_model.hpp",
        "qml/Panels/Sidebar/MeshLogsTree.qml",
        "native/bridge/src/settings.hpp",
        "native/bridge/src/import_interaction_controller.hpp",
        "native/bridge/src/vtu_result_controller.hpp",
        "native/visualization/include/panta/visualization/cae_viewport.hpp",
    ] {
        assert!(make_plan(&[path.into()], &root)?.qml_lint, "{path}");
    }
    for path in [
        "crates/panta-core/src/project/service.rs",
        "native/i18n/qm_catalog.cpp",
        "qml/Themes/dark.pa",
        "native/app/document_path_adapter.hpp",
    ] {
        assert!(!make_plan(&[path.into()], &root)?.qml_lint, "{path}");
    }
    Ok(())
}

#[test]
fn empty_and_unknown_inputs_request_complete_quality_and_test_ranges() -> Result<(), Box<dyn Error>>
{
    let root = repository_root()?;
    for paths in [vec![], vec!["new-area/unknown.rs".into()]] {
        let plan = make_plan(&paths, &root)?;
        assert!(plan.full && plan.code, "{paths:?}: {plan:?}");
        assert!(plan.rust && plan.native && plan.qml, "{paths:?}: {plan:?}");
        assert!(
            plan.cpp_lint_all
                && plan.cpp_format_all
                && plan.cmake_lint_all
                && plan.cmake_format_all
                && plan.qml_lint
                && plan.layering,
            "{paths:?}: {plan:?}"
        );
        assert_eq!(
            plan.rust_format_packages.len(),
            cargo_graph(&root)?.package_names().len()
        );
        assert_eq!(
            plan.rust_lint_packages.len(),
            cargo_graph(&root)?.package_names().len()
        );
    }
    Ok(())
}

#[test]
fn vtk_viewport_subdirectories_select_visualization_consumers() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let labels = BTreeSet::from([
        "visualization".into(),
        "bridge".into(),
        "app".into(),
        "qml".into(),
    ]);
    for path in [
        "native/visualization/src/vtk/viewport/vtk_viewport.cpp",
        "native/visualization/src/vtk/platform/vtk_native_surface_wayland.cpp",
        "native/visualization/src/vtk/platform/vtk_viewport_wayland_input.cpp",
        "native/visualization/src/vtk/platform/vtk_native_surface.mm",
        "native/visualization/src/vtk/scene/surface_mesh.cpp",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(
            !plan.full && plan.native && plan.cpp && plan.cpp_lint,
            "{path}"
        );
        assert_eq!(plan.native_labels, labels, "{path}");
        assert!(plan.packages_l1.is_empty(), "{path}");
    }
    Ok(())
}

#[test]
fn vtk_io_changes_select_vtk_io_and_downstream_native_labels() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let labels = BTreeSet::from([
        "vtk-io".into(),
        "visualization".into(),
        "bridge".into(),
        "app".into(),
        "qml".into(),
    ]);
    for path in [
        "native/vtk-io/src/xml_grid_import.cpp",
        "tests/cpp/vtk-io/vtp_import_test.cpp",
    ] {
        let plan = make_plan(&[path.into()], &root)?;
        assert!(
            !plan.full && plan.native && plan.cpp && plan.cpp_lint,
            "{path}"
        );
        assert_eq!(plan.native_labels, labels, "{path}");
    }
    for path in [
        "tests/fixtures/vtk-io/README.md",
        "tests/fixtures/vtk-io/indexed_surface.vtp",
        "tests/fixtures/vtk-io/partitioned/partitioned-surface.pvtp",
        "tests/fixtures/vtk-io/partitioned/partitioned-volume.pvtu",
        "tests/fixtures/vtk-io/partitioned/volume-0.vtu",
    ] {
        let fixture = make_plan(&[path.into()], &root)?;
        assert!(fixture.native && !fixture.full && !fixture.rust, "{path}");
        assert_eq!(fixture.native_labels, labels, "{path}");
    }
    Ok(())
}
