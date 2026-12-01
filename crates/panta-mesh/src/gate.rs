//! 在已定向的型腔边界上确定入口面并推荐浇口位置。

mod paths;

use crate::{MeshIndex, TetMesh, cross, dot, norm, sub};
use paths::CavityPaths;
pub use paths::validate_cavity_connectivity;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

const MAX_SURFACE_OFFSET_RATIO: f64 = 0.1;
const MIN_NORMAL_DOT: f64 = 0.965_925_826_289_068_3; // cos(15°)
const MAX_VERTEX_RADIUS_RATIO: f64 = 1.25;
const AREA_RATIO: std::ops::RangeInclusive<f64> = 0.8..=1.2;
const MAX_CANDIDATE_SAMPLES: usize = 96;
const LOCAL_RADIUS_IN_EDGES: f64 = 3.0;

type Point = [f64; 3];
type Edge = [MeshIndex; 2];

/// 毫米坐标、外法向、原网格边界三角形编号及其实际面积。
#[derive(Debug, Clone, PartialEq)]
pub struct GatePatch {
    pub center_mm: [f64; 3],
    pub normal: [f64; 3],
    pub face_indices: Vec<usize>,
    pub area_mm2: f64,
}

#[derive(Clone, Copy)]
struct BoundaryTriangle {
    nodes: [MeshIndex; 3],
    points: [Point; 3],
    normal: Point,
    center: Point,
    longest_edge: f64,
    area: f64,
    group: MeshIndex,
}

impl BoundaryTriangle {
    fn edges(self) -> impl Iterator<Item = (Edge, Point, Point)> {
        (0..3).map(move |a| {
            let b = (a + 1) % 3;
            let mut edge = [self.nodes[a], self.nodes[b]];
            edge.sort_unstable();
            (edge, self.points[a], self.points[b])
        })
    }

    fn nearest(self, point: Point) -> Point {
        let distance = dot(sub(point, self.points[0]), self.normal);
        let projected = add_scaled(point, self.normal, -distance);
        let inside = self
            .edges()
            .all(|(_, a, b)| dot(cross(sub(b, a), sub(projected, a)), self.normal) >= 0.0);
        if inside {
            return projected;
        }
        self.edges()
            .map(|(_, a, b)| nearest_segment(point, a, b))
            .min_by(|a, b| norm(sub(point, *a)).total_cmp(&norm(sub(point, *b))))
            .unwrap_or(self.points[0])
    }
}

struct GateSurface {
    triangles: Vec<BoundaryTriangle>,
    groups: HashMap<MeshIndex, Vec<usize>>,
}

impl GateSurface {
    fn new(mesh: &TetMesh) -> Option<Self> {
        let mut triangles = Vec::with_capacity(mesh.boundary.len());
        let mut groups: HashMap<MeshIndex, Vec<usize>> = HashMap::new();
        for (index, face) in mesh.boundary.iter().enumerate() {
            let [a, b, c] = face.nodes;
            let a = *mesh.nodes.get(a as usize)?;
            let b = *mesh.nodes.get(b as usize)?;
            let c = *mesh.nodes.get(c as usize)?;
            let normal = cross(sub(b, a), sub(c, a));
            let double_area = norm(normal);
            if !double_area.is_finite() || double_area <= 0.0 {
                return None;
            }
            triangles.push(BoundaryTriangle {
                nodes: face.nodes,
                points: [a, b, c],
                normal: normal.map(|value| value / double_area),
                center: std::array::from_fn(|axis| a[axis] / 3.0 + b[axis] / 3.0 + c[axis] / 3.0),
                longest_edge: norm(sub(a, b)).max(norm(sub(b, c))).max(norm(sub(c, a))),
                area: double_area / 2.0,
                group: face.group,
            });
            groups.entry(face.group).or_default().push(index);
        }
        Some(Self { triangles, groups })
    }

