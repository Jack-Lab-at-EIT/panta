//! 平台 sanitizer 矩阵、构建目录、子进程环境与已登记排除。

use std::error::Error;
use std::path::Path;
use std::process::Command;

use crate::build::run_ctest_in;
use crate::command::run;
use crate::paths::{repository_root, target_root};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SanitizerProfile {
    Address,
    AddressUndefined,
    Thread,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SanitizerPlatform {
    Linux,
    MacOs,
    Windows,
}

const fn sanitizer_platform() -> SanitizerPlatform {
    if cfg!(windows) {
        SanitizerPlatform::Windows
    } else if cfg!(target_os = "macos") {
        SanitizerPlatform::MacOs
    } else {
        SanitizerPlatform::Linux
    }
}

impl SanitizerProfile {
    const fn name(self) -> &'static str {
        match self {
            Self::Address => "asan",
            Self::AddressUndefined => "asan-ubsan",
            Self::Thread => "tsan",
        }
    }

    const fn flags(self) -> &'static str {
        match self {
            Self::Address => "address",
            Self::AddressUndefined => "address,undefined",
            Self::Thread => "thread",
        }
    }
}

/// sanitizer 矩阵（任务 042）：ASan+UBSan 是三平台主组合；TSan 与其他
/// sanitizer 运行库互斥，只能独立构建，且官方支持平台不含 Windows；clang-cl
/// 仅支持部分 UBSan 检查，Windows 矩阵只验证 ASan。官方依据见任务 042。
fn sanitizer_profiles(platform: SanitizerPlatform) -> &'static [SanitizerProfile] {
    if platform == SanitizerPlatform::Windows {
        &[SanitizerProfile::Address]
    } else {
        &[SanitizerProfile::AddressUndefined, SanitizerProfile::Thread]
    }
}

fn selected_profiles<'a>(
    arguments: &[String],
    supported: &'a [SanitizerProfile],
) -> Result<&'a [SanitizerProfile], Box<dyn Error>> {
    match arguments {
        [] => Ok(supported),
        [name] => supported
            .iter()
            .find(|profile| profile.name() == name)
            .map(std::slice::from_ref)
            .ok_or_else(|| format!("当前平台不支持 sanitizer '{name}'").into()),
        _ => Err("用法：cargo sanitize [asan|asan-ubsan|tsan]".into()),
    }
}

pub(super) fn sanitize(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    for profile in selected_profiles(arguments, sanitizer_profiles(sanitizer_platform()))? {
        sanitize_profile(*profile)?;
    }
    Ok(())
}

/// 每个组合构建独立的插桩 CMake 树并完整执行 CTest；UBSan 以
/// `-fno-sanitize-recover=undefined` 保证错误即非零退出，sanitizer 缺省
/// 退出码（ASan/UBSan 非零、TSan 66）经 CTest 原样失败。目录名由 flags
/// 派生，与 launcher build.rs 的构建树命名规则保持一致。
fn sanitize_profile(profile: SanitizerProfile) -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    let target = target_root();
    let mut build = Command::new("cargo");
    build
        .current_dir(root)
        .args(["build", "--locked", "-p", "panta-launcher", "--target-dir"])
        .arg(target)
        .env("PANTA_NATIVE_SANITIZER", profile.flags());
    run(&format!("sanitizer {} build", profile.name()), build)?;
    let native = target.join("native").join(format!(
        "debug-sanitizer-{}",
        profile.flags().replace(',', "-")
    ));
    if !native.is_dir() {
        return Err(format!("sanitizer 构建树不存在：{}", native.display()).into());
    }
    // Linux TSan 无法识别未插桩 Rust std 的同步关系（rust-lang/rust#110485），
    // QML 测试栈也存在 Qt/glib 运行时噪声。普通 CTest 和 ASan/UBSan 仍覆盖这些用例。
    // macOS 恢复全部用例的验证记录见任务 144。
    // Windows ASan 下未插桩 Qt DLL 的分配器边界可触发 bad-free。
    // App.MeshCommands 启动桌面程序，QML 资源在 main 前注册（任务 133）。
    let exclude = sanitizer_test_exclude(profile, sanitizer_platform());
    run_ctest_in(
        &native,
        sanitizer_test_env(target, profile)?,
        &format!("sanitizer {} ctest", profile.name()),
        None,
        None,
        exclude.as_deref(),
    )
}

