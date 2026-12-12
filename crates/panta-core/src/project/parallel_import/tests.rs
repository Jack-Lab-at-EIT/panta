use super::*;
use crate::project::{GridDataset, ProjectService, VtuCell, VtuTopology, temp_directory};
use std::fs;

fn index(pieces: &str) -> String {
    format!("<VTKFile type='PPolyData'><PPolyData>{pieces}</PPolyData></VTKFile>")
}

fn decode(format: ImportFormat, bytes: &[u8]) -> Result<DecodedXmlGrid, ProjectError> {
    assert_eq!(format, ImportFormat::Vtp);
    let last = if bytes == b"bad connection" { 3 } else { 2 };
    Ok(DecodedXmlGrid {
        dataset: GridDataset {
            topology: VtuTopology {
                points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                cells: vec![VtuCell::Triangle([0, 1, last])],
                labels: Vec::new(),
            },
            fields: Vec::new(),
            skipped_arrays: Vec::new(),
            time: None,
            millimetres_per_unit: None,
        },
        point_id_array: None,
        cell_id_array: None,
        skipped_arrays: Vec::new(),
    })
}

#[test]
fn rejects_missing_duplicate_and_invalid_pieces() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Partitioned")?;
    let source = fixture.root.join("partitioned.pvtp");
    fs::write(fixture.root.join("first.vtp"), b"triangle")?;
    fs::write(fixture.root.join("bad.vtp"), b"bad connection")?;
    for (reference, detail) in [
        ("missing.vtp", "missing.vtp"),
        ("./first.vtp", "referenced more than once"),
        ("bad.vtp", "connectivity"),
        ("../outside.vtp", "portable relative"),
        ("second.vtu", "portable relative"),
    ] {
        fs::write(
            &source,
            index(&format!(
                "<Piece Source='first.vtp'/><Piece Source='{reference}'/>"
            )),
        )?;
        let result = NativeImportSource::read(service.native_import_scope()?, &source)?
            .prepare_parallel(|format, bytes, _| decode(format, bytes));
        let Err(error) = result else {
            panic!("accepted {reference}");
        };
        let actual = error.detail().to_ascii_lowercase();
        assert!(
            actual.contains("piece 2") && actual.contains(detail),
            "{actual}"
        );
    }
    Ok(())
}

#[test]
fn passes_remaining_payload_budget_to_piece_decoder() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Partitioned")?;
    let source = fixture.root.join("index.pvtp");
    fs::write(fixture.root.join("first.vtp"), b"triangle")?;
    fs::write(&source, index("<Piece Source='first.vtp'/>"))?;

    let result = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_parallel(|format, bytes, budget| {
            assert_eq!(budget, MAX_DECODED_PIECE_BYTES);
            decode(format, bytes)
        });
    assert!(result.is_ok());
    Ok(())
}

#[test]
#[cfg(unix)]
fn rejects_a_symlink_outside_the_index_directory() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Partitioned")?;
    let directory = fixture.root.join("collection");
    fs::create_dir(&directory)?;
    let source = directory.join("index.pvtp");
    let outside = fixture.root.join("outside.vtp");
    fs::write(&outside, b"triangle")?;
    std::os::unix::fs::symlink(outside, directory.join("link.vtp"))?;
    fs::write(&source, index("<Piece Source='link.vtp'/>"))?;
    let result = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_parallel(|_, _, _| panic!("must not decode an outside file"));
    assert!(
        matches!(result, Err(ProjectError::ImportInvalidFile(detail))
        if detail.contains("link.vtp") && detail.contains("outside"))
    );
    Ok(())
}

#[test]
fn verifies_every_piece_before_committing() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Partitioned")?;
    let source = fixture.root.join("index.pvtp");
    let last = fixture.root.join("last.vtp");
    fs::write(fixture.root.join("first.vtp"), b"triangle")?;
    fs::write(&last, b"triangle")?;
    fs::write(
        &source,
        index("<Piece Source='first.vtp'/><Piece Source='last.vtp'/>"),
    )?;
    let preview = NativeImportSource::read(service.native_import_scope()?, &source)?
        .prepare_parallel(|format, bytes, _| decode(format, bytes))?;
    fs::write(&last, b"modified")?;
    let result = preview.prepare_commit(1, false, Some(1.0), || false);
    assert!(
        matches!(result, Err(ProjectError::ImportSourceChanged(detail))
        if detail.contains("piece 2 (last.vtp)"))
    );
    Ok(())
}
