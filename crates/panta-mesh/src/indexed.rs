//! 工程索引网格与从同一拓扑派生的显示和分析表示。

use crate::{
    SurfaceBounds, SurfaceMesh, SurfaceSummary, SurfaceTriangle, TetMesh, Tetrahedron,
    validate_tet_mesh,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, hash_map::Entry};

#[derive(Debug, Clone, Copy, PartialEq)]
/// 有序单元以零起索引引用节点表。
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

#[derive(Debug, Clone, Copy)]
struct DisplayFace {
    nodes: [u32; 3],
    cell: usize,
}

struct BoundaryFaces {
    faces: HashMap<[u32; 3], Option<DisplayFace>>,
    outside_count: usize,
}

/// 紧凑显示表面。坐标沿用源网格单位，三角面的零起索引引用本表的点。
/// 源节点坐标相同时仍保留各自的索引，避免合并不同的点场值。
#[derive(Debug, PartialEq)]
pub struct IndexedSurface {
    pub points: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl IndexedSurface {
    fn compact(
        points: &[[f64; 3]],
        faces: impl Iterator<Item = [u32; 3]>,
        mut record_node: impl FnMut(u32),
    ) -> Result<Self, String> {
        let mut surface = Self {
            points: Vec::new(),
            triangles: Vec::new(),
        };
        let mut indices = vec![u32::MAX; points.len()];
        for face in faces {
            let mut triangle = [0; 3];
            for (corner, source) in triangle.iter_mut().zip(face) {
                let index = indices
                    .get_mut(source as usize)
                    .ok_or_else(|| format!("Display face refers to unknown node {source}"))?;
                if *index != u32::MAX {
                    *corner = *index;
                } else {
                    *corner = u32::try_from(surface.points.len())
                        .ok()
                        .filter(|&value| value != u32::MAX)
                        .ok_or_else(|| "Display surface has too many nodes".to_owned())?;
                    *index = *corner;
                    surface.points.push(points[source as usize]);
                    record_node(source);
                }
            }
            surface.triangles.push(triangle);
        }
        Ok(surface)
    }
}

impl TetMesh {
    /// 提取参与体网格边界的节点，保持原边界面顺序与绕序。
    ///
    /// # Errors
    ///
    /// 边界引用越界或紧凑节点无法用索引表示时返回错误。
    pub fn indexed_surface(&self) -> Result<IndexedSurface, String> {
        IndexedSurface::compact(
            &self.nodes,
            self.boundary.iter().map(|face| face.nodes),
            |_| {},
        )
    }
}

/// 显示几何和原始场元组的对应关系，可供同一拓扑的多个字段共享。
#[derive(Debug)]
pub struct IndexedSurfaceProjection {
    surface: IndexedSurface,
    source_points: Vec<u32>,
    // 纯三角网格的显示面按源单元顺序排列，直接使用整个场数组。
    source_cells: Option<Vec<usize>>,
    points: usize,
    cells: usize,
}

impl IndexedSurfaceProjection {
    pub fn surface(&self) -> &IndexedSurface {
        &self.surface
    }

    /// 返回该关联在源网格中应有的元组数，供读取字段时校验。
    pub fn value_count(&self, association: FieldAssociation) -> usize {
        match association {
            FieldAssociation::Point => self.points,
            FieldAssociation::Cell => self.cells,
        }
    }

    /// 将已校验的有限值或 NaN 缺失值投影为显示数组，并求可见值的范围。
    /// 单元顺序未改变时直接移交源缓冲。没有可见有限值时返回空范围。
    ///
    /// # Errors
    ///
    /// 源缓冲的元组数量和该关联的网格元组数不一致时返回错误。
    pub fn project_display_values(
        &self,
        association: FieldAssociation,
        source: Vec<f64>,
    ) -> Result<(Vec<f64>, Option<[f64; 2]>), String> {
        if source.len() != self.value_count(association) {
            return Err("Invalid display field tuple count".to_owned());
        }
        let mut range = [f64::INFINITY, f64::NEG_INFINITY];
        let mut observe = |value: f64| {
            if value.is_finite() {
                range[0] = range[0].min(value);
                range[1] = range[1].max(value);
            }
            value
        };
        let values = match association {
            FieldAssociation::Point => self
                .source_points
                .iter()
                .map(|&index| observe(source[index as usize]))
                .collect(),
            FieldAssociation::Cell => match &self.source_cells {
                Some(cells) => cells.iter().map(|&index| observe(source[index])).collect(),
                None => {
                    for &value in &source {
                        observe(value);
                    }
                    source
                }
            },
        };
        Ok((values, (range[0] <= range[1]).then_some(range)))
    }

