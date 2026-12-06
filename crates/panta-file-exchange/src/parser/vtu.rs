//! 外部 VTU 数据集与导入时的单位归一化。

use panta_mesh::SurfaceSummary;

pub use panta_mesh::{
    FieldAssociation as VtuAssociation, IndexedCell as VtuCell, IndexedMesh as VtuTopology,
    ScalarField as VtuField,
};

/// 预览、导出与显示读取外部 VTU 来源时允许的最大字节数。
pub const MAX_SOURCE_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) fn validate(dataset: &VtuDataset) -> Result<SurfaceSummary, String> {
    dataset.validate()?;
    validate_surface_summary(dataset.topology.surface_summary()?)
}

/// 复核 VTU 表面的实际显示范围。调用方在坐标换算后也应使用同一规则。
///
/// # Errors
///
/// 表面为空或坐标范围无法用有限数值表示时返回格式诊断。
pub fn validate_surface_summary(summary: SurfaceSummary) -> Result<SurfaceSummary, String> {
    if summary.triangle_count == 0 || summary.dimensions.iter().any(|size| !size.is_finite()) {
        return Err("invalid VTU surface bounds".to_owned());
    }
    Ok(summary)
}

/// 按源点和单元顺序持有 VTU 拓扑及标量。坐标尺度缺失时由导入者选择。
#[derive(Debug)]
pub struct VtuDataset {
    pub topology: VtuTopology,
    pub fields: Vec<VtuField>,
    pub skipped_arrays: Vec<String>,
    pub time: Option<f64>,
    pub millimetres_per_unit: Option<f64>,
}

impl VtuDataset {
    /// 复核原生解码的数据。点和单元各自的顺序决定字段元组的对应关系。
    ///
    /// # Errors
    ///
    /// 拓扑、字段、时间或坐标尺度无效时返回格式诊断。
    pub fn validate(&self) -> Result<(), String> {
        self.topology.validate()?;
        self.topology.validate_fields(&self.fields)?;
        if self.time.is_some_and(|time| !time.is_finite())
            || self
                .millimetres_per_unit
                .is_some_and(|scale| !valid_scale(scale))
        {
            return Err("VTU contains invalid coordinate units or time metadata".to_owned());
        }
        Ok(())
    }

    /// 原地换算到毫米，优先采用文件的毫米比例，并返回实际使用的比例。
    ///
    /// # Errors
    ///
    /// 缺少有效比例或换算结果会溢出时保留原坐标并返回诊断。
    pub fn normalize_coordinates(&mut self, requested_scale: Option<f64>) -> Result<f64, String> {
        let scale = self
            .millimetres_per_unit
            .or(requested_scale)
            .filter(|&value| valid_scale(value))
            .ok_or_else(|| "Select a length unit for the VTU coordinates".to_owned())?;
        if self
            .topology
            .points
            .iter()
            .flatten()
            .any(|coordinate| !(coordinate * scale).is_finite())
        {
            return Err("VTU coordinates overflow in millimetres".to_owned());
        }
        for coordinate in self.topology.points.iter_mut().flatten() {
            *coordinate *= scale;
        }
        self.millimetres_per_unit = Some(1.0);
        Ok(scale)
    }
}

fn valid_scale(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use panta_mesh::validate_tet_mesh;

    fn tetrahedron() -> VtuTopology {
        VtuTopology {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 2.0, 0.0],
                [0.0, 0.0, 3.0],
            ],
            cells: vec![VtuCell::Tetrahedron([0, 1, 2, 3])],
            labels: Vec::new(),
        }
    }

    #[test]
    fn volume_uses_source_connectivity_and_scales_once() -> Result<(), String> {
        let mut data = VtuDataset {
            topology: tetrahedron(),
            fields: Vec::new(),
            skipped_arrays: Vec::new(),
            time: Some(1.0),
            millimetres_per_unit: None,
        };
        data.validate()?;
        assert!(data.normalize_coordinates(None).is_err());
        assert_eq!(data.normalize_coordinates(Some(10.0))?, 10.0);
        let (surface, volume) = data.topology.surface_and_volume()?;
        assert_eq!(surface, data.topology.surface()?);
        let volume = volume.ok_or("no volume")?;
        assert_eq!(volume.tets[0].nodes, [0, 1, 2, 3]);
        assert_eq!(volume.boundary.len(), 4);
        assert_eq!(validate_tet_mesh(&volume).volume_mm3, 1000.0);
        Ok(())
    }

    #[test]
    fn indexed_surface_preserves_node_and_cell_values() -> Result<(), String> {
        let mut topology = tetrahedron();
        topology.points.push([50.0, 60.0, 70.0]);
        topology.cells = vec![VtuCell::Triangle([0, 1, 2]), VtuCell::Triangle([0, 3, 1])];
        topology.validate()?;
        let projection = topology.surface_projection()?;
        let surface = projection.surface();
        assert_eq!(surface.points, topology.points[..4]);
        assert_eq!(surface.triangles, [[0, 1, 2], [0, 3, 1]]);
        let (combined_surface, volume) = topology.surface_and_volume()?;
        assert!(volume.is_none());
        assert_eq!(
            combined_surface.triangles,
            vec![
                [topology.points[0], topology.points[1], topology.points[2]],
                [topology.points[0], topology.points[3], topology.points[1]],
            ]
        );
        let (points, range) = projection.project_display_values(
            VtuAssociation::Point,
            vec![10.0, 20.0, f64::NAN, 40.0, 500.0],
        )?;
        assert_eq!(points[..2], [10.0, 20.0]);
        assert!(points[2].is_nan());
        assert_eq!(points[3..], [40.0]);
        assert_eq!(range, Some([10.0, 40.0]));
        let (cells, range) =
            projection.project_display_values(VtuAssociation::Cell, vec![700.0, 800.0])?;
        assert_eq!(cells, [700.0, 800.0]);
        assert_eq!(range, Some([700.0, 800.0]));
        topology.cells.push(VtuCell::Triangle([0, 5, 1]));
        assert!(topology.validate().is_err());
        Ok(())
    }
}
