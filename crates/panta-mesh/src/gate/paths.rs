//! 四面体型腔内从入口到体单元的最短路径。

use crate::cavity_boundary::{oriented_faces, sorted};
use crate::{MeshIndex, TetMesh, norm, sub};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, hash_map::Entry};
use std::num::NonZeroUsize;

const INVALID_CAVITY: &str = "The cavity has invalid volume mesh connectivity.";
const DISCONNECTED_CAVITY: &str = "Filling requires a single face-connected cavity.";

/// 检查已校验的四面体能否经共享三角面到达型腔内的每个单元。
pub fn validate_cavity_connectivity(mesh: &TetMesh) -> Result<(), String> {
    let mut neighbors = vec![[usize::MAX; 4]; mesh.tets.len()];
    pair_faces(mesh, |_, (cell, side), (other, other_side)| {
        neighbors[cell][side] = other;
        neighbors[other][other_side] = cell;
        Ok(())
    })?;
    if neighbors.is_empty() {
        return Err(INVALID_CAVITY.to_owned());
    }
    let mut seen = vec![false; neighbors.len()];
    let mut pending = vec![0];
    seen[0] = true;
    let mut reached = 0;
    while let Some(cell) = pending.pop() {
        reached += 1;
        for neighbor in neighbors[cell] {
            if neighbor != usize::MAX && !seen[neighbor] {
                seen[neighbor] = true;
                pending.push(neighbor);
            }
        }
    }
    if reached != neighbors.len() {
        return Err(DISCONNECTED_CAVITY.to_owned());
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Step {
    cell: usize,
    length: f64,
}

impl Ord for Step {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .length
            .total_cmp(&self.length)
            .then_with(|| other.cell.cmp(&self.cell))
    }
}

impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Step {}

const NO_NEIGHBOR: Step = Step {
    cell: usize::MAX,
    length: 0.0,
};

#[derive(Clone)]
struct CellNeighbors {
    steps: [Step; 4],
    count: usize,
}

impl CellNeighbors {
    fn pack(&mut self) {
        // 保留四面体面序。连续存放有邻接的面，供每次路径查询直接遍历。
        for side in 0..self.steps.len() {
            let step = self.steps[side];
            if step.cell != NO_NEIGHBOR.cell {
                self.steps[self.count] = step;
                self.count += 1;
            }
        }
    }
}

pub(super) struct CavityPaths {
    neighbors: Vec<CellNeighbors>,
    entrances: Vec<Step>,
    distances: Vec<f64>,
    queue: BinaryHeap<Step>,
}

impl CavityPaths {
    pub(super) fn new(mesh: &TetMesh) -> Result<Self, String> {
        let centers = mesh
            .tets
            .iter()
            .map(|tet| centroid(mesh, tet.nodes))
            .collect::<Result<Vec<_>, _>>()?;
        let mut neighbors = vec![
            CellNeighbors {
                steps: [NO_NEIGHBOR; 4],
                count: 0,
            };
            centers.len()
        ];
        let mut faces = pair_faces(mesh, |face, (cell, side), (other, other_side)| {
            // 两段均位于各自四面体内，经共享面进入相邻单元。
            let crossing = centroid(mesh, face)?;
            let length = norm(sub(centers[cell], crossing)) + norm(sub(centers[other], crossing));
            neighbors[cell].steps[side] = Step {
                cell: other,
                length,
            };
            neighbors[other].steps[other_side] = Step { cell, length };
            Ok(())
        })?;

        let mut entrances = Vec::with_capacity(mesh.boundary.len());
        for face in &mesh.boundary {
            let slot = faces
                .remove(&sorted(face.nodes))
                .flatten()
                .ok_or(INVALID_CAVITY)?
                .get()
                - 1;
            let cell = slot / 4;
            let length = norm(sub(centers[cell], centroid(mesh, face.nodes)?));
            entrances.push(Step { cell, length });
        }
        if faces.values().any(Option::is_some) {
            return Err(INVALID_CAVITY.to_owned());
        }
        for row in &mut neighbors {
            row.pack();
        }
        Ok(Self {
            neighbors,
            entrances,
            distances: vec![f64::INFINITY; centers.len()],
            queue: BinaryHeap::new(),
        })
    }

    pub(super) fn longest_path(&mut self, inlet: &[usize]) -> Result<f64, String> {
        self.distances.fill(f64::INFINITY);
        self.queue.clear();
        for &face in inlet {
            enqueue(&mut self.distances, &mut self.queue, self.entrances[face]);
        }
        let mut reached = 0;
        let mut longest = 0.0;
        while let Some(Step { cell, length }) = self.queue.pop() {
            if length > self.distances[cell] {
                continue;
            }
            reached += 1;
            longest = length;
            let row = &self.neighbors[cell];
            for step in &row.steps[..row.count] {
                enqueue(
                    &mut self.distances,
                    &mut self.queue,
                    Step {
                        cell: step.cell,
                        length: length + step.length,
                    },
                );
            }
        }
        if reached != self.distances.len() {
            return Err("Gate Location requires a single face-connected cavity.".to_owned());
        }
        Ok(longest)
    }
}

fn pair_faces(
    mesh: &TetMesh,
    mut connect: impl FnMut([MeshIndex; 3], (usize, usize), (usize, usize)) -> Result<(), String>,
) -> Result<HashMap<[MeshIndex; 3], Option<NonZeroUsize>>, String> {
    // 每个内部面共享两次，总面数为 (4 × 单元数 + 边界面数) / 2。
    let capacity = 2 * mesh.tets.len() + mesh.boundary.len() / 2;
    let mut faces = HashMap::<_, Option<NonZeroUsize>>::with_capacity(capacity);
    for (cell, tet) in mesh.tets.iter().enumerate() {
        for (side, face) in oriented_faces(tet.nodes).into_iter().enumerate() {
            match faces.entry(sorted(face)) {
                Entry::Vacant(entry) => {
                    // 面用单元的四个固定槽位编号，0 留给已配对状态。
                    entry.insert(NonZeroUsize::new(4 * cell + side + 1));
                }
                Entry::Occupied(mut entry) => {
                    let slot = entry.get_mut().take().ok_or(INVALID_CAVITY)?.get() - 1;
                    let (other, other_side) = (slot / 4, slot % 4);
                    if other == cell {
                        return Err(INVALID_CAVITY.to_owned());
                    }
                    connect(face, (cell, side), (other, other_side))?;
                }
            }
        }
    }
    Ok(faces)
}

fn centroid<const N: usize>(mesh: &TetMesh, nodes: [MeshIndex; N]) -> Result<[f64; 3], String> {
    let mut center = [0.0; 3];
    for node in nodes {
        let point = mesh.nodes.get(node as usize).ok_or(INVALID_CAVITY)?;
        for (coordinate, value) in center.iter_mut().zip(point) {
            *coordinate += value / N as f64;
        }
    }
    Ok(center)
}

fn enqueue(distances: &mut [f64], queue: &mut BinaryHeap<Step>, step: Step) {
    if step.length < distances[step.cell] {
        distances[step.cell] = step.length;
        queue.push(step);
    }
}