const TSAN_LINUX_PROJECT_VIEW_MODEL_EXCLUDES: &[&str] = &[
    "ConfirmedImportCompletesThroughBackgroundViewModelRequest",
    "DuplicateImportOrdinalsFollowImportOrderAcrossActivationAndClose",
    "ReopenLoadsWelcomeOnlyAndActivatesSavedRecordOnDemand",
    "FailedLoadRetainsTabAndCloseReleasesActivationState",
    "FillSettingsConfirmAsynchronouslyAndReopenFromRust",
    "StructuredImportFailuresPreserveTheCommittedProjectAndViewport",
    "PreviewsImportsAndPersistsLatestRecord",
    "PreviewCancellationReplacementAndProjectSwitchIgnoreOldResults",
    "PreviewNotificationsCanReplaceOrCancelTheCompletedRequest",
    "ImportInteractionStateMachineGatesAndSerializesCommands",
    "CreatesOpensRenamesAndSavesThroughRustService",
    "ProjectCommandsReturnAdmissionAndPublishWithoutBlockingGuiEvents",
    "ProjectWaiterStartupFailureNeverAdmitsFilesystemWork",
    "CompletionDoesNotEraseAnErrorFromTheNextReentrantCommand",
    "DestroyingProjectRequestOwnerDoesNotAccessDeletedQtObjects",
    "DisplayPreparationCoalescesSelectionAndRejectsTheOldDisplayResult",
    "GpuSamplingRejectsEmptyFramesAndWaitsForTheTargetScene",
    "DestroyingDisplayPreparationOwnerDoesNotAccessDeletedQtObjects",
    "CreatesAndOpensProjectThroughUnicodeFilesystemPaths",
    "VariableDocumentsPreserveDiagnosticsAndRejectStaleUpdates",
    "OldVariableRequestCannotWriteIntoAnotherProject",
    "VariableWaiterStartupFailureDoesNotSubmitOrFreezeProject",
    "VariableSaveRejectsConflictingSwitchUntilQueuedCompletion",
    "VariableReadCompletionFromOldProjectDoesNotReplaceNewProjection",
    "VariableReadKeepsGuiResponsiveWhileFilesystemIsBlocked",
    "DestroyingVariableRequestOwnerDoesNotWaitForQtCompletion",
    "MapsRustErrorsWithoutCreatingInvalidTargets",
    "ImportProjectionRefreshFailureDoesNotRepeatCommittedImport",
    "DocumentTabsFollowWelcomeImportAndClose",
    "ReorderingAndClosingDocumentsPreservesActiveMeshSelection",
    "ClosedDocumentsReleaseTheirMeshSnapshotsAfterRepeatedSwitching",
    "ClosingLastTabFlipsPlaceholderVisibility",
];

/// 按平台排除有已知第三方运行时或同步边界的用例。普通 CTest 仍运行这些用例。
fn sanitizer_test_exclude(
    profile: SanitizerProfile,
    platform: SanitizerPlatform,
) -> Option<String> {
    match (profile, platform) {
        (SanitizerProfile::Thread, SanitizerPlatform::Linux) => Some(format!(
            "^(Ffi|Qml)\\.|^ProjectViewModelTest\\.({})$",
            TSAN_LINUX_PROJECT_VIEW_MODEL_EXCLUDES.join("|")
        )),
        (SanitizerProfile::Address, SanitizerPlatform::Windows) => {
            Some(r"^Qml\.|^App\.MeshCommands$".to_owned())
        }
        _ => None,
    }
}

