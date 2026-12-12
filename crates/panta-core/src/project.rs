//! 工程领域数据、诊断与应用服务的公共入口。
//!
//! 工程目录由宿主选择，工程模型和清单事务由 Rust 持有。Qt/QML 只通过
//! CXX adapter 传递 UTF-8 路径、名称和命令，不直接读写清单文件。

use panta_file_exchange::import::stl::StlImportSession;
mod activation_result;
mod error;
pub use activation_result::{CompletedActivation, ImportSurfaceDisplay};
mod mesh_binding;
mod mesh_cache;
mod model;
mod repository;
mod service;
mod variable_document;
mod workspace;
pub use error::ProjectError;
pub use mesh_binding::MeshBindingPlan;
pub(crate) use mesh_binding::fill_directory;
use mesh_cache::SurfaceMeshCache;
use model::ProjectState;
pub use model::{ProjectCommand, ProjectSnapshot};
pub use panta_file_exchange::import::stl::StlImportPreview;
pub use panta_file_exchange::import::{
    IMPORT_RECORD_VERSION, ImportFormat, ImportRecord, default_display_name,
    import_dialog_filter_source, import_file_globs, import_file_placeholder_source,
    import_file_suffixes, import_invalid_file_source,
};
pub use panta_file_exchange::parser::geometry::{
    GeometryImportInput, GeometryLayer, TriangleRange,
};
pub use panta_file_exchange::parser::grid::{DecodedXmlGrid, GridDataset};
pub use panta_file_exchange::parser::stl::STL_IMPORT_PARSER_VERSION;
pub use panta_file_exchange::parser::vtu::{VtuAssociation, VtuCell, VtuField, VtuTopology};
pub(crate) use repository::{WriteLeaseError, resolve_asset_path};
pub use service::{ProjectService, VariableDocumentError};
pub use variable_document::{VariableDocumentCompletion, VariableDocumentRequest};
pub use workspace::{
    ActivationRequest as WorkspaceActivationRequest, ActivationResultKind, CloseDocumentResult,
    DocumentDiagnostic, DocumentKind, DocumentState, DocumentWorkspace, WorkspaceDocument,
    WorkspaceSnapshot, activation_error_message_key,
    format_dimensions as format_project_dimensions, project_error_message_key,
};

mod command_job;
mod compute_budget;
pub use command_job::{ProjectOperation, ProjectOperationCompletion, ProjectOperationRequest};

mod analysis_sequence;
pub use analysis_sequence::{ANALYSIS_SEQUENCES, AnalysisSequenceDefinition};
mod analysis_mesh_type;
pub use analysis_mesh_type::{MESH_TYPES, SOLID_3D_MESH_TYPE};
mod asset_capabilities;
pub use asset_capabilities::{
    AnalysisMeshRevisionCapability, AssetCapabilities, FillJobCapability, ResultFieldCapability,
    SourceGeometryCapability, SourceMeshCapability,
};
mod plan_settings;
pub use plan_settings::PlanSettings;
mod process_settings;
pub use process_settings::{
    FLOW_RATE_CONSTRAINT, FillSettings, HOLDING_DURATION_CONSTRAINT, HOLDING_PRESSURE_CONSTRAINT,
    HOLDING_PROFILE_MAX_POINTS, HoldingProfilePoint, NumericConstraint,
    SWITCH_OVER_VOLUME_CONSTRAINT, TEMPERATURE_CONSTRAINT,
};
mod gate_location;
pub use gate_location::{GateLocationSettings, GateLocatorAlgorithm, NUMBER_OF_GATES_CONSTRAINT};
mod material;
pub use material::{MaterialDefinition, MaterialProperty, default_material};
mod file_export;
mod import;
mod import_flow;
// 生成器同时输出状态名称和清单，导入运行期只消费转移表。
#[allow(dead_code)]
mod import_states {
    include!(concat!(env!("OUT_DIR"), "/fsm/import_part.rs"));
}
pub use file_export::{ExportChoice, ExportDestination, ExportJob, ExportKind, ExportSelection};
pub use panta_file_exchange::export::NativeEncoder;
pub use panta_file_exchange::parser::vtu::MAX_SOURCE_BYTES as MAX_VTU_SOURCE_BYTES;
mod import_volume_mesh;
pub use import_volume_mesh::{CheckedImportVolumeMesh, PreparedImportVolumeMesh, VolumeMeshMatch};
mod mesh_assets;
pub mod mesh_worker;
mod native_import;
pub use native_import::{NativeImportCancellation, NativeImportScope, NativeImportSource};
mod geometry_import;
pub use geometry_import::{PreparedGeometryImport, occt_preview_thread_limits};
mod geometry_repair;
pub use geometry_repair::{GeometryRepairSource, PreparedGeometryRepairCommit};
mod indexed_import;
pub use indexed_import::{ImportedVtuDisplay, PreparedIndexedImport, VtuDisplayInput};
mod mesh_results;
mod parallel_import;
mod series_import;
mod step_mesh;
pub use mesh_results::MeshResultField;
pub use step_mesh::section::StepMeshSectionCompletion;
pub use step_mesh::{GeneratedStepMesh, PreparedStepMesh, tet_quality_thread_limits};
mod preview;
pub use preview::{ImportPreview, ImportPreviewKind, PreparedImport};
mod storage;

pub use crate::fsm::open_saved_stl::{ActivationAttempt, Outcome, OutcomeKind};

/// 无几何修复记录的工程清单 schema 版本。
pub const PROJECT_SCHEMA_VERSION: u32 = 5;
const PROJECT_FILE_EXTENSION: &str = "panta";

#[cfg(test)]
#[path = "../../../tests/support/rust/temp_directory.rs"]
pub(crate) mod temp_directory;

#[cfg(test)]
mod tests;
