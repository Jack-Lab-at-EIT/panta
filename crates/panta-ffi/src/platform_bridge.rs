//! 应用平台服务的 CXX 边界，与工程、交换和显示桥接分开生成。

use crate::path::{
    PathService, path_ref_parse, path_ref_to_logical, path_service_new, path_service_resolve,
    path_service_resolve_existing, path_service_resolve_write_target, path_service_set_root,
};
use crate::settings::{
    UserSettingsService, settings_service_candidate_recent_project,
    settings_service_colormap_options, settings_service_commit, settings_service_current,
    settings_service_mesh_thread_limits, settings_service_mesh_volume_thread_limits,
    settings_service_new, settings_service_occt_preview_thread_limits,
    settings_service_supported_languages, settings_service_tet_quality_thread_limits,
    settings_service_validate,
};
use crate::theme::{
    ThemeService, theme_service_current, theme_service_new, theme_service_select,
    theme_service_theme_ids,
};

#[allow(unsafe_code)]
#[cxx::bridge(namespace = "panta::ffi")]
pub mod bridge {
    /// 逻辑根类别（任务 023），与 panta_core::path::RootCategory 一一对应；
    /// qrc 只读、无本机根。跨语言按数值传递。
    pub enum PathRootKind {
        Project = 0,
        UserConfig = 1,
        AppData = 2,
        Cache = 3,
        Session = 4,
        Qrc = 5,
    }

    /// 结构化逻辑资源引用；字符串形态 `scheme:/relative`（`path_ref_parse`
    /// /`path_ref_to_logical` 互逆）。相对片段只跨边界传可往返 UTF-8。
    /// CXX 共享枚举不支持自定义 derive，因此不派生 Debug。
    #[derive(Clone, PartialEq, Eq)]
    pub struct PathRef {
        pub kind: PathRootKind,
        pub relative: String,
    }

    /// 已验证主题的 QML 属性值；类型标签由 Rust schema 决定，Qt 仅转换 QVariant。
    #[derive(Clone, PartialEq)]
    pub struct ThemeToken {
        pub qml_name: String,
        pub value_type: String,
        pub value: String,
    }

    #[derive(Clone, PartialEq)]
    pub struct ThemeSnapshot {
        pub id: String,
        pub tokens: Vec<ThemeToken>,
    }

    /// Rust 校验后的应用偏好快照；窗口尺寸是 Qt 逻辑像素，不包含屏幕坐标。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct UserSettingsSnapshot {
        pub schema_version: u32,
        pub theme_id: String,
        pub language: String,
        pub pressure_colormap: String,
        pub temperature_colormap: String,
        pub fraction_colormap: String,
        pub invert_rotation_x: bool,
        pub invert_rotation_y: bool,
        pub mesh_threads: u32,
        pub mesh_volume_threads: u32,
        pub occt_preview_threads: u32,
        pub tet_quality_threads: u32,
        pub window_width: u32,
        pub window_height: u32,
        pub window_maximized: bool,
        pub recent_project_paths: Vec<String>,
    }

    /// 当前进程和 Gmsh SDK 支持的网格线程档位。
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MeshThreadLimits {
        pub maximum: u32,
        pub automatic: u32,
    }

    pub struct ResultColormapOptions {
        pressure: Vec<String>,
        temperature: Vec<String>,
        fraction: Vec<String>,
    }

    extern "Rust" {
        /// Rust 拥有用户偏好 schema、默认值和候选校验；Qt adapter 负责持久化。
        type UserSettingsService;

        fn settings_service_new() -> Box<UserSettingsService>;
        fn settings_service_current(service: &UserSettingsService) -> UserSettingsSnapshot;
        fn settings_service_supported_languages() -> Vec<String>;
        fn settings_service_mesh_thread_limits() -> MeshThreadLimits;
        fn settings_service_mesh_volume_thread_limits() -> MeshThreadLimits;
        fn settings_service_occt_preview_thread_limits() -> MeshThreadLimits;
        fn settings_service_tet_quality_thread_limits() -> MeshThreadLimits;
        fn settings_service_colormap_options() -> ResultColormapOptions;
        fn settings_service_candidate_recent_project(
            service: &UserSettingsService,
            path: String,
        ) -> Result<UserSettingsSnapshot>;
        fn settings_service_validate(
            service: &UserSettingsService,
            candidate: &UserSettingsSnapshot,
        ) -> Result<UserSettingsSnapshot>;
        fn settings_service_commit(
            service: &mut UserSettingsService,
            candidate: &UserSettingsSnapshot,
        ) -> Result<UserSettingsSnapshot>;

        /// 主题基线、主题定义与 token 校验由 Rust 服务拥有；此服务不读写设置。
        type ThemeService;

        fn theme_service_new(
            gui_source: String,
            theme_ids: Vec<String>,
            theme_sources: Vec<String>,
            default_theme_id: String,
        ) -> Result<Box<ThemeService>>;
        fn theme_service_theme_ids(service: &ThemeService) -> Vec<String>;
        fn theme_service_current(service: &ThemeService) -> ThemeSnapshot;
        fn theme_service_select(service: &mut ThemeService, id: String) -> Result<ThemeSnapshot>;

        /// 路径服务（panta_core::path::PathService 的包装）：根由宿主注入，
        /// 解析与 cwd 无关；错误以 `path.*: detail` 文本传递，UI 只按前缀分支。
        type PathService;

        fn path_service_new() -> Box<PathService>;
        fn path_service_set_root(
            service: &mut PathService,
            kind: PathRootKind,
            utf8_root: String,
        ) -> Result<()>;
        fn path_ref_parse(reference: String) -> Result<PathRef>;
        fn path_ref_to_logical(reference: &PathRef) -> Result<String>;
        /// 纯逻辑解析：结构校验 + 根拼接，不访问文件系统。
        fn path_service_resolve(service: &PathService, reference: &PathRef) -> Result<String>;
        /// 读解析：目标必须存在，规范化后仍在根内（拒绝符号链接越界）。
        fn path_service_resolve_existing(
            service: &PathService,
            reference: &PathRef,
        ) -> Result<String>;
        /// 写目标解析：目标可不存在，最深现存祖先仍需在根内。
        fn path_service_resolve_write_target(
            service: &PathService,
            reference: &PathRef,
        ) -> Result<String>;
    }
}