    /// 按缓冲容量估算几何与索引映射的驻留字节数，供显示缓存限制使用。
    pub fn allocated_bytes(&self) -> usize {
        Self::buffer_bytes(
            self.surface.points.capacity(),
            self.surface.triangles.capacity(),
            self.source_points.capacity(),
            self.source_cells.as_ref().map_or(0, Vec::capacity),
        )
    }

    /// 当载荷本身能装入预算时，尝试回收扩容余量并返回实际缓冲容量是否符合预算。
    pub fn fit_in_budget(&mut self, budget: usize) -> bool {
        if self.allocated_bytes() <= budget {
            return true;
        }
        let used = Self::buffer_bytes(
            self.surface.points.len(),
            self.surface.triangles.len(),
            self.source_points.len(),
            self.source_cells.as_ref().map_or(0, Vec::len),
        );
        if used > budget {
            return false;
        }
        self.surface.points.shrink_to_fit();
        self.surface.triangles.shrink_to_fit();
        self.source_points.shrink_to_fit();
        if let Some(cells) = &mut self.source_cells {
            cells.shrink_to_fit();
        }
        self.allocated_bytes() <= budget
    }

    fn buffer_bytes(
        points: usize,
        triangles: usize,
        source_points: usize,
        source_cells: usize,
    ) -> usize {
        (points * size_of::<[f64; 3]>())
            .saturating_add(triangles * size_of::<[u32; 3]>())
            .saturating_add(source_points * size_of::<u32>())
            .saturating_add(source_cells * size_of::<usize>())
    }
}

impl IndexedMesh {
    /// 返回四面体单元中不同 `region_id` 的数量；缺失或无效标签按区域零处理。
    pub fn tetrahedral_region_count(&self) -> u32 {
        let regions = self.cell_label("region_id");
        let count = group_ids(
            self.cells
                .iter()
                .enumerate()
                .filter(|(_, cell)| matches!(cell, IndexedCell::Tetrahedron(_)))
                .map(|(index, _)| label_at(regions, index)),
        )
        .len();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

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
            validate_field(field, count)?;
            if !names.insert((field.association, field.name.as_str())) {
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

    pub(super) fn gmsh_display_triangles(
        &self,
    ) -> Result<impl ExactSizeIterator<Item = Result<[&[f64; 3]; 3], String>> + '_, String> {
        let faces = self.display_faces()?;
        Ok(faces
            .into_iter()
            .map(|face| self.display_triangle(face.nodes)))
    }

    fn match_boundary_faces(
        &self,
        mut boundary: BoundaryFaces,
        match_face: impl Fn(DisplayFace, DisplayFace) -> DisplayFace,
    ) -> Result<Vec<DisplayFace>, String> {
        let mut supplied = self.supplied_faces().peekable();
        if supplied.peek().is_none() {
            let mut outside: Vec<_> = boundary
                .faces
                .into_iter()
                .filter_map(|(key, face)| face.map(|face| (key, face)))
                .collect();
            outside.sort_unstable_by_key(|(key, _)| *key);
            return Ok(outside.into_iter().map(|(_, face)| face).collect());
        }
        let mut faces = Vec::with_capacity(boundary.outside_count);
        for face in supplied {
            let Some(outside) = boundary
                .faces
                .get_mut(&sorted(face.nodes))
                .and_then(Option::take)
            else {
                return Err("A boundary triangle is not a unique outside face".to_owned());
            };
            boundary.outside_count -= 1;
            faces.push(match_face(face, outside));
        }
        if boundary.outside_count != 0 {
            return Err("Boundary triangles do not cover the outside faces".to_owned());
        }
        Ok(faces)
    }

    fn tetrahedron_boundary(&self) -> Result<BoundaryFaces, String> {
        // 闭合体网格中每个内部面被两个四面体共享，预分配约 2× 单元数可减少扩容。
        let mut incidence = HashMap::with_capacity(self.cells.len().saturating_mul(2));
        let mut outside_count = 0usize;
        for (cell, kind) in self.cells.iter().enumerate() {
            let IndexedCell::Tetrahedron([a, b, c, d]) = *kind else {
                continue;
            };
            for nodes in [[b, c, d], [a, d, c], [a, b, d], [a, c, b]] {
                match incidence.entry(sorted(nodes)) {
                    Entry::Vacant(entry) => {
                        entry.insert(Some(DisplayFace { nodes, cell }));
                        outside_count += 1;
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
                        outside_count -= 1;
                    }
                }
            }
        }
        Ok(BoundaryFaces {
            faces: incidence,
            outside_count,
        })
    }

    /// 从已通过结构校验的网格提取显示表面，保留显式边界的单元顺序。
    pub fn surface(&self) -> Result<SurfaceMesh, String> {
        self.materialize_surface(self.display_faces()?.into_iter().map(|face| face.nodes))
    }

    /// 根据显示三角面及其引用的节点计算摘要，保留源网格单位。
    ///
    /// # Errors
    ///
    /// 体网格边界不一致或边界引用越界时返回错误。
    pub fn surface_summary(&self) -> Result<SurfaceSummary, String> {
        let faces = self.display_faces()?;
        let mut bounds = SurfaceBounds::new();
        for face in &faces {
            bounds.include(self.display_triangle(face.nodes)?);
        }
        Ok(bounds.summary(faces.len()))
    }

    /// 为已通过结构校验的拓扑提取显示表面，并保留源节点与单元映射。
    ///
    /// # Errors
    ///
    /// 体网格边界不一致、边界引用越界或紧凑节点无法用索引表示时返回错误。
    pub fn surface_projection(&self) -> Result<IndexedSurfaceProjection, String> {
        let faces = self.display_faces()?;
        let mut source_points = Vec::new();
        let surface = IndexedSurface::compact(
            &self.points,
            faces.iter().map(|face| face.nodes),
            |source| source_points.push(source),
        )?;
        let cell_order_changed = faces.len() != self.cells.len()
            || faces
                .iter()
                .enumerate()
                .any(|(index, face)| index != face.cell);
        Ok(IndexedSurfaceProjection {
            surface,
            source_points,
            source_cells: cell_order_changed
                .then(|| faces.into_iter().map(|face| face.cell).collect()),
            points: self.points.len(),
            cells: self.cells.len(),
        })
    }

    fn materialize_surface(
        &self,
        faces: impl Iterator<Item = [u32; 3]>,
    ) -> Result<SurfaceMesh, String> {
        let triangles = faces
            .map(|nodes| {
                self.display_triangle(nodes)
                    .map(|triangle| triangle.map(|point| *point))
            })
            .collect::<Result<_, _>>()?;
        Ok(SurfaceMesh::new(triangles))
    }

    fn display_triangle(&self, [a, b, c]: [u32; 3]) -> Result<[&[f64; 3]; 3], String> {
        let point = |index: u32| {
            self.points
                .get(index as usize)
                .ok_or_else(|| format!("Display face refers to unknown node {index}"))
        };
        Ok([point(a)?, point(b)?, point(c)?])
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

fn validate_field(field: &ScalarField, count: usize) -> Result<(), String> {
    if field.name.is_empty()
        || field.values.len() != count
        || field
            .values
            .iter()
            .flatten()
            .any(|value| !value.is_finite())
    {
        return Err(format!("Invalid mesh scalar field {}", field.name));
    }
    Ok(())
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
    fn tetrahedral_region_count_uses_solver_region_label_rules() {
        let mesh = IndexedMesh {
            points: vec![[0.; 3]; 8],
            cells: vec![
                IndexedCell::Tetrahedron([0, 1, 2, 3]),
                IndexedCell::Triangle([0, 1, 2]),
                IndexedCell::Tetrahedron([4, 5, 6, 7]),
            ],
            labels: vec![ScalarField {
                association: FieldAssociation::Cell,
                name: "region_id".to_owned(),
                units: String::new(),
                values: vec![Some(1.), Some(4.), Some(2.)],
            }],
        };

        assert_eq!(mesh.tetrahedral_region_count(), 2);
        let unlabeled = IndexedMesh {
            labels: Vec::new(),
            ..mesh
        };
        assert_eq!(unlabeled.tetrahedral_region_count(), 1);
    }

    #[test]
    fn display_compaction_preserves_coincident_node_ids_and_drops_unreferenced_points()
    -> Result<(), String> {
        let mesh = IndexedMesh {
            points: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.], [0.; 3], [100.; 3]],
            cells: vec![
                IndexedCell::Triangle([0, 1, 2]),
                IndexedCell::Triangle([3, 2, 1]),
            ],
            labels: Vec::new(),
        };
        mesh.validate()?;
        assert_eq!(
            mesh.surface_summary()?,
            SurfaceSummary {
                triangle_count: 2,
                dimensions: [1., 1., 0.],
            }
        );
        let projection = mesh.surface_projection()?;
        assert_eq!(projection.surface().points, mesh.points[..4]);
        assert_eq!(projection.surface().triangles, [[0, 1, 2], [3, 2, 1]]);
        let cell_values = vec![6., 8.];
        let source_buffer = cell_values.as_ptr();
        let (displayed, range) =
            projection.project_display_values(FieldAssociation::Cell, cell_values)?;
        assert_eq!(displayed, [6., 8.]);
        assert_eq!(displayed.as_ptr(), source_buffer);
        assert_eq!(range, Some([6., 8.]));
        let (point_values, point_range) = projection
            .project_display_values(FieldAssociation::Point, vec![5., 6., 7., 8., 999.])?;
        assert_eq!(point_values, [5., 6., 7., 8.]);
        assert_eq!(point_range, Some([5., 8.]));
        Ok(())
    }

    #[test]
    fn display_cache_trims_slack_only_if_projection_can_fit() -> Result<(), String> {
        let mesh = IndexedMesh {
            points: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
                [-1., 1., 0.],
            ],
            cells: vec![
                IndexedCell::Triangle([0, 1, 2]),
                IndexedCell::Triangle([0, 2, 3]),
                IndexedCell::Triangle([0, 3, 4]),
            ],
            labels: Vec::new(),
        };
        mesh.validate()?;
        let mut projection = mesh.surface_projection()?;
        let allocated = projection.allocated_bytes();
        let required = IndexedSurfaceProjection::buffer_bytes(5, 3, 5, 0);
        assert!(allocated > required);
        assert!(!projection.fit_in_budget(required - 1));
        assert_eq!(projection.allocated_bytes(), allocated);
        assert!(projection.fit_in_budget(required));
        assert_eq!(projection.allocated_bytes(), required);
        assert_eq!(projection.surface().points, mesh.points);
        assert_eq!(
            projection.surface().triangles,
            [[0, 1, 2], [0, 2, 3], [0, 3, 4]]
        );
        Ok(())
    }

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
        assert_eq!(mesh.surface_summary()?, surface.summary());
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
        assert!(
            matches!(mesh.surface_summary(), Err(error) if error.contains("cover the outside faces"))
        );
        mesh.cells.push(IndexedCell::Triangle([0, 2, 1]));
        mesh.labels[0].values.push(None);
        assert!(matches!(mesh.volume(), Err(error) if error.contains("not a unique outside face")));
        assert!(
            matches!(mesh.surface_summary(), Err(error) if error.contains("not a unique outside face"))
        );
        Ok(())
    }
}
