use super::*;
use crate::Tetrahedron;

fn regular_points() -> [[f64; 3]; 4] {
    let root_three = 3.0_f64.sqrt();
    [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.5, root_three / 2.0, 0.0],
        [0.5, root_three / 6.0, (2.0_f64 / 3.0).sqrt()],
    ]
}

#[test]
fn regular_tetrahedron_quality_is_scale_and_rotation_invariant() -> Result<(), String> {
    let [origin, a, b, c] = regular_points();
    let (angle, ratio) = metrics(origin, a, b, c).ok_or("missing regular tetrahedron metrics")?;
    assert!((angle - (1.0_f64 / 3.0).acos().to_degrees()).abs() < 1e-10);
    assert!((ratio - 1.0).abs() < 1e-12);
    let [origin, a, b, c] =
        [origin, a, b, c].map(|[x, y, z]| [100.0 - 7.0 * y, 300.0 + 7.0 * x, -40.0 + 7.0 * z]);
    let (transformed_angle, transformed_ratio) =
        metrics(origin, a, b, c).ok_or("missing transformed tetrahedron metrics")?;
    assert!((transformed_angle - angle).abs() < 1e-10);
    assert!((transformed_ratio - ratio).abs() < 1e-12);
    Ok(())
}

#[test]
fn sliver_is_identified_and_invalid_nodes_are_rejected() -> Result<(), String> {
    let mut nodes = regular_points().to_vec();
    let mut sliver = regular_points();
    sliver[3][2] = 0.001;
    nodes.extend(sliver.map(|[x, y, z]| [x + 3.0, y, z]));
    let mut mesh = TetMesh {
        nodes,
        tets: vec![
            Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0,
            },
            Tetrahedron {
                nodes: [4, 5, 6, 7],
                region: 0,
            },
        ],
        boundary: Vec::new(),
        region_count: 1,
        boundary_group_count: 0,
    };
    let quality = tet_quality(&mesh)?;
    assert_eq!(quality.worst_dihedral_element, 1);
    assert_eq!(quality.worst_radius_ratio_element, 1);
    assert!(quality.min_dihedral_degrees.min < 1.0);
    assert!(quality.radius_ratio.max > 100.0);

    for invalid in [[0, 1, 2, 8], [0, 1, 2, 2], [0, 1, 3, 2]] {
        mesh.tets[0].nodes = invalid;
        assert!(tet_quality(&mesh).is_err());
    }
    Ok(())
}
