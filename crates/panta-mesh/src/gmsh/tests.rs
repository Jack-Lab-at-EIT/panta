use super::*;
use crate::{IndexedCell, IndexedMesh, MeshAsset, SurfaceMesh, validate_tet_mesh};
use std::collections::HashMap;

fn prepare_surface(mesh: &SurfaceMesh) -> Result<(Vec<f64>, Vec<u32>), String> {
    prepare_gmsh_closed_surface(&MeshAsset::Surface(mesh.clone()))
}

fn tetra_surface(points: [[f64; 3]; 4]) -> Vec<[[f64; 3]; 3]> {
    let [a, b, c, d] = points;
    vec![[a, c, b], [a, b, d], [a, d, c], [b, c, d]]
}

fn api_tetra() -> Result<TetMesh, String> {
    decode_gmsh_api_tet4(
        &[10, 20, 30, 40],
        &[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.],
        &[10, 20, 30, 40],
        &[10, 30, 20, 10, 20, 40, 10, 40, 30, 20, 30, 40],
        &[1, 2, 3, 4],
    )
}

#[test]
fn converts_sparse_node_tags_to_a_valid_domain_mesh() -> Result<(), String> {
    let mesh = api_tetra()?;
    assert_eq!(mesh.nodes.len(), 4);
    assert_eq!(mesh.tets.len(), 1);
    assert_eq!(mesh.boundary.len(), 4);
    assert!(mesh.tets[0].nodes.iter().all(|&index| index < 4));
    assert!(mesh.tets[0].region == 0);
    assert_eq!(mesh.region_count, 1);
    assert_eq!(mesh.boundary_group_count, 4);
    assert!(validate_tet_mesh(&mesh).is_ok());
    Ok(())
}

#[test]
fn normalizes_negative_tetra_orientation() -> Result<(), String> {
    let mesh = decode_gmsh_api_tet4(
        &[10, 20, 30, 40],
        &[0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.],
        &[10, 30, 20, 40],
        &[10, 30, 20, 10, 20, 40, 10, 40, 30, 20, 30, 40],
        &[4],
    )?;
    assert!(mesh.tets[0].nodes[0] != 0 || mesh.tets[0].nodes[1] != 2);
    assert!(validate_tet_mesh(&mesh).is_ok());
    Ok(())
}

#[test]
fn rejects_invalid_bulk_arrays_and_groups() {
    let cases = [
        decode_gmsh_api_tet4(&[], &[], &[1, 2, 3, 4], &[1, 2, 3], &[1]),
        decode_gmsh_api_tet4(&[1], &[0., 0.], &[1, 2, 3, 4], &[1, 2, 3], &[1]),
        decode_gmsh_api_tet4(&[1, 1], &[0.; 6], &[1, 2, 3, 4], &[1, 2, 3], &[1]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3], &[1, 2, 3], &[1]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3, 4], &[1, 2], &[1]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3, 4], &[1, 2, 3], &[]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3, 4], &[1, 2, 3], &[0]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3, 4], &[1, 2, 3], &[2]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3, 4], &[1, 2, 3], &[1, 1]),
        decode_gmsh_api_tet4(&[1, 2, 3, 4], &[0.; 12], &[1, 2, 3, 5], &[1, 2, 3], &[1]),
        decode_gmsh_api_tet4(
            &[1, 2, 3, 4],
            &[f64::NAN, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.],
            &[1, 2, 3, 4],
            &[1, 2, 3],
            &[1],
        ),
    ];
    assert!(cases.into_iter().all(|result| result.is_err()));
}

#[test]
fn prepares_closed_surface_arrays_with_exact_vertex_merging() -> Result<(), String> {
    let surface = SurfaceMesh {
        triangles: tetra_surface([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]),
        corner_normals: Vec::new(),
    };
    let (points, triangles) = prepare_surface(&surface)?;
    assert_eq!(points.len(), 12);
    assert_eq!(triangles.len(), 12);
    assert!(triangles.iter().all(|&index| index < 4));
    Ok(())
}

