//! 以已安装的独立 worker 验证无参数进程协议和运行时装载。

use super::*;
use panta_mesh::SurfaceMesh;
use std::error::Error;
use std::path::Path;
use yuki_platform::host::{HOST_OS, HostOs, executable_name};

const WORKER_FIXTURE: &[u8] =
    include_bytes!("../../../../../../tests/fixtures/geometry/box_mm_worker.brep");
const PACKAGE_TEST_TIMEOUT: Duration = Duration::from_secs(60);

#[test]
#[ignore = "requires a Panta installation; run panta-xtask package-mesh-worker"]
fn installed_worker_handles_frozen_geometry() -> Result<(), Box<dyn Error>> {
    let package = PathBuf::from(
        std::env::var_os("PANTA_PACKAGE_MESH_TEST_DIR").ok_or("missing Panta installation path")?,
    );
    let worker = if HOST_OS == HostOs::Macos {
        package
            .join("panta.app/Contents/MacOS")
            .join(executable_name("panta-mesh-worker"))
    } else {
        package
            .join("bin")
            .join(executable_name("panta-mesh-worker"))
    };
    let mut stage = Stage::create()?;
    write_new(&stage.path.join(CAD_FILE), WORKER_FIXTURE)?;
    let allocation = configured_thread_allocation(0, 0)?;
    let request = Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source: SourceKind::Brep,
        max_size_mm: 8.0,
        threads: allocation.boundary,
        volume_threads: allocation.volume,
        recipe: recipe_id_for(allocation)?,
        surface_digest: None,
    };
    let mut command = Command::new(worker.clone());
    let cancelled = AtomicBool::new(false);
    let result = run_worker(
        &mut stage,
        &request,
        &mut command,
        &cancelled,
        PACKAGE_TEST_TIMEOUT,
    )
    .and_then(|outcome| read_completed_mesh(&stage, outcome, &cancelled))?;
    assert_eq!(result.metadata.recipe, request.recipe);
    assert_eq!(result.metadata.surface, MeshSurfaceStrategy::Cad);
    let mesh = result.mesh;
    assert!(!mesh.tets.is_empty());
    assert_eq!(mesh.boundary_group_count, 6);
    // BinTools 夹具来自 box_mm.step，来源面顺序与二维平面记录在夹具 README 中。
    let planes = [(0, 0.), (0, 10.), (1, 0.), (1, 20.), (2, 0.), (2, 30.)];
    let mut groups = [false; 6];
    for triangle in &mesh.boundary {
        let group = triangle.group as usize;
        let (axis, coordinate) = planes[group];
        groups[group] = true;
        for node in triangle.nodes {
            assert!(
                (mesh.nodes[node as usize][axis] - coordinate).abs() < 1e-6,
                "CAD face {group} has a vertex off its source plane"
            );
        }
    }
    assert!(groups.into_iter().all(|present| present));

    let closed = SurfaceMesh {
        corner_normals: Vec::new(),
        triangles: [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]]
            .map(|triangle| triangle.map(|index| tetrahedron_points()[index]))
            .to_vec(),
    };
    let surface_mesh = run_surface_worker(&worker, &closed, 1.0)?;
    assert!(!surface_mesh.mesh.tets.is_empty());
    assert_eq!(surface_mesh.mesh.boundary_group_count, 4);
    assert_eq!(surface_mesh.metadata.surface, MeshSurfaceStrategy::Remeshed);

    let smooth = subdivided_sphere();
    let smooth_mesh = run_surface_worker(&worker, &smooth, 1.0)?;
    assert_eq!(smooth_mesh.mesh.boundary_group_count, 1);
    assert_eq!(smooth_mesh.metadata.surface, MeshSurfaceStrategy::Preserved);
    assert_preserved_boundary(&smooth, &smooth_mesh.mesh);

    let cylinder = capped_cylinder();
    let cylinder_mesh = run_surface_worker(&worker, &cylinder, 0.35)?;
    assert_eq!(cylinder_mesh.mesh.boundary_group_count, 3);
    assert_eq!(
        cylinder_mesh.metadata.surface,
        MeshSurfaceStrategy::Preserved
    );
    assert_preserved_boundary(&cylinder, &cylinder_mesh.mesh);

    let open = SurfaceMesh {
        corner_normals: Vec::new(),
        triangles: vec![[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]],
    };
    let mut invalid = Stage::create()?;
    let (asset, digest) = panta_mesh::encode_mesh_asset_ref(MeshAssetRef::Surface(&open))?;
    write_new(&invalid.path.join(SURFACE_FILE), &asset)?;
    let request = surface_request(&invalid, digest, 1.0)?;
    let mut command = Command::new(worker);
    let outcome = run_worker(
        &mut invalid,
        &request,
        &mut command,
        &cancelled,
        PACKAGE_TEST_TIMEOUT,
    )?;
    let Outcome::Failed { detail } = outcome else {
        return Err("installed worker accepted an open discrete surface".into());
    };
    assert!(detail.contains("closed"), "{detail}");
    Ok(())
}

