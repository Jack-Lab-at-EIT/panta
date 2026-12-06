//! 固定输入的 CPU 微基准；手动用 `cargo test -p panta-file-exchange --release --test mesh_performance -- --ignored --nocapture` 运行。
use panta_file_exchange::parser::stl::parse_stl;
use panta_mesh::{
    IndexedCell, IndexedMesh, MeshAsset, SurfaceMesh, SurfaceTriangle, TetMesh, Tetrahedron,
    decode_mesh_asset, encode_mesh_asset, section_tet_mesh, tet_quality, validate_tet_mesh,
};
use std::hint::black_box;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;
use std::time::{Duration, Instant};

const TRIANGLE_COUNT: usize = 100_000;
const SAMPLES: usize = 21;

fn binary_fixture() -> Vec<u8> {
    let mut bytes = vec![0_u8; 84 + TRIANGLE_COUNT * 50];
    bytes[80..84].copy_from_slice(&(TRIANGLE_COUNT as u32).to_le_bytes());
    for triangle in 0..TRIANGLE_COUNT {
        let base = 84 + triangle * 50 + 12;
        let offset = triangle as f32 * 2.0;
        for (corner, point) in [
            [offset, 0.0, 0.0],
            [offset + 1.0, 0.0, 0.0],
            [offset, 1.0, 0.0],
        ]
        .into_iter()
        .enumerate()
        {
            for (axis, value) in point.into_iter().enumerate() {
                let offset = base + corner * 12 + axis * 4;
                bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
    }
    bytes
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn flatten(mesh: &SurfaceMesh) -> Vec<f64> {
    let mut coordinates = Vec::with_capacity(mesh.triangles.len() * 9);
    for triangle in &mesh.triangles {
        for point in triangle {
            coordinates.extend_from_slice(point);
        }
    }
    coordinates
}

#[test]
#[ignore = "CPU microbenchmark; run explicitly in release mode"]
fn parse_and_snapshot_copy_cost() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = binary_fixture();
    let mesh = parse_stl(&bytes)?;
    assert_eq!(mesh.summary().triangle_count, TRIANGLE_COUNT as u64);

    let mut parse_samples = Vec::with_capacity(SAMPLES);
    let mut copy_samples = Vec::with_capacity(SAMPLES);
    let mut borrow_samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let parsed = parse_stl(black_box(&bytes))?;
        parse_samples.push(start.elapsed());
        let start = Instant::now();
        let coordinates = flatten(black_box(&parsed));
        copy_samples.push(start.elapsed());
        assert_eq!(coordinates.len(), TRIANGLE_COUNT * 9);
        black_box(coordinates);

        let start = Instant::now();
        let view = black_box(black_box(&parsed).triangles.as_flattened().as_flattened());
        borrow_samples.push(start.elapsed());
        assert_eq!(view.len(), TRIANGLE_COUNT * 9);
    }
    println!(
        "triangles={TRIANGLE_COUNT} input_bytes={} mesh_bytes={} former_ffi_buffer_bytes={} parse_median_ms={:.3} flatten_median_ms={:.3} borrow_median_ns={}",
        bytes.len(),
        mesh.triangles.len() * std::mem::size_of::<[[f64; 3]; 3]>(),
        TRIANGLE_COUNT * 9 * std::mem::size_of::<f64>(),
        median(parse_samples).as_secs_f64() * 1000.0,
        median(copy_samples).as_secs_f64() * 1000.0,
        median(borrow_samples).as_nanos()
    );
    Ok(())
}

#[test]
#[ignore = "manual STL workload benchmark; set PANTA_BENCH_STL and run in release mode"]
fn supplied_stl_parse_and_snapshot_copy_cost() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var_os("PANTA_BENCH_STL")
        .ok_or("set PANTA_BENCH_STL to a representative STL file before running this benchmark")?;
    let bytes = std::fs::read(&path)?;
    let mesh = parse_stl(&bytes)?;
    let triangle_count = mesh.triangles.len();
    let filename = Path::new(&path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("stl");

    let mut parse_samples = Vec::with_capacity(SAMPLES);
    let mut copy_samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let parsed = parse_stl(black_box(&bytes))?;
        parse_samples.push(start.elapsed());
        let start = Instant::now();
        let coordinates = flatten(black_box(&parsed));
        copy_samples.push(start.elapsed());
        assert_eq!(coordinates.len(), triangle_count * 9);
        black_box(coordinates);
    }

    println!(
        "file={filename} triangles={triangle_count} input_bytes={} mesh_payload_bytes={} ffi_coordinates_bytes={} parse_median_ms={:.3} flatten_median_ms={:.3}",
        bytes.len(),
        mesh.triangles.capacity() * std::mem::size_of::<[[f64; 3]; 3]>(),
        triangle_count * 9 * std::mem::size_of::<f64>(),
        median(parse_samples).as_secs_f64() * 1000.0,
        median(copy_samples).as_secs_f64() * 1000.0
    );
    Ok(())
}

