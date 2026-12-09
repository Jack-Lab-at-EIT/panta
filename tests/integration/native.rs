use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::process::Command;

#[test]
fn native_and_qml_suite_passes() -> Result<(), Box<dyn Error>> {
    let target_root = Path::new(env!("PANTA_TEST_TARGET_DIR"));
    let cmake = panta_build::resolve_cmake(Path::new(env!("PANTA_TEST_TARGET_DIR")))?;
    let native_dir = Path::new(env!("PANTA_TEST_NATIVE_DIR"));
    let build_type = env!("PANTA_TEST_BUILD_TYPE");
    let ctest_name = if cfg!(windows) { "ctest.exe" } else { "ctest" };
    let ctest = cmake.with_file_name(ctest_name);
    if !native_dir.is_dir() {
        return Err(format!("native 构建树不存在：{}", native_dir.display()).into());
    }
    if !ctest.is_file() {
        return Err(format!("ctest 不存在：{}", ctest.display()).into());
    }
    let native_env =
        panta_build::native_test_env(target_root, env!("PANTA_TEST_HOST"), native_dir)?;
    let ctest_command = || {
        let mut command = Command::new(&ctest);
        command
            .envs(native_env.iter().cloned())
            .current_dir(native_dir)
            .args(["-C", build_type]);
        command
    };

    let run_qml_lint = std::env::var("PANTA_TEST_QML_LINT")
        .map(|value| value != "false")
        .unwrap_or(true);
    if run_qml_lint {
        let status = Command::new(&cmake)
            .envs(native_env.iter().cloned())
            .args(["--build"])
            .arg(native_dir)
            .args(["--config", build_type, "--target", "all_qmllint"])
            .status()?;
        if !status.success() {
            return Err(format!("qmllint 失败（退出码 {:?}）", status.code()).into());
        }
    }

    let labels = std::env::var("PANTA_TEST_CTEST_LABELS")
        .ok()
        .filter(|labels| !labels.is_empty());
    let mut build_command = Command::new(&cmake);
    build_command
        .envs(native_env.iter().cloned())
        .args(["--build"])
        .arg(native_dir)
        .args(["--config", build_type]);
    if let Some(labels) = &labels {
        // all_qmllint 重配后可能有 GTest 缺少程序或 POST_BUILD 生成的清单。
        // 先重建占位项，避免它们因缺少标签被 CTest 静默排除。
        let missing_discovery = unbuilt_test_targets(ctest_command())?;
        if !missing_discovery.is_empty() {
            let status = Command::new(&cmake)
                .envs(native_env.iter().cloned())
                .args(["--build"])
                .arg(native_dir)
                .args(["--config", build_type, "--target"])
                .args(&missing_discovery)
                .status()?;
            if !status.success() {
                return Err(format!(
                    "恢复 GTest discovery 清单失败（退出码 {:?}）",
                    status.code()
                )
                .into());
            }
        }
        let targets = selected_test_targets(ctest_command(), native_dir, labels)?;
        if !targets.is_empty() {
            build_command.arg("--target").args(&targets);
        }
    } else {
        // 完整套件先构建 all，再由 CTest 枚举一次。
        build_command.args(["--target", "all"]);
    }
    let status = build_command.status()?;
    if !status.success() {
        return Err(format!("native test build 失败（退出码 {:?}）", status.code()).into());
    }

    let mut test = ctest_command();
    test.args(["--output-on-failure", "--no-tests=error"]);
    if let Some(labels) = labels {
        // PR CI 只运行影响闭包内的标签；本地未设置时仍执行完整 CTest。
        test.arg("-L").arg(labels);
    }
    let status = test.status()?;
    if !status.success() {
        return Err(format!("CTest 失败（退出码 {:?}）", status.code()).into());
    }
    Ok(())
}

