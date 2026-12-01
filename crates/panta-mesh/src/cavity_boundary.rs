//! 从正向四面体恢复单型腔的外边界及绕序。
use crate::{MeshIndex, TetMesh};
use std::collections::{HashMap, hash_map::Entry};

/// 保留边界三角形的编号与分组，将绕序归一为朝向外侧。
/// 调用方仍需进行常规 Mesh IR 校验，包括坐标、节点索引和正有向体积。
pub fn orient_cavity_boundary(mesh: &mut TetMesh) -> Result<(), String> {
    let mut faces = HashMap::new();
    for tet in &mesh.tets {
        for oriented in oriented_faces(tet.nodes) {
            let key = sorted(oriented);
            match faces.entry(key) {
                Entry::Vacant(entry) => {
                    entry.insert(Some(oriented));
                }
                Entry::Occupied(mut entry) => {
                    if !entry.get().is_some_and(|other| opposite(other, oriented)) {
                        return Err(format!(
                            "inconsistent tetrahedron incidence at face {key:?}"
                        ));
                    }
                    entry.insert(None);
                }
            }
        }
    }
    for (index, face) in mesh.boundary.iter_mut().enumerate() {
        let Some(Some(outward)) = faces.remove(&sorted(face.nodes)) else {
            return Err(format!(
                "boundary triangle {index} is not a unique external face"
            ));
        };
        face.nodes = outward;
    }
    if faces.values().any(Option::is_some) {
        return Err("mesh boundary is missing external tetrahedron faces".to_owned());
    }
    Ok(())
}

pub(crate) fn oriented_faces([a, b, c, d]: [MeshIndex; 4]) -> [[MeshIndex; 3]; 4] {
    [[b, c, d], [a, d, c], [a, b, d], [a, c, b]]
}

pub(crate) fn sorted(mut face: [MeshIndex; 3]) -> [MeshIndex; 3] {
    face.sort_unstable();
    face
}

fn opposite([a, b, c]: [MeshIndex; 3], other: [MeshIndex; 3]) -> bool {
    other == [a, c, b] || other == [c, b, a] || other == [b, a, c]
}