    fn patch(&self, seed: usize, center: Point, radius: f64) -> Result<GatePatch, String> {
        let anchor = self.triangles[seed];
        let group = &self.groups[&anchor.group];
        let mut crossed_edges = HashMap::<Edge, (Point, usize)>::new();
        let mut face_indices = Vec::new();
        let mut area = 0.0;
        let offset = |point| sub(point, center);
        let height = |point| dot(offset(point), anchor.normal);
        let tangent = |point| add_scaled(offset(point), anchor.normal, -height(point));
        for &index in group {
            let face = self.triangles[index];
            let center_distance = norm(tangent(face.center));
            if center_distance > radius + face.longest_edge {
                continue;
            }
            if dot(face.normal, anchor.normal) < MIN_NORMAL_DOT {
                continue;
            }
            if face
                .points
                .iter()
                .any(|&point| height(point).abs() > radius * MAX_SURFACE_OFFSET_RATIO)
            {
                continue;
            }
            for (edge, a, b) in face.edges() {
                if norm(nearest_segment([0.0; 3], tangent(a), tangent(b))) <= radius {
                    let (other, count) = crossed_edges.entry(edge).or_insert((face.normal, 0));
                    if dot(*other, face.normal) < MIN_NORMAL_DOT {
                        return Err("The gate crosses a boundary or sharp feature.".to_owned());
                    }
                    *count += 1;
                }
            }
            if center_distance <= radius {
                if face.longest_edge > radius
                    || face
                        .points
                        .iter()
                        .any(|&point| norm(tangent(point)) > radius * MAX_VERTEX_RADIUS_RATIO)
                {
                    return Err("The mesh is too coarse to resolve this gate.".to_owned());
                }
                face_indices.push(index);
                area += face.area;
            }
        }
        if crossed_edges.values().any(|&(_, count)| count != 2) || face_indices.len() == group.len()
        {
            return Err("The gate crosses a boundary or sharp feature.".to_owned());
        }
        if !face_indices.contains(&seed) || !AREA_RATIO.contains(&(area / (PI * radius * radius))) {
            return Err("The mesh is too coarse to resolve this gate.".to_owned());
        }
        if self.connected_faces(&face_indices, seed).len() != face_indices.len() {
            return Err("The gate must form one connected mesh patch.".to_owned());
        }
        Ok(GatePatch {
            center_mm: center,
            normal: anchor.normal,
            face_indices,
            area_mm2: area,
        })
    }

    fn local_patch(&self, seed: usize, center: Point) -> GatePatch {
        let anchor = self.triangles[seed];
        let radius = anchor.longest_edge * LOCAL_RADIUS_IN_EDGES;
        let faces = self.groups[&anchor.group]
            .iter()
            .copied()
            .filter(|&index| {
                let face = self.triangles[index];
                norm(sub(face.center, center)) <= radius
                    && dot(face.normal, anchor.normal) >= MIN_NORMAL_DOT
            })
            .collect::<Vec<_>>();
        let face_indices = self.connected_faces(&faces, seed);
        let area_mm2 = face_indices
            .iter()
            .map(|&index| self.triangles[index].area)
            .sum();
        GatePatch {
            center_mm: center,
            normal: anchor.normal,
            face_indices,
            area_mm2,
        }
    }

    fn connected_faces(&self, faces: &[usize], seed: usize) -> Vec<usize> {
        let mut edge_faces = HashMap::<Edge, Vec<usize>>::new();
        for &index in faces {
            for (edge, _, _) in self.triangles[index].edges() {
                edge_faces.entry(edge).or_default().push(index);
            }
        }
        let mut seen = HashSet::from([seed]);
        let mut pending = vec![seed];
        let mut connected = Vec::new();
        while let Some(index) = pending.pop() {
            connected.push(index);
            for (edge, _, _) in self.triangles[index].edges() {
                for &neighbor in &edge_faces[&edge] {
                    if seen.insert(neighbor) {
                        pending.push(neighbor);
                    }
                }
            }
        }
        connected
    }

    fn nearest(&self, center: Point) -> Result<(usize, Point, f64), String> {
        if center.iter().any(|value| !value.is_finite()) {
            return Err("The gate location must be finite.".to_owned());
        }
        self.triangles
            .iter()
            .enumerate()
            .map(|(index, triangle)| {
                let projected = triangle.nearest(center);
                (index, projected, norm(sub(projected, center)))
            })
            .min_by(|(_, _, a), (_, _, b)| a.total_cmp(b))
            .filter(|(_, _, distance)| distance.is_finite())
            .ok_or_else(|| "The cavity has an invalid boundary.".to_owned())
    }
}

/// 将浇口中心投影到已校验且定向的外表面。每个入口面保持原有网格拓扑。
/// 投影偏移至多为半径的 10%。要求同组、连通、近共面且圆盘不越界。
/// 仅选取质心位于圆盘内的三角形，面元最长边不超过半径，顶点越出至多 25%。
/// 实际面积须在解析圆面积的 ±20% 内，否则应调整位置、尺寸或细化网格。
pub fn map_circular_gate(
    mesh: &TetMesh,
    center_mm: [f64; 3],
    diameter_mm: f64,
) -> Result<GatePatch, String> {
    let radius = gate_radius(diameter_mm)
        .ok_or_else(|| "The gate diameter must be finite and positive.".to_owned())?;
    let surface =
        GateSurface::new(mesh).ok_or_else(|| "The cavity has an invalid boundary.".to_owned())?;
    let (seed, projected, distance) = surface.nearest(center_mm)?;
    if distance > radius * MAX_SURFACE_OFFSET_RATIO {
        return Err("The gate is not on the cavity surface.".to_owned());
    }
    surface.patch(seed, projected, radius)
}