#[test]
#[ignore = "manual sidecar benchmark; run in release mode"]
fn supplied_stl_and_sidecar_costs() -> Result<(), Box<dyn std::error::Error>> {
    let (filename, bytes) = match std::env::var_os("PANTA_BENCH_STL") {
        Some(path) => {
            let bytes = std::fs::read(&path)?;
            let filename = Path::new(&path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("stl")
                .to_owned();
            (filename, bytes)
        }
        None => ("synthetic-100k.stl".to_owned(), binary_fixture()),
    };
    let asset = MeshAsset::Surface(parse_stl(&bytes)?);
    let mesh = match &asset {
        MeshAsset::Surface(mesh) => mesh,
        MeshAsset::Volume(_) | MeshAsset::Indexed(_) => {
            return Err("expected a surface mesh".into());
        }
    };
    let (encoded, _) = encode_mesh_asset(&asset)?;
    assert_eq!(decode_mesh_asset(&encoded)?, asset);
    let raw_sidecar_estimate = 56 + 8 + mesh.triangles.len() * 72;
    let compressed_ratio_percent = encoded.len() as f64 / raw_sidecar_estimate as f64 * 100.0;

    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let sidecar_path = std::env::temp_dir().join(format!(
        "panta-sidecar-benchmark-{}-{nonce}.pmesh",
        std::process::id()
    ));
    let cleanup = TemporaryFile(sidecar_path.clone());
    let write_start = Instant::now();
    {
        let mut file = std::fs::File::create(&sidecar_path)?;
        file.write_all(&encoded)?;
        file.sync_all()?;
    }
    let write_once = write_start.elapsed();

    let mut parse_samples = Vec::with_capacity(SAMPLES);
    let mut encode_samples = Vec::with_capacity(SAMPLES);
    let mut decode_samples = Vec::with_capacity(SAMPLES);
    let mut disk_read_decode_samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        black_box(parse_stl(black_box(&bytes))?);
        parse_samples.push(start.elapsed());

        let start = Instant::now();
        let (candidate, _) = encode_mesh_asset(black_box(&asset))?;
        encode_samples.push(start.elapsed());
        assert_eq!(candidate.len(), encoded.len());
        black_box(candidate);

        let start = Instant::now();
        black_box(decode_mesh_asset(black_box(&encoded))?);
        decode_samples.push(start.elapsed());

        let start = Instant::now();
        let sidecar = std::fs::read(&sidecar_path)?;
        black_box(decode_mesh_asset(black_box(&sidecar))?);
        disk_read_decode_samples.push(start.elapsed());
    }
    println!(
        "file={filename} triangles={} source_bytes={} expanded_sidecar_estimate_bytes={} compressed_sidecar_bytes={} compressed_ratio_percent={:.2} parse_p50_ms={:.3} encode_p50_ms={:.3} decode_p50_ms={:.3} warm_disk_read_decode_p50_ms={:.3} first_write_sync_ms={:.3}",
        mesh.triangles.len(),
        bytes.len(),
        raw_sidecar_estimate,
        encoded.len(),
        compressed_ratio_percent,
        median(parse_samples).as_secs_f64() * 1000.0,
        median(encode_samples).as_secs_f64() * 1000.0,
        median(decode_samples).as_secs_f64() * 1000.0,
        median(disk_read_decode_samples).as_secs_f64() * 1000.0,
        write_once.as_secs_f64() * 1000.0,
    );
    drop(cleanup);
    Ok(())
}

struct TemporaryFile(std::path::PathBuf);

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
#[ignore = "CPU microbenchmark; run explicitly in release mode"]
fn tetrahedron_validation_cost() -> Result<(), Box<dyn std::error::Error>> {
    const COUNT: usize = 10_000;
    let mut mesh = TetMesh {
        nodes: Vec::with_capacity(COUNT * 4),
        tets: Vec::with_capacity(COUNT),
        boundary: Vec::with_capacity(COUNT),
        region_count: 1,
        boundary_group_count: 1,
    };
    for index in 0..COUNT {
        let origin = index as f64 * 2.0;
        let node = (index * 4) as u32;
        mesh.nodes.extend_from_slice(&[
            [origin, 0.0, 0.0],
            [origin + 1.0, 0.0, 0.0],
            [origin, 1.0, 0.0],
            [origin, 0.0, 1.0],
        ]);
        mesh.tets.push(Tetrahedron {
            nodes: [node, node + 1, node + 2, node + 3],
            region: 0,
        });
        mesh.boundary.push(SurfaceTriangle {
            nodes: [node, node + 1, node + 2],
            group: 0,
        });
    }
    print_tetrahedron_validation_cost(&mesh);
    if let Some(path) = std::env::var_os("PANTA_BENCH_VOLUME") {
        let bytes = std::fs::read(path)?;
        let MeshAsset::Volume(mesh) = decode_mesh_asset(&bytes)? else {
            return Err("PANTA_BENCH_VOLUME must point to a volume mesh sidecar".into());
        };
        print_tetrahedron_validation_cost(&mesh);
        let mut decodes = Vec::with_capacity(SAMPLES);
        let mut quality = Vec::with_capacity(SAMPLES);
        let mut sections = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let start = Instant::now();
            let decoded = decode_mesh_asset(black_box(&bytes))?;
            decodes.push(start.elapsed());
            black_box(decoded);

            let start = Instant::now();
            let report = tet_quality(black_box(&mesh))?;
            quality.push(start.elapsed());
            black_box(report);

            let start = Instant::now();
            let section = section_tet_mesh(black_box(&mesh), [1.0; 3], 0.5, || false)?;
            sections.push(start.elapsed());
            black_box(section);
        }
        println!(
            "tetrahedra={} sidecar_bytes={} decode_p50_ms={:.3} quality_p50_ms={:.3} section_p50_ms={:.3}",
            mesh.tets.len(),
            bytes.len(),
            median(decodes).as_secs_f64() * 1000.0,
            median(quality).as_secs_f64() * 1000.0,
            median(sections).as_secs_f64() * 1000.0,
        );
    }
    Ok(())
}

