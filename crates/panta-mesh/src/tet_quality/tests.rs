use super::*;
use crate::Tetrahedron;

#[test]
fn distribution_matches_sorted_ranks_for_small_samples_and_ties() {
    for len in 1..=64 {
        let mut values: Vec<_> = (0..len)
            .map(|index| f64::from(index * 17 % 23 + 1))
            .collect();
        let mut sorted = values.clone();
        sorted.sort_unstable_by(f64::total_cmp);
        let last = sorted.len() - 1;
        assert_eq!(
            distribution(&mut values),
            QualityDistribution {
                min: sorted[0],
                p05: sorted[last * 5 / 100],
                p50: sorted[last / 2],
                p95: sorted[last * 95 / 100],
                max: sorted[last],
            },
            "sample size {len}",
        );
    }
}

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

#[test]
fn parallel_report_preserves_ties_and_the_first_error() -> Result<(), String> {
    let mut mesh = TetMesh {
        nodes: regular_points().to_vec(),
        tets: vec![
            Tetrahedron {
                nodes: [0, 1, 2, 3],
                region: 0
            };
            9
        ],
        boundary: Vec::new(),
        region_count: 1,
        boundary_group_count: 0,
    };
    let threads = NonZeroUsize::new(4).ok_or("missing test thread count")?;
    let serial = tet_quality(&mesh)?;
    assert_eq!(serial.worst_dihedral_element, 0);
    assert_eq!(serial.worst_radius_ratio_element, 0);
    assert_eq!(tet_quality_with_threads(&mesh, threads)?, serial);

    mesh.tets[4].nodes[3] = 2;
    mesh.tets[7].nodes[3] = 5;
    let first = "cannot compute quality for tetrahedron 4".to_owned();
    assert_eq!(tet_quality(&mesh), Err(first.clone()));
    assert_eq!(tet_quality_with_threads(&mesh, threads), Err(first));
    Ok(())
}
