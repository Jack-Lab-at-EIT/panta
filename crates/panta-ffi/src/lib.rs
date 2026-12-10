//! 最小 CXX 双向边界：验证 DTO、opaque 句柄所有权、错误转换、C++ 实现
//! 调用，以及路径服务与工程应用服务。

/// 当前 Cargo 编译单元的 CXX 生成目录，供 launcher 取得桥接头和编译数据库。
pub const CXX_OUT_DIR: &str = env!("OUT_DIR");

mod project_response;

#[cfg(test)]
#[path = "../../../tests/support/rust/temp_directory.rs"]
mod temp_directory;

#[cfg(test)]
use panta_core::project::NativeEncoder;
#[cfg(test)]
#[path = "../../../tests/support/rust/test_native_encoder.rs"]
mod test_native_encoder;

use project_response::{
    default_material_response, project_service_begin_asset_activation_response,
    project_service_begin_fill_settings_confirmation_response,
    project_service_begin_gate_location_settings_confirmation_response,
    project_service_begin_import_preview_response,
    project_service_begin_material_confirmation_response, project_service_cancel_import,
    project_service_cancel_import_preview_response, project_service_confirm_import_preview,
    project_service_current_response, project_service_execute_response,
    project_service_finish_fill_settings_confirmation_response,
    project_service_finish_gate_location_settings_confirmation_response,
    project_service_finish_import_preview_response, project_service_finish_import_response,
    project_service_finish_material_confirmation_response, project_service_import_preview_ready,
    project_service_imports_response, project_service_mesh_snapshot_for_import_response,
};
mod support;
pub use support::Session;
use support::{
    finish_background_work, install_crash_handler, panic_probe, process, session_close,
    session_create, session_label, session_live_count,
};
mod theme;
pub use theme::ThemeService;
mod settings;
pub use settings::UserSettingsService;
mod path;
pub use path::PathService;
mod export_bridge;
mod fill_bridge;
mod platform_bridge;
mod project;
mod step_mesh_bridge;
pub use project::{ProjectService, VariableDocumentCompletion, VariableDocumentRequest};
use project::{
    analysis_sequence_catalog, default_material, format_project_dimensions,
    import_dialog_filter_source, import_file_globs, import_file_placeholder_source,
    import_invalid_file_source, mesh_type_catalog, project_error_message_key,
    project_service_activate_mesh_document, project_service_begin_asset_activation,
    project_service_begin_fill_settings_confirmation,
    project_service_begin_gate_location_settings_confirmation,
    project_service_begin_material_confirmation, project_service_begin_variable_document,
    project_service_cancel_asset_activation, project_service_current,
    project_service_deactivate_mesh_document, project_service_drain_asset_activations,
    project_service_drain_workspace_activations, project_service_execute,
    project_service_finish_fill_settings_confirmation,
    project_service_finish_gate_location_settings_confirmation, project_service_finish_import,
    project_service_finish_material_confirmation, project_service_finish_variable_document,
    project_service_imports, project_service_mesh_snapshot_for_import, project_service_new,
    project_service_plan_settings, project_service_release_mesh_document,
    project_service_resident_mesh_ids, project_service_variable_document_generation,
    project_service_workspace_activate, project_service_workspace_cancel_activation,
    project_service_workspace_close, project_service_workspace_move,
    project_service_workspace_open_import, project_service_workspace_snapshot, stl_import_preview,
    validate_fill_settings_draft, validate_gate_location_settings_draft,
    validate_holding_profile_draft, variable_document_request_accepted, variable_document_wait,
};
mod project_operation;
pub use project_operation::{ProjectOperationCompletion, ProjectOperationRequest};
use project_operation::{
    project_operation_accepted, project_operation_wait, project_service_begin_operation,
    project_service_finish_operation,
};
mod display;
pub use display::MeshDisplayInput;
use display::{
    mesh_display_coordinates, mesh_display_error, mesh_display_has_edges, mesh_display_layer_count,
    mesh_display_layer_name, mesh_display_layer_range, mesh_display_layer_range_count,
    mesh_display_normals, mesh_display_revision, project_service_mesh_display_input,
};
mod mesh;
use mesh::mesh_coordinates;
mod file_export;
mod fill;
mod geometry_repair;
use geometry_repair::{
    GeometryRepairCandidate, GeometryRepairCommit, GeometryRepairSource, geometry_repair_begin,
    geometry_repair_brep, geometry_repair_candidate, geometry_repair_catalog,
    geometry_repair_commit_begin, geometry_repair_commit_finish, geometry_repair_format,
    geometry_repair_name, geometry_repair_ordinals, geometry_repair_triangle_count,
    geometry_repair_triangles,
};
mod indexed_import;
mod native_import;
mod step_mesh;
mod volume_mesh;
use indexed_import::{
    VtuDisplay, VtuDisplayInput, prepare_vtu_display, project_service_vtu_display_input,
    project_service_vtu_fields, project_service_vtu_times, vtu_display_coordinates,
    vtu_display_info, vtu_display_triangles, vtu_display_values,
};
use native_import::file_import_format;
use volume_mesh::{
    MeshWorkerInputHandle, VolumeMeshCancellation, VolumeMeshMatch, VolumeMeshPreflight,
    VolumeMeshPreview, VolumeMeshRequest, mesh_worker_algorithm_3d, mesh_worker_cad_is_step,
    mesh_worker_cad_path, mesh_worker_max_size_mm, mesh_worker_open, mesh_worker_prepare_input,
    mesh_worker_take_surface_points, mesh_worker_take_surface_triangles, mesh_worker_write_failure,
    mesh_worker_write_mesh, project_part_asset_capabilities, project_service_persisted_revision,
    project_volume_mesh_catalog, volume_mesh_abort, volume_mesh_abort_preflight,
    volume_mesh_begin_from_geometry, volume_mesh_bind, volume_mesh_cancel,
    volume_mesh_cancellation, volume_mesh_check_existing, volume_mesh_completed_match,
    volume_mesh_geometry_ordinal, volume_mesh_match_info, volume_mesh_preflight_info,
    volume_mesh_preserves_surface, volume_mesh_preview, volume_mesh_published_asset,
    volume_mesh_run, volume_mesh_synchronize_match, volume_preview_asset,
    volume_preview_coordinates, volume_preview_geometry_ordinal, volume_preview_project_revision,
    volume_preview_reuses_source, volume_preview_revision, volume_preview_triangles,
};

