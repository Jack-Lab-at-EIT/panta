//! 手动测量已有网格重新打开后，由工程服务加载并投影单个结果字段的耗时。
use panta_core::project::{
    GridDataset, NativeImportSource, ProjectService, VtuAssociation, VtuCell, VtuField, VtuTopology,
};
use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::{Duration, Instant};

#[path = "../../support/rust/temp_directory.rs"]
mod temp_directory;

const SAMPLES: usize = 7;

fn synthetic_mesh(volume: bool) -> VtuTopology {
    let mut points = Vec::new();
    let mut cells = Vec::new();
    let side: u32 = if volume { 25 } else { 500 };
    let width = side + 1;
    let layers = if volume { width } else { 1 };
    for z in 0..layers {
        for y in 0..width {
            for x in 0..width {
                points.push([f64::from(x), f64::from(y), f64::from(z)]);
            }
        }
    }
    let index = |x, y, z| (z * width + y) * width + x;
    if volume {
        for z in 0..side {
            for y in 0..side {
                for x in 0..side {
                    let a = index(x, y, z);
                    let b = index(x + 1, y, z);
                    let c = index(x, y + 1, z);
                    let d = index(x + 1, y + 1, z);
                    let e = index(x, y, z + 1);
                    let f = index(x + 1, y, z + 1);
                    let g = index(x, y + 1, z + 1);
                    let h = index(x + 1, y + 1, z + 1);
                    // 相邻立方体使用相同的面剖分，每个四面体保持正绕序。
                    for tet in [
                        [a, b, d, h],
                        [a, f, b, h],
                        [a, d, c, h],
                        [a, c, g, h],
                        [a, e, f, h],
                        [a, g, e, h],
                    ] {
                        cells.push(VtuCell::Tetrahedron(tet));
                    }
                }
            }
        }
    } else {
        for y in 0..side {
            for x in 0..side {
                let a = index(x, y, 0);
                let b = index(x + 1, y, 0);
                let c = index(x, y + 1, 0);
                let d = index(x + 1, y + 1, 0);
                cells.push(VtuCell::Triangle([a, b, d]));
                cells.push(VtuCell::Triangle([a, d, c]));
            }
        }
    }
    VtuTopology {
        points,
        cells,
        labels: Vec::new(),
    }
}

fn asset_bytes(directory: &Path, extension: &str) -> std::io::Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            total += asset_bytes(&entry.path(), extension)?;
        } else if kind.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|item| item == extension)
        {
            total += entry.metadata()?.len();
        }
    }
    Ok(total)
}

fn measure_surface_summary(kind: &str, topology: &VtuTopology) -> Result<(), String> {
    let mut expanded_samples = Vec::with_capacity(SAMPLES);
    let mut traversed_samples = Vec::with_capacity(SAMPLES);
    let expected = topology.surface()?.summary();
    for _ in 0..SAMPLES {
        let start = Instant::now();
        black_box(black_box(topology).surface()?.summary());
        expanded_samples.push(start.elapsed());

        let start = Instant::now();
        let summary = black_box(black_box(topology).surface_summary()?);
        traversed_samples.push(start.elapsed());
        assert_eq!(summary, expected);
    }
    let expanded_bytes = expected.triangle_count * size_of::<[[f64; 3]; 3]>() as u64;
    expanded_samples.sort_unstable();
    traversed_samples.sort_unstable();
    eprintln!(
        "{kind} import preview summary: {expanded_bytes} temporary coordinate bytes removed, {:.3} to {:.3} ms preparation p50",
        expanded_samples[SAMPLES / 2].as_secs_f64() * 1000.0,
        traversed_samples[SAMPLES / 2].as_secs_f64() * 1000.0
    );
    Ok(())
}

