//! 命令行 STEP 网格生成、质量查询与导出命令的 CXX 边界，与工程 GUI 桥接分开生成。

use crate::step_mesh::{
    StepMeshProject, mesh_cli_open_project, step_mesh_export_vtu, step_mesh_generate,
    step_mesh_list, step_mesh_quality, step_mesh_section_vtu,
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

    extern "Rust" {
        type StepMeshProject;

        fn mesh_cli_open_project(path: &str) -> Result<Box<StepMeshProject>>;
        fn step_mesh_generate(
            service: &mut StepMeshProject,
            source: &str,
            size_mm: &str,
            boundary_threads: u32,
            volume_threads: u32,
        ) -> Result<String>;
        fn step_mesh_list(service: &StepMeshProject) -> Result<String>;
        fn step_mesh_quality(
            service: &StepMeshProject,
            asset_id: &str,
            quality_threads: u32,
        ) -> Result<String>;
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
