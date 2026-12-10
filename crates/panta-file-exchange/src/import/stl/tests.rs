use super::*;
use crate::import::{ImportFormat, tests::Fixture};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn preview_reports_expanded_asset_cost_without_rejecting_large_counts() {
    let preview = |triangle_count| {
        StlImportPreview::from_summary(
            "model.stl".to_owned(),
            SurfaceSummary {
                triangle_count,
                dimensions: [1.0; 3],
            },
        )
    };
    assert_eq!(preview(1).expanded_mesh_bytes, 136);
    let below = preview(29_826_160);
    assert_eq!(below.expanded_mesh_bytes, 2_147_483_584);
    assert!(!below.large_mesh_warning);
    let above = preview(29_826_161);
    assert_eq!(above.expanded_mesh_bytes, 2_147_483_656);
    assert!(above.large_mesh_warning);
    let overflowing = preview(u64::MAX);
    assert_eq!(overflowing.expanded_mesh_bytes, u64::MAX);
    assert!(overflowing.large_mesh_warning);
    assert_eq!(overflowing.triangle_count, u64::MAX);
}

#[test]
fn preview_cancellation_before_read_and_after_parse_does_not_publish_a_snapshot()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let path = fixture.root.join("preview.stl");
    fs::write(&path, "vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    let mut session = StlImportSession::default();
    assert!(matches!(
        session.preview_checked(&path, || true),
        Err(CheckedReadError::Cancelled(_))
    ));
    assert!(session.preview.is_none());
    let checks = AtomicUsize::new(0);
    // 小文件经过两次读检查（数据、EOF），第三次位于解析后发布前。
    assert!(matches!(
        session.preview_checked(&path, || checks.fetch_add(1, Ordering::Relaxed) >= 2),
        Err(CheckedReadError::Cancelled(_))
    ));
    assert!(session.preview.is_none());
    assert_eq!(session.preview(&path)?.triangle_count, 1);
    Ok(())
}

#[test]
fn import_options_records_and_unit_scaling_are_consistent() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = Fixture::new()?;
    let source = fixture.root.join("part.stl");
    fs::write(
        &source,
        b"solid part\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 2 0\nendsolid\n",
    )?;

    let millimeters = ImportOptions::new("millimeters", false)?;
    let centimeters = ImportOptions::new("centimeters", true)?;
    let inches = ImportOptions::new("inches", false)?;
    assert!(matches!(
        ImportOptions::new("metres", false),
        Err(ImportError::UnsupportedUnits(units)) if units == "metres"
    ));
    assert_eq!(
        ImportError::CoordinateOverflow.to_string(),
        "CoordinateOverflow"
    );

    let mut session = StlImportSession::default();
    let preview = session.preview(&source)?;
    assert_eq!(preview.source_name, "part.stl");
    assert_eq!(preview.triangle_count, 1);
    assert_eq!(preview.dimensions, [1.0, 2.0, 0.0]);
    assert_eq!(preview.expanded_mesh_bytes, 136);
    assert!(!preview.large_mesh_warning);

    let prepared = session.prepare(&source)?;
    assert_eq!(prepared.summary().dimensions, preview.dimensions);
    let record = prepared.record(7, centimeters);
    assert_eq!(record.record_version, IMPORT_RECORD_VERSION);
    assert_eq!(record.parser_version, STL_IMPORT_PARSER_VERSION);
    assert_eq!(record.id, "import-7");
    assert_eq!(record.display_name, "part");
    assert_eq!(
        record.source_digest,
        Some(source_digest(&fs::read(&source)?))
    );
    assert_eq!(record.mesh_asset_id, "mesh-import-7");
    assert_eq!(record.source_path, source.to_string_lossy());
    assert_eq!(record.source_size_bytes, fs::metadata(&source)?.len());
    assert_eq!(record.mesh_type, "solid-3d");
    assert_eq!(record.units, "centimeters");
    assert!(record.show_import_log);
    assert_eq!(record.triangle_count, 1);
    assert_eq!(record.dimensions, [1.0, 2.0, 0.0]);

    let mut millimeter_mesh = prepared;
    millimeter_mesh.scale_mesh_mm(millimeters)?;
    assert_eq!(millimeter_mesh.summary().dimensions, [1.0, 2.0, 0.0]);
    let mut inch_mesh = session.prepare(&source)?;
    inch_mesh.scale_mesh_mm(inches)?;
    assert_eq!(inch_mesh.summary().dimensions, [25.4, 50.8, 0.0]);

    session.preview(&source)?;
    session.clear();
    let cleared = session.prepare(&source)?;
    assert_eq!(cleared.summary().dimensions, [1.0, 2.0, 0.0]);
    Ok(())
}