fn measure(root: &Path, volume: bool, field_count: usize) -> Result<(), Box<dyn Error>> {
    let kind = if volume { "Tet4" } else { "Tri3" };
    let mut service = ProjectService::default();
    let project = service.create(root, &format!("{kind}-{field_count}"))?;
    let directory = project.path.parent().ok_or("missing project directory")?;
    let source_path = directory.join("synthetic.vtu");
    // 夹具直接提供已解码的数据。这个文件仅供工程导入入口建立来源快照。
    fs::write(&source_path, b"synthetic decoded test data")?;
    let topology = synthetic_mesh(volume);
    if field_count == 1 {
        measure_surface_summary(kind, &topology)?;
    }
    let points = topology.points.len();
    let cells = topology.cells.len();
    let fields = (0..field_count)
        .map(|field| VtuField {
            association: VtuAssociation::Cell,
            name: format!("scalar_{field}"),
            units: String::new(),
            values: (0..cells)
                .map(|cell| Some(((cell as f64 + field as f64) * 0.00067).sin() * 100.0))
                .collect(),
        })
        .collect();
    let dataset = GridDataset {
        topology,
        fields,
        skipped_arrays: Vec::new(),
        time: None,
        millimetres_per_unit: Some(1.0),
    };
    let source = NativeImportSource::read(service.native_import_scope()?, &source_path)?;
    let request = service.begin_indexed_import(source.prepare_xml_grid(dataset)?, false, None)?;
    let wait = Instant::now();
    let record = loop {
        if let Some(record) = service.finish_stl_import(request)? {
            break record;
        }
        if wait.elapsed() > Duration::from_secs(60) {
            return Err("VTU benchmark import did not complete".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    drop(service);
    fs::remove_file(source_path)?;

    let mut reopen_samples = Vec::with_capacity(SAMPLES);
    let mut cold_field_samples = Vec::with_capacity(SAMPLES);
    for round in 0..=SAMPLES {
        let start = Instant::now();
        let mut reopened = ProjectService::default();
        reopened.open(&project.path)?;
        let reopen = start.elapsed();
        let start = Instant::now();
        let display = reopened.read_imported_vtu_display(&record.id, round % field_count)?;
        let field = start.elapsed();
        let expected_count = match display.association {
            VtuAssociation::Point => display.mesh().points.len(),
            VtuAssociation::Cell => display.mesh().triangles.len(),
        };
        if display.values.len() != expected_count {
            return Err("VTU benchmark display has an incorrect scalar count".into());
        }
        black_box(&display);
        if round > 0 {
            reopen_samples.push(reopen);
            cold_field_samples.push(field);
        }
    }
    let mut reopened = ProjectService::default();
    reopened.open(&project.path)?;
    let display = reopened.read_imported_vtu_display(&record.id, 0)?;
    let geometry = display.mesh();
    let display_bytes = std::mem::size_of_val(geometry.points.as_slice())
        + std::mem::size_of_val(geometry.triangles.as_slice())
        + std::mem::size_of_val(display.values.as_slice());
    eprintln!(
        "{kind} {field_count} fields: {} display points, {} faces, {display_bytes} bytes of geometry and scalars",
        geometry.points.len(),
        geometry.triangles.len()
    );
    black_box(display);
    let mut warm_field_samples = Vec::with_capacity(SAMPLES);
    for round in 0..SAMPLES {
        let start = Instant::now();
        black_box(reopened.read_imported_vtu_display(&record.id, (round + 1) % field_count)?);
        warm_field_samples.push(start.elapsed());
    }
    reopen_samples.sort_unstable();
    cold_field_samples.sort_unstable();
    warm_field_samples.sort_unstable();
    println!(
        "{kind},{points},{cells},{field_count},{SAMPLES},{},{},{},{:.3},{:.3},{:.3}",
        asset_bytes(directory, "pmesh")?,
        asset_bytes(directory, "pgrid")?,
        asset_bytes(directory, "presult")?,
        reopen_samples[SAMPLES / 2].as_secs_f64() * 1000.0,
        cold_field_samples[SAMPLES / 2].as_secs_f64() * 1000.0,
        warm_field_samples[SAMPLES / 2].as_secs_f64() * 1000.0,
    );
    if volume && field_count == 8 {
        let (asset, _) = reopened
            .generated_volume_for_import(&record.id)
            .ok_or("missing volume asset")?;
        let mesh = reopened.read_generated_volume_mesh(&asset)?;
        let mut expanded_samples = Vec::with_capacity(SAMPLES);
        let mut indexed_samples = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let start = Instant::now();
            let mut expanded = Vec::with_capacity(mesh.boundary.len() * 9);
            for triangle in &mesh.boundary {
                for node in triangle.nodes {
                    expanded.extend_from_slice(&mesh.nodes[node as usize]);
                }
            }
            black_box(expanded);
            expanded_samples.push(start.elapsed());

            let start = Instant::now();
            black_box(mesh.indexed_surface()?);
            indexed_samples.push(start.elapsed());
        }
        let indexed = mesh.indexed_surface()?;
        let expanded_bytes = mesh.boundary.len() * size_of::<[[f64; 3]; 3]>();
        let indexed_bytes = std::mem::size_of_val(indexed.points.as_slice())
            + std::mem::size_of_val(indexed.triangles.as_slice());
        expanded_samples.sort_unstable();
        indexed_samples.sort_unstable();
        eprintln!(
            "Volume preview: {expanded_bytes} to {indexed_bytes} geometry bytes, {:.3} to {:.3} ms preparation p50",
            expanded_samples[SAMPLES / 2].as_secs_f64() * 1000.0,
            indexed_samples[SAMPLES / 2].as_secs_f64() * 1000.0
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let fixture = temp_directory::Fixture::new()?;
    // pgrid_bytes 单列用于与仍存 JSON 拓扑的基线比较。
    println!(
        "mesh,points,cells,fields,samples,pmesh_bytes,pgrid_bytes,presult_bytes,reopen_p50_ms,cold_field_p50_ms,warm_field_p50_ms"
    );
    for volume in [false, true] {
        for fields in [1, 8] {
            measure(&fixture.root, volume, fields)?;
        }
    }
    Ok(())
}