/// 从未筛选的 CTest 清单找出尚未构建或发现的 GoogleTest target。
fn unbuilt_test_targets(mut ctest: Command) -> Result<Vec<String>, Box<dyn Error>> {
    let output = ctest.arg("--show-only=json-v1").output()?;
    if !output.status.success() {
        return Err(format!(
            "读取未筛选 CTest 清单失败（退出码 {:?}）：{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let tests = report["tests"]
        .as_array()
        .ok_or("CTest JSON 缺少 tests 数组")?;
    let mut targets = BTreeSet::new();
    for test in tests {
        let Some(name) = test["name"].as_str() else {
            continue;
        };
        if let Some(target) = unbuilt_target_from_name(name)? {
            targets.insert(target);
        }
    }
    Ok(targets.into_iter().collect())
}

fn unbuilt_target_from_name(name: &str) -> Result<Option<String>, String> {
    let Some(target) = name.strip_suffix("_NOT_BUILT") else {
        return Ok(None);
    };
    if target.starts_with("panta_")
        && target.ends_with("_test")
        && target
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        Ok(Some(target.to_owned()))
    } else {
        Err(format!("无法识别 CTest 未构建占位项：{name}"))
    }
}

/// 从 CTest 的已筛选清单提取实际可执行目标，避免为局部验证构建全部 native 测试。
fn selected_test_targets(
    mut ctest: Command,
    native_dir: &Path,
    labels: &str,
) -> Result<Vec<String>, Box<dyn Error>> {
    let output = ctest.args(["--show-only=json-v1", "-L", labels]).output()?;
    if !output.status.success() {
        return Err(format!(
            "读取受影响 CTest 清单失败（退出码 {:?}）：{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let tests = report["tests"]
        .as_array()
        .ok_or("CTest JSON 缺少 tests 数组")?;
    let mut targets = BTreeSet::new();
    for test in tests {
        let Some(arguments) = test["command"].as_array() else {
            continue;
        };
        for argument in arguments {
            if let Some(name) = argument
                .as_str()
                .and_then(|argument| native_test_target(argument, native_dir))
            {
                targets.insert(name.to_owned());
            }
        }
    }
    Ok(targets.into_iter().collect())
}

fn native_test_target<'a>(argument: &'a str, native_dir: &Path) -> Option<&'a str> {
    // CMake 4.4 PRE_TEST 通过 LaunchTest.cmake 的 -D TEST_EXECUTABLE=<path> 启动 GTest。
    let executable = Path::new(
        argument
            .strip_prefix("TEST_EXECUTABLE=")
            .unwrap_or(argument),
    );
    if !executable.starts_with(native_dir) {
        return None;
    }
    let name = executable.file_stem()?.to_str()?;
    (name.starts_with("panta_")
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_'))
    .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::{native_test_target, unbuilt_target_from_name};

    #[test]
    fn recognizes_direct_and_cmake_wrapped_native_test_targets() {
        let root = std::env::temp_dir();
        let native_dir = root.join("native with spaces").join("debug");
        let direct = native_dir.join("bridge/panta_bridge_settings_test");
        let discovered = native_dir.join("panta_bridge_project_view_model_test.exe");
        let outside = root.join("panta_other_test.exe");
        assert_eq!(
            native_test_target(&direct.to_string_lossy(), &native_dir),
            Some("panta_bridge_settings_test")
        );
        assert_eq!(
            native_test_target(
                &format!("TEST_EXECUTABLE={}", discovered.display()),
                &native_dir
            ),
            Some("panta_bridge_project_view_model_test")
        );
        assert_eq!(
            native_test_target(
                &format!("TEST_EXECUTABLE={}", outside.display()),
                &native_dir
            ),
            None
        );
    }

    #[test]
    fn recognizes_google_test_discovery_placeholders() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            unbuilt_target_from_name("panta_bridge_project_view_model_test_NOT_BUILT")?,
            Some("panta_bridge_project_view_model_test".into())
        );
        assert_eq!(unbuilt_target_from_name("Mesh.ValidatesInput")?, None);
        Ok(())
    }

    #[test]
    fn rejects_unknown_discovery_placeholder_names() {
        assert!(unbuilt_target_from_name("unknown_NOT_BUILT").is_err());
    }
}
