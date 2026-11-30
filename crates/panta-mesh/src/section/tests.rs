use super::*;
use crate::Tetrahedron;

fn fixture(with_neighbor: bool) -> TetMesh {
    let mut mesh = TetMesh {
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
        boundary: Vec::new(),
        region_count: 1,
        boundary_group_count: 0,
    };
    if with_neighbor {
        mesh.nodes.push([0.0, 0.0, -1.0]);
        mesh.tets.push(Tetrahedron {
            nodes: [0, 2, 1, 4],
            region: 1,
        });
        mesh.region_count = 2;
    }
    mesh
}

fn section_area(section: &TetSection) -> f64 {
    section
        .triangles
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.nodes.map(|node| section.points[node]);
            let oriented_area = dot(cross(sub(b, a), sub(c, a)), section.normal) / 2.0;
            assert!(oriented_area > 0.0);
            oriented_area
        })
        .sum()
}

#[test]
fn oblique_quadrilateral_has_scaled_normal_invariance_and_oriented_area() -> Result<(), String> {
    let mesh = fixture(false);
    let section = section_tet_mesh(&mesh, [1.0, 1.0, 0.0], 0.5, || false)?;
    assert_eq!(section.triangles.len(), 2);
    assert_eq!(section.points.len(), 4);
    assert!(
        section
            .points
            .iter()
            .all(|p| (p[0] + p[1] - 0.5).abs() < 1e-12)
    );
    assert!((section_area(&section) - 2.0_f64.sqrt() / 4.0).abs() < 1e-12);
    assert_eq!(
        section,
        section_tet_mesh(&mesh, [1e300, 1e300, 0.0], 0.5, || false)?
    );
    Ok(())
}

#[test]
fn adjacent_tetrahedra_share_cut_points_and_emit_a_coincident_face_once() -> Result<(), String> {
    let mesh = fixture(true);
    let crossing = section_tet_mesh(&mesh, [1.0, 0.0, 0.0], 0.5, || false)?;
    assert_eq!(crossing.points.len(), 4);
    assert_eq!(crossing.triangles.len(), 2);
    let [first, second] = crossing.triangles.as_slice() else {
        return Err("expected two triangles across the neighboring tetrahedra".to_owned());
    };
    assert_eq!(
        first
            .nodes
            .iter()
            .filter(|node| second.nodes.contains(node))
            .count(),
        2
    );
    assert_eq!((first.region, first.source_tetrahedron), (0, 0));
    assert_eq!((second.region, second.source_tetrahedron), (1, 1));

    let coincident = section_tet_mesh(&mesh, [0.0, 0.0, 1.0], 0.5, || false)?;
    assert_eq!(coincident.triangles.len(), 1);
    assert_eq!(coincident.points.len(), 3);
    assert_eq!(coincident.triangles[0].source_tetrahedron, 0);
    assert!((section_area(&coincident) - 0.5).abs() < 1e-12);
    let reversed = section_tet_mesh(&mesh, [0.0, 0.0, -1.0], 0.5, || false)?;
    assert!((section_area(&reversed) - 0.5).abs() < 1e-12);
    Ok(())
}

#[test]
fn point_or_edge_tangency_and_invalid_planes() -> Result<(), String> {
    let mesh = fixture(false);
    for normal in [[0.0, 0.0, 1.0], [1.0, 1.0, 0.0]] {
        let tangent = section_tet_mesh(&mesh, normal, 1.0, || false)?;
        assert!(tangent.triangles.is_empty() && tangent.points.is_empty());
    }
    assert!(section_tet_mesh(&mesh, [0.0; 3], 0.5, || false).is_err());
    assert!(section_tet_mesh(&mesh, [f64::INFINITY, 0.0, 1.0], 0.5, || false).is_err());
    assert!(section_tet_mesh(&mesh, [0.0, 0.0, 1.0], f64::NAN, || false).is_err());
    assert!(section_tet_mesh(&mesh, [0.0, 0.0, 1.0], 1.1, || false).is_err());
    assert!(section_tet_mesh(&mesh, [0.0, 0.0, 1.0], 0.5, || true).is_err());
    Ok(())
}
