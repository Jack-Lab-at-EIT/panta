//! 用户设置服务的 CXX 转发；Rust 校验完整快照，Qt adapter 执行持久化。

use panta_core::settings::{
    FRACTION_COLORMAPS, PRESSURE_COLORMAPS, SettingsService, TEMPERATURE_COLORMAPS, UserSettings,
};

pub struct UserSettingsService {
    service: SettingsService,
}

pub(super) fn settings_service_new() -> Box<UserSettingsService> {
    Box::new(UserSettingsService {
        service: SettingsService::default(),
    })
}

pub(super) fn settings_service_current(
    service: &UserSettingsService,
) -> crate::bridge::UserSettingsSnapshot {
    to_snapshot(service.service.current())
}

pub(super) fn settings_service_supported_languages() -> Vec<String> {
    owned_strings(panta_core::language::LanguageService::supported_locales())
}

pub(super) fn settings_service_mesh_thread_limits() -> crate::bridge::MeshThreadLimits {
    let (maximum, automatic) = panta_core::project::mesh_worker::mesh_thread_limits();
    crate::bridge::MeshThreadLimits { maximum, automatic }
}

pub(super) fn settings_service_occt_preview_thread_limits() -> crate::bridge::MeshThreadLimits {
    let (maximum, automatic) = panta_core::project::occt_preview_thread_limits();
    crate::bridge::MeshThreadLimits { maximum, automatic }
}

pub(super) fn settings_service_tet_quality_thread_limits() -> crate::bridge::MeshThreadLimits {
    let (maximum, automatic) = panta_core::project::tet_quality_thread_limits();
    crate::bridge::MeshThreadLimits { maximum, automatic }
}

pub(super) fn settings_service_mesh_volume_thread_limits() -> crate::bridge::MeshThreadLimits {
    let (maximum, automatic) = panta_core::project::mesh_worker::mesh_volume_thread_limits();
    crate::bridge::MeshThreadLimits { maximum, automatic }
}

fn owned_strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

pub(super) fn settings_service_colormap_options() -> crate::bridge::ResultColormapOptions {
    crate::bridge::ResultColormapOptions {
        pressure: owned_strings(PRESSURE_COLORMAPS),
        temperature: owned_strings(TEMPERATURE_COLORMAPS),
        fraction: owned_strings(FRACTION_COLORMAPS),
    }
}

pub(super) fn settings_service_candidate_recent_project(
    service: &UserSettingsService,
    path: String,
) -> Result<crate::bridge::UserSettingsSnapshot, String> {
    service
        .service
        .candidate_recent_project(&path)
        .map(|settings| to_snapshot(&settings))
        .map_err(|error| error.to_string())
}

pub(super) fn settings_service_validate(
    service: &UserSettingsService,
    candidate: &crate::bridge::UserSettingsSnapshot,
) -> Result<crate::bridge::UserSettingsSnapshot, String> {
    service
        .service
        .validate(from_snapshot(candidate))
        .map(|settings| to_snapshot(&settings))
        .map_err(|error| error.to_string())
}

pub(super) fn settings_service_commit(
    service: &mut UserSettingsService,
    candidate: &crate::bridge::UserSettingsSnapshot,
) -> Result<crate::bridge::UserSettingsSnapshot, String> {
    service
        .service
        .commit(from_snapshot(candidate))
        .map(to_snapshot)
        .map_err(|error| error.to_string())
}

fn from_snapshot(snapshot: &crate::bridge::UserSettingsSnapshot) -> UserSettings {
    UserSettings {
        schema_version: snapshot.schema_version,
        theme_id: snapshot.theme_id.clone(),
        language: snapshot.language.clone(),
        pressure_colormap: snapshot.pressure_colormap.clone(),
        temperature_colormap: snapshot.temperature_colormap.clone(),
        fraction_colormap: snapshot.fraction_colormap.clone(),
        invert_rotation_x: snapshot.invert_rotation_x,
        invert_rotation_y: snapshot.invert_rotation_y,
        mesh_threads: snapshot.mesh_threads,
        mesh_volume_threads: snapshot.mesh_volume_threads,
        occt_preview_threads: snapshot.occt_preview_threads,
        tet_quality_threads: snapshot.tet_quality_threads,
        window_width: snapshot.window_width,
        window_height: snapshot.window_height,
        window_maximized: snapshot.window_maximized,
        recent_project_paths: snapshot.recent_project_paths.clone(),
    }
}

