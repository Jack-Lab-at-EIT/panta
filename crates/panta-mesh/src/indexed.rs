//! 工程索引网格与从同一拓扑派生的显示和分析表示。

use crate::{SurfaceMesh, SurfaceTriangle, TetMesh, Tetrahedron, validate_tet_mesh};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

#[derive(Debug, Clone, Copy, PartialEq)]
/// 有序单元引用毫米节点表中的零起索引。
pub enum IndexedCell {
    Triangle([u32; 3]),
    Tetrahedron([u32; 4]),
}

impl IndexedCell {
    /// 返回单元局部节点顺序中的零起索引。
    pub fn nodes(&self) -> &[u32] {
        match self {
            Self::Triangle(nodes) => nodes,
            Self::Tetrahedron(nodes) => nodes,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialOrd, Ord, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// 标量元组按原始节点或单元顺序对应。
pub enum FieldAssociation {
    Point,
    Cell,
}

#[derive(Debug, Clone, PartialEq)]
/// 标量值以 `None` 表示缺失数据。有效值必须有限。
pub struct ScalarField {
    pub association: FieldAssociation,
    pub name: String,
    pub units: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
/// 有序网格拓扑。坐标相同的原始节点可具有不同索引。
pub struct IndexedMesh {
    pub points: Vec<[f64; 3]>,
    pub cells: Vec<IndexedCell>,
    /// 保留检查输出的区域、边界面和来源拓扑标签；数组与原单元逐项对应。
    pub labels: Vec<ScalarField>,
}

#[derive(Clone, Copy)]
struct DisplayFace {
    nodes: [u32; 3],
    cell: usize,
}

impl IndexedMesh {
    /// 校验节点、单元连接和可选单元标签，供文件边界与持久化入口调用。
    pub fn validate(&self) -> Result<(), String> {
        if self.points.is_empty()
            || self.cells.is_empty()
            || self.points.iter().flatten().any(|value| !value.is_finite())
        {
            return Err("Indexed mesh requires finite points and at least one cell".to_owned());
        }
        for (index, cell) in self.cells.iter().enumerate() {
            let nodes = cell.nodes();
            if nodes.iter().enumerate().any(|(position, node)| {
                *node as usize >= self.points.len() || nodes[..position].contains(node)
            }) {
                return Err(format!("Invalid mesh connectivity at cell {index}"));
            }
            if let IndexedCell::Triangle(nodes) = cell {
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
                    return Err(format!("Degenerate mesh triangle at cell {index}"));
                }
            }
        }
        self.validate_fields(&self.labels)?;
        for label in &self.labels {
            if label.association != FieldAssociation::Cell
                || label.values.iter().flatten().any(|&value| {
                    value != -1.0
                        && (value < 0.0 || value > f64::from(u32::MAX) || value.fract() != 0.0)
                })
            {
                return Err(format!("Invalid mesh cell label {}", label.name));
            }
        }
        Ok(())
    }

    /// 校验标量字段与节点或单元数量的对应关系及字段标识唯一性。
    pub fn validate_fields(&self, fields: &[ScalarField]) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for field in fields {
            let count = match field.association {
                FieldAssociation::Point => self.points.len(),
                FieldAssociation::Cell => self.cells.len(),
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
                return Err(format!("Invalid mesh scalar field {}", field.name));
            }
        }
        Ok(())
    }

    fn supplied_faces(&self) -> impl Iterator<Item = DisplayFace> + '_ {
        self.cells
            .iter()
            .enumerate()
            .filter_map(|(cell, kind)| match kind {
                IndexedCell::Triangle(nodes) => Some(DisplayFace {
                    nodes: *nodes,
                    cell,
                }),
                IndexedCell::Tetrahedron(_) => None,
            })
    }

    /// 保持输入表面的顺序与绕序，并检查体网格的显式边界覆盖全部外表面。
    fn display_faces(&self) -> Result<Vec<DisplayFace>, String> {
        if !self
            .cells
            .iter()
            .any(|cell| matches!(cell, IndexedCell::Tetrahedron(_)))
        {
            return Ok(self.supplied_faces().collect());
        }
        self.match_boundary_faces(self.tetrahedron_boundary()?, |supplied, _| supplied)
    }

    fn match_boundary_faces(
        &self,
        mut boundary: BTreeMap<[u32; 3], DisplayFace>,
        match_face: impl Fn(DisplayFace, DisplayFace) -> DisplayFace,
    ) -> Result<Vec<DisplayFace>, String> {
        let mut supplied = self.supplied_faces().peekable();
        if supplied.peek().is_none() {
            return Ok(boundary.into_values().collect());
        }
        let mut faces = Vec::with_capacity(boundary.len());
        for face in supplied {
            let Some(outside) = boundary.remove(&sorted(face.nodes)) else {
                return Err("A boundary triangle is not a unique outside face".to_owned());
            };
            faces.push(match_face(face, outside));
        }
        if !boundary.is_empty() {
            return Err("Boundary triangles do not cover the outside faces".to_owned());
        }
        Ok(faces)
    }

    fn tetrahedron_boundary(&self) -> Result<BTreeMap<[u32; 3], DisplayFace>, String> {
        let mut incidence = BTreeMap::new();
        for (cell, kind) in self.cells.iter().enumerate() {
            let IndexedCell::Tetrahedron([a, b, c, d]) = *kind else {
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
                                "Mesh has inconsistent or nonmanifold tetrahedron faces".to_owned()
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

    /// 从已通过结构校验的网格提取显示表面，保留显式边界的单元顺序。
    pub fn surface(&self) -> Result<SurfaceMesh, String> {
        self.materialize_surface(self.display_faces()?.into_iter().map(|face| face.nodes))
    }

    fn materialize_surface(
        &self,
        faces: impl Iterator<Item = [u32; 3]>,
    ) -> Result<SurfaceMesh, String> {
        let point = |index: u32| {
            self.points
                .get(index as usize)
                .copied()
                .ok_or_else(|| format!("Display face refers to unknown node {index}"))
        };
        let triangles = faces
            .map(|[a, b, c]| Ok([point(a)?, point(b)?, point(c)?]))
            .collect::<Result<_, String>>()?;
        Ok(SurfaceMesh { triangles })
    }

    /// 从已通过结构校验的网格一次提取表面及每个三角形顶点的场值。
    pub fn surface_and_values(
        &self,
        field: &ScalarField,
    ) -> Result<(SurfaceMesh, Vec<f64>), String> {
        self.validate_fields(std::slice::from_ref(field))?;
        let faces = self.display_faces()?;
        let surface = self.materialize_surface(faces.iter().map(|face| face.nodes))?;
        let values = faces
            .iter()
            .flat_map(|face| {
                match field.association {
                    FieldAssociation::Point => face.nodes.map(|node| field.values[node as usize]),
                    FieldAssociation::Cell => [field.values[face.cell]; 3],
                }
                .map(|value| value.unwrap_or(f64::NAN))
            })
            .collect();
        Ok((surface, values))
    }

    /// 从已通过结构校验的网格提取分析体网格并校验闭合四面体边界。
    /// 纯表面网格返回 `None`。
    pub fn volume(&self) -> Result<Option<TetMesh>, String> {
        let tets: Vec<_> = self
            .cells
            .iter()
            .enumerate()
            .filter_map(|(index, kind)| match kind {
                IndexedCell::Tetrahedron(nodes) => Some((index, *nodes)),
                IndexedCell::Triangle(_) => None,
            })
            .collect();
        if tets.is_empty() {
            return Ok(None);
        }
        let regions = self.cell_label("region_id");
        let groups = self.cell_label("boundary_group_id");
        let faces =
            self.match_boundary_faces(self.tetrahedron_boundary()?, |supplied, outside| {
                DisplayFace {
                    nodes: outside.nodes,
                    cell: supplied.cell,
                }
            })?;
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
                    nodes: face.nodes,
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

    /// 一起派生显示表面和分析体网格，共用已提取的外边界并保留显式表面的原始绕序。
    pub fn surface_and_volume(&self) -> Result<(SurfaceMesh, Option<TetMesh>), String> {
        let volume = self.volume()?;
        let mut supplied = self.supplied_faces().peekable();
        let surface = match &volume {
            Some(volume) if supplied.peek().is_none() => {
                self.materialize_surface(volume.boundary.iter().map(|face| face.nodes))?
            }
            _ => self.materialize_surface(supplied.map(|face| face.nodes))?,
        };
        Ok((surface, volume))
    }

    fn cell_label(&self, name: &str) -> Option<&ScalarField> {
        self.labels
            .iter()
            .find(|field| field.association == FieldAssociation::Cell && field.name == name)
    }
}

fn sorted(mut nodes: [u32; 3]) -> [u32; 3] {
    nodes.sort_unstable();
    nodes
}

fn label_at(field: Option<&ScalarField>, index: usize) -> u32 {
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

    #[test]
    fn explicit_boundary_keeps_cell_order_and_uses_outward_winding_for_analysis()
    -> Result<(), String> {
        let mut mesh = IndexedMesh {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            cells: vec![
                IndexedCell::Triangle([0, 1, 2]),
                IndexedCell::Tetrahedron([0, 1, 2, 3]),
                IndexedCell::Triangle([1, 2, 3]),
                IndexedCell::Triangle([0, 3, 1]),
                IndexedCell::Triangle([0, 2, 3]),
            ],
            labels: vec![ScalarField {
                association: FieldAssociation::Cell,
                name: "boundary_group_id".to_owned(),
                units: String::new(),
                values: vec![Some(10.0), None, Some(20.0), Some(10.0), Some(20.0)],
            }],
        };
        mesh.validate()?;
        let (surface, volume) = mesh.surface_and_volume()?;
        assert_eq!(surface, mesh.surface()?);
        assert_eq!(
            surface.triangles[0],
            [0, 1, 2].map(|node| mesh.points[node])
        );
        assert_eq!(
            surface.triangles[2],
            [0, 3, 1].map(|node| mesh.points[node])
        );

        assert_eq!(volume, mesh.volume()?);
        let volume = volume.ok_or("missing volume")?;
        let boundary: Vec<_> = volume
            .boundary
            .iter()
            .map(|face| (face.nodes, face.group))
            .collect();
        assert_eq!(
            boundary,
            [
                ([0, 2, 1], 0),
                ([1, 2, 3], 1),
                ([0, 1, 3], 0),
                ([0, 3, 2], 1)
            ]
        );

        mesh.cells.pop();
        mesh.labels[0].values.pop();
        assert!(
            matches!(mesh.surface_and_volume(), Err(error) if error.contains("cover the outside faces"))
        );
        mesh.cells.push(IndexedCell::Triangle([0, 2, 1]));
        mesh.labels[0].values.push(None);
        assert!(matches!(mesh.volume(), Err(error) if error.contains("not a unique outside face")));
        Ok(())
    }
}