/// 在已校验、已定向的体网格上将毫米坐标投影到最近的边界三角形。
/// 投影偏移大于基准面最长边的 10% 时返回错误。返回同组、近共面、与基准面连通的局部三角形。
pub fn map_local_gate(mesh: &TetMesh, center_mm: [f64; 3]) -> Result<GatePatch, String> {
    let surface =
        GateSurface::new(mesh).ok_or_else(|| "The cavity has an invalid boundary.".to_owned())?;
    let (seed, projected, distance) = surface.nearest(center_mm)?;
    if distance > surface.triangles[seed].longest_edge * MAX_SURFACE_OFFSET_RATIO {
        return Err("The gate is not on the cavity surface.".to_owned());
    }
    Ok(surface.local_patch(seed, projected))
}

/// 从已定向的单型腔体网格中选取几何有效的圆形浇口，直径以毫米计。
/// 以从入口到最难抵达的体单元的最短图路径排序，优先推荐路径更短的位置。
/// 没有几何可行位置时返回空列表，型腔无效或无法由单个入口到达时返回错误。
pub fn gate_candidates(
    mesh: &TetMesh,
    diameter_mm: f64,
    limit: usize,
) -> Result<Vec<GatePatch>, String> {
    let radius = gate_radius(diameter_mm)
        .ok_or_else(|| "The gate diameter must be finite and positive.".to_owned())?;
    rank_gate_candidates(mesh, Some(radius), limit)
}

/// 对已校验、已定向的单型腔网格推荐至多 `limit` 个局部入口。
/// 按最远可达体单元的最短流路升序排列，无法从单入口覆盖型腔时返回错误。
pub fn local_gate_candidates(mesh: &TetMesh, limit: usize) -> Result<Vec<GatePatch>, String> {
    rank_gate_candidates(mesh, None, limit)
}

fn rank_gate_candidates(
    mesh: &TetMesh,
    radius: Option<f64>,
    limit: usize,
) -> Result<Vec<GatePatch>, String> {
    let surface =
        GateSurface::new(mesh).ok_or_else(|| "The cavity has an invalid boundary.".to_owned())?;
    let mut patches = surface_samples(&surface.triangles)
        .into_iter()
        .filter_map(|index| {
            let center = surface.triangles[index].center;
            match radius {
                Some(radius) => surface.patch(index, center, radius).ok(),
                None => Some(surface.local_patch(index, center)),
            }
        })
        .peekable();
    if limit == 0 || patches.peek().is_none() {
        return Ok(Vec::new());
    }

    let mut paths = CavityPaths::new(mesh)?;
    let mut ranked = patches
        .map(|patch| {
            paths
                .longest_path(&patch.face_indices)
                .map(|length| (length, patch))
        })
        .collect::<Result<Vec<_>, _>>()?;
    ranked.sort_by(|(a, _), (b, _)| a.total_cmp(b));

    let mut candidates: Vec<GatePatch> = Vec::new();
    for (_, patch) in ranked {
        if candidates.iter().any(|other| {
            let separation = radius.map_or_else(
                || (other.area_mm2 / PI).sqrt() + (patch.area_mm2 / PI).sqrt(),
                |radius| radius * 2.0,
            );
            dot(other.normal, patch.normal) >= MIN_NORMAL_DOT
                && norm(sub(other.center_mm, patch.center_mm)) < separation
        }) {
            continue;
        }
        candidates.push(patch);
        if candidates.len() == limit {
            break;
        }
    }
    Ok(candidates)
}

