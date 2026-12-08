//! 保留并行索引的块顺序和参与拓扑的源元组顺序。

use super::GlobalIdArrays;
use crate::parser::grid::{DecodedXmlGrid, GridDataset};
use panta_mesh::{FieldAssociation, IndexedCell, ScalarField};
use std::collections::{BTreeMap, HashMap, HashSet};

const GHOST_ARRAY: &str = "vtkGhostType";
// vtkDataSetAttributes::PointGhostTypes / CellGhostTypes (VTK 9.7)。
const DUPLICATE: u8 = 1;
const HIDDEN_POINT: u8 = 2;
const HIDDEN_CELL: u8 = 32;
const EXACT_ID_LIMIT: f64 = 9_007_199_254_740_992.0;

/// 按块累积拓扑、点场、单元场和网格标签。
pub struct ParallelGrid {
    ids: GlobalIdArrays,
    merged: Option<GridDataset>,
    points_by_id: HashMap<i64, PointOwner>,
    used_points: Vec<bool>,
    cell_ids: HashSet<i64>,
    skipped_arrays: HashSet<String>,
}

#[derive(Clone, Copy)]
struct PointOwner {
    index: u32,
    ghost: bool,
}

impl ParallelGrid {
    pub fn new(ids: GlobalIdArrays) -> Self {
        Self {
            ids,
            merged: None,
            points_by_id: HashMap::new(),
            used_points: Vec::new(),
            cell_ids: HashSet::new(),
            skipped_arrays: HashSet::new(),
        }
    }

    /// 按声明顺序加入一块。失败后调用方丢弃候选结果。
    ///
    /// # Errors
    ///
    /// 拒绝不一致的单位、时间、字段目录、编号或重叠点，以及无效的 ghost 标记。
    pub fn append(&mut self, mut piece: DecodedXmlGrid) -> Result<(), String> {
        piece.dataset.validate()?;
        let point_ghosts = take_ghost_flags(&mut piece, FieldAssociation::Point, HIDDEN_POINT)?;
        let cell_ghosts = take_ghost_flags(&mut piece, FieldAssociation::Cell, HIDDEN_CELL)?;
        let point_ids = identifiers(
            &piece,
            FieldAssociation::Point,
            self.ids.point.as_deref(),
            piece.point_id_array.as_deref(),
            &["GlobalNodeId", "GlobalNodeIds", "GlobalPointIds"],
        )?;
        let cell_ids = identifiers(
            &piece,
            FieldAssociation::Cell,
            self.ids.cell.as_deref(),
            piece.cell_id_array.as_deref(),
            &["GlobalElementId", "GlobalElementIds", "GlobalCellIds"],
        )?;
        match &mut self.merged {
            None => {
                self.ids.point = point_ids.as_ref().map(|(name, _)| name.clone());
                self.ids.cell = cell_ids.as_ref().map(|(name, _)| name.clone());
            }
            Some(_)
                if self.ids.point.is_some() != point_ids.is_some()
                    || self.ids.cell.is_some() != cell_ids.is_some() =>
            {
                return Err("piece global ID declarations differ".to_owned());
            }
            Some(_) => {}
        }

        let input = piece.dataset;
        let merged = self.merged.get_or_insert_with(|| empty_grid(&input));
        if merged.millimetres_per_unit != input.millimetres_per_unit || merged.time != input.time {
            return Err("piece coordinate scales or times differ".to_owned());
        }
        let fields = aligned_fields(&merged.fields, &input.fields)?;
        let labels = aligned_fields(&merged.topology.labels, &input.topology.labels)?;
        for name in input.skipped_arrays {
            if self.skipped_arrays.insert(name.clone()) {
                merged.skipped_arrays.push(name);
            }
        }
        let owned_cells = || {
            input
                .topology
                .cells
                .iter()
                .enumerate()
                .filter(|(local, _)| cell_ghosts.get(*local).copied().unwrap_or(0) == 0)
        };
        let mut used = vec![false; input.topology.points.len()];
        for (_, cell) in owned_cells() {
            for &node in cell.nodes() {
                used[node as usize] = true;
            }
        }
        let mut nodes = vec![0; used.len()];
        for (local, point) in input.topology.points.into_iter().enumerate() {
            let used = used[local];
            let flags = point_ghosts.get(local).copied().unwrap_or(0);
            if flags & HIDDEN_POINT != 0 {
                if used {
                    return Err(format!("retained cell refers to hidden point {local}"));
                }
                continue;
            }
            let id = point_ids.as_ref().map(|(_, ids)| ids[local]);
            let ghost = flags & DUPLICATE != 0;
            // 未参与本块保留单元的普通点，仍可为其他块的重复点提供字段。
            if !used && (id.is_none() || ghost) {
                continue;
            }
            let existing =
                id.and_then(|id| self.points_by_id.get_mut(&id).map(|owner| (id, owner)));
            nodes[local] = match existing {
                Some((id, owner)) => {
                    let index = merge_point(merged, &fields, owner, point, local, ghost, id)?;
                    self.used_points[index as usize] |= used;
                    index
                }
                None => {
                    let index = u32::try_from(merged.topology.points.len())
                        .map_err(|_| "parallel VTK has too many points")?;
                    merged.topology.points.push(point);
                    self.used_points.push(used);
                    for (output, field) in merged.fields.iter_mut().zip(&fields) {
                        if field.association == FieldAssociation::Point {
                            output.values.push(field.values[local]);
                        }
                    }
                    if let Some(id) = id {
                        self.points_by_id.insert(id, PointOwner { index, ghost });
                    }
                    index
                }
            };
        }
        for (local, cell) in owned_cells() {
            if let Some((_, ids)) = &cell_ids
                && !self.cell_ids.insert(ids[local])
            {
                return Err(format!(
                    "multiple retained cells have global ID {}",
                    ids[local]
                ));
            }
            let remap = |node: u32| nodes[node as usize];
            merged.topology.cells.push(match cell {
                IndexedCell::Triangle(points) => IndexedCell::Triangle(points.map(remap)),
                IndexedCell::Tetrahedron(points) => IndexedCell::Tetrahedron(points.map(remap)),
            });
            for (output, field) in merged.fields.iter_mut().zip(&fields) {
                if field.association == FieldAssociation::Cell {
                    output.values.push(field.values[local]);
                }
            }
            for (output, field) in merged.topology.labels.iter_mut().zip(&labels) {
                output.values.push(field.values[local]);
            }
        }
        Ok(())
    }