fn assert_preserved_boundary(source: &SurfaceMesh, mesh: &TetMesh) {
    let key = |triangle: [[f64; 3]; 3]| {
        let mut vertices = triangle.map(|point| {
            point.map(|coordinate| {
                if coordinate == 0.0 {
                    0
                } else {
                    coordinate.to_bits()
                }
            })
        });
        vertices.sort_unstable();
        vertices
    };
    let mut original = source
        .triangles
        .iter()
        .copied()
        .map(key)
        .collect::<Vec<_>>();
    let mut generated = mesh
        .boundary
        .iter()
        .map(|triangle| key(triangle.nodes.map(|node| mesh.nodes[node as usize])))
        .collect::<Vec<_>>();
    original.sort_unstable();
    generated.sort_unstable();
    assert_eq!(generated, original);
}

fn tetrahedron_points() -> [[f64; 3]; 4] {
    [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
}

fn subdivided_sphere() -> SurfaceMesh {
    let points = [
        [1., 0., 0.],
        [0., 1., 0.],
        [-1., 0., 0.],
        [0., -1., 0.],
        [0., 0., 1.],
        [0., 0., -1.],
    ];
    let mut triangles = [
        [4, 0, 1],
        [4, 1, 2],
        [4, 2, 3],
        [4, 3, 0],
        [5, 1, 0],
        [5, 2, 1],
        [5, 3, 2],
        [5, 0, 3],
    ]
    .map(|triangle| triangle.map(|index| points[index]))
    .to_vec();
    let midpoint = |a: [f64; 3], b: [f64; 3]| {
        let sum = std::array::from_fn::<_, 3, _>(|axis| a[axis] + b[axis]);
        let length = sum.iter().map(|value| value * value).sum::<f64>().sqrt();
        sum.map(|value| value / length)
    };
    for _ in 0..2 {
        triangles = triangles
            .into_iter()
            .flat_map(|[a, b, c]| {
                let ab = midpoint(a, b);
                let bc = midpoint(b, c);
                let ca = midpoint(c, a);
                [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
            })
            .collect();
    }
    SurfaceMesh {
        corner_normals: Vec::new(),
        triangles,
    }
}

fn capped_cylinder() -> SurfaceMesh {
    let ring = (0..16)
        .map(|index| {
            let angle = f64::from(index) * std::f64::consts::TAU / 16.0;
            let (y, x) = angle.sin_cos();
            [x, y, 0.0]
        })
        .collect::<Vec<_>>();
    let triangles = (0..ring.len())
        .flat_map(|index| {
            let a = ring[index];
            let b = ring[(index + 1) % ring.len()];
            let c = [a[0], a[1], 1.0];
            let d = [b[0], b[1], 1.0];
            [
                [a, b, d],
                [a, d, c],
                [[0., 0., 0.], b, a],
                [[0., 0., 1.], c, d],
            ]
        })
        .collect();
    SurfaceMesh {
        corner_normals: Vec::new(),
        triangles,
    }
}

fn surface_request(stage: &Stage, digest: String, max_size_mm: f64) -> io::Result<Request> {
    Ok(Request {
        version: PROTOCOL_VERSION,
        request_id: stage.id.clone(),
        source: SourceKind::Surface,
        max_size_mm,
        threads: 1,
        volume_threads: 1,
        recipe: recipe_id(1)?,
        surface_digest: Some(digest),
    })
}

fn run_surface_worker(
    worker: &Path,
    surface: &SurfaceMesh,
    max_size_mm: f64,
) -> Result<MeshWorkerResult, Box<dyn Error>> {
    let mut stage = Stage::create()?;
    let (asset, digest) = panta_mesh::encode_mesh_asset_ref(MeshAssetRef::Surface(surface))?;
    write_new(&stage.path.join(SURFACE_FILE), &asset)?;
    let request = surface_request(&stage, digest, max_size_mm)?;
    let mut command = Command::new(worker);
    let cancelled = AtomicBool::new(false);
    let outcome = run_worker(
        &mut stage,
        &request,
        &mut command,
        &cancelled,
        PACKAGE_TEST_TIMEOUT,
    )?;
    Ok(read_completed_mesh(&stage, outcome, &cancelled)?)
}
