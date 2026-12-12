//! 后端中立的网格数据、内部资产与 Mesh IR 领域校验。
//!
//! `SurfaceMesh` 坐标保留解析来源单位，工程提交前由导入事务换算到毫米；
//! `TetMesh` 坐标固定为毫米，四面体局部节点顺序要求正有向体积。

use std::collections::{HashMap, HashSet};

mod asset;
mod cavity_boundary;
mod gate;
mod gmsh;
mod indexed;
mod section;
mod tet_quality;
pub use asset::{
    DecodedMeshAsset, MESH_ASSET_FORMAT_VERSION, MeshAsset, MeshAssetError, MeshAssetRef,
    VolumeAssetMetadata, decode_mesh_asset, decode_mesh_asset_report,
    decode_mesh_asset_with_digest, encode_mesh_asset, encode_mesh_asset_ref, format_asset_digest,
    mesh_asset_encoded_len, read_indexed_mesh_counts, read_volume_asset_metadata,
    surface_mesh_expanded_bytes,
};
pub use cavity_boundary::orient_cavity_boundary;
pub use gate::{
    GatePatch, gate_candidates, local_gate_candidates, map_circular_gate, map_local_gate,
    validate_cavity_connectivity,
};
pub use gmsh::{
    IndexedRemeshCapability, decode_gmsh_api_tet4, indexed_remesh_capability,
    prepare_gmsh_closed_surface,
};
pub use indexed::{
    FieldAssociation, IndexedCell, IndexedMesh, IndexedSurface, IndexedSurfaceProjection,
    ScalarField,
};
pub use section::{TetSection, TetSectionTriangle, section_tet_mesh};
pub use tet_quality::{QualityDistribution, TetQuality, tet_quality, tet_quality_with_threads};