/// sanitizer 测试环境：托管 LLVM bin 前置到 PATH，让运行时报告用配套
/// llvm-symbolizer 符号化；Windows 的 ASan 动态运行库 DLL 由编译器资源
/// 目录解析。LeakSanitizer 在 macOS 默认关闭，显式开启；第三方 SDK/系统
/// 运行时的已知问题按 `tests/lsan-suppressions.txt`（泄漏）与
/// `tests/tsan-suppressions.txt`（竞态，仅 tsan 组合）抑制，自有代码的
/// 问题报告仍然阻断。
fn sanitizer_test_env(
    target: &Path,
    profile: SanitizerProfile,
) -> Result<Vec<(std::ffi::OsString, std::ffi::OsString)>, Box<dyn Error>> {
    let environment = panta_build::native_test_env(target, env!("PANTA_TEST_HOST"))?;
    let llvm = panta_build::resolve_llvm_compilers(target)?;
    let mut prepend = vec![llvm.root.join("bin")];
    if cfg!(windows) {
        prepend.push(panta_build::compiler_rt_dll_dir(&llvm)?);
    }
    let mut environment = panta_build::prepend_path(environment, prepend)?;
    if !cfg!(windows) {
        let suppressions = repository_root()?.join("tests/lsan-suppressions.txt");
        environment.push((
            std::ffi::OsString::from("ASAN_OPTIONS"),
            std::ffi::OsString::from("detect_leaks=1"),
        ));
        environment.push((
            std::ffi::OsString::from("LSAN_OPTIONS"),
            std::ffi::OsString::from(format!(
                "suppressions={}",
                suppressions.to_str().ok_or("抑制清单路径不是 UTF-8")?
            )),
        ));
    }
    if profile == SanitizerProfile::Thread {
        let suppressions = repository_root()?.join("tests/tsan-suppressions.txt");
        environment.push((
            std::ffi::OsString::from("TSAN_OPTIONS"),
            std::ffi::OsString::from(format!(
                "suppressions={}",
                suppressions.to_str().ok_or("抑制清单路径不是 UTF-8")?
            )),
        ));
    }
    Ok(environment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_preserve_platform_matrix() {
        let expected = if sanitizer_platform() == SanitizerPlatform::Windows {
            &[SanitizerProfile::Address][..]
        } else {
            &[SanitizerProfile::AddressUndefined, SanitizerProfile::Thread][..]
        };
        assert_eq!(sanitizer_profiles(sanitizer_platform()), expected);
        assert_eq!(
            sanitizer_profiles(SanitizerPlatform::Windows),
            &[SanitizerProfile::Address]
        );
        assert_eq!(
            sanitizer_profiles(SanitizerPlatform::Linux),
            &[SanitizerProfile::AddressUndefined, SanitizerProfile::Thread]
        );
        assert_eq!(
            sanitizer_profiles(SanitizerPlatform::MacOs),
            &[SanitizerProfile::AddressUndefined, SanitizerProfile::Thread]
        );
    }

    #[test]
    fn tsan_excludes_only_tests_with_uninstrumented_sync_boundaries() {
        fn project_view_model_names(exclude: &str) -> Vec<&str> {
            exclude
                .split_once("ProjectViewModelTest\\.(")
                .map(|(_, names)| names.trim_end_matches(")$").split('|').collect())
                .unwrap_or_default()
        }

        let linux = sanitizer_test_exclude(SanitizerProfile::Thread, SanitizerPlatform::Linux)
            .unwrap_or_default();
        let linux_names = project_view_model_names(&linux);
        assert!(linux.starts_with("^(Ffi|Qml)\\.|^ProjectViewModelTest\\.("));
        assert!(linux.ends_with(")$"));
        assert!(linux_names.contains(&"ConfirmedImportCompletesThroughBackgroundViewModelRequest"));
        assert!(linux_names.contains(&"DestroyingVariableRequestOwnerDoesNotWaitForQtCompletion"));
        assert_eq!(
            sanitizer_test_exclude(SanitizerProfile::Thread, SanitizerPlatform::MacOs),
            None
        );

        assert_eq!(
            sanitizer_test_exclude(SanitizerProfile::AddressUndefined, SanitizerPlatform::Linux),
            None
        );
        assert_eq!(
            sanitizer_test_exclude(SanitizerProfile::Address, SanitizerPlatform::Windows)
                .as_deref(),
            Some(r"^Qml\.|^App\.MeshCommands$")
        );
        assert_eq!(
            sanitizer_test_exclude(SanitizerProfile::Address, SanitizerPlatform::Linux),
            None
        );
        assert_eq!(
            sanitizer_test_exclude(SanitizerProfile::Thread, SanitizerPlatform::Windows),
            None
        );
    }

    #[test]
    fn selects_one_profile_or_rejects_an_unsupported_combination() -> Result<(), Box<dyn Error>> {
        let linux = sanitizer_profiles(SanitizerPlatform::Linux);
        let windows = sanitizer_profiles(SanitizerPlatform::Windows);
        assert_eq!(selected_profiles(&[], linux)?, linux);
        assert_eq!(
            selected_profiles(&["tsan".to_owned()], linux)?,
            &[SanitizerProfile::Thread]
        );
        assert!(selected_profiles(&["tsan".to_owned()], windows).is_err());
        assert!(selected_profiles(&["typo".to_owned()], linux).is_err());
        assert!(selected_profiles(&["tsan".to_owned(), "asan".to_owned()], linux).is_err());
        Ok(())
    }
}
