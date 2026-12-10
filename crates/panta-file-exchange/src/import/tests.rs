use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) struct Fixture {
    pub(crate) root: PathBuf,
}

impl Fixture {
    pub(crate) fn new() -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("panta-file-exchange-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn display_name_strips_only_the_declared_format_extension() {
    assert_eq!(default_display_name("part.stl", "stl"), "part");
    assert_eq!(default_display_name("Case.STL", "stl"), "Case");
    assert_eq!(default_display_name("零件.模型.stl", "stl"), "零件.模型");
    assert_eq!(default_display_name("part", "stl"), "part");
    assert_eq!(default_display_name("part.stl.bak", "stl"), "part.stl.bak");
    assert_eq!(default_display_name("part.step", "step"), "part");
    assert_eq!(default_display_name("part.stl", "step"), "part.stl");
}

#[test]
fn checked_read_supports_cancellation_checkpoints() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let source = fixture.root.join("part.stl");
    let payload = b"vertex 0 0 0\nvertex 2 0 0\nvertex 0 3 0\n";
    fs::write(&source, payload)?;
    let snapshot = read_source_checked(&source, || false)?;
    assert_eq!(snapshot.bytes.len(), payload.len());

    assert!(matches!(
        read_source_checked(&source, || true),
        Err(CheckedReadError::Cancelled(_))
    ));
    let large_source = fixture.root.join("large.stl");
    fs::write(&large_source, vec![b' '; READ_CHUNK_BYTES + 1])?;
    let checkpoints = AtomicUsize::new(0);
    assert!(matches!(
        read_source_checked(&large_source, || {
            checkpoints.fetch_add(1, Ordering::Relaxed) == 1
        }),
        Err(CheckedReadError::Cancelled(path)) if path == large_source.display().to_string()
    ));
    // 第二次检查发生在首个 256 KiB 数据块读取后。
    assert_eq!(checkpoints.load(Ordering::Relaxed), 2);
    // 不存在的文件以 Failed(Missing) 表达，不冒充取消。
    assert!(matches!(
        read_source_checked(&fixture.root.join("absent.stl"), || false),
        Err(CheckedReadError::Failed(ImportError::Missing(_)))
    ));
    // 未登记扩展名在读取前即拒绝；
    // .step 能通过格式识别，拒绝发生在解析层，不属读取边界。
    let unknown = fixture.root.join("part.obj");
    fs::write(&unknown, b"anything")?;
    assert!(matches!(
        read_source_checked(&unknown, || false),
        Err(CheckedReadError::Failed(ImportError::UnsupportedFormat(_)))
    ));

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;

        let non_utf8_name = std::ffi::OsString::from_vec(b"part-\xff.stl".to_vec());
        let non_utf8 = fixture.root.join(non_utf8_name);
        match fs::write(&non_utf8, payload) {
            Ok(()) => {
                let source = read_source_checked(&non_utf8, || false)?;
                assert_eq!(source.source_name, "part-\u{fffd}.stl");
                fs::remove_file(non_utf8)?;
            }
            // Some filesystems reject non-UTF-8 names before they can be read.
            Err(error)
                if error.kind() == std::io::ErrorKind::PermissionDenied
                    || error.kind() == std::io::ErrorKind::InvalidInput
                    || (cfg!(target_os = "macos") && error.raw_os_error() == Some(92)) =>
            {
                assert_eq!(source_name(&non_utf8)?, "part-\u{fffd}.stl");
            }
            Err(error) => return Err(error.into()),
        }
    }

    assert!(matches!(
        read_error(&source, std::io::Error::other("fixture error")),
        CheckedReadError::Failed(ImportError::Read(message))
            if message.contains("part.stl") && message.contains("fixture error")
    ));
    let mut unreserved = Vec::new();
    assert!(matches!(
        reserve_source_bytes(&source, &mut unreserved, usize::MAX),
        Err(CheckedReadError::Failed(ImportError::Read(message)))
            if message.contains("part.stl") && message.contains("allocation failed")
    ));

    let cancelled = CheckedReadError::Cancelled(source.display().to_string());
    assert!(cancelled.to_string().contains("Cancelled"));
    let failed = CheckedReadError::Failed(ImportError::Missing(source.display().to_string()));
    assert!(failed.to_string().contains("Missing"));
    Ok(())
}