#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceMesh {
    pub triangles: Vec<[[f64; 3]; 3]>,
    pub corner_normals: Vec<[[f32; 3]; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceSummary {
    pub triangle_count: u64,
    pub dimensions: [f64; 3],
}

impl SurfaceMesh {
    pub fn new(triangles: Vec<[[f64; 3]; 3]>) -> Self {
        Self {
            triangles,
            corner_normals: Vec::new(),
        }
    }

    /// Checks that normals are absent or contain one finite zero/unit normal per corner.
    pub fn has_valid_corner_normals(&self) -> bool {
        self.corner_normals.is_empty()
            || (self.corner_normals.len() == self.triangles.len()
                && self.corner_normals.iter().flatten().all(|normal| {
                    if normal.iter().any(|value| !value.is_finite()) {
                        return false;
                    }
                    let squared = normal.iter().map(|value| value * value).sum::<f32>();
                    *normal == [0.0; 3] || (squared - 1.0).abs() <= 0.001
                }))
    }

    pub fn summary(&self) -> SurfaceSummary {
        let mut bounds = SurfaceBounds::new();
        for triangle in &self.triangles {
            bounds.include(triangle.each_ref());
        }
        bounds.summary(self.triangles.len())
    }
}

struct SurfaceBounds {
    minimum: [f64; 3],
    maximum: [f64; 3],
}

impl SurfaceBounds {
    fn new() -> Self {
        Self {
            minimum: [f64::INFINITY; 3],
            maximum: [f64::NEG_INFINITY; 3],
        }
    }

    fn include(&mut self, triangle: [&[f64; 3]; 3]) {
        for point in triangle {
            for (axis, &coordinate) in point.iter().enumerate() {
                self.minimum[axis] = self.minimum[axis].min(coordinate);
                self.maximum[axis] = self.maximum[axis].max(coordinate);
            }
        }
    }

    fn summary(self, triangle_count: usize) -> SurfaceSummary {
        SurfaceSummary {
            triangle_count: triangle_count as u64,
            dimensions: std::array::from_fn(|axis| self.maximum[axis] - self.minimum[axis]),
        }
    }
}

pub type MeshIndex = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tetrahedron {
    pub nodes: [MeshIndex; 4],
    pub region: MeshIndex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceTriangle {
    pub nodes: [MeshIndex; 3],
    pub group: MeshIndex,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TetMesh {
    /// 网格和工程契约中的毫米坐标。
    pub nodes: Vec<[f64; 3]>,
    pub tets: Vec<Tetrahedron>,
    pub boundary: Vec<SurfaceTriangle>,
    pub region_count: MeshIndex,
    pub boundary_group_count: MeshIndex,
}

/// Node and tetrahedron counts reported from a volume mesh asset prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeMeshCounts {
    pub node_count: u64,
    pub tet_count: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeshValidationReport {
    pub issues: Vec<String>,
    /// 仅当校验成功时提供，单位为 mm³。
    pub volume_mm3: f64,
}

impl MeshValidationReport {
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }
}

#[derive(Default)]
struct BoundaryFaceStatus {
    matched: bool,
    seen: bool,
}

/// 领域校验：输入源自后端转换后、自有 Mesh IR 提交前。
pub fn validate_tet_mesh(mesh: &TetMesh) -> MeshValidationReport {
    let mut issues = Vec::new();
    let (mut boundary_faces, boundary_nodes) = index_boundary_faces(mesh);
    validate_mesh_headers_and_nodes(mesh, &mut issues);
    let (mut volume_mm3, volume_overflow) =
        validate_tet_elements(mesh, &boundary_nodes, &mut boundary_faces, &mut issues);
    validate_boundary_faces(mesh, &mut boundary_faces, &mut issues);
    if volume_overflow {
        issues.push("mesh has non-finite total volume".to_owned());
        volume_mm3 = 0.0;
    }
    if !issues.is_empty() {
        volume_mm3 = 0.0;
    }
    MeshValidationReport { issues, volume_mm3 }
}

fn index_boundary_faces(mesh: &TetMesh) -> (HashMap<[u32; 3], BoundaryFaceStatus>, Vec<bool>) {
    // 仅标记清单中的边界面，避免为每个体单元保留四个面的索引（任务 156）。
    let mut boundary_faces = HashMap::<_, BoundaryFaceStatus>::with_capacity(mesh.boundary.len());
    let mut boundary_nodes = if mesh.boundary.is_empty() {
        Vec::new()
    } else {
        vec![false; mesh.nodes.len()]
    };
    for face in &mesh.boundary {
        let mut key = face.nodes;
        key.sort_unstable();
        boundary_faces.entry(key).or_default();
        if (key[2] as usize) < boundary_nodes.len() {
            for node in key {
                boundary_nodes[node as usize] = true;
            }
        }
    }
    (boundary_faces, boundary_nodes)
}

fn validate_mesh_headers_and_nodes(mesh: &TetMesh, issues: &mut Vec<String>) {
    if mesh.nodes.is_empty() {
        issues.push("mesh has no nodes".to_owned());
    }
    if mesh.tets.is_empty() {
        issues.push("mesh has no volume elements".to_owned());
    }
    for (index, point) in mesh.nodes.iter().enumerate() {
        if point.iter().any(|value| !value.is_finite()) {
            issues.push(format!("node {index} has a non-finite coordinate"));
        }
    }
    if mesh.region_count as usize > mesh.tets.len() {
        issues.push("declared region count exceeds tetrahedron count".to_owned());
    }
    if mesh.boundary_group_count as usize > mesh.boundary.len() {
        issues.push("declared boundary group count exceeds boundary triangle count".to_owned());
    }
}

fn validate_tet_elements(
    mesh: &TetMesh,
    boundary_nodes: &[bool],
    boundary_faces: &mut HashMap<[u32; 3], BoundaryFaceStatus>,
    issues: &mut Vec<String>,
) -> (f64, bool) {
    let mut unique_tets = HashSet::with_capacity(mesh.tets.len());
    let mut volume_mm3 = 0.0;
    let mut volume_overflow = false;
    let mut regions =
        vec![false; (mesh.region_count as usize).min(mesh.tets.len().saturating_add(1))];

    for (index, tet) in mesh.tets.iter().enumerate() {
        let in_range = tet
            .nodes
            .iter()
            .all(|&node| (node as usize) < mesh.nodes.len());
        if !in_range {
            issues.push(format!(
                "tetrahedron {index} references node outside the node range"
            ));
        }
        let unique = tet
            .nodes
            .iter()
            .enumerate()
            .all(|(i, node)| !tet.nodes[..i].contains(node));
        if !unique {
            issues.push(format!("tetrahedron {index} repeats a node"));
        }
        if unique {
            let mut key = tet.nodes;
            key.sort_unstable();
            if !unique_tets.insert(key) {
                issues.push(format!(
                    "tetrahedron {index} duplicates another tetrahedron"
                ));
            }
            if in_range
                && !boundary_faces.is_empty()
                && key
                    .iter()
                    .filter(|&&node| boundary_nodes[node as usize])
                    .count()
                    >= 3
            {
                let [a, b, c, d] = key;
                for face in [[a, b, c], [a, b, d], [a, c, d], [b, c, d]] {
                    if let Some(status) = boundary_faces.get_mut(&face) {
                        status.matched = true;
                    }
                }
            }
        }
        if in_range
            && unique
            && tet.nodes.iter().all(|&node| {
                mesh.nodes[node as usize]
                    .iter()
                    .all(|value| value.is_finite())
            })
        {
            let [a, b, c, d] = tet.nodes.map(|node| mesh.nodes[node as usize]);
            let u = sub(b, a);
            let v = sub(c, a);
            let w = sub(d, a);
            let volume6 = (u[1] * v[2] - u[2] * v[1]) * w[0]
                + (u[2] * v[0] - u[0] * v[2]) * w[1]
                + (u[0] * v[1] - u[1] * v[0]) * w[2];
            if !volume6.is_finite() {
                issues.push(format!("tetrahedron {index} has non-finite signed volume"));
            } else if volume6 <= 0.0 {
                issues.push(format!(
                    "tetrahedron {index} has non-positive signed volume"
                ));
            } else if !volume_overflow {
                let next = volume_mm3 + volume6 / 6.0;
                if next.is_finite() {
                    volume_mm3 = next;
                } else {
                    volume_overflow = true;
                }
            }
        }
        if let Some(used) = regions.get_mut(tet.region as usize) {
            *used = true;
        } else if tet.region >= mesh.region_count {
            issues.push(format!(
                "tetrahedron {index} references region outside the declared count"
            ));
        }
    }
    for (index, used) in regions.iter().enumerate() {
        if !used {
            issues.push(format!("region {index} is not referenced"));
        }
    }
    (volume_mm3, volume_overflow)
}

fn validate_boundary_faces(
    mesh: &TetMesh,
    boundary_faces: &mut HashMap<[u32; 3], BoundaryFaceStatus>,
    issues: &mut Vec<String>,
) {
    let mut groups = vec![
        false;
        (mesh.boundary_group_count as usize)
            .min(mesh.boundary.len().saturating_add(1))
    ];
    for (index, face) in mesh.boundary.iter().enumerate() {
        let in_range = !face
            .nodes
            .iter()
            .any(|&node| (node as usize) >= mesh.nodes.len());
        if !in_range {
            issues.push(format!(
                "boundary triangle {index} references node outside the node range"
            ));
        }
        let unique = !(face.nodes[0] == face.nodes[1]
            || face.nodes[0] == face.nodes[2]
            || face.nodes[1] == face.nodes[2]);
        if !unique {
            issues.push(format!("boundary triangle {index} repeats a node"));
        }
        if in_range && unique {
            let mut key = face.nodes;
            key.sort_unstable();
            let status = boundary_faces.entry(key).or_default();
            if std::mem::replace(&mut status.seen, true) {
                issues.push(format!(
                    "boundary triangle {index} duplicates another triangle"
                ));
            }
            if !status.matched {
                issues.push(format!(
                    "boundary triangle {index} is not a tetrahedron face"
                ));
            }
            let [a, b, c] = face.nodes.map(|node| mesh.nodes[node as usize]);
            if [a, b, c]
                .iter()
                .all(|point| point.iter().all(|coordinate| coordinate.is_finite()))
            {
                let u = sub(b, a);
                let v = sub(c, a);
                let cross = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                let area4 = cross.iter().map(|value| value * value).sum::<f64>();
                if !area4.is_finite() {
                    issues.push(format!("boundary triangle {index} has non-finite area"));
                } else if area4 == 0.0 {
                    issues.push(format!("boundary triangle {index} has zero area"));
                }
            }
        }
        if let Some(used) = groups.get_mut(face.group as usize) {
            *used = true;
        } else if face.group >= mesh.boundary_group_count {
            issues.push(format!(
                "boundary triangle {index} references group outside the declared count"
            ));
        }
    }
    for (index, used) in groups.iter().enumerate() {
        if !used {
            issues.push(format!("boundary group {index} is not referenced"));
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: [f64; 3]) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tet_validation_rejects_overflow_and_out_of_range_without_indexing() {
        let mesh = TetMesh {
            nodes: vec![
                [0.0; 3],
                [f64::MAX, 0.0, 0.0],
                [0.0, f64::MAX, 0.0],
                [0.0, 0.0, f64::MAX],
            ],
            tets: vec![Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: vec![SurfaceTriangle {
                nodes: [0, 1, 9],
                group: 0,
            }],
            region_count: 1,
            boundary_group_count: 1,
        };
        let report = validate_tet_mesh(&mesh);
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.contains("non-finite signed volume"))
        );
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.contains("outside the node range"))
        );
    }

    #[test]
    fn tet_validation_returns_total_volume() {
        let mesh = TetMesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            tets: vec![Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            }],
            boundary: vec![SurfaceTriangle {
                nodes: [0, 1, 2],
                group: 0,
            }],
            region_count: 1,
            boundary_group_count: 1,
        };
        let report = validate_tet_mesh(&mesh);
        assert!(report.is_ok());
        assert!((report.volume_mm3 - 1.0 / 6.0).abs() < f64::EPSILON);
    }

    #[test]
    fn tet_validation_rejects_total_volume_overflow() {
        let mut nodes = Vec::new();
        let mut tets = Vec::new();
        let mut boundary = Vec::new();
        for index in 0..2_000_u32 {
            let origin = f64::from(index) * 1.0e103;
            let first_node = index * 4;
            nodes.extend_from_slice(&[
                [origin, 0.0, 0.0],
                [origin + 1.0e102, 0.0, 0.0],
                [origin, 1.0e102, 0.0],
                [origin, 0.0, 1.0e102],
            ]);
            tets.push(Tetrahedron {
                nodes: [first_node, first_node + 1, first_node + 2, first_node + 3],
                region: 0,
            });
            boundary.push(SurfaceTriangle {
                nodes: [first_node, first_node + 1, first_node + 2],
                group: 0,
            });
        }
        let mesh = TetMesh {
            nodes,
            tets,
            boundary,
            region_count: 1,
            boundary_group_count: 1,
        };
        let report = validate_tet_mesh(&mesh);
        assert!(!report.is_ok());
        assert_eq!(report.volume_mm3, 0.0);
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue == "mesh has non-finite total volume")
        );
    }

    #[test]
    fn tet_validation_matches_each_face_ignoring_node_order_and_rejects_duplicates() {
        let mut mesh = TetMesh {
            nodes: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [2.0, 0.0, 0.0],
            ],
            tets: vec![Tetrahedron {
                nodes: [1, 2, 0, 3],
                region: 0,
            }],
            boundary: [[2, 1, 0], [3, 0, 1], [2, 3, 0], [3, 2, 1]]
                .map(|nodes| SurfaceTriangle { nodes, group: 0 })
                .to_vec(),
            region_count: 1,
            boundary_group_count: 1,
        };
        assert!(validate_tet_mesh(&mesh).is_ok());
        mesh.tets.push(mesh.tets[0]);
        mesh.boundary.push(SurfaceTriangle {
            nodes: [0, 1, 2],
            group: 0,
        });
        mesh.boundary.push(SurfaceTriangle {
            nodes: [0, 1, 4],
            group: 0,
        });
        let report = validate_tet_mesh(&mesh);
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.contains("duplicates another tetrahedron"))
        );
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.contains("duplicates another triangle"))
        );
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.contains("not a tetrahedron face"))
        );
    }
}