fn surface_samples(triangles: &[BoundaryTriangle]) -> Vec<usize> {
    if triangles.len() <= MAX_CANDIDATE_SAMPLES {
        return (0..triangles.len()).collect();
    }
    let center = std::array::from_fn(|axis| {
        let (lo, hi) = triangles.iter().map(|face| face.center[axis]).fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(lo, hi), coordinate| (lo.min(coordinate), hi.max(coordinate)),
        );
        lo.midpoint(hi)
    });
    let mut nearest = vec![f64::INFINITY; triangles.len()];
    let mut samples = Vec::with_capacity(MAX_CANDIDATE_SAMPLES);
    let mut next = triangles
        .iter()
        .enumerate()
        .map(|(index, triangle)| (index, norm(sub(triangle.center, center))))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map_or(0, |(index, _)| index);

    // 最近样本距离最大的面优先，避免按网格写入顺序漏掉整片区域。
    for _ in 0..MAX_CANDIDATE_SAMPLES {
        let point = triangles[next].center;
        samples.push(next);
        nearest[next] = -1.0;
        let mut farthest = f64::NEG_INFINITY;
        for (index, (distance, triangle)) in nearest.iter_mut().zip(triangles).enumerate() {
            let delta = sub(triangle.center, point);
            *distance = distance.min(dot(delta, delta));
            // 同距时仍取最后一项，与按索引扫描取最大值一致。
            if distance.total_cmp(&farthest).is_ge() {
                farthest = *distance;
                next = index;
            }
        }
    }
    samples
}

fn add_scaled(point: Point, direction: Point, scale: f64) -> Point {
    std::array::from_fn(|axis| point[axis] + scale * direction[axis])
}

fn nearest_segment(point: Point, a: Point, b: Point) -> Point {
    let direction = sub(b, a);
    let length = norm(direction);
    if length <= 0.0 {
        return a;
    }
    let unit = direction.map(|value| value / length);
    let along = dot(sub(point, a), unit).clamp(0.0, length);
    add_scaled(a, unit, along)
}