    /// 返回合并后具有保留单元的候选网格。
    ///
    /// # Errors
    ///
    /// 所有分块均无可保留单元时返回诊断。
    pub fn finish(self) -> Result<GridDataset, String> {
        let mut grid = self
            .merged
            .filter(|grid| !grid.topology.cells.is_empty())
            .ok_or_else(|| "parallel VTK contains no retained cells".to_owned())?;
        if self.used_points.contains(&false) {
            compact_points(&mut grid, &self.used_points);
        }
        Ok(grid)
    }
}

fn compact_points(grid: &mut GridDataset, used: &[bool]) {
    let mut next = 0;
    let remap: Vec<_> = used
        .iter()
        .map(|&keep| {
            let index = next;
            next += u32::from(keep);
            index
        })
        .collect();
    retain_points(&mut grid.topology.points, used);
    for field in &mut grid.fields {
        if field.association == FieldAssociation::Point {
            retain_points(&mut field.values, used);
        }
    }
    for cell in &mut grid.topology.cells {
        let index = |node: u32| remap[node as usize];
        match cell {
            IndexedCell::Triangle(nodes) => *nodes = nodes.map(index),
            IndexedCell::Tetrahedron(nodes) => *nodes = nodes.map(index),
        }
    }
}

fn retain_points<T>(values: &mut Vec<T>, used: &[bool]) {
    let mut row = 0;
    values.retain(|_| {
        let keep = used[row];
        row += 1;
        keep
    });
}

fn take_ghost_flags(
    piece: &mut DecodedXmlGrid,
    association: FieldAssociation,
    hidden: u8,
) -> Result<Vec<u8>, String> {
    let fields = &mut piece.dataset.fields;
    let mut flags = Vec::new();
    if piece
        .skipped_arrays
        .iter()
        .any(|(kind, name)| *kind == association && name == GHOST_ARRAY)
    {
        return Err(format!("unsupported {association:?} {GHOST_ARRAY} array"));
    }
    if let Some(index) = fields
        .iter()
        .position(|field| field.association == association && field.name == GHOST_ARRAY)
    {
        flags = fields
            .remove(index)
            .values
            .into_iter()
            .enumerate()
            .map(|(row, value)| {
                let valid = value
                    .filter(|&value| {
                        (0.0..=255.0).contains(&value)
                            && value.fract() == 0.0
                            && (value as u8) & !(DUPLICATE | hidden) == 0
                    })
                    .ok_or_else(|| {
                        format!("invalid {association:?} {GHOST_ARRAY} flag at row {row}")
                    })?;
                Ok(valid as u8)
            })
            .collect::<Result<_, String>>()?;
    }
    Ok(flags)
}

