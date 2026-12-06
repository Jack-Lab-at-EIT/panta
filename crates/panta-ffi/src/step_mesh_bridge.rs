//! 命令行 STEP 网格生成、质量查询与导出命令的 CXX 边界，与工程 GUI 桥接分开生成。

use crate::step_mesh::{
    PreparedStepMesh, StepMeshProject, mesh_cli_open_project, prepared_step_mesh_size,
    prepared_step_mesh_source, step_mesh_commit, step_mesh_export_vtu, step_mesh_list,
    step_mesh_prepare, step_mesh_quality, step_mesh_section_vtu,
};

#[allow(unsafe_code)]
#[cxx::bridge(namespace = "panta::ffi")]
pub mod bridge {
    /// 法向和投影区间比例由 Rust 网格领域校验。
    pub struct MeshSectionPlane {
        pub normal_x: f64,
        pub normal_y: f64,
        pub normal_z: f64,
        pub fraction: f64,
    }

    unsafe extern "C++" {
        include!("rust/cxx.h");
        include!("panta-ffi/src/mesh_bridge.rs.h");

        type TetMeshData = crate::mesh_bridge::bridge::TetMeshData;
    }

    extern "Rust" {
        type StepMeshProject;
        type PreparedStepMesh;

        fn mesh_cli_open_project(path: &str) -> Result<Box<StepMeshProject>>;
        fn step_mesh_prepare(
            service: &StepMeshProject,
            source: &str,
            size_mm: &str,
        ) -> Result<Box<PreparedStepMesh>>;
        fn prepared_step_mesh_source(request: &PreparedStepMesh) -> &[u8];
        fn prepared_step_mesh_size(request: &PreparedStepMesh) -> f64;
        fn step_mesh_commit(
            service: &mut StepMeshProject,
            request: Box<PreparedStepMesh>,
            data: TetMeshData,
            source_face_count: u32,
            face_ids: Vec<u32>,
        ) -> Result<String>;
        fn step_mesh_list(service: &StepMeshProject) -> Result<String>;
        fn step_mesh_quality(service: &StepMeshProject, asset_id: &str) -> Result<String>;
        fn step_mesh_export_vtu(
            service: &StepMeshProject,
            asset_id: &str,
            output: &str,
        ) -> Result<()>;
        fn step_mesh_section_vtu(
            service: &StepMeshProject,
            asset_id: &str,
            plane: MeshSectionPlane,
            output: &str,
        ) -> Result<()>;
    }
}
