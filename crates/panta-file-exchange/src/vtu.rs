//! 外部 VTU 数据集与导入时的单位归一化。

pub use panta_mesh::{
    FieldAssociation as VtuAssociation, IndexedCell as VtuCell, IndexedMesh as VtuTopology,
    ScalarField as VtuField,
};

#[derive(Debug)]
pub struct VtuDataset {
    pub topology: VtuTopology,
    pub fields: Vec<VtuField>,
    pub skipped_arrays: Vec<String>,
    pub time: Option<f64>,
    pub millimetres_per_unit: Option<f64>,
}

impl VtuDataset {
    /// 从解码 DTO 构建来源快照。VTU 点和单元序号是字段关联的唯一依据。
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
        topology.cells = vec![VtuCell::Triangle([0, 1, 2]), VtuCell::Triangle([0, 3, 1])];
        let point = VtuField {
            association: VtuAssociation::Point,
            name: "temperature".to_owned(),
            units: "K".to_owned(),
            values: vec![Some(10.0), Some(20.0), None, Some(40.0)],
        };
        let cell = VtuField {
            association: VtuAssociation::Cell,
            name: "pressure".to_owned(),
            units: "Pa".to_owned(),
            values: vec![Some(700.0), Some(800.0)],
        };
        topology.validate()?;
        let (surface, points) = topology.surface_and_values(&point)?;
        let (combined_surface, volume) = topology.surface_and_volume()?;
        assert_eq!(combined_surface, surface);
        assert!(volume.is_none());
        assert_eq!(
            surface.triangles,
            vec![
                [topology.points[0], topology.points[1], topology.points[2]],
                [topology.points[0], topology.points[3], topology.points[1]],
            ]
        );
        assert!(points[2].is_nan());
        assert_eq!(points[3..], [10.0, 40.0, 20.0]);
        assert_eq!(
            topology.surface_and_values(&cell)?.1,
            [700.0, 700.0, 700.0, 800.0, 800.0, 800.0]
        );
        topology.cells.push(VtuCell::Triangle([0, 4, 1]));
        assert!(topology.validate().is_err());
        Ok(())
    }
}