#[test]
fn verifies_source_content_length_and_cancellation_across_chunks()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let path = fixture.root.join("part.vtu");
    let mut content = vec![b'a'; READ_CHUNK_BYTES + 1];
    fs::write(&path, &content)?;
    let source = read_native_source_checked(&path, || false)?;
    assert_eq!(
        verify_source_unchanged(&path, &source.bytes, || false)?,
        source.modified_unix_ms
    );

    let checkpoints = AtomicUsize::new(0);
    assert!(matches!(
        verify_source_unchanged(&path, &source.bytes, || {
            checkpoints.fetch_add(1, Ordering::Relaxed) == 1
        }),
        Err(CheckedReadError::Cancelled(cancelled)) if cancelled == path.to_string_lossy()
    ));
    assert_eq!(checkpoints.load(Ordering::Relaxed), 2);

    content[READ_CHUNK_BYTES] = b'b';
    for changed in [
        &content[..],
        &source.bytes[..READ_CHUNK_BYTES],
        &[source.bytes.as_slice(), b"b"].concat(),
    ] {
        fs::write(&path, changed)?;
        assert!(matches!(
            verify_source_unchanged(&path, &source.bytes, || false),
            Err(CheckedReadError::Failed(ImportError::SourceChanged(source_path)))
                if source_path == path.to_string_lossy()
        ));
    }
    Ok(())
}

#[test]
fn recognizes_supported_import_formats() {
    assert_eq!(
        ImportFormat::detect(Path::new("a.STL")).ok(),
        Some(ImportFormat::Stl)
    );
    assert_eq!(
        ImportFormat::detect(Path::new("a.stp")).ok(),
        Some(ImportFormat::Step)
    );
    assert_eq!(
        ImportFormat::detect(Path::new("a.IGS")).ok(),
        Some(ImportFormat::Iges)
    );
    assert_eq!(
        ImportFormat::detect(Path::new("a.VtK")).ok(),
        Some(ImportFormat::Vtk)
    );
    assert_eq!(
        ImportFormat::detect(Path::new("a.VtP")).ok(),
        Some(ImportFormat::Vtp)
    );
    assert_eq!(
        ImportFormat::detect(Path::new("a.PVTU")).ok(),
        Some(ImportFormat::Pvtu)
    );
    assert_eq!(
        ImportFormat::detect(Path::new("a.PVTP")).ok(),
        Some(ImportFormat::Pvtp)
    );
    assert!(ImportFormat::detect(Path::new("a.txt")).is_err());
}

#[test]
fn dialog_projection_uses_the_detect_catalog() {
    let suffixes = import_file_suffixes();
    assert_eq!(
        suffixes,
        [
            "step", "stp", "iges", "igs", "stl", "vtu", "vtp", "vtk", "pvd", "pvtu", "pvtp"
        ]
    );
    let mut globs = Vec::new();
    for suffix in &suffixes {
        globs.push(format!("*.{suffix}"));
    }
    for suffix in &suffixes {
        globs.push(format!("*.{}", suffix.to_ascii_uppercase()));
    }
    assert_eq!(import_file_globs(), globs.join(" "));
    for suffix in &suffixes {
        assert!(
            ImportFormat::detect(Path::new(&format!("part.{suffix}"))).is_ok(),
            "{suffix}"
        );
        assert!(
            ImportFormat::detect(Path::new(&format!("part.{}", suffix.to_ascii_uppercase())))
                .is_ok(),
            "{suffix}"
        );
    }

    let sources = [
        (import_dialog_filter_source(), 1),
        (import_file_placeholder_source(), 1),
        (import_invalid_file_source(), 2),
    ];
    for dictionary in [
        include_str!("../../../../resources/i18n/panta-en.pa"),
        include_str!("../../../../resources/i18n/panta-cn.pa"),
    ] {
        for (source, count) in &sources {
            let matches = dictionary
                .lines()
                .filter(|line| line.trim() == format!("src: {source}"))
                .count();
            assert_eq!(matches, *count, "{source}");
        }
    }
}

