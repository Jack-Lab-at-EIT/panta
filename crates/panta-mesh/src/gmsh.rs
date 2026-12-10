//! Bulk conversion between the Gmsh API arrays and the mesh domain model.
use crate::{
    MeshIndex, SurfaceTriangle, TetMesh, Tetrahedron, orient_cavity_boundary, validate_tet_mesh,
};
use std::collections::HashMap;

mod surface;
#[cfg(test)]
mod tests;
pub use surface::{
    IndexedRemeshCapability, indexed_remesh_capability, prepare_gmsh_closed_surface,
};

/// 将 Gmsh API 的节点与单元数组转换为领域四面体网格。
///
/// `points` 按 xyz 顺序紧密存储坐标，坐标单位沿用调用方输入；`tet_nodes` 和 `tri_nodes`
/// 存储从 1 开始的节点标签，不是数组索引。返回网格中的节点索引从 0 开始，四面体局部顺序
/// 会调整为正有向体积。`boundary_group_ends` 按稳定 CAD 面顺序或离散实体排序，记录累计三角面数。
///
/// # Errors
///
/// 节点标签、数组长度、边界分组、几何坐标或生成网格的拓扑校验失败时返回错误。
pub fn decode_gmsh_api_tet4(
    node_tags: &[usize],
    points: &[f64],
    tet_nodes: &[usize],
    tri_nodes: &[usize],
    boundary_group_ends: &[usize],
) -> Result<TetMesh, String> {
    if node_tags.is_empty() {
        return Err("Gmsh mesh has no nodes".into());
    }
    let (positions, remainder) = points.as_chunks::<3>();
    if !remainder.is_empty() || positions.len() != node_tags.len() {
        return Err("Gmsh point count does not match node tags".into());
    }
    if points.iter().any(|coordinate| !coordinate.is_finite()) {
        return Err("Gmsh mesh has a non-finite coordinate".into());
    }
    let max_index = node_tags.len() - 1;
    u32::try_from(max_index).map_err(|_| "Gmsh node index overflow")?;

    let mut node_index = HashMap::with_capacity(node_tags.len());
    for (index, &tag) in node_tags.iter().enumerate() {
        if tag == 0 || node_index.insert(tag, index as MeshIndex).is_some() {
            return Err(format!("invalid or duplicated Gmsh node tag {tag}"));
        }
    }

    let (tet_nodes, remainder) = tet_nodes.as_chunks::<4>();
    if tet_nodes.is_empty() || !remainder.is_empty() {
        return Err("Gmsh Tet4 connectivity must be nonempty and divisible by four".into());
    }
    let (tri_nodes, remainder) = tri_nodes.as_chunks::<3>();
    if tri_nodes.is_empty() || !remainder.is_empty() {
        return Err("Gmsh boundary connectivity must be nonempty and divisible by three".into());
    }
    let triangle_count = tri_nodes.len();
    if boundary_group_ends.first() == Some(&0)
        || boundary_group_ends
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
        || boundary_group_ends.last().copied() != Some(triangle_count)
    {
        return Err("Gmsh boundary groups must be nonempty and cover every triangle".into());
    }
    let group_count =
        u32::try_from(boundary_group_ends.len()).map_err(|_| "too many Gmsh boundary groups")?;

    let resolve = |tag: usize| {
        node_index
            .get(&tag)
            .copied()
            .ok_or_else(|| format!("Gmsh element references missing node {tag}"))
    };
    let mut tets = Vec::with_capacity(tet_nodes.len());
    for &[a, b, c, d] in tet_nodes {
        tets.push(Tetrahedron {
            nodes: [resolve(a)?, resolve(b)?, resolve(c)?, resolve(d)?],
            region: 0,
        });
    }
    let mut boundary = Vec::with_capacity(triangle_count);
    let mut group_start = 0;
    for (group, &group_end) in boundary_group_ends.iter().enumerate() {
        for &[a, b, c] in &tri_nodes[group_start..group_end] {
            boundary.push(SurfaceTriangle {
                nodes: [resolve(a)?, resolve(b)?, resolve(c)?],
                group: group as MeshIndex,
            });
        }
        group_start = group_end;
    }

    let mut mesh = TetMesh {
        nodes: positions.to_vec(),
        tets,
        boundary,
        region_count: 1,
        boundary_group_count: group_count,
    };
    orient_tets(&mut mesh)?;
    orient_cavity_boundary(&mut mesh)?;
    let validation = validate_tet_mesh(&mesh);
    if !validation.is_ok() {
        return Err(format!(
            "invalid Gmsh Tet4 hull: {}",
            validation.issues.join("; ")
        ));
    }
    Ok(mesh)
}

fn orient_tets(mesh: &mut TetMesh) -> Result<(), String> {
    for (index, tet) in mesh.tets.iter_mut().enumerate() {
        let [a, b, c, d] = tet.nodes.map(|node| mesh.nodes[node as usize]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let w = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
        let volume6 = u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0])
            + u[2] * (v[0] * w[1] - v[1] * w[0]);
        if !volume6.is_finite() || volume6 == 0.0 {
            return Err(format!("tetrahedron {index} has invalid volume"));
        }
        if volume6 < 0.0 {
            tet.nodes.swap(0, 1);
        }
    }
    Ok(())
}
