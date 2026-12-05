//! VTU 解码结果的领域校验及节点、单元到显示面的对应关系。

use panta_mesh::{SurfaceMesh, SurfaceTriangle, TetMesh, Tetrahedron, validate_tet_mesh};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VtuCell {
    Triangle([u32; 3]),
    Tetrahedron([u32; 4]),
}

impl VtuCell {
    pub(crate) fn nodes(&self) -> &[u32] {
        match self {
            Self::Triangle(nodes) => nodes,
            Self::Tetrahedron(nodes) => nodes,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialOrd, Ord, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VtuAssociation {
    Point,
    Cell,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VtuField {
    pub association: VtuAssociation,
    pub name: String,
    pub units: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VtuTopology {
    pub points: Vec<[f64; 3]>,
    pub cells: Vec<VtuCell>,
    /// 保留检查输出的区域、边界面和来源拓扑标签；数组与原单元逐项对应。
    pub labels: Vec<VtuField>,
}

#[derive(Debug)]
pub struct VtuDataset {
    pub topology: VtuTopology,
    pub fields: Vec<VtuField>,
    pub skipped_arrays: Vec<String>,
    pub time: Option<f64>,
    pub millimetres_per_unit: Option<f64>,
}

#[derive(Clone, Copy)]
struct DisplayFace {
    nodes: [u32; 3],
    cell: usize,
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

impl VtuTopology {
    pub fn validate(&self) -> Result<(), String> {
        if self.points.is_empty()
            || self.cells.is_empty()
            || self.points.iter().flatten().any(|value| !value.is_finite())
        {
            return Err("VTU mesh requires finite points and at least one cell".to_owned());
        }
        for (index, cell) in self.cells.iter().enumerate() {
            let nodes = cell.nodes();
            if nodes.iter().enumerate().any(|(position, node)| {
                *node as usize >= self.points.len() || nodes[..position].contains(node)
            }) {
                return Err(format!("Invalid VTU connectivity at cell {index}"));
            }
            if let VtuCell::Triangle(nodes) = cell {
                let [a, b, c] = nodes.map(|node| self.points[node as usize]);
                let ab = std::array::from_fn::<_, 3, _>(|axis| b[axis] - a[axis]);
                let ac = std::array::from_fn::<_, 3, _>(|axis| c[axis] - a[axis]);
                let cross = [
                    ab[1] * ac[2] - ab[2] * ac[1],
                    ab[2] * ac[0] - ab[0] * ac[2],
                    ab[0] * ac[1] - ab[1] * ac[0],
                ];
                if cross.iter().all(|&value| value == 0.0)
                    || cross.iter().any(|value| !value.is_finite())
                {
                    return Err(format!("Degenerate VTU triangle at cell {index}"));
                }
            }
        }
        self.validate_fields(&self.labels)?;
        for label in &self.labels {
            if label.association != VtuAssociation::Cell
                || label.values.iter().flatten().any(|&value| {
                    value != -1.0
                        && (value < 0.0 || value > f64::from(u32::MAX) || value.fract() != 0.0)
                })
            {
                return Err(format!("Invalid VTU cell label {}", label.name));
            }
        }
        Ok(())
    }

    pub fn validate_fields(&self, fields: &[VtuField]) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for field in fields {
            let count = match field.association {
                VtuAssociation::Point => self.points.len(),
                VtuAssociation::Cell => self.cells.len(),
            };
            if field.name.is_empty()
                || !names.insert((field.association, field.name.as_str()))
                || field.values.len() != count
                || field
                    .values
                    .iter()
                    .flatten()
                    .any(|value| !value.is_finite())
            {
                return Err(format!("Invalid VTU scalar field {}", field.name));
            }
        }
        Ok(())
    }

    /// 保持已有表面三角形及其单元顺序。仅对没有显式边界的体网格提取外表面。
    fn display_faces(&self) -> Result<Vec<DisplayFace>, String> {
        let supplied: Vec<_> = self
            .cells
            .iter()
            .enumerate()
            .filter_map(|(cell, kind)| match kind {
                VtuCell::Triangle(nodes) => Some(DisplayFace {
                    nodes: *nodes,
                    cell,
                }),
                VtuCell::Tetrahedron(_) => None,
            })
            .collect();
        if !self
            .cells
            .iter()
            .any(|cell| matches!(cell, VtuCell::Tetrahedron(_)))
        {
            return Ok(supplied);
        }
        let mut boundary = self.tetrahedron_boundary()?;
        if supplied.is_empty() {
            return Ok(boundary.into_values().collect());
        }
        for face in &supplied {
            if boundary.remove(&sorted(face.nodes)).is_none() {
                return Err("A VTU boundary triangle is not a unique outside face".to_owned());
            }
        }
        if !boundary.is_empty() {
            return Err("VTU boundary triangles do not cover the outside faces".to_owned());
        }
        Ok(supplied)
    }

    fn tetrahedron_boundary(&self) -> Result<BTreeMap<[u32; 3], DisplayFace>, String> {
        let mut incidence = BTreeMap::new();
        for (cell, kind) in self.cells.iter().enumerate() {
            let VtuCell::Tetrahedron([a, b, c, d]) = *kind else {
                continue;
            };
            for nodes in [[b, c, d], [a, d, c], [a, b, d], [a, c, b]] {
                match incidence.entry(sorted(nodes)) {
                    Entry::Vacant(entry) => {
                        entry.insert(Some(DisplayFace { nodes, cell }));
                    }
                    Entry::Occupied(mut entry) => {
                        let [x, y, z] = nodes;
                        if !entry.get().is_some_and(|face| {
                            [[x, z, y], [y, x, z], [z, y, x]].contains(&face.nodes)
                        }) {
                            return Err(
                                "VTU has inconsistent or nonmanifold tetrahedron faces".to_owned()
                            );
                        }
                        entry.insert(None);
                    }
                }
            }
        }
        Ok(incidence
            .into_iter()
            .filter_map(|(key, face)| face.map(|face| (key, face)))
            .collect())
    }

    pub fn surface(&self) -> Result<SurfaceMesh, String> {
        let faces = self.display_faces()?;
        let triangles = faces
            .iter()
            .map(|face| face.nodes.map(|node| self.points[node as usize]))
            .collect();
        Ok(SurfaceMesh { triangles })
    }

    pub fn surface_values(&self, field: &VtuField) -> Result<Vec<f64>, String> {
        self.validate_fields(std::slice::from_ref(field))?;
        let faces = self.display_faces()?;
        Ok(faces
            .iter()
            .flat_map(|face| {
                match field.association {
                    VtuAssociation::Point => face.nodes.map(|node| field.values[node as usize]),
                    VtuAssociation::Cell => [field.values[face.cell]; 3],
                }
                .map(|value| value.unwrap_or(f64::NAN))
            })
            .collect())
    }

    pub fn volume(&self) -> Result<Option<TetMesh>, String> {
        let tets: Vec<_> = self
            .cells
            .iter()
            .enumerate()
            .filter_map(|(index, kind)| match kind {
                VtuCell::Tetrahedron(nodes) => Some((index, *nodes)),
                VtuCell::Triangle(_) => None,
            })
            .collect();
        if tets.is_empty() {
            return Ok(None);
        }
        let regions = self.cell_label("region_id");
        let groups = self.cell_label("boundary_group_id");
        let faces = self.display_faces()?;
        let boundary = self.tetrahedron_boundary()?;
        let region_ids = group_ids(tets.iter().map(|(index, _)| label_at(regions, *index)));
        let group_ids = group_ids(faces.iter().map(|face| label_at(groups, face.cell)));
        let mesh = TetMesh {
            nodes: self.points.clone(),
            tets: tets
                .into_iter()
                .map(|(cell, nodes)| Tetrahedron {
                    nodes,
                    region: region_ids[&label_at(regions, cell)],
                })
                .collect(),
            boundary: faces
                .into_iter()
                .map(|face| SurfaceTriangle {
                    nodes: boundary[&sorted(face.nodes)].nodes,
                    group: group_ids[&label_at(groups, face.cell)],
                })
                .collect(),
            region_count: region_ids.len() as u32,
            boundary_group_count: group_ids.len() as u32,
        };
        let check = validate_tet_mesh(&mesh);
        if !check.is_ok() {
            return Err(check.issues.join("; "));
        }
        Ok(Some(mesh))
    }

    fn cell_label(&self, name: &str) -> Option<&VtuField> {
        self.labels
            .iter()
            .find(|field| field.association == VtuAssociation::Cell && field.name == name)
    }
}

fn sorted(mut nodes: [u32; 3]) -> [u32; 3] {
    nodes.sort_unstable();
    nodes
}

fn label_at(field: Option<&VtuField>, index: usize) -> u32 {
    field
        .and_then(|field| field.values[index])
        .filter(|&value| value >= 0.0 && value <= f64::from(u32::MAX) && value.fract() == 0.0)
        .map_or(0, |value| value as u32)
}

fn group_ids(labels: impl Iterator<Item = u32>) -> BTreeMap<u32, u32> {
    labels
        .collect::<BTreeSet<_>>()
        .into_iter()
        .enumerate()
        .map(|(index, label)| (label, index as u32))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let volume = data.topology.volume()?.ok_or("no volume")?;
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
        let points = topology.surface_values(&point)?;
        assert!(points[2].is_nan());
        assert_eq!(points[3..], [10.0, 40.0, 20.0]);
        assert_eq!(
            topology.surface_values(&cell)?,
            [700.0, 700.0, 700.0, 800.0, 800.0, 800.0]
        );
        topology.cells.push(VtuCell::Triangle([0, 4, 1]));
        assert!(topology.validate().is_err());
        Ok(())
    }
}
