//! 外部 VTU 数据集与导入时的单位归一化。

use super::grid::{self, GridDataset};
use panta_mesh::SurfaceSummary;

pub use panta_mesh::{
    FieldAssociation as VtuAssociation, IndexedCell as VtuCell, IndexedMesh as VtuTopology,
    ScalarField as VtuField,
};

/// 预览、导出与显示读取外部 VTU 来源时允许的最大字节数。
pub const MAX_SOURCE_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) fn validate(dataset: &GridDataset) -> Result<SurfaceSummary, String> {
    grid::validate(dataset)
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
        let mut data = GridDataset {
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
