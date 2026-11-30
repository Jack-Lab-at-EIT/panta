use super::*;
use crate::project::temp_directory::Fixture;
use panta_mesh::{SurfaceTriangle, Tetrahedron};
use std::cell::Cell;

type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn unit_mesh() -> TetMesh {
    TetMesh {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        tets: vec![Tetrahedron {
            nodes: [0, 1, 2, 3],
            region: 0,
        }],
        boundary: vec![
            SurfaceTriangle {
                nodes: [1, 3, 2],
                group: 0,
            },
            SurfaceTriangle {
                nodes: [0, 2, 3],
                group: 1,
            },
            SurfaceTriangle {
                nodes: [0, 1, 3],
                group: 2,
            },
            SurfaceTriangle {
                nodes: [0, 2, 1],
                group: 3,
            },
        ],
        region_count: 1,
        boundary_group_count: 4,
    }
}

fn commit(
    service: &mut ProjectService,
    request: PreparedStepMesh,
    cancelled: impl Fn() -> bool,
) -> Result<GeneratedStepMesh, ProjectError> {
    service.commit_step_mesh(request, unit_mesh(), 4, vec![2, 1, 3, 0], cancelled)
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn generated_mesh_reopens_from_frozen_step_and_exports_older_revisions() -> TestResult {
    let temp = Fixture::new()?;
    let source = temp.root.join("part.step");
    fs::write(&source, b"original STEP bytes for transaction fixture")?;
    let mut service = ProjectService::new();
    let path = service.create(&temp.root, "Cavity")?.path;
    let first = service.prepare_step_mesh(&source, 0.8)?;
    let expected = panta_import::source_digest(first.source());
    fs::write(&source, b"changed after the request was created")?;
    let first = commit(&mut service, first, || false)?;
    let mut competing_service = ProjectService::new();
    competing_service.open(&path)?;
    let stale_on_disk = competing_service.prepare_step_mesh(&source, 0.5)?;
    let second = service.prepare_step_mesh(&source, 0.4)?;
    let second = commit(&mut service, second, || false)?;
    let failure = commit(&mut competing_service, stale_on_disk, || false)
        .err()
        .ok_or("stale disk revision accepted")?;
    assert_eq!(failure.detail(), "project changed on disk");
    assert_ne!(first.id, second.id);
    assert_eq!(first.source_digest, expected);
    assert_ne!(first.source_digest, second.source_digest);
    fs::remove_file(&source)?;
    service.open(&path)?;
    assert_eq!(service.generated_step_meshes()?, [first.clone(), second]);
    let (record, mesh) = service.read_generated_step_mesh(&first.id)?;
    assert_eq!(record, first);
    assert_eq!(mesh.boundary[0].nodes, [1, 2, 3]);
    assert_eq!(record.generation.boundary_group_face_ids, [2, 1, 3, 0]);
    let (_, volume, count) = service.generated_step_mesh_quality(&first.id)?;
    assert_eq!(volume, 1.0 / 6.0);
    assert_eq!(count, 1);

    let output = temp.root.join("inspect.vtu");
    let before = fs::read(&path)?;
    service.export_generated_step_mesh_vtu(&first.id, &output, || false)?;
    let exported = fs::read(&output)?;
    let cancellation_checks = Cell::new(0);
    assert!(
        service
            .export_generated_step_mesh_vtu(&first.id, &output, || {
                cancellation_checks.set(cancellation_checks.get() + 1);
                cancellation_checks.get() > 1
            })
            .is_err()
    );
    let parent_as_file = temp.root.join("blocked");
    fs::write(&parent_as_file, b"existing unrelated file")?;
    assert!(
        service
            .export_generated_step_mesh_vtu(&first.id, &parent_as_file.join("mesh.vtu"), || false)
            .is_err()
    );
    let asset_path = temp
        .root
        .join("Cavity/assets/meshes")
        .join(format!("{}.pmesh", first.id));
    fs::write(asset_path, b"corrupt sidecar")?;
    assert!(
        service
            .export_generated_step_mesh_vtu(&first.id, &output, || false)
            .is_err()
    );
    assert!(
        service
            .export_generated_step_mesh_vtu("unknown", &output, || false)
            .is_err()
    );
    assert_eq!(fs::read(&output)?, exported);
    assert_eq!(fs::read(&path)?, before);
    Ok(())
}

#[test]
#[cfg_attr(
    miri,
    ignore = "commits a compressed mesh sidecar through zstd native FFI"
)]
fn cancelled_stale_or_invalid_candidates_and_commit_failure_keep_the_existing_asset() -> TestResult
{
    let temp = Fixture::new()?;
    let source = temp.root.join("part.step");
    fs::write(&source, b"transaction fixture")?;
    let mut service = ProjectService::new();
    let path = service.create(&temp.root, "Cavity")?.path;
    let first = service.prepare_step_mesh(&source, 1.0)?;
    let first = commit(&mut service, first, || false)?;
    let before = fs::read(&path)?;
    let stale = service.prepare_step_mesh(&source, 1.0)?;
    service.open(&path)?;
    assert!(commit(&mut service, stale, || false).is_err());
    let mut other = ProjectService::new();
    other.open(&path)?;
    let wrong_service = other.prepare_step_mesh(&source, 1.0)?;
    assert!(commit(&mut service, wrong_service, || false).is_err());

    let cancelled = service.prepare_step_mesh(&source, 1.0)?;
    let checks = Cell::new(0);
    assert!(
        commit(&mut service, cancelled, || {
            checks.set(checks.get() + 1);
            checks.get() > 1
        })
        .is_err()
    );
    assert_eq!(checks.get(), 2);

    assert!(service.prepare_step_mesh(&source, f64::NAN).is_err());
    let invalid = service.prepare_step_mesh(&source, 1.0)?;
    let mut mesh = unit_mesh();
    mesh.boundary.pop();
    assert!(
        service
            .commit_step_mesh(invalid, mesh, 4, vec![2, 1, 3, 0], || false)
            .is_err()
    );

    let staging = path.with_extension("panta.write");
    fs::remove_dir(&staging)?;
    fs::write(&staging, b"block manifest staging")?;
    let failed = service.prepare_step_mesh(&source, 1.0)?;
    assert!(commit(&mut service, failed, || false).is_err());
    assert_eq!(fs::read(&path)?, before);
    assert_eq!(
        service.generated_step_meshes()?,
        std::slice::from_ref(&first)
    );
    assert!(service.read_generated_step_mesh(&first.id).is_ok());
    let root = path.parent().ok_or("missing project root")?;
    assert_eq!(fs::read_dir(root.join("assets/meshes"))?.count(), 1);
    Ok(())
}