#[test]
fn decoder_dispatch_requires_matching_supported_format() -> Result<(), Box<dyn std::error::Error>> {
    use panta_mesh::SurfaceMesh;
    use parser::geometry::GeometryImportInput;
    use parser::vtu::{VtuCell, VtuTopology};

    let fixture = Fixture::new()?;
    let source = |name: &str| -> Result<SourceSnapshot, Box<dyn std::error::Error>> {
        let path = fixture.root.join(name);
        fs::write(&path, b"native reader input")?;
        Ok(read_native_source_checked(&path, || false)?)
    };
    let step = source("model.StP")?;
    let vtu = source("model.VTU")?;
    let vtp = source("model.VTP")?;
    let iges = source("model.IGES")?;
    assert_eq!(iges.format(), ImportFormat::Iges);

    let points = [[0.0; 3], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]];
    let mut shape = GeometryImportInput {
        mesh: SurfaceMesh {
            corner_normals: Vec::new(),
            triangles: vec![points],
        },
        layers: Vec::new(),
        brep: Vec::new(),
        embedded_triangle_count: 1,
        can_mesh_solid: false,
        source_units: "millimeters".to_owned(),
    };
    let mut dataset = GridDataset {
        topology: VtuTopology {
            points: points.to_vec(),
            cells: vec![VtuCell::Triangle([0, 1, 2])],
            labels: Vec::new(),
        },
        fields: Vec::new(),
        skipped_arrays: Vec::new(),
        time: None,
        millimetres_per_unit: Some(1.0),
    };
    for (source, input) in [
        (&step, ImportInput::Geometry(&shape)),
        (&vtu, ImportInput::XmlGrid(&dataset)),
        (&vtp, ImportInput::XmlGrid(&dataset)),
    ] {
        assert!(
            matches!(parse(source, input), Ok(ParsedImport::Native(summary))
            if summary.triangle_count == 1 && summary.dimensions == [2.0, 3.0, 0.0])
        );
    }
    assert!(
        matches!(parse(&step, ImportInput::XmlGrid(&dataset)), Err(ImportError::UnsupportedFormat(path))
        if path == step.path.to_string_lossy())
    );
    assert!(
        matches!(parse(&vtu, ImportInput::Stl), Err(ImportError::UnsupportedFormat(path))
        if path == vtu.path.to_string_lossy())
    );

    assert!(matches!(
        parse(&iges, ImportInput::Geometry(&shape)),
        Err(ImportError::Decode(detail)) if detail == "IGES contains no exact B-rep"
    ));
    shape.brep = vec![1];
    shape.embedded_triangle_count = 0;
    assert!(matches!(
        parse(&iges, ImportInput::Geometry(&shape)),
        Ok(ParsedImport::Native(summary)) if summary.dimensions == [2.0, 3.0, 0.0]
    ));
    shape.mesh.triangles[0][0][0] = f64::NAN;
    dataset.topology.points.push([0.0, 0.0, 4.0]);
    dataset.topology.cells[0] = VtuCell::Tetrahedron([0, 1, 2, 3]);
    assert!(matches!(
        parse(&vtu, ImportInput::XmlGrid(&dataset)),
        Ok(ParsedImport::Native(_))
    ));
    assert!(
        matches!(parse(&vtp, ImportInput::XmlGrid(&dataset)), Err(ImportError::Decode(detail))
        if detail.contains("triangle polygons"))
    );
    dataset.topology.cells[0] = VtuCell::Triangle([0, 1, 10]);
    assert!(matches!(
        parse(&step, ImportInput::Geometry(&shape)),
        Err(ImportError::Decode(_))
    ));
    assert!(matches!(
        parse(&vtu, ImportInput::XmlGrid(&dataset)),
        Err(ImportError::Decode(_))
    ));
    Ok(())
}

#[test]
fn rejects_oversized_vtu_before_reading_on_both_import_and_export_paths()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new()?;
    let path = fixture.root.join("large.VTU");
    fs::File::create(&path)?.set_len(MAX_SOURCE_BYTES + 1)?;
    assert!(matches!(
        read_source_checked(&path, || false),
        Err(CheckedReadError::Failed(ImportError::Decode(detail))) if detail.contains("import limit")
    ));
    assert!(matches!(
        read_native_source_checked(&path, || false),
        Err(CheckedReadError::Failed(ImportError::Decode(detail))) if detail.contains("import limit")
    ));
    assert!(matches!(
        read_native_source_checked(&path, || true),
        Err(CheckedReadError::Cancelled(cancelled)) if cancelled == path.to_string_lossy()
    ));

    struct UnreadablePayload;
    impl Read for UnreadablePayload {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("oversized VTU payload was read");
        }
    }
    assert!(matches!(
        read_snapshot_bytes(
            &path,
            &mut UnreadablePayload,
            MAX_SOURCE_BYTES + 1,
            Some(MAX_SOURCE_BYTES),
            || false,
        ),
        Err(CheckedReadError::Failed(ImportError::Decode(detail))) if detail.contains("import limit")
    ));
    Ok(())
}
