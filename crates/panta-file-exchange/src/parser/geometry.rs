//! STEP 和 IGES 原生解码交给 Rust 的几何数据契约。

use panta_mesh::{SurfaceMesh, SurfaceSummary};

/// 原生解码产生的自有数据。坐标已换算为毫米，`source_units` 记录来源单位。
/// STEP 的空 B-rep 表示只有来源内嵌的三角面。
pub struct GeometryImportInput {
    pub mesh: SurfaceMesh,
    pub brep: Vec<u8>,
    pub embedded_triangle_count: u64,
    pub can_mesh_solid: bool,
    pub source_units: String,
}

pub(crate) fn validate(
    input: &GeometryImportInput,
    format: crate::import::ImportFormat,
) -> Result<SurfaceSummary, String> {
    if format == crate::import::ImportFormat::Iges && input.brep.is_empty() {
        return Err("IGES contains no exact B-rep".to_owned());
    }
    let summary = input.mesh.summary();
    if summary.triangle_count == 0
        || input.embedded_triangle_count > summary.triangle_count
        || !input.mesh.has_valid_corner_normals()
        || (input.brep.is_empty()
            && (input.can_mesh_solid || input.embedded_triangle_count != summary.triangle_count))
        || summary.dimensions.iter().any(|value| !value.is_finite())
        || input
            .mesh
            .triangles
            .iter()
            .flatten()
            .flatten()
            .any(|value| !value.is_finite())
    {
        return Err(format!(
            "invalid {} geometry or surface",
            format.id().to_ascii_uppercase()
        ));
    }
    Ok(summary)
}