fn print_tetrahedron_validation_cost(mesh: &TetMesh) {
    assert!(validate_tet_mesh(mesh).is_ok());
    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let report = validate_tet_mesh(black_box(mesh));
        samples.push(start.elapsed());
        assert!(report.is_ok());
    }
    println!(
        "tetrahedra={} nodes={} boundary={} validation_median_ms={:.3}",
        mesh.tets.len(),
        mesh.nodes.len(),
        mesh.boundary.len(),
        median(samples).as_secs_f64() * 1000.0
    );
}

#[test]
#[ignore = "CPU microbenchmark; run explicitly in release mode"]
fn indexed_tet_boundary_and_encode_cost() -> Result<(), Box<dyn std::error::Error>> {
    // 20×20×20 规则六面体网格（每单元拆 5 个四面体，共 40,000 四面体）覆盖内部共享面与外边界提取。
    const SIDE: usize = 20;
    let stride = SIDE + 1;
    let mut points = Vec::with_capacity(stride * stride * stride);
    for z in 0..stride {
        for y in 0..stride {
            for x in 0..stride {
                points.push([x as f64, y as f64, z as f64]);
            }
        }
    }
    let idx = |x: usize, y: usize, z: usize| -> u32 { ((z * stride + y) * stride + x) as u32 };
    let mut cells = Vec::with_capacity(SIDE * SIDE * SIDE * 5);
    for z in 0..SIDE {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let c000 = idx(x, y, z);
                let c100 = idx(x + 1, y, z);
                let c010 = idx(x, y + 1, z);
                let c110 = idx(x + 1, y + 1, z);
                let c001 = idx(x, y, z + 1);
                let c101 = idx(x + 1, y, z + 1);
                let c011 = idx(x, y + 1, z + 1);
                let c111 = idx(x + 1, y + 1, z + 1);
                let parity = (x + y + z) % 2 == 0;
                let tets = if parity {
                    [
                        [c000, c100, c110, c101],
                        [c000, c110, c010, c011],
                        [c000, c001, c101, c011],
                        [c111, c110, c101, c011],
                        [c000, c110, c101, c011],
                    ]
                } else {
                    [
                        [c100, c110, c010, c111],
                        [c000, c100, c010, c001],
                        [c100, c101, c111, c001],
                        [c010, c111, c011, c001],
                        [c100, c010, c111, c001],
                    ]
                };
                for mut nodes in tets {
                    let [a, b, c, d] = nodes.map(|n| points[n as usize]);
                    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let ad = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
                    let det = ab[0] * (ac[1] * ad[2] - ac[2] * ad[1])
                        - ab[1] * (ac[0] * ad[2] - ac[2] * ad[0])
                        + ab[2] * (ac[0] * ad[1] - ac[1] * ad[0]);
                    if det < 0.0 {
                        nodes.swap(2, 3);
                    }
                    cells.push(IndexedCell::Tetrahedron(nodes));
                }
            }
        }
    }
    let mesh = IndexedMesh {
        points,
        cells,
        labels: Vec::new(),
    };
    let asset = MeshAsset::Indexed(mesh);
    let MeshAsset::Indexed(ref indexed) = asset else {
        return Err("expected indexed mesh".into());
    };
    let mut projection_samples = Vec::with_capacity(SAMPLES);
    let mut encode_samples = Vec::with_capacity(SAMPLES);
    let mut boundary_triangles = 0usize;
    let mut encoded_bytes = 0usize;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let projection = indexed.surface_projection()?;
        projection_samples.push(start.elapsed());
        boundary_triangles = projection.surface().triangles.len();
        black_box(projection);

        let start = Instant::now();
        let (encoded, _) = encode_mesh_asset(black_box(&asset))?;
        encode_samples.push(start.elapsed());
        encoded_bytes = encoded.len();
        black_box(encoded);
    }
    println!(
        "tetrahedra={} boundary_triangles={} encoded_bytes={} surface_projection_p50_ms={:.3} encode_p50_ms={:.3}",
        indexed.cells.len(),
        boundary_triangles,
        encoded_bytes,
        median(projection_samples).as_secs_f64() * 1000.0,
        median(encode_samples).as_secs_f64() * 1000.0,
    );
    Ok(())
}
