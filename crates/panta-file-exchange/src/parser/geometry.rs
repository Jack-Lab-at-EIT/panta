//! STEP 和 IGES 原生解码交给 Rust 的几何数据契约。

use panta_mesh::{SurfaceMesh, SurfaceSummary};
use serde::{Deserialize, Serialize};

/// 源几何图层在展开显示三角面数组中的连续片段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriangleRange {
    pub begin: u64,
    pub end: u64,
}

/// 来源文件中的逻辑图层。名称为空表示没有来源图层的实体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeometryLayer {
    pub name: String,
    pub ranges: Vec<TriangleRange>,
}

/// 原生解码产生的自有数据。坐标已换算为毫米，`source_units` 记录来源单位。
/// STEP 的空 B-rep 表示只有来源内嵌的三角面。
pub struct GeometryImportInput {
    pub mesh: SurfaceMesh,
    pub layers: Vec<GeometryLayer>,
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
    if !validate_layers(&input.layers, format.id(), summary.triangle_count)
        || summary.triangle_count == 0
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

pub fn validate_layers(layers: &[GeometryLayer], format_id: &str, count: u64) -> bool {
    if !layers.is_empty() && format_id != crate::import::ImportFormat::Step.id() {
        return false;
    }
    layers.iter().all(|layer| {
        !layer.ranges.is_empty()
            && layer
                .ranges
                .iter()
                .all(|range| range.begin < range.end && range.end <= count)
            && layer
                .ranges
                .windows(2)
                .all(|ranges| ranges[0].end < ranges[1].begin)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(ranges: &[(u64, u64)]) -> GeometryLayer {
        GeometryLayer {
            name: "body".into(),
            ranges: ranges
                .iter()
                .map(|&(begin, end)| TriangleRange { begin, end })
                .collect(),
        }
    }

    #[test]
    fn validates_nonempty_bounded_sorted_coalesced_ranges() {
        let format = crate::import::ImportFormat::Step.id();
        assert!(validate_layers(&[layer(&[(0, 2), (4, 6)])], format, 6));
        assert!(!validate_layers(&[layer(&[(0, 0)])], format, 6));
        assert!(!validate_layers(&[layer(&[(0, 7)])], format, 6));
        assert!(!validate_layers(&[layer(&[(2, 4), (3, 5)])], format, 6));
        assert!(!validate_layers(&[layer(&[(0, 2), (2, 4)])], format, 6));
        assert!(!validate_layers(&[layer(&[(4, 5), (1, 2)])], format, 6));
        assert!(!validate_layers(
            &[layer(&[(0, 1)])],
            crate::import::ImportFormat::Iges.id(),
            6
        ));
        assert!(validate_layers(
            &[layer(&[(0, 3)]), layer(&[(2, 5)])],
            format,
            6
        ));
    }
}
