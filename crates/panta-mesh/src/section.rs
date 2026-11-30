//! 已有线性四面体的平面交截，输出共享节点且沿请求法向定向的三角面。
use crate::{MeshIndex, TetMesh, cross, dot, norm, sub};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct TetSectionTriangle {
    pub nodes: [usize; 3],
    pub region: MeshIndex,
    pub source_tetrahedron: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TetSection {
    pub points: Vec<[f64; 3]>,
    pub triangles: Vec<TetSectionTriangle>,
    pub normal: [f64; 3],
    pub fraction: f64,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum PointKey {
    Node(MeshIndex),
    Edge(MeshIndex, MeshIndex),
}

#[derive(Clone, Copy)]
struct PolygonPoint {
    key: PointKey,
    position: [f64; 3],
}

/// 在节点的法向投影区间选取平面。输出折线交点的共享身份来自原节点或原网格边。
/// 当多个单元与整个公共面重合，保留遍历中先遇到的来源单元。
pub fn section_tet_mesh(
    mesh: &TetMesh,
    normal: [f64; 3],
    fraction: f64,
    cancelled: impl Fn() -> bool,
) -> Result<TetSection, String> {
    let normal = normalize(normal)?;
    if !(0.0..=1.0).contains(&fraction) {
        return Err("section fraction must be between 0 and 1".to_owned());
    }
    if cancelled() {
        return Err("section cancelled".to_owned());
    }
    let distances = plane_distances(&mesh.nodes, normal, fraction)?;
    let mut section = TetSection {
        points: Vec::new(),
        triangles: Vec::new(),
        normal,
        fraction,
    };
    let mut point_ids = HashMap::new();
    let mut triangles = HashSet::new();
    for (source_tetrahedron, tet) in mesh.tets.iter().enumerate() {
        if source_tetrahedron.is_multiple_of(256) && cancelled() {
            return Err("section cancelled".to_owned());
        }
        let [Some(a), Some(b), Some(c), Some(d)] =
            tet.nodes.map(|node| distances.get(node as usize).copied())
        else {
            return Err(format!(
                "tetrahedron {source_tetrahedron} references a missing node"
            ));
        };
        let offsets = [a, b, c, d];
        if offsets.iter().all(|&d| d > 0.0) || offsets.iter().all(|&d| d < 0.0) {
            continue;
        }
        let mut polygon = intersect_tet(tet.nodes, offsets, &mesh.nodes);
        if polygon.len() < 3 {
            continue;
        }
        order_polygon(&mut polygon, normal);
        for pair in polygon[1..].windows(2) {
            let [first, second, third] = [polygon[0], pair[0], pair[1]];
            let orientation = dot(
                cross(
                    sub(second.position, first.position),
                    sub(third.position, first.position),
                ),
                normal,
            );
            if !orientation.is_finite() {
                return Err("section triangle area is outside numeric range".to_owned());
            }
            if orientation == 0.0 {
                continue;
            }
            let mut nodes = [first, second, third].map(|point| {
                *point_ids.entry(point.key).or_insert_with(|| {
                    let id = section.points.len();
                    section.points.push(point.position);
                    id
                })
            });
            let mut key = nodes;
            key.sort_unstable();
            if triangles.insert(key) {
                if orientation < 0.0 {
                    nodes.swap(1, 2);
                }
                section.triangles.push(TetSectionTriangle {
                    nodes,
                    region: tet.region,
                    source_tetrahedron,
                });
            }
        }
    }
    if cancelled() {
        return Err("section cancelled".to_owned());
    }
    Ok(section)
}

fn normalize(normal: [f64; 3]) -> Result<[f64; 3], String> {
    let scale = normal.into_iter().map(f64::abs).fold(0.0, f64::max);
    if scale == 0.0 || !normal.iter().all(|value| value.is_finite()) {
        return Err("section normal must be finite and nonzero".to_owned());
    }
    let scaled = normal.map(|value| value / scale);
    let length = norm(scaled);
    Ok(scaled.map(|value| value / length))
}

fn plane_distances(
    points: &[[f64; 3]],
    normal: [f64; 3],
    fraction: f64,
) -> Result<Vec<f64>, String> {
    let reference = points.first().copied().ok_or("mesh has no nodes")?;
    let mut distances = Vec::with_capacity(points.len());
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for &point in points {
        let offset = dot(sub(point, reference), normal);
        if !offset.is_finite() {
            return Err("section plane projection is outside numeric range".to_owned());
        }
        distances.push(offset);
        low = low.min(offset);
        high = high.max(offset);
    }
    let extent = high - low;
    if !extent.is_finite() || extent <= 0.0 {
        return Err("mesh projection has no usable extent".to_owned());
    }
    let plane = low * (1.0 - fraction) + high * fraction;
    let tolerance = extent * (16.0 * f64::EPSILON);
    for value in &mut distances {
        *value -= plane;
        if value.abs() <= tolerance {
            *value = 0.0;
        }
    }
    Ok(distances)
}

fn intersect_tet(
    nodes: [MeshIndex; 4],
    distances: [f64; 4],
    points: &[[f64; 3]],
) -> Vec<PolygonPoint> {
    let mut polygon = Vec::with_capacity(4);
    for (index, node) in nodes.into_iter().enumerate() {
        let offset = distances[index];
        if offset == 0.0 {
            polygon.push(PolygonPoint {
                key: PointKey::Node(node),
                position: points[node as usize],
            });
            continue;
        }
        for other in index + 1..4 {
            let other_offset = distances[other];
            if other_offset == 0.0 || offset.is_sign_positive() == other_offset.is_sign_positive() {
                continue;
            }
            let other_node = nodes[other];
            // 固定插值方向，相同网格边的相邻单元得到一致的交点。
            let (a, b, da, db) = if node < other_node {
                (node, other_node, offset.abs(), other_offset.abs())
            } else {
                (other_node, node, other_offset.abs(), offset.abs())
            };
            let fraction = da / (da + db);
            let position = std::array::from_fn(|axis| {
                points[a as usize][axis] * (1.0 - fraction) + points[b as usize][axis] * fraction
            });
            polygon.push(PolygonPoint {
                key: PointKey::Edge(a, b),
                position,
            });
        }
    }
    polygon
}

fn order_polygon(polygon: &mut [PolygonPoint], normal: [f64; 3]) {
    let reference = polygon[0].position;
    let center_delta = std::array::from_fn(|axis| {
        polygon
            .iter()
            .map(|point| (point.position[axis] - reference[axis]) / polygon.len() as f64)
            .sum()
    });
    let axis = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = cross(normal, axis);
    let v = cross(normal, u);
    let angle = |point: &PolygonPoint| {
        let delta = sub(sub(point.position, reference), center_delta);
        dot(delta, v).atan2(dot(delta, u))
    };
    polygon.sort_unstable_by(|left, right| angle(left).total_cmp(&angle(right)));
}

#[cfg(test)]
mod tests;