fn gate_radius(diameter: f64) -> Option<f64> {
    let radius = diameter / 2.0;
    let area = PI * radius * radius;
    (area.is_finite() && area > 0.0 && radius > 0.0).then_some(radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cavity_boundary::{oriented_faces, sorted};
    use crate::{SurfaceTriangle, Tetrahedron};
    use std::collections::BTreeMap;

    fn flat_boundary(spacing: f64, cells: u32) -> TetMesh {
        let width = cells + 1;
        let origin = f64::from(cells) * spacing / 2.0;
        let nodes = (0..width)
            .flat_map(|y| {
                (0..width).map(move |x| {
                    [
                        f64::from(x) * spacing - origin,
                        f64::from(y) * spacing - origin,
                        0.0,
                    ]
                })
            })
            .collect();
        let mut boundary = Vec::new();
        for y in 0..cells {
            for x in 0..cells {
                let node = y * width + x;
                for nodes in [
                    [node, node + 1, node + width],
                    [node + 1, node + width + 1, node + width],
                ] {
                    boundary.push(SurfaceTriangle { nodes, group: 0 });
                }
            }
        }
        TetMesh {
            nodes,
            tets: Vec::new(),
            boundary,
            region_count: 0,
            boundary_group_count: 1,
        }
    }

    fn plate() -> TetMesh {
        let [length, width, depth] = [44_u32, 16, 4];
        let node = |x, y, z| (z * (width + 1) + y) * (length + 1) + x;
        let mut mesh = TetMesh {
            nodes: (0..=depth)
                .flat_map(|z| {
                    (0..=width).flat_map(move |y| {
                        (0..=length).map(move |x| [x, y, z].map(|value| f64::from(value) / 2.0))
                    })
                })
                .collect(),
            tets: Vec::new(),
            boundary: Vec::new(),
            region_count: 1,
            boundary_group_count: 1,
        };
        let mut boundary = BTreeMap::new();
        for z in 0..depth {
            for y in 0..width {
                for x in 0..length {
                    let a = node(x, y, z);
                    let b = node(x + 1, y, z);
                    let c = node(x, y + 1, z);
                    let d = node(x + 1, y + 1, z);
                    let e = node(x, y, z + 1);
                    let f = node(x + 1, y, z + 1);
                    let g = node(x, y + 1, z + 1);
                    let h = node(x + 1, y + 1, z + 1);
                    for nodes in [
                        [a, b, d, h],
                        [a, d, c, h],
                        [a, c, g, h],
                        [a, g, e, h],
                        [a, e, f, h],
                        [a, f, b, h],
                    ] {
                        mesh.tets.push(Tetrahedron { nodes, region: 0 });
                        for face in oriented_faces(nodes) {
                            let key = sorted(face);
                            if boundary.remove(&key).is_none() {
                                boundary.insert(
                                    key,
                                    SurfaceTriangle {
                                        nodes: face,
                                        group: 0,
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
        mesh.boundary = boundary.into_values().collect();
        mesh
    }

    #[test]
    fn gate_maps_a_local_connected_patch() -> Result<(), String> {
        let mesh = flat_boundary(0.25, 40);
        let patch = map_circular_gate(&mesh, [0.2, 0.1, 0.05], 4.0)?;
        assert_eq!(patch.normal, [0.0, 0.0, 1.0]);
        assert_eq!(patch.center_mm, [0.2, 0.1, 0.0]);
        assert!(patch.face_indices.len() < mesh.boundary.len());
        assert!((patch.area_mm2 - PI * 4.0).abs() < 0.5);
        Ok(())
    }

    #[test]
    fn local_gate_stops_at_the_pick_surface_edge() -> Result<(), String> {
        let mesh = flat_boundary(0.25, 20);
        let point = [0.0, 2.4, 0.0];
        assert!(matches!(map_circular_gate(&mesh, point, 1.5),
                         Err(error) if error == "The gate crosses a boundary or sharp feature."));
        let patch = map_local_gate(&mesh, point)?;
        assert_eq!(patch.center_mm, point);
        assert!(patch.face_indices.len() > 1);
        assert!(patch.area_mm2 > 0.0);
        assert!(map_local_gate(&mesh, [0.0, 2.4, 3.0]).is_err());
        Ok(())
    }

    #[test]
    fn gate_rejects_off_surface_coarse_boundaries_and_bad_inputs() {
        let mesh = flat_boundary(0.25, 40);
        assert!(map_circular_gate(&mesh, [0.0, 0.0, 0.25], 4.0).is_err());
        assert!(map_circular_gate(&mesh, [4.0, 0.0, 0.0], 4.0).is_err());
        assert!(map_circular_gate(&mesh, [f64::NAN, 0.0, 0.0], 4.0).is_err());
        assert!(map_circular_gate(&mesh, [0.0; 3], -1.0).is_err());
        assert!(map_circular_gate(&flat_boundary(2.0, 6), [0.0; 3], 4.0).is_err());
        let mut seam = mesh;
        seam.boundary_group_count = 2;
        for face in &mut seam.boundary {
            if face
                .nodes
                .iter()
                .all(|&node| seam.nodes[node as usize][0] >= 0.0)
            {
                face.group = 1;
            }
        }
        assert!(map_circular_gate(&seam, [0.75, 0.0, 0.0], 4.0).is_err());
    }

    #[test]
    fn gate_candidates_favor_the_plate_center_and_remain_selectable() -> Result<(), String> {
        let mut mesh = plate();
        let diameter = 4.0;
        let candidates = gate_candidates(&mesh, diameter, 3)?;
        assert_eq!(candidates.len(), 3);
        let best = &candidates[0];
        assert!((best.center_mm[0] - 11.0).abs() <= 2.0, "{best:?}");
        let end_gate = map_circular_gate(&mesh, [3.1, 4.1, 2.0], diameter)?;
        let mut paths = CavityPaths::new(&mesh)?;
        assert!(
            paths.longest_path(&best.face_indices)? < paths.longest_path(&end_gate.face_indices)?
        );
        for (index, candidate) in candidates.iter().enumerate() {
            let manual = map_circular_gate(&mesh, candidate.center_mm, diameter)?;
            assert_eq!(manual.face_indices, candidate.face_indices);
            assert!(candidates[..index].iter().all(|other| {
                dot(other.normal, candidate.normal) < MIN_NORMAL_DOT
                    || norm(sub(candidate.center_mm, other.center_mm)) >= diameter
            }));
        }
        assert_eq!(gate_candidates(&mesh, diameter, 3)?, candidates);
        mesh.boundary.reverse();
        let reordered = gate_candidates(&mesh, diameter, 1)?;
        assert!((reordered[0].center_mm[0] - 11.0).abs() <= 2.0);
        Ok(())
    }

    #[test]
    fn a_gate_cannot_fill_disconnected_volume_components() -> Result<(), String> {
        let mut mesh = plate();
        validate_cavity_connectivity(&mesh)?;
        let offset = mesh.nodes.len() as MeshIndex;
        mesh.nodes.extend([
            [30.0, 0.0, 0.0],
            [31.0, 0.0, 0.0],
            [30.0, 1.0, 0.0],
            [30.0, 0.0, 1.0],
        ]);
        let nodes = [offset, offset + 1, offset + 2, offset + 3];
        mesh.tets.push(Tetrahedron { nodes, region: 0 });
        mesh.boundary
            .extend(oriented_faces(nodes).map(|nodes| SurfaceTriangle { nodes, group: 0 }));
        assert!(crate::validate_tet_mesh(&mesh).is_ok());
        assert!(matches!(validate_cavity_connectivity(&mesh), Err(message)
            if message == "Filling requires a single face-connected cavity."));
        assert!(matches!(gate_candidates(&mesh, 4.0, 3), Err(message)
            if message == "Gate Location requires a single face-connected cavity."));
        Ok(())
    }
}