fn to_snapshot(settings: &UserSettings) -> crate::bridge::UserSettingsSnapshot {
    crate::bridge::UserSettingsSnapshot {
        schema_version: settings.schema_version,
        theme_id: settings.theme_id.clone(),
        language: settings.language.clone(),
        pressure_colormap: settings.pressure_colormap.clone(),
        temperature_colormap: settings.temperature_colormap.clone(),
        fraction_colormap: settings.fraction_colormap.clone(),
        invert_rotation_x: settings.invert_rotation_x,
        invert_rotation_y: settings.invert_rotation_y,
        mesh_threads: settings.mesh_threads,
        mesh_volume_threads: settings.mesh_volume_threads,
        occt_preview_threads: settings.occt_preview_threads,
        tet_quality_threads: settings.tet_quality_threads,
        window_width: settings.window_width,
        window_height: settings.window_height,
        window_maximized: settings.window_maximized,
        recent_project_paths: settings.recent_project_paths.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        settings_service_candidate_recent_project, settings_service_colormap_options,
        settings_service_commit, settings_service_current, settings_service_mesh_thread_limits,
        settings_service_new, settings_service_supported_languages, settings_service_validate,
    };
    use crate::bridge::UserSettingsSnapshot;

    #[test]
    fn settings_ffi_validates_then_commits_complete_snapshots() -> Result<(), String> {
        let mut service = settings_service_new();
        let original = settings_service_current(&service);
        assert_eq!(original.theme_id, "light");
        assert_eq!(original.language, "en");
        assert!(!original.invert_rotation_x && !original.invert_rotation_y);
        assert_eq!(original.mesh_threads, 0);
        assert!(settings_service_supported_languages().contains(&"zh-CN".to_owned()));
        let limits = settings_service_mesh_thread_limits();
        assert!(limits.maximum >= 1);
        assert!((1..=limits.maximum).contains(&limits.automatic));

        let mut candidate = original.clone();
        candidate.theme_id = "dark".to_owned();
        candidate.language = "zh-CN".to_owned();
        candidate.pressure_colormap = "turbo".to_owned();
        candidate.temperature_colormap = "plasma".to_owned();
        candidate.fraction_colormap = "cividis".to_owned();
        candidate.invert_rotation_y = true;
        candidate.window_width = 1440;
        candidate.window_height = 900;
        candidate.window_maximized = false;
        candidate.mesh_threads = 4;
        let validated = settings_service_validate(&service, &candidate)?;
        assert_eq!(settings_service_current(&service), original);
        assert_eq!(validated, candidate);

        assert_eq!(
            settings_service_commit(&mut service, &validated)?,
            candidate
        );
        assert_eq!(settings_service_current(&service), candidate);

        let invalid = UserSettingsSnapshot {
            language: "fr".to_owned(),
            ..candidate.clone()
        };
        assert!(settings_service_validate(&service, &invalid).is_err());
        assert!(settings_service_commit(&mut service, &invalid).is_err());
        assert_eq!(settings_service_current(&service), candidate);
        Ok(())
    }

    #[test]
    fn recent_project_candidate_keeps_preferences_and_reorders_only_on_commit()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = crate::temp_directory::Fixture::new()?;
        let first = fixture
            .root
            .join("first.panta")
            .to_string_lossy()
            .into_owned();
        let second = fixture
            .root
            .join("second.panta")
            .to_string_lossy()
            .into_owned();
        let mut service = settings_service_new();
        let initial = settings_service_current(&service);
        let choices = settings_service_colormap_options();
        assert!(choices.pressure.contains(&initial.pressure_colormap));
        assert!(choices.temperature.contains(&initial.temperature_colormap));
        assert!(choices.fraction.contains(&initial.fraction_colormap));
        let mut configured = initial;
        configured.pressure_colormap = "turbo".into();
        configured.recent_project_paths = vec![first.clone(), second.clone()];
        let configured = settings_service_commit(&mut service, &configured)?;

        let candidate = settings_service_candidate_recent_project(&service, second.clone())?;
        assert_eq!(settings_service_current(&service), configured);
        assert_eq!(candidate.recent_project_paths, [second, first]);
        assert_eq!(candidate.pressure_colormap, "turbo");
        assert_eq!(
            settings_service_commit(&mut service, &candidate)?,
            candidate
        );
        let invalid = settings_service_candidate_recent_project(&service, "relative.panta".into());
        assert!(
            matches!(invalid, Err(error) if error.contains("settings.invalid_recent_project_path"))
        );
        assert_eq!(settings_service_current(&service), candidate);
        Ok(())
    }
}