#[test]
fn preserves_small_nonzero_coordinates_in_bulk_arrays() -> Result<(), String> {
    let scale = 1e-20;
    let surface = SurfaceMesh {
        triangles: tetra_surface([
            [0., 0., 0.],
            [scale, 0., 0.],
            [0., scale, 0.],
            [0., 0., scale],
        ]),
        corner_normals: Vec::new(),
    };
    let (points, _) = prepare_surface(&surface)?;
    assert!(points.contains(&scale));
    Ok(())
}

#[test]
fn rejects_invalid_closed_surfaces() {
    let closed = SurfaceMesh {
        triangles: tetra_surface([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]),
        corner_normals: Vec::new(),
    };
    let mut open = closed.clone();
    open.triangles.pop();
    assert!(prepare_surface(&open).is_err());
    let mut misoriented = closed.clone();
    misoriented.triangles[0].swap(1, 2);
    assert!(prepare_surface(&misoriented).is_err());
    let mut nonmanifold = closed.clone();
    nonmanifold
        .triangles
        .push([[0., 0., 0.], [0., 1., 0.], [0., 0., -1.]]);
    assert!(prepare_surface(&nonmanifold).is_err());

    let mut disconnected = closed.clone();
    disconnected.triangles.extend(
        closed
            .triangles
            .iter()
            .map(|triangle| triangle.map(|point| [point[0] + 3., point[1], point[2]])),
    );
    assert!(prepare_surface(&disconnected).is_err());
    assert!(
        prepare_surface(&SurfaceMesh {
            triangles: Vec::new(),
            corner_normals: Vec::new(),
        })
        .is_err()
    );
}

#[test]
fn rejects_shells_that_share_only_a_vertex() {
    let first = tetra_surface([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
    let second = tetra_surface([[0., 0., 0.], [-1., 0., 0.], [0., -1., 0.], [0., 0., -1.]]);
    let mut triangles = first;
    triangles.extend(second);
    assert!(prepare_surface(&SurfaceMesh::new(triangles)).is_err());
}

#[test]
fn indexed_and_expanded_surfaces_prepare_identical_gmsh_arrays() -> Result<(), String> {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [-0.0, 0.0, 0.0],
    ];
    let topology: [[u32; 3]; 4] = [[0, 2, 1], [4, 1, 3], [0, 3, 2], [1, 2, 3]];
    let expanded = SurfaceMesh {
        triangles: topology
            .map(|face| face.map(|node| points[node as usize]))
            .to_vec(),
        corner_normals: Vec::new(),
    };
    let indexed = MeshAsset::Indexed(IndexedMesh {
        points: points.to_vec(),
        cells: topology.map(IndexedCell::Triangle).to_vec(),
        labels: Vec::new(),
    });
    let expanded_arrays = prepare_surface(&expanded)?;
    let indexed_arrays = prepare_gmsh_closed_surface(&indexed)?;
    assert_eq!(expanded_arrays, indexed_arrays);
    assert_eq!(indexed_arrays.0.len(), 12);
    assert!(prepare_gmsh_closed_surface(&MeshAsset::Volume(api_tetra()?)).is_err());
    Ok(())
}

#[test]
fn rejects_pinched_vertex_links() {
    let triangles = vec![
        [1, 3, 2],
        [1, 2, 4],
        [1, 4, 3],
        [2, 3, 4],
        [1, 6, 5],
        [1, 5, 7],
        [1, 7, 6],
        [5, 6, 7],
    ];
    let mut edges = HashMap::<(u32, u32), (u32, i32, usize, usize)>::new();
    for (face, triangle) in triangles.iter().enumerate() {
        for (from, to) in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            let (key, direction) = if from < to {
                ((from, to), 1)
            } else {
                ((to, from), -1)
            };
            let entry = edges.entry(key).or_insert((0, 0, face, face));
            if entry.0 == 1 {
                entry.3 = face;
            }
            entry.0 += 1;
            entry.1 += direction;
        }
    }
    assert!(super::surface::validate_vertex_links(&triangles, 7, &edges).is_err());
}
