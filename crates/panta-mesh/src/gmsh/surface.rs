//! 闭合离散表面的校验及 Gmsh API 数组转换。
use crate::MeshAsset;
use std::collections::{HashMap, HashSet};

/// 校验闭合表面并转换为紧密 xyz 坐标和三角面索引。
///
/// 输入为表面资产或索引网格；索引网格沿用显示面的顺序和绕向。坐标单位保持输入值，
/// 输出三角面索引从 0 开始。按坐标精确合并点（正负零视为相同），并检查三角面非退化、
/// 边流形闭合、绕向一致且只有一个连通壳。体网格资产不支持此表面入口。
///
/// # Errors
///
/// 输入为空、坐标或面积无效、索引拓扑无效，或表面不满足单一闭合壳条件时返回错误。
pub fn prepare_gmsh_closed_surface(mesh: &MeshAsset) -> Result<(Vec<f64>, Vec<u32>), String> {
    match mesh {
        MeshAsset::Surface(surface) => prepare_triangles(
            surface
                .triangles
                .iter()
                .map(|triangle| Ok(triangle.each_ref())),
        ),
        MeshAsset::Indexed(indexed) => prepare_triangles(indexed.gmsh_display_triangles()?),
        MeshAsset::Volume(_) => {
            Err("volume mesh is not supported by the Gmsh surface worker".into())
        }
    }
}

fn prepare_triangles<'a>(
    triangles: impl ExactSizeIterator<Item = Result<[&'a [f64; 3]; 3], String>>,
) -> Result<(Vec<f64>, Vec<u32>), String> {
    if triangles.len() == 0 {
        return Err("source surface has no triangles".into());
    }
    let mut points = Vec::<f64>::new();
    let mut point_ids = HashMap::<[u64; 3], u32>::new();
    let mut indexed_triangles = Vec::with_capacity(triangles.len());
    let mut triangle_ids = HashSet::with_capacity(triangles.len());
    let edge_capacity = triangles
        .len()
        .checked_mul(3)
        .ok_or("source surface has too many edges")?
        / 2;
    let mut edges = HashMap::<(u32, u32), (u32, i32, usize, usize)>::with_capacity(edge_capacity);
    let mut face_parents = (0..triangles.len()).collect::<Vec<_>>();
    let mut face_ranks = vec![0_u8; triangles.len()];
    for (index, triangle) in triangles.enumerate() {
        let triangle = triangle?;
        let mut nodes = [0; 3];
        for (corner, point) in triangle.into_iter().enumerate() {
            if point.iter().any(|value| !value.is_finite()) {
                return Err(format!(
                    "source triangle {index} has a non-finite coordinate"
                ));
            }
            let key = point.map(|value| if value == 0.0 { 0 } else { value.to_bits() });
            nodes[corner] = if let Some(&node) = point_ids.get(&key) {
                node
            } else {
                let node = u32::try_from(points.len() / 3 + 1)
                    .map_err(|_| "source surface has too many points")?;
                points.extend_from_slice(point);
                point_ids.insert(key, node);
                node
            };
        }
        if nodes[0] == nodes[1] || nodes[1] == nodes[2] || nodes[2] == nodes[0] {
            return Err(format!("source triangle {index} repeats a point"));
        }
        let [a, b, c] = nodes.map(|node| {
            let start = (node as usize - 1) * 3;
            [points[start], points[start + 1], points[start + 2]]
        });
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cross = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        if cross.iter().any(|value| !value.is_finite()) || cross.iter().all(|value| *value == 0.0) {
            return Err(format!("source triangle {index} has invalid area"));
        }
        let mut triangle_key = nodes;
        triangle_key.sort_unstable();
        if !triangle_ids.insert(triangle_key) {
            return Err(format!(
                "source triangle {index} duplicates another triangle"
            ));
        }
        for (from, to) in [
            (nodes[0], nodes[1]),
            (nodes[1], nodes[2]),
            (nodes[2], nodes[0]),
        ] {
            let (key, direction) = if from < to {
                ((from, to), 1)
            } else {
                ((to, from), -1)
            };
            let face = index;
            let entry = edges.entry(key).or_insert((0, 0, face, face));
            if entry.0 == 1 {
                entry.3 = face;
                let root_a = root(&mut face_parents, entry.2);
                let root_b = root(&mut face_parents, face);
                if root_a != root_b {
                    if face_ranks[root_a] < face_ranks[root_b] {
                        face_parents[root_a] = root_b;
                    } else {
                        face_parents[root_b] = root_a;
                        if face_ranks[root_a] == face_ranks[root_b] {
                            face_ranks[root_a] += 1;
                        }
                    }
                }
            }
            entry.0 += 1;
            entry.1 += direction;
        }
        indexed_triangles.push(nodes);
    }
    if let Some((edge, (incidence, _direction, _, _))) = edges
        .iter()
        .find(|(_, (incidence, direction, _, _))| *incidence != 2 || *direction != 0)
    {
        let issue = if *incidence != 2 {
            "not closed manifold"
        } else {
            "inconsistent orientation"
        };
        return Err(format!(
            "source surface edge {}-{} is {issue}",
            edge.0, edge.1
        ));
    }
    let first_face = root(&mut face_parents, 0);
    if (1..indexed_triangles.len()).any(|face| root(&mut face_parents, face) != first_face) {
        return Err("source surface must contain one edge-connected shell".into());
    }
    validate_vertex_links(&indexed_triangles, points.len() / 3, &edges)?;
    let packed_triangles = indexed_triangles
        .into_iter()
        .flat_map(|triangle| triangle.map(|node| node - 1))
        .collect();
    Ok((points, packed_triangles))
}