type Ids = (String, Vec<i64>);

fn identifiers(
    piece: &DecodedXmlGrid,
    association: FieldAssociation,
    expected: Option<&str>,
    declared: Option<&str>,
    common_names: &[&str],
) -> Result<Option<Ids>, String> {
    if let (Some(expected), Some(declared)) = (expected, declared)
        && expected != declared
    {
        return Err(format!(
            "{association:?} global ID array must be {expected}, got {declared}"
        ));
    }
    let explicit = expected.or(declared);
    let is_id = |name: &str| explicit.map_or_else(|| common_names.contains(&name), |id| name == id);
    if let Some((_, name)) = piece
        .skipped_arrays
        .iter()
        .find(|(kind, name)| *kind == association && is_id(name))
    {
        return Err(format!(
            "unsupported {association:?} global ID array {name}"
        ));
    }
    let mut found = piece
        .dataset
        .fields
        .iter()
        .chain(&piece.dataset.topology.labels)
        .filter(|field| field.association == association && is_id(&field.name));
    let Some(field) = found.next() else {
        return if let Some(name) = explicit {
            Err(format!("missing {association:?} global ID array {name}"))
        } else {
            Ok(None)
        };
    };
    if found.next().is_some() {
        return Err(format!("ambiguous {association:?} global ID arrays"));
    }
    let ids = field
        .values
        .iter()
        .enumerate()
        .map(|(row, value)| {
            let id = value
                .filter(|&id| id.fract() == 0.0 && id.abs() < EXACT_ID_LIMIT)
                .ok_or_else(|| format!("invalid global ID in {} at row {row}", field.name))?;
            Ok(id as i64)
        })
        .collect::<Result<_, String>>()?;
    Ok(Some((field.name.clone(), ids)))
}

fn empty_grid(input: &GridDataset) -> GridDataset {
    let blank = |field: &ScalarField| ScalarField {
        association: field.association,
        name: field.name.clone(),
        units: field.units.clone(),
        values: Vec::new(),
    };
    GridDataset {
        topology: panta_mesh::IndexedMesh {
            points: Vec::new(),
            cells: Vec::new(),
            labels: input.topology.labels.iter().map(blank).collect(),
        },
        fields: input.fields.iter().map(blank).collect(),
        skipped_arrays: Vec::new(),
        time: input.time,
        millimetres_per_unit: input.millimetres_per_unit,
    }
}

fn aligned_fields<'a>(
    expected: &[ScalarField],
    input: &'a [ScalarField],
) -> Result<Vec<&'a ScalarField>, String> {
    if expected.len() != input.len() {
        return Err("piece scalar field counts differ".to_owned());
    }
    let by_key: BTreeMap<_, _> = input
        .iter()
        .map(|field| ((field.association, field.name.as_str()), field))
        .collect();
    expected
        .iter()
        .map(|field| {
            by_key
                .get(&(field.association, field.name.as_str()))
                .copied()
                .filter(|candidate| field.units == candidate.units)
                .ok_or_else(|| {
                    format!(
                        "{:?} field {} is missing or has different units",
                        field.association, field.name
                    )
                })
        })
        .collect()
}

fn merge_point(
    grid: &mut GridDataset,
    fields: &[&ScalarField],
    owner: &mut PointOwner,
    point: [f64; 3],
    local: usize,
    ghost: bool,
    id: i64,
) -> Result<u32, String> {
    let node = owner.index as usize;
    if grid.topology.points[node] != point {
        return Err(format!("coordinates differ for global point ID {id}"));
    }
    for (output, input) in grid.fields.iter_mut().zip(fields) {
        if input.association != FieldAssociation::Point {
            continue;
        }
        let value = input.values[local];
        if owner.ghost && !ghost {
            output.values[node] = value;
        } else if !owner.ghost && !ghost && output.values[node] != value {
            return Err(format!(
                "field {} differs for global point ID {id}",
                input.name
            ));
        }
    }
    owner.ghost &= ghost;
    Ok(owner.index)
}
