//! 网格 IR 批量校验的 CXX 边界，与工程、填充和导出桥接分开生成。

use crate::mesh::{mesh_allocate_tet_data, mesh_validate_tet};

#[allow(unsafe_code)]
#[cxx::bridge(namespace = "panta::ffi")]
pub mod bridge {
    /// native Netgen 转换结果的批量输入。坐标每三项一个节点；tet 每四项、
    /// boundary 每三项一个单元；区域 / 分组数组各与对应单元数一致。
    pub struct TetMeshData {
        pub nodes: Vec<f64>,
        pub tets: Vec<u32>,
        pub tet_regions: Vec<u32>,
        pub boundary: Vec<u32>,
        pub boundary_groups: Vec<u32>,
        pub region_count: u32,
        pub boundary_group_count: u32,
    }

    /// Rust 领域校验结果；诊断和有效网格总体积统一从 Rust 返回。
    pub struct TetMeshValidation {
        pub issues: Vec<String>,
        pub volume_mm3: f64,
    }

    extern "Rust" {
        /// 分配已初始化的定长缓冲，native 直接写入对应数组。
        fn mesh_allocate_tet_data(
            node_count: usize,
            tet_count: usize,
            boundary_count: usize,
        ) -> Result<TetMeshData>;
        fn mesh_validate_tet(data: TetMeshData) -> TetMeshValidation;
    }
}
