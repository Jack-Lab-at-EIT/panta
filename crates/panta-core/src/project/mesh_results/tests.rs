use super::*;
use crate::project::temp_directory;
use std::fs::OpenOptions;

fn mesh() -> MeshAssetRef {
    MeshAssetRef {
        id: "mesh-1".to_owned(),
        revision: 2,
        format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
        kind: "surface".to_owned(),
        relative_path: "assets/meshes/mesh-1.pmesh".to_owned(),
        digest: format!("sha256:{:064x}", 1),
        units: "millimeters".to_owned(),
        source_revision: None,
        step_generation: None,
        volume_import: None,
        geometry: None,
        indexed_import: None,
    }
}

fn fields() -> [ScalarField; 2] {
    [
        ScalarField {
            association: FieldAssociation::Point,
            name: "temperature".to_owned(),
            units: "K".to_owned(),
            values: vec![Some(-0.0), None, Some(330.0)],
        },
        ScalarField {
            association: FieldAssociation::Cell,
            name: "pressure".to_owned(),
            units: "Pa".to_owned(),
            values: vec![Some(10.0)],
        },
    ]
}

#[test]
fn reads_requested_field_when_another_field_is_corrupted() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let mesh = mesh();
    let fields = fields();
    let catalog: Vec<_> = fields.iter().map(MeshResultField::from).collect();
    let skipped = ["velocity".to_owned()];
    let (reference, publication) = publish(&fixture.root, &mesh, &fields, &skipped, Some(0.5))?;
    assert_eq!(
        publication.receipt_digest,
        Some(crate::project::repository::bytes_digest(&fs::read(
            &publication.path
        )?))
    );
    let (_, reused) = publish(&fixture.root, &mesh, &fields, &skipped, Some(0.5))?;
    assert!(reused.receipt_digest.is_none());
    let mut reader = reference.open(&fixture.root, &mesh, &catalog)?;
    assert_eq!(reader.time, Some(0.5));
    assert_eq!(reader.skipped_arrays, skipped);
    assert_eq!(reader.read_field(1, 1)?, fields[1]);
    let offset = reader.fields[1].offset;
    drop(reader);
    let mut file = OpenOptions::new().write(true).open(&publication.path)?;
    file.seek(SeekFrom::Start(offset))?;
    file.write_all(&20.0f64.to_le_bytes())?;
    drop(file);

    let mut reader = reference.open(&fixture.root, &mesh, &catalog)?;
    let selected = reader.read_field(0, 3)?;
    assert_eq!(selected, fields[0]);
    assert_eq!(
        selected.values[0].map(f64::to_bits),
        Some((-0.0f64).to_bits())
    );
    assert!(matches!(
        reader.read_field(1, 1),
        Err(ProjectError::ManifestInvalid(message)) if message.contains("pressure digest")
    ));
    let visible = reader.read_display_field(0, 3)?;
    assert_eq!(visible[0].to_bits(), (-0.0_f64).to_bits());
    assert!(visible[1].is_nan());
    assert_eq!(visible[2], 330.0);
    assert!(matches!(
        reader.read_display_field(1, 1),
        Err(ProjectError::ManifestInvalid(message)) if message.contains("pressure digest")
    ));
    assert!(matches!(
        publish(&fixture.root, &mesh, &fields, &skipped, Some(0.5)),
        Err(ProjectError::ImportAssetWriteFailed(_))
    ));
    Ok(())
}

#[test]
fn rejects_wrong_binding_wrong_count_and_unknown_version() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let mesh = mesh();
    let fields = fields();
    let catalog: Vec<_> = fields.iter().map(MeshResultField::from).collect();
    let (reference, publication) = publish(&fixture.root, &mesh, &fields, &[], None)?;

    let mut changed = mesh.clone();
    changed.revision += 1;
    assert!(matches!(
        reference.open(&fixture.root, &changed, &catalog),
        Err(ProjectError::ManifestInvalid(message)) if message.contains("different mesh")
    ));
    let mut reader = reference.open(&fixture.root, &mesh, &catalog)?;
    assert!(matches!(
        reader.read_field(0, 2),
        Err(ProjectError::ManifestInvalid(message)) if message.contains("wrong tuple count")
    ));
    drop(reader);

    for incompatible in [VERSION - 1, VERSION + 1] {
        let mut file = OpenOptions::new().write(true).open(&publication.path)?;
        file.seek(SeekFrom::Start(8))?;
        file.write_all(&incompatible.to_le_bytes())?;
        drop(file);
        assert!(matches!(
            reference.open(&fixture.root, &mesh, &catalog),
            Err(ProjectError::ManifestInvalid(message)) if message.contains("version")
        ));
    }
    Ok(())
}

#[test]
fn rejects_directory_tampering_and_truncated_field_extent() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let mesh = mesh();
    let fields = fields();
    let catalog: Vec<_> = fields.iter().map(MeshResultField::from).collect();
    let (reference, publication) = publish(&fixture.root, &mesh, &fields, &[], None)?;
    let mut file = OpenOptions::new().write(true).open(&publication.path)?;
    file.set_len(file.metadata()?.len() - 1)?;
    assert!(matches!(
        reference.open(&fixture.root, &mesh, &catalog),
        Err(ProjectError::ManifestInvalid(message)) if message.contains("field exceeds the file length")
    ));
    file.seek(SeekFrom::Start(HEADER_SIZE as u64))?;
    file.write_all(b"[")?;
    drop(file);
    assert!(matches!(
        reference.open(&fixture.root, &mesh, &catalog),
        Err(ProjectError::ManifestInvalid(message)) if message.contains("directory digest")
    ));
    Ok(())
}