fn root(parents: &mut [usize], mut node: usize) -> usize {
    while parents[node] != node {
        parents[node] = parents[parents[node]];
        node = parents[node];
    }
    node
}

pub(super) fn validate_vertex_links(
    triangles: &[[u32; 3]],
    point_count: usize,
    edges: &HashMap<(u32, u32), (u32, i32, usize, usize)>,
) -> Result<(), String> {
    let mut face_counts = vec![0_usize; point_count];
    for triangle in triangles {
        for &node in triangle {
            face_counts[node as usize - 1] += 1;
        }
    }
    let mut offsets = Vec::with_capacity(point_count + 1);
    offsets.push(0_usize);
    for count in face_counts {
        offsets.push(offsets.last().copied().unwrap_or(0) + count);
    }
    let mut incident_faces = vec![0_usize; triangles.len() * 3];
    let mut cursors = offsets[..point_count].to_vec();
    for (face, triangle) in triangles.iter().enumerate() {
        for &node in triangle {
            let cursor = &mut cursors[node as usize - 1];
            incident_faces[*cursor] = face;
            *cursor += 1;
        }
    }

    let mut face_index = HashMap::<usize, usize>::new();
    let mut parents = Vec::<usize>::new();
    let mut ranks = Vec::<u8>::new();
    for vertex in 0..point_count {
        let faces = &incident_faces[offsets[vertex]..offsets[vertex + 1]];
        if faces.len() < 3 {
            return Err(format!(
                "source vertex {} has a non-manifold neighborhood",
                vertex + 1
            ));
        }
        face_index.clear();
        parents.clear();
        ranks.clear();
        for (local, &face) in faces.iter().enumerate() {
            face_index.insert(face, local);
            parents.push(local);
            ranks.push(0);
        }
        for &face in faces {
            for &neighbor in triangles[face]
                .iter()
                .filter(|&&node| node as usize != vertex + 1)
            {
                let key = if neighbor as usize > vertex + 1 {
                    ((vertex + 1) as u32, neighbor)
                } else {
                    (neighbor, (vertex + 1) as u32)
                };
                let &(_, _, adjacent_a, adjacent_b) = edges
                    .get(&key)
                    .ok_or_else(|| format!("missing source edge {}-{}", key.0, key.1))?;
                let local_a = *face_index
                    .get(&adjacent_a)
                    .ok_or("source edge references a face outside its vertex neighborhood")?;
                let local_b = *face_index
                    .get(&adjacent_b)
                    .ok_or("source edge references a face outside its vertex neighborhood")?;
                let root_a = root(&mut parents, local_a);
                let root_b = root(&mut parents, local_b);
                if root_a != root_b {
                    if ranks[root_a] < ranks[root_b] {
                        parents[root_a] = root_b;
                    } else {
                        parents[root_b] = root_a;
                        if ranks[root_a] == ranks[root_b] {
                            ranks[root_a] += 1;
                        }
                    }
                }
            }
        }
        let link_root = root(&mut parents, 0);
        if (1..parents.len()).any(|face| root(&mut parents, face) != link_root) {
            return Err(format!(
                "source vertex {} has a pinched neighborhood",
                vertex + 1
            ));
        }
    }
    Ok(())
}