#[test]
fn source_reads_and_previews_reject_invalid_or_changed_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let source = fixture.root.join("part.stl");
    let original = b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n";
    fs::write(&source, original)?;

    assert!(matches!(
        ImportFormat::detect(Path::new("extensionless")),
        Err(ImportError::UnsupportedFormat(_))
    ));
    assert!(matches!(
        read_source_checked(Path::new("relative.stl"), || false),
        Err(CheckedReadError::Failed(ImportError::Missing(_)))
    ));
    assert!(matches!(
        read_source_checked(&fixture.root.join("missing.stl"), || false),
        Err(CheckedReadError::Failed(ImportError::Missing(_)))
    ));
    let unsupported = fixture.root.join("part.txt");
    fs::write(&unsupported, b"text")?;
    assert!(matches!(
        read_source_checked(&unsupported, || false),
        Err(CheckedReadError::Failed(ImportError::UnsupportedFormat(_)))
    ));

    let non_stl = SourceSnapshot {
        path: fixture.root.join("part.step"),
        source_name: "part.step".to_owned(),
        format: ImportFormat::Step,
        bytes: original.to_vec(),
        modified_unix_ms: None,
    };
    assert!(matches!(
        decode_snapshot(&non_stl),
        Err(CheckedReadError::Failed(ImportError::UnsupportedFormat(_)))
    ));
    let non_stl_path = fixture.root.join("part.step");
    fs::write(&non_stl_path, original)?;
    assert!(matches!(
        StlImportSession::default().prepare(&non_stl_path),
        Err(ImportError::UnsupportedFormat(_))
    ));

    let mut session = StlImportSession::default();
    session.preview(&source)?;
    fs::write(&source, b"vertex 0 0 0\nvertex 3 0 0\nvertex 0 4 0\n")?;
    assert!(matches!(
        session.prepare(&source),
        Err(ImportError::SourceChanged(_))
    ));
    fs::write(&source, original)?;
    let checkpoints = AtomicUsize::new(0);
    // 读到 EOF 后仍有一次取消检查，此时原预览应继续用于重试。
    assert!(matches!(
        session.prepare_checked(&source, || checkpoints.fetch_add(1, Ordering::Relaxed) == 2),
        Err(CheckedReadError::Cancelled(_))
    ));
    assert!(session.has_preview_for(&source));
    let retried = session.prepare(&source)?;
    assert_eq!(retried.summary().dimensions, [1.0, 1.0, 0.0]);

    fs::write(&source, b"vertex 0 0 0\nvertex 3 0 0\nvertex 0 4 0\n")?;
    session.clear();
    let updated = session.prepare(&source)?;
    assert_eq!(updated.summary().dimensions, [3.0, 4.0, 0.0]);

    fs::write(&source, b"invalid stl")?;
    assert!(matches!(
        session.preview(&source),
        Err(ImportError::Parse(_))
    ));
    fs::write(&source, original)?;
    let reread = session.prepare(&source)?;
    assert_eq!(reread.summary().dimensions, [1.0, 1.0, 0.0]);
    Ok(())
}

#[test]
fn load_asset_scales_units_and_reports_coordinate_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let source = fixture.root.join("part.stl");
    fs::write(&source, b"vertex 0 0 0\nvertex 2 0 0\nvertex 0 3 0\n")?;
    let centimeters = ImportOptions::new("centimeters", false)?;
    let mut mesh = StlImportSession::default().prepare(&source)?;
    mesh.scale_mesh_mm(centimeters)?;
    assert_eq!(mesh.summary().dimensions, [20.0, 30.0, 0.0]);
    assert!(matches!(
        ImportOptions::new("yards", false),
        Err(ImportError::UnsupportedUnits(units)) if units == "yards"
    ));

    fs::write(
        &source,
        format!(
            "vertex 0 0 0\nvertex {} 0 0\nvertex 0 1 0\n",
            f64::MAX / 2.0
        ),
    )?;
    let mut scaled_mesh = StlImportSession::default().prepare(&source)?;
    let inches = ImportOptions::new("inches", false)?;
    assert!(matches!(
        scaled_mesh.scale_mesh_mm(inches),
        Err(ImportError::CoordinateOverflow)
    ));

    // 有限坐标本身仍可能让包围盒的 max - min 溢出。
    let mut wide_mesh = SurfaceMesh {
        corner_normals: Vec::new(),
        triangles: vec![[[-f64::MAX, 0.0, 0.0], [f64::MAX, 0.0, 0.0], [0.0, 1.0, 0.0]]],
    };
    assert!(matches!(
        scale_mesh_mm(&mut wide_mesh, LengthUnit::Millimeters),
        Err(ImportError::CoordinateOverflow)
    ));
    Ok(())
}