const MAX_REPEAT: u32 = 8;
/// 句柄标签按 UTF-8 字节数设界，与请求文本的有界策略一致。
const MAX_LABEL_BYTES: usize = 64;

// unsafe 由 CXX 桥接宏生成的胶水产生（边界安全前提由 cxx 运行时的类型
// 检查与 ffi.hpp 签名一致性承担）。崩溃设施的手写 unsafe 位于
// yuki-platform::crash，本 crate 对外只暴露安全签名。
#[allow(unsafe_code)]
#[cxx::bridge(namespace = "panta::ffi")]
mod project_bridge {
    /// 只跨边界传递 UTF-8 文本和有界整数，不暴露 Qt/CAE 类型布局。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FfiRequest {
        pub text: String,
        pub repeat: u32,
    }

    /// 成功响应保留机器可检查的重复次数，避免调用方解析展示文本。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FfiResponse {
        pub value: String,
        pub repeat: u32,
    }

    /// Rust 工程服务返回的稳定状态快照；path/name 均为可往返 UTF-8。
    #[derive(Default, Clone, PartialEq, Eq)]
    pub struct ProjectSnapshot {
        pub path: String,
        pub name: String,
        pub revision: u64,
        pub dirty: bool,
    }

    /// 已导入网格的持久化元数据。尺寸拆成标量，避免 CXX shared struct
    /// 直接暴露 Rust 数组，便于 Qt 侧消费。
    #[derive(Default, Clone, PartialEq)]
    pub struct ProjectImport {
        pub record_version: u32,
        pub parser_version: u32,
        pub id: String,
        pub display_name: String,
        pub source_name: String,
        pub mesh_asset_path: String,
        pub format: String,
        pub mesh_type: String,
        pub units: String,
        pub show_import_log: bool,
        pub triangle_count: u64,
        pub size_x: f64,
        pub size_y: f64,
        pub size_z: f64,
    }

    /// 工程中单个零件的来源序号，0 表示原始几何。
    pub struct GeometryRepairCatalogEntry {
        pub part: String,
        pub ordinals: Vec<u32>,
    }

    /// Rust 工程文档工作区的批量显示快照；文档顺序与活动 ID 由 Rust 决定。
    #[derive(Default)]
    pub struct WorkspaceDocument {
        pub id: String,
        pub kind: String,
        pub state: String,
        pub title: String,
        pub message_key: String,
        pub diagnostic_code: String,
        pub diagnostic_category: String,
        pub diagnostic_detail: String,
        pub display_ordinal: u64,
        pub display_count: u64,
    }

    #[derive(Default)]
    pub struct WorkspaceSnapshot {
        pub documents: Vec<WorkspaceDocument>,
        pub active_document_id: String,
    }

    struct ChoiceDefinition {
        id: String,
        source_text: String,
    }

    struct MaterialProperty {
        source_text: String,
        value: String,
    }

    #[derive(Default)]
    struct MaterialDefinition {
        family_source_text: String,
        id: String,
        source_text: String,
        properties: Vec<MaterialProperty>,
    }

    struct HoldingProfilePoint {
        duration_seconds: f64,
        pressure_percent: f64,
    }

    struct FillSettings {
        mold_temperature_celsius: f64,
        melt_temperature_celsius: f64,
        flow_rate_cm3_per_second: f64,
        switch_over_volume_percent: f64,
        fiber_orientation: bool,
        crystallization: bool,
        holding_profile: Vec<HoldingProfilePoint>,
    }

    struct GateLocationSettings {
        machine_id: String,
        machine_source_text: String,
        mold_temperature_celsius: f64,
        melt_temperature_celsius: f64,
        algorithm_id: String,
        algorithm_source_text: String,
        number_of_gates: u32,
    }

    struct NumericConstraint {
        minimum: f64,
        maximum: f64,
        has_minimum: bool,
        has_maximum: bool,
        minimum_inclusive: bool,
        maximum_inclusive: bool,
        integer: bool,
        unit: String,
    }

    struct ProcessConstraints {
        temperature: NumericConstraint,
        flow_rate: NumericConstraint,
        switch_over_volume: NumericConstraint,
        holding_duration: NumericConstraint,
        holding_pressure: NumericConstraint,
        number_of_gates: NumericConstraint,
        holding_profile_max_points: u64,
    }

    struct ProcessDraftValidation {
        valid: bool,
        errors: Vec<String>,
    }

    struct PlanSettings {
        project_path: String,
        revision: u64,
        import_id: String,
        mesh_type: String,
        can_select_solid_3d: bool,
        can_generate_volume_mesh: bool,
        volume_mesh_blocked_reason: String,
        sequence_id: String,
        sequence_source_text: String,
        material_id: String,
        material_source_text: String,
        fill_settings: FillSettings,
        fill_settings_confirmed: bool,
        gate_location_settings: GateLocationSettings,
        gate_location_settings_confirmed: bool,
        process_constraints: ProcessConstraints,
    }

    #[derive(Default)]
    enum ProjectOperationKind {
        #[default]
        Create,
        Open,
        Save,
        AnalysisSequence,
        SetAnalysisMeshType,
    }
    #[derive(Default)]
    struct ProjectOperationInput {
        kind: ProjectOperationKind,
        path: String,
        name: String,
        revision: u64,
        import_id: String,
        sequence_id: String,
        mesh_type: String,
    }

    /// 源文件尚未复制时供导入弹窗展示的 STL 元数据。
    #[derive(Default, Clone, PartialEq)]
    pub struct StlImportPreview {
        pub expanded_mesh_bytes: u64,
        pub large_mesh_warning: bool,
        pub source_name: String,
        pub triangle_count: u64,
        pub size_x: f64,
        pub size_y: f64,
        pub size_z: f64,
    }

    pub struct GeometryImportData {
        pub coordinates: Vec<f64>,
        pub corner_normals: Vec<f32>,
        pub brep: Vec<u8>,
        pub embedded_triangle_count: u64,
        pub can_mesh_solid: bool,
        pub source_units: String,
        pub preview_error: String,
        pub layers: Vec<GeometryLayer>,
    }

    pub struct TriangleRange {
        pub begin: u64,
        pub end: u64,
    }

    pub struct GeometryLayer {
        pub name: String,
        pub ranges: Vec<TriangleRange>,
    }

    pub struct GridInputCell {
        pub nodes: [u32; 4],
        pub tetrahedron: bool,
    }

    pub struct GridInputScalar {
        pub name: String,
        pub units: String,
        pub values: Vec<f64>,
        pub point_data: bool,
    }

    pub struct GridSkippedArray {
        pub name: String,
        pub point_data: bool,
        pub integer_precision: bool,
    }

    pub struct GridImportData {
        pub coordinates: Vec<f64>,
        pub cells: Vec<GridInputCell>,
        pub fields: Vec<GridInputScalar>,
        pub skipped_arrays: Vec<GridSkippedArray>,
        pub point_id_array: String,
        pub cell_id_array: String,
        pub has_coordinate_scale: bool,
        pub coordinate_scale_mm: f64,
        pub has_time: bool,
        pub time: f64,
    }

    pub struct VtuFieldItem {
        pub name: String,
        pub units: String,
        pub point_data: bool,
    }

    #[derive(Default)]
    pub enum FileImportFormat {
        Stl,
        Geometry,
        IndexedGrid,
        #[default]
        Unsupported,
    }

    #[derive(Default)]
    pub struct NativeImportPreviewInfo {
        pub surface: StlImportPreview,
        pub format: FileImportFormat,
        pub source_units: String,
        pub has_brep: bool,
        pub has_embedded_mesh: bool,
        pub tetrahedra: u64,
        pub fields: Vec<VtuFieldItem>,
        pub skipped_arrays: Vec<String>,
        pub coordinate_scale_mm: f64,
    }

    pub struct VtuDisplayInfo {
        pub range: [f64; 2],
        pub revision: u64,
        pub cell_data: bool,
    }

    /// 连续三角面坐标：每三个 f64 为一个点，每三个点为一片面；
    /// CXX Vec 独占缓冲区，调用返回后 C++ 复制到自身场景快照。
    #[derive(Default)]
    pub struct SurfaceMeshSnapshot {
        pub coordinates: Vec<f64>,
        pub revision: u64,
    }

    pub struct PartVolumeMeshes {
        pub part: String,
        pub versions: Vec<VolumeMeshVersion>,
        pub diagnostic: String,
    }

    pub struct VolumeMeshVersion {
        pub asset: String,
        pub revision: u64,
        pub reuses_source: bool,
        pub analysis: bool,
        pub available: bool,
        pub has_tetrahedra: bool,
        pub tetrahedra: u64,
        pub geometry_ordinal: u32,
        pub size_mm: f64,
    }

    #[derive(Default)]
    pub struct VolumeMeshMatchInfo {
        pub asset: String,
        pub revision: u64,
        pub project_revision: u64,
        pub size_mm: f64,
        pub preserves_surface: bool,
        pub warning: String,
    }

    #[derive(Default)]
    pub struct VolumeMeshPreflightInfo {
        pub needs_generation: bool,
        pub warning: String,
    }

    #[derive(Default)]
    pub struct PartAssetCapabilities {
        pub part: String,
        pub source_asset: String,
        pub source_revision: u64,
        pub source_geometry: String,
        pub source_topology: String,
        pub has_source_region_count: bool,
        pub source_region_count: u32,
        pub analysis_mesh_type: String,
        pub can_select_solid_3d: bool,
        pub can_generate_volume_mesh: bool,
        pub can_reuse_original_tet: bool,
        pub meshes: Vec<AnalysisAssetRevision>,
        pub result_fields: Vec<AssetResultField>,
        pub fill_jobs: Vec<AssetFillJob>,
    }

    enum MeshWorkerSurface {
        Cad,
        Remeshed,
        Preserved,
    }

    struct MeshWorkerAppliedSettings {
        gmsh_version: String,
        algorithm_3d: f64,
        surface: MeshWorkerSurface,
    }

    pub struct AnalysisAssetRevision {
        pub asset: String,
        pub revision: u64,
        pub original_import: bool,
        pub generated: bool,
        pub bound: bool,
        pub available: bool,
    }

    /// 帧索引从零开始，时间使用秒；字段身份只对这份资产修订有效。
    pub struct AssetResultField {
        pub asset: String,
        pub revision: u64,
        pub frame: usize,
        pub has_time: bool,
        pub time_s: f64,
        pub field: VtuFieldItem,
    }

    pub struct AssetFillJob {
        pub asset: String,
        pub revision: u64,
        pub directory: String,
        pub mesh_available: bool,
    }

    /// 工程模型命令种类；新增值必须同步 Rust 映射与失败测试。
    pub enum ProjectCommandKind {
        Rename = 0,
    }

    /// 工程模型命令 DTO；value 的语义由 kind 决定。
    pub struct ProjectCommand {
        pub kind: ProjectCommandKind,
        pub value: String,
    }

    /// 只读资产激活的终态。`Expired` 仅用于可观测性，
    /// UI 不得依据它更新任何文档状态。
    pub enum ActivationOutcomeKind {
        Succeeded = 0,
        Failed = 1,
        Cancelled = 2,
        Expired = 3,
    }

    /// begin 返回的运行期相关性句柄；generation 是会话级计数（create/open
    /// 递增），不是工程 revision，也不持久化。
    #[derive(Default)]
    pub struct ActivationAttempt {
        pub attempt: u64,
        pub generation: u64,
    }

    /// 一次激活的终态结果。coordinates 仅在 Succeeded 时非空（每三角形
    /// 9 个 f64）；C++ 复制进自身文档快照后即释放 CXX 缓冲区。
    pub struct ActivationOutcome {
        pub attempt: u64,
        pub generation: u64,
        pub import_id: String,
        pub kind: ActivationOutcomeKind,
        pub error: ProjectDiagnostic,
        pub coordinates: Vec<f64>,
    }

    /// 所有工程结果遵循同一契约：code 为空表示成功，其余诊断字段为空；
    /// 失败时 value 为缺省占位，不可消费，调用方保留上一次有效状态。
    /// detail 保留原始上下文供诊断，界面仅按稳定 code 选择本地化摘要。
    #[derive(Default, Debug, Clone, PartialEq, Eq)]
    pub struct ProjectDiagnostic {
        pub code: String,
        pub category: String,
        pub detail: String,
    }

    /// 工程操作的快照结果。
    #[derive(Default)]
    pub struct ProjectSnapshotResult {
        pub value: ProjectSnapshot,
        pub error: ProjectDiagnostic,
    }

    /// 当前工程导入记录列表；空列表也可为成功。
    #[derive(Default)]
    pub struct ProjectImportsResult {
        pub value: Vec<ProjectImport>,
        pub error: ProjectDiagnostic,
    }

    /// 已校验的变量快照条目；值使用文本传输，`value_type` 保留其领域类型。
    pub struct VariableValue {
        pub name: String,
        pub value_type: String,
        pub value: String,
    }

    /// DSL 源码诊断，范围为 UTF-8 字节偏移，行列从 1 开始。
    pub struct VariableDiagnostic {
        pub code: String,
        pub message: String,
        pub start_offset: u64,
        pub end_offset: u64,
        pub line: u64,
        pub column: u64,
    }

    /// 变量文件载入或保存的结果；失败时调用方保留之前的值快照。
    #[derive(Default)]
    pub struct VariableDocumentResult {
        pub source: String,
        pub generation: u64,
        pub revision: u64,
        pub values: Vec<VariableValue>,
        pub diagnostics: Vec<VariableDiagnostic>,
        pub error: ProjectDiagnostic,
    }

    /// 只读预检的运行期请求编号；失败 value 不可消费。
    #[derive(Default)]
    pub struct ImportRequestResult {
        pub value: u64,
        pub error: ProjectDiagnostic,
    }

    /// ready=false 且诊断为空表示尚未完成；只有 ready=true 才能消费 value。
    #[derive(Default)]
    pub struct ImportPreviewPoll {
        pub ready: bool,
        pub value: NativeImportPreviewInfo,
        pub error: ProjectDiagnostic,
    }

    /// 确认导入的终态轮询；ready=false 且诊断为空表示仍在写入。
    #[derive(Default)]
    pub struct ImportPoll {
        pub ready: bool,
        pub value: ProjectImport,
        pub error: ProjectDiagnostic,
    }

    /// 内置材料摘要结果。
    #[derive(Default)]
    pub struct MaterialDefinitionResult {
        pub value: MaterialDefinition,
        pub error: ProjectDiagnostic,
    }

    /// 确认请求 / 轮询结果；成功 value=false 分别表示无需写入 / 尚未完成。
    #[derive(Default)]
    pub struct ProjectConfirmationResult {
        pub value: bool,
        pub error: ProjectDiagnostic,
    }

    /// 驻留 Mesh 的显示快照结果。
    #[derive(Default)]
    pub struct SurfaceMeshSnapshotResult {
        pub value: SurfaceMeshSnapshot,
        pub error: ProjectDiagnostic,
    }

    /// 资产激活请求的相关性句柄结果。
    #[derive(Default)]
    pub struct ActivationAttemptResult {
        pub value: ActivationAttempt,
        pub error: ProjectDiagnostic,
    }

    unsafe extern "C++" {
        include!("panta/ffi.hpp");

        fn cpp_prefix() -> String;
        type FileExchangeBackend;
        fn decode_step(self: &FileExchangeBackend, bytes: &[u8]) -> Result<GeometryImportData>;
        fn decode_iges(self: &FileExchangeBackend, bytes: &[u8]) -> Result<GeometryImportData>;
        fn decode_vtu(self: &FileExchangeBackend, bytes: &[u8]) -> Result<GridImportData>;
        fn decode_vtp(self: &FileExchangeBackend, bytes: &[u8]) -> Result<GridImportData>;
        fn encode_step(self: &FileExchangeBackend, brep: &[u8]) -> Result<UniquePtr<CxxString>>;
        fn encode_fill_vtu(
            self: &FileExchangeBackend,
            bytes: &[u8],
            time: f64,
            revision: u64,
        ) -> Result<UniquePtr<CxxString>>;
    }

    extern "Rust" {
        /// Rust 侧拥有的 opaque 句柄：C++ 经 `rust::Box` 持有唯一所有权，
        /// 释放只能把 Box move 回 Rust；不暴露指针或复制语义。
        type Session;

        fn session_create(label: String) -> Result<Box<Session>>;
        fn session_label(session: &Session) -> String;
        /// 显式释放并返回剩余存活句柄数，供两侧断言释放真实发生。
        fn session_close(session: Box<Session>) -> u32;
        fn session_live_count() -> u32;

        fn process(request: &FfiRequest) -> Result<FfiResponse>;
        fn panic_probe();

        /// Rust 拥有的工程 application service：目录、清单和模型状态不由
        /// QML/C++ 持有；C++ 只负责 Qt 字符串/URL 适配和 ViewModel 通知。
        type ProjectService;

        type ProjectOperationRequest;
        type ProjectOperationCompletion;
        type MeshDisplayInput;
        fn project_service_begin_operation(
            service: &mut ProjectService,
            input: ProjectOperationInput,
        ) -> Box<ProjectOperationRequest>;
        fn project_operation_accepted(request: &ProjectOperationRequest) -> bool;
        fn project_operation_wait(
            request: Box<ProjectOperationRequest>,
        ) -> Box<ProjectOperationCompletion>;
        fn project_service_finish_operation(
            service: &mut ProjectService,
            completion: Box<ProjectOperationCompletion>,
        ) -> ProjectSnapshotResult;
        /// 捕获驻留表面网格。后台持有返回的句柄时，工程可以卸载该网格。
        fn project_service_mesh_display_input(
            service: &ProjectService,
            import_id: &str,
        ) -> Box<MeshDisplayInput>;
        /// 毫米坐标按三角面和顶点顺序排列，借用只在输入句柄存活期间有效。
        fn mesh_display_coordinates(input: &MeshDisplayInput) -> &[f64];
        fn mesh_display_normals(input: &MeshDisplayInput) -> &[f32];
        fn mesh_display_revision(input: &MeshDisplayInput) -> u64;
        fn mesh_display_error(input: &MeshDisplayInput) -> ProjectDiagnostic;
        fn mesh_display_has_edges(input: &MeshDisplayInput) -> bool;
        fn mesh_display_layer_count(input: &MeshDisplayInput) -> usize;
        /// 图层名称借用输入句柄，索引从零开始。
        fn mesh_display_layer_name(input: &MeshDisplayInput, layer: usize) -> Result<&str>;
        fn mesh_display_layer_range_count(input: &MeshDisplayInput, layer: usize) -> usize;
        /// 读取来源图层的一个半开区间，图层与区间索引均从零开始。
        fn mesh_display_layer_range(
            input: &MeshDisplayInput,
            layer: usize,
            range: usize,
        ) -> Result<TriangleRange>;

        fn project_service_new() -> Box<ProjectService>;
        fn project_service_variable_document_generation(service: &ProjectService) -> u64;
        type VariableDocumentRequest;
        type VariableDocumentCompletion;
        /// 发起有界后台读写；save=false 忽略 source。请求独占所有权，可移交等待线程。
        fn project_service_begin_variable_document(
            service: &mut ProjectService,
            expected_generation: u64,
            expected_revision: u64,
            source: String,
            save: bool,
        ) -> Box<VariableDocumentRequest>;
        fn variable_document_request_accepted(request: &VariableDocumentRequest) -> bool;
        /// 仅在独立等待线程调用；拒绝准入的请求立即返回，不借用服务。
        fn variable_document_wait(
            request: Box<VariableDocumentRequest>,
        ) -> Box<VariableDocumentCompletion>;
        /// 仅在服务拥有线程消费完成结果并映射 DTO。
        fn project_service_finish_variable_document(
            service: &mut ProjectService,
            completion: Box<VariableDocumentCompletion>,
        ) -> VariableDocumentResult;
        #[rust_name = "project_service_execute_response"]
        fn project_service_execute(
            service: &mut ProjectService,
            command: ProjectCommand,
        ) -> ProjectSnapshotResult;
        #[rust_name = "project_service_current_response"]
        fn project_service_current(service: &ProjectService) -> ProjectSnapshotResult;
        #[rust_name = "project_service_imports_response"]
        fn project_service_imports(service: &ProjectService) -> ProjectImportsResult;
        fn project_service_workspace_snapshot(service: &ProjectService) -> WorkspaceSnapshot;
        fn project_service_workspace_open_import(
            service: &mut ProjectService,
            import_id: &str,
            title: &str,
        );
        fn project_service_workspace_activate(service: &mut ProjectService, document_id: &str);
        fn project_service_workspace_cancel_activation(
            service: &mut ProjectService,
            document_id: &str,
        );
        fn project_service_workspace_close(service: &mut ProjectService, document_id: &str);
        fn project_service_workspace_move(service: &mut ProjectService, from: u64, to: u64);
        fn project_error_message_key(code: &str) -> String;
        fn import_dialog_filter_source() -> String;
        fn import_file_placeholder_source() -> String;
        fn import_invalid_file_source() -> String;
        fn import_file_globs() -> String;
        fn format_project_dimensions(size_x: f64, size_y: f64, size_z: f64, unit: &str) -> String;
        fn analysis_sequence_catalog() -> Vec<ChoiceDefinition>;
        fn mesh_type_catalog() -> Vec<ChoiceDefinition>;
        #[rust_name = "default_material_response"]
        fn default_material() -> MaterialDefinitionResult;
        #[rust_name = "project_service_begin_material_confirmation_response"]
        fn project_service_begin_material_confirmation(
            service: &mut ProjectService,
            project_path: &str,
            revision: u64,
            import_id: &str,
            material_id: &str,
        ) -> ProjectConfirmationResult;
        #[rust_name = "project_service_finish_material_confirmation_response"]
        fn project_service_finish_material_confirmation(
            service: &mut ProjectService,
        ) -> ProjectConfirmationResult;
        #[rust_name = "project_service_begin_fill_settings_confirmation_response"]
        fn project_service_begin_fill_settings_confirmation(
            service: &mut ProjectService,
            project_path: &str,
            revision: u64,
            import_id: &str,
            settings: FillSettings,
        ) -> ProjectConfirmationResult;
        #[rust_name = "project_service_finish_fill_settings_confirmation_response"]
        fn project_service_finish_fill_settings_confirmation(
            service: &mut ProjectService,
        ) -> ProjectConfirmationResult;
        #[rust_name = "project_service_begin_gate_location_settings_confirmation_response"]
        fn project_service_begin_gate_location_settings_confirmation(
            service: &mut ProjectService,
            project_path: &str,
            revision: u64,
            import_id: &str,
            settings: GateLocationSettings,
        ) -> ProjectConfirmationResult;
        #[rust_name = "project_service_finish_gate_location_settings_confirmation_response"]
        fn project_service_finish_gate_location_settings_confirmation(
            service: &mut ProjectService,
        ) -> ProjectConfirmationResult;
        fn project_service_plan_settings(
            service: &ProjectService,
            preferred_import_id: &str,
        ) -> PlanSettings;
        fn validate_fill_settings_draft(settings: FillSettings) -> ProcessDraftValidation;
        fn validate_holding_profile_draft(
            holding_profile: Vec<HoldingProfilePoint>,
        ) -> ProcessDraftValidation;
        fn validate_gate_location_settings_draft(
            mold_temperature_celsius: f64,
            melt_temperature_celsius: f64,
            number_of_gates: f64,
            machine_id: String,
        ) -> ProcessDraftValidation;
        #[rust_name = "project_service_begin_import_preview_response"]
        fn project_service_begin_import_preview(
            service: &mut ProjectService,
            source: &str,
            backend: UniquePtr<FileExchangeBackend>,
        ) -> ImportRequestResult;
        #[rust_name = "project_service_finish_import_preview_response"]
        fn project_service_finish_import_preview(
            service: &mut ProjectService,
            request: u64,
        ) -> ImportPreviewPoll;
        #[rust_name = "project_service_cancel_import_preview_response"]
        fn project_service_cancel_import_preview(
            service: &mut ProjectService,
            request: u64,
        ) -> bool;
        fn project_service_import_preview_ready(service: &ProjectService, request: u64) -> bool;
        fn project_service_confirm_import_preview(
            service: &mut ProjectService,
            request: u64,
            source: &str,
            units: &str,
            show_import_log: bool,
            requested_scale: f64,
        ) -> ImportRequestResult;
        #[rust_name = "project_service_finish_import_response"]
        fn project_service_finish_import(service: &mut ProjectService, request: u64) -> ImportPoll;
        fn project_service_cancel_import(service: &mut ProjectService, request: u64) -> bool;
        fn file_import_format(filename: &str) -> FileImportFormat;
        fn project_service_vtu_times(service: &ProjectService, part: &str) -> Vec<f64>;
        fn project_service_vtu_fields(
            service: &ProjectService,
            part: &str,
            frame: usize,
        ) -> Vec<VtuFieldItem>;
        type VtuDisplayInput;
        /// 在服务线程捕获已提交资产和字段，返回可独占移交给后台的请求。
        fn project_service_vtu_display_input(
            service: &ProjectService,
            part: &str,
            frame: usize,
            field: usize,
        ) -> Result<Box<VtuDisplayInput>>;
        type VtuDisplay;
        /// 后台消费请求并读取字段，资产校验或读取失败时返回异常。
        fn prepare_vtu_display(input: Box<VtuDisplayInput>) -> Result<Box<VtuDisplay>>;
        /// 紧凑网格的毫米坐标，每个点三个分量。借用与快照句柄同寿命。
        fn vtu_display_coordinates(display: &VtuDisplay) -> &[f64];
        /// 每三个零起索引构成一个面。借用与快照句柄同寿命。
        fn vtu_display_triangles(display: &VtuDisplay) -> &[u32];
        /// 按点或面排列，每个位置有一个值，NaN 表示缺失。借用与句柄同寿命。
        fn vtu_display_values(display: &VtuDisplay) -> &[f64];
        fn vtu_display_info(display: &VtuDisplay) -> VtuDisplayInfo;
        /// 已驻留 Mesh 的一次性显示快照；只由文档激活路径调用，不用于逐帧读取。
        #[rust_name = "project_service_mesh_snapshot_for_import_response"]
        fn project_service_mesh_snapshot_for_import(
            service: &ProjectService,
            import_id: &str,
        ) -> SurfaceMeshSnapshotResult;
        /// 活动页签 pin/unpin 与关闭释放属于粗粒度文档状态变化。
        fn project_service_activate_mesh_document(
            service: &mut ProjectService,
            import_id: &str,
        ) -> bool;
        fn project_service_deactivate_mesh_document(service: &mut ProjectService);
        fn project_service_release_mesh_document(service: &mut ProjectService, import_id: &str);
        fn project_service_resident_mesh_ids(service: &ProjectService) -> Vec<String>;

        /// 只读资产激活（073 首个 FSM 消费者）：按稳定 ImportRecord ID
        /// 异步读取并解析已提交 STL；结果只在会话仍有效时发布。
        #[rust_name = "project_service_begin_asset_activation_response"]
        fn project_service_begin_asset_activation(
            service: &mut ProjectService,
            import_id: &str,
        ) -> ActivationAttemptResult;
        fn project_service_cancel_asset_activation(
            service: &mut ProjectService,
            attempt: u64,
        ) -> bool;
        fn project_service_drain_asset_activations(
            service: &mut ProjectService,
        ) -> Vec<ActivationOutcome>;
        fn project_service_drain_workspace_activations(service: &mut ProjectService) -> bool;
        type GeometryRepairSource;
        type GeometryRepairCandidate;
        type GeometryRepairCommit;
        fn geometry_repair_catalog(service: &ProjectService) -> Vec<GeometryRepairCatalogEntry>;
        fn geometry_repair_ordinals(service: &ProjectService, part: &str) -> Result<Vec<u32>>;
        fn geometry_repair_begin(
            service: &ProjectService,
            part: &str,
            ordinal: u32,
        ) -> Result<Box<GeometryRepairSource>>;
        fn geometry_repair_name(source: &GeometryRepairSource) -> &str;
        fn geometry_repair_format(source: &GeometryRepairSource) -> &str;
        fn geometry_repair_triangle_count(source: &GeometryRepairSource) -> u64;
        fn geometry_repair_brep(source: &GeometryRepairSource) -> Result<Vec<u8>>;
        fn geometry_repair_triangles(source: &GeometryRepairSource) -> Result<Vec<f64>>;
        fn geometry_repair_candidate(
            source: Box<GeometryRepairSource>,
            brep: Vec<u8>,
            triangles: &[f64],
            tolerance_mm: f64,
        ) -> Result<Box<GeometryRepairCandidate>>;
        fn geometry_repair_commit_begin(
            service: &mut ProjectService,
            candidate: Box<GeometryRepairCandidate>,
        ) -> Result<Box<GeometryRepairCommit>>;
        fn geometry_repair_commit_finish(
            write: Box<GeometryRepairCommit>,
        ) -> Box<ProjectOperationCompletion>;
        type VolumeMeshRequest;
        type VolumeMeshMatch;
        type VolumeMeshPreflight;
        type VolumeMeshCancellation;
        type MeshWorkerInputHandle;
        fn volume_mesh_begin_from_geometry(
            service: &mut ProjectService,
            part: &str,
            ordinal: u32,
            size_mm: f64,
        ) -> Result<Box<VolumeMeshRequest>>;
        /// 后台消费已准入请求，返回已查重的生成请求或可直接收尾的结果。
        fn volume_mesh_check_existing(request: Box<VolumeMeshRequest>) -> Box<VolumeMeshPreflight>;
        fn volume_mesh_preflight_info(preflight: &VolumeMeshPreflight) -> VolumeMeshPreflightInfo;
        fn volume_mesh_completed_match(
            completion: &ProjectOperationCompletion,
        ) -> Box<VolumeMeshMatch>;
        fn volume_mesh_match_info(matched: &VolumeMeshMatch) -> VolumeMeshMatchInfo;
        fn volume_mesh_published_asset(completion: &ProjectOperationCompletion) -> String;
        fn volume_mesh_synchronize_match(
            service: &mut ProjectService,
            matched: &VolumeMeshMatch,
        ) -> ProjectSnapshotResult;
        fn volume_mesh_cancellation(request: &VolumeMeshRequest) -> Box<VolumeMeshCancellation>;
        fn volume_mesh_cancel(handle: &VolumeMeshCancellation);
        fn mesh_worker_open() -> Result<Box<MeshWorkerInputHandle>>;
        fn mesh_worker_prepare_input(input: &mut MeshWorkerInputHandle) -> Result<()>;
        fn mesh_worker_cad_path(input: &MeshWorkerInputHandle) -> &str;
        fn mesh_worker_cad_is_step(input: &MeshWorkerInputHandle) -> bool;
        fn mesh_worker_max_size_mm(input: &MeshWorkerInputHandle) -> f64;
        fn mesh_worker_algorithm_3d(input: &MeshWorkerInputHandle) -> Result<f64>;
        fn mesh_worker_take_surface_points(input: &mut MeshWorkerInputHandle) -> Vec<f64>;
        fn mesh_worker_take_surface_triangles(input: &mut MeshWorkerInputHandle) -> Vec<u32>;
        fn mesh_worker_write_mesh(
            input: &MeshWorkerInputHandle,
            applied: &MeshWorkerAppliedSettings,
            node_tags: &[usize],
            points: &[f64],
            tet_nodes: &[usize],
            tri_nodes: &[usize],
            boundary_group_ends: &[usize],
        ) -> Result<()>;
        fn mesh_worker_write_failure(input: &MeshWorkerInputHandle, detail: &str) -> Result<()>;
        /// 仍需生成时在后台运行。已命中、失败或取消时直接返回完成值。
        fn volume_mesh_run(preflight: Box<VolumeMeshPreflight>) -> Box<ProjectOperationCompletion>;
        fn volume_mesh_abort_preflight(
            preflight: Box<VolumeMeshPreflight>,
            error: &str,
        ) -> Box<ProjectOperationCompletion>;
        fn volume_mesh_abort(
            request: Box<VolumeMeshRequest>,
            error: &str,
        ) -> Box<ProjectOperationCompletion>;
        /// 预览独占边界几何。资产 ID、坐标与三角面索引仅在句柄存活期间借用。
        type VolumeMeshPreview;
        fn volume_mesh_preview(
            project_path: &str,
            part: &str,
            selected_asset: &str,
        ) -> Result<Box<VolumeMeshPreview>>;
        fn volume_preview_asset(preview: &VolumeMeshPreview) -> &str;
        fn volume_preview_revision(preview: &VolumeMeshPreview) -> u64;
        fn volume_preview_project_revision(preview: &VolumeMeshPreview) -> u64;
        fn volume_preview_geometry_ordinal(preview: &VolumeMeshPreview) -> u32;
        fn volume_preview_reuses_source(preview: &VolumeMeshPreview) -> bool;
        fn volume_mesh_geometry_ordinal(service: &ProjectService, asset: &str) -> u32;
        fn volume_mesh_preserves_surface(service: &ProjectService, asset: &str) -> bool;
        /// 毫米坐标，每个点三个分量。
        fn volume_preview_coordinates(preview: &VolumeMeshPreview) -> &[f64];
        /// 每三个零起索引构成一个边界面，顺序沿用体网格边界。
        fn volume_preview_triangles(preview: &VolumeMeshPreview) -> &[u32];
        fn project_service_persisted_revision(service: &ProjectService) -> u64;
        fn project_volume_mesh_catalog(
            project_path: &str,
            persisted_revision: u64,
        ) -> Result<Vec<PartVolumeMeshes>>;
        fn project_part_asset_capabilities(
            project_path: &str,
            persisted_revision: u64,
            active_part: &str,
        ) -> Result<PartAssetCapabilities>;
        fn volume_mesh_bind(project_path: &str, part: &str, asset: &str) -> Result<()>;

        /// QML 服务销毁、事件循环退出后等待已接受写入；禁止在写入 worker 调用。
        fn finish_background_work();

        /// 安装 yuki_platform::crash 的信号处理器。
        /// 返回日志路径；log_dir 为空时用系统临时目录。
        fn install_crash_handler(log_dir: &str) -> Result<String>;
    }
}

/// Rust 客户端统一使用桥接类型。C++ 按领域分别包含对应桥接的生成头。
pub mod bridge {
    pub use super::export_bridge::bridge::*;
    pub use super::fill_bridge::bridge::*;
    pub use super::platform_bridge::bridge::*;
    pub use super::project_bridge::FileExchangeBackend;
    pub use super::project_bridge::*;
    pub use super::step_mesh_bridge::bridge::*;
}

// SAFETY: C++ 随预览请求独占移交后端。实现不持有 Qt 对象或线程绑定状态，
// 工作线程在解码完成前持有后端，转移期间没有其他引用可访问它。
#[allow(unsafe_code)]
unsafe impl Send for bridge::FileExchangeBackend {}

pub use bridge::{FfiRequest, FfiResponse};
