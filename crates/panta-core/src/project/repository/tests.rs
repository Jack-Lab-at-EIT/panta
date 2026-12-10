use super::super::{ProjectError, ProjectService, temp_directory};
use super::{TEMPORARY_ATTEMPTS, Temporary};
use std::fs;
use std::sync::atomic::AtomicU64;

#[test]
fn temporary_candidates_are_distinct_and_cleanup_preserves_unowned_files()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let directory = fixture.root.join("staging");
    fs::create_dir(&directory)?;
    let unowned = directory.join("foreign.tmp");
    fs::write(&unowned, "preserve")?;
    let counter = AtomicU64::new(0);
    let first = Temporary::create(directory.clone(), &counter)?;
    let second = Temporary::create(directory, &counter)?;
    assert_ne!(first.path, second.path);
    let first_path = first.path.clone();
    let second_path = second.path.clone();
    drop(first);
    assert!(!first_path.exists());
    assert!(second_path.exists());
    assert_eq!(fs::read_to_string(&unowned)?, "preserve");
    drop(second);
    assert!(!second_path.exists());
    assert_eq!(fs::read_to_string(unowned)?, "preserve");
    Ok(())
}

#[test]
fn temporary_creation_retries_collisions_without_overwriting()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let counter = AtomicU64::new(0);
    let occupied = fixture.root.join(format!("{}-0.tmp", std::process::id()));
    fs::write(&occupied, "preserve")?;
    let temporary = Temporary::create(fixture.root.clone(), &counter)?;
    assert_eq!(
        temporary.path,
        fixture.root.join(format!("{}-1.tmp", std::process::id()))
    );
    drop(temporary);
    assert_eq!(fs::read_to_string(occupied)?, "preserve");
    Ok(())
}

#[test]
fn temporary_creation_reports_a_non_directory_parent_without_overwriting()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let blocked_directory = fixture.root.join("staging");
    fs::write(&blocked_directory, "preserve")?;
    let error = Temporary::create(blocked_directory.clone(), &AtomicU64::new(0))
        .err()
        .ok_or("file unexpectedly accepted as a staging directory")?;

    assert!(matches!(error, ProjectError::Io(_)));
    assert_eq!(fs::read_to_string(blocked_directory)?, "preserve");
    Ok(())
}

#[test]
fn commit_rejects_state_that_no_longer_matches_its_lease() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let snapshot = service.create(&fixture.root, "Demo")?;
    let manifest_before = fs::read(&snapshot.path)?;
    let mut state = service
        .current
        .take()
        .ok_or("created project state missing")?;
    let lease = super::WriteLease::acquire(&state)?;
    state.persisted_revision = Some(state.revision + 1);

    assert!(matches!(
        lease.commit(&mut state),
        Err(ProjectError::CommandInvalid(message))
            if message == "project write lease changed"
    ));
    assert_eq!(fs::read(&snapshot.path)?, manifest_before);
    Ok(())
}

#[test]
fn commit_does_not_recreate_a_manifest_removed_during_lease()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let snapshot = service.create(&fixture.root, "Removed manifest")?;
    let mut state = service
        .current
        .take()
        .ok_or("created project state missing")?;
    let lease = super::WriteLease::acquire(&state)?;
    fs::remove_file(&snapshot.path)?;
    state.name = "Must not be written".into();
    state.revision += 1;

    assert!(matches!(lease.commit(&mut state), Err(ProjectError::Io(_))));
    assert!(!snapshot.path.exists());

    Ok(())
}

#[test]
fn commit_rejects_a_manifest_revision_changed_during_lease()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let snapshot = service.create(&fixture.root, "Changed revision")?;
    let mut state = service
        .current
        .take()
        .ok_or("created project state missing")?;
    let lease = super::WriteLease::acquire(&state)?;
    let mut manifest: serde_json::Value = serde_json::from_slice(&fs::read(&snapshot.path)?)?;
    manifest["revision"] = serde_json::Value::from(state.revision + 1);
    let external_update = serde_json::to_vec_pretty(&manifest)?;
    fs::write(&snapshot.path, &external_update)?;
    state.name = "Must not overwrite disk".into();
    state.revision += 1;

    let error = lease
        .commit(&mut state)
        .err()
        .ok_or("stale write lease unexpectedly committed")?;

    assert!(matches!(error, ProjectError::CommandInvalid(_)));
    assert_eq!(error.code(), "project.command_invalid");
    assert_eq!(error.detail(), "project changed on disk");
    assert_eq!(fs::read(snapshot.path)?, external_update);
    Ok(())
}

#[test]
fn temporary_creation_bounds_collisions_and_identifier_exhaustion()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    for id in 0..TEMPORARY_ATTEMPTS {
        fs::write(
            fixture
                .root
                .join(format!("{}-{id}.tmp", std::process::id())),
            "preserve",
        )?;
    }
    let counter = AtomicU64::new(0);
    let error = Temporary::create(fixture.root.clone(), &counter)
        .err()
        .ok_or("colliding candidates unexpectedly succeeded")?;
    assert_eq!(error.detail(), "temporary file collision limit reached");
    assert_eq!(
        fs::read_dir(&fixture.root)?
            .collect::<Result<Vec<_>, _>>()?
            .len(),
        TEMPORARY_ATTEMPTS
    );
    let exhausted = AtomicU64::new(u64::MAX);
    let error = Temporary::create(fixture.root.clone(), &exhausted)
        .err()
        .ok_or("exhausted identifiers unexpectedly succeeded")?;
    assert_eq!(error.detail(), "temporary file identifiers exhausted");
    for id in 0..TEMPORARY_ATTEMPTS {
        assert_eq!(
            fs::read_to_string(
                fixture
                    .root
                    .join(format!("{}-{id}.tmp", std::process::id()))
            )?,
            "preserve"
        );
    }
    Ok(())
}

#[test]
fn lease_release_is_not_prolonged_by_a_duplicated_file_handle()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = super::super::ProjectService::new();
    let project = service.create(&fixture.root, "Duplicated")?;
    let mut state = service.current.as_ref().ok_or("missing project")?.clone();
    let lease = super::WriteLease::acquire(&state)?;
    // dup 与 fork 继承共享 open file description，控制其存活期即可复现竞态。
    let duplicated = lease.lock.try_clone()?;
    let probe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(project.path.with_extension("panta.lock"))?;
    assert!(matches!(
        fs4::FileExt::try_lock(&probe),
        Err(fs4::TryLockError::WouldBlock)
    ));
    state.name = "Committed".into();
    state.revision += 1;
    lease.commit(&mut state)?;
    assert!(matches!(
        fs4::FileExt::try_lock(&probe),
        Err(fs4::TryLockError::WouldBlock)
    ));
    drop(lease);
    fs4::FileExt::try_lock(&probe)?;
    drop(duplicated);
    let competing = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(project.path.with_extension("panta.lock"))?;
    assert!(matches!(
        fs4::FileExt::try_lock(&competing),
        Err(fs4::TryLockError::WouldBlock)
    ));
    fs4::FileExt::unlock(&probe)?;
    let mut reopened = super::super::ProjectService::new();
    reopened.open(&project.path)?;
    assert_eq!(reopened.current()?.name, "Committed");
    assert_eq!(reopened.current()?.revision, 1);
    Ok(())
}

#[test]
fn lease_acquisition_rejects_a_target_created_after_project_creation()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.create(&fixture.root, "Raced create")?;
    let mut state = service.current.as_ref().ok_or("missing project")?.clone();
    state.persisted_revision = None;

    let error = super::WriteLease::acquire(&state)
        .err()
        .ok_or("existing project target unexpectedly acquired a create lease")?;

    assert!(matches!(error, ProjectError::AlreadyExists(_)));
    Ok(())
}

#[test]
fn lease_acquisition_rejects_a_corrupted_project_manifest() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Corrupted manifest")?;
    let state = service.current.as_ref().ok_or("missing project")?.clone();
    fs::write(&project.path, b"not a project manifest")?;

    let error = super::WriteLease::acquire(&state)
        .err()
        .ok_or("corrupted project manifest unexpectedly acquired a lease")?;

    assert!(matches!(error, ProjectError::ManifestInvalid(_)));
    Ok(())
}

#[test]
fn conflicting_lease_validates_the_observed_schema_and_manifest()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Conflicting manifest")?;
    let state = service.current.as_ref().ok_or("missing project")?;
    let mut manifest = super::decode_manifest(&project.path, &fs::read(&project.path)?)?;
    let supported_schema = manifest.schema;
    manifest.revision += 1;
    manifest.schema = 3;
    fs::write(&project.path, serde_json::to_vec(&manifest)?)?;

    assert!(matches!(
        super::WriteLease::try_acquire_or_read_latest(state),
        Err(super::WriteLeaseError::Project(
            ProjectError::UnsupportedSchema(3)
        ))
    ));

    manifest.schema = supported_schema;
    manifest.name.clear();
    fs::write(&project.path, serde_json::to_vec(&manifest)?)?;

    assert!(matches!(
        super::WriteLease::try_acquire_or_read_latest(state),
        Err(super::WriteLeaseError::Project(ProjectError::EmptyName))
    ));
    Ok(())
}

#[test]
fn lease_acquisition_reports_an_unopenable_lock_path() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Blocked lock")?;
    let state = service.current.as_ref().ok_or("missing project")?.clone();
    let lock_path = project.path.with_extension("panta.lock");

    fs::remove_file(&lock_path)?;
    fs::create_dir(&lock_path)?;
    let error = super::WriteLease::acquire(&state)
        .err()
        .ok_or("directory unexpectedly opened as a lock file")?;

    assert!(matches!(error, ProjectError::Io(_)));
    assert!(error.detail().contains(&lock_path.display().to_string()));
    assert!(project.path.is_file());
    Ok(())
}

#[test]
fn rejected_import_gate_never_publishes_a_recovery_receipt()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Cancelled before publication")?;
    let manifest_before = fs::read(&project.path)?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;

    let error = lease
        .commit_import_with_hooks(
            &mut state,
            "import-1",
            &[],
            || {
                assert!(
                    !super::has_import_recovery_receipt(&project.path)?,
                    "the recovery receipt was visible while cancellation was still accepted"
                );
                Err(crate::project::import::import_cancelled())
            },
            |_, _| panic!("cancelled import must not replace the manifest"),
            |_| panic!("cancelled import has no replacement outcome"),
        )
        .err()
        .ok_or("cancelled import unexpectedly committed")?;

    assert!(matches!(
        error,
        ProjectError::CommandInvalid(message) if message == "import cancelled"
    ));
    assert!(!super::has_import_recovery_receipt(&project.path)?);
    assert_eq!(fs::read(&project.path)?, manifest_before);
    assert_eq!(state.persisted_revision, Some(0));
    Ok(())
}

#[test]
fn import_replace_error_after_rename_is_success() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Post rename")?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;

    lease.commit_import_with_hooks(
        &mut state,
        "import-1",
        &[],
        || Ok(()),
        |from, to| {
            fs::rename(from, to)?;
            Err(std::io::Error::other("reported after rename"))
        },
        |path| fs::read(path),
    )?;

    assert_eq!(state.persisted_revision, Some(1));
    assert!(super::has_import_recovery_receipt(&project.path)?);
    Ok(())
}

#[test]
fn manifest_replace_error_after_rename_is_success() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Manifest replaced")?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;

    let receipt = lease.commit_protocol(
        &mut state,
        None,
        || Ok(()),
        |from, to| {
            fs::rename(from, to)?;
            Err(std::io::Error::other("reported after rename"))
        },
        |path| fs::read(path),
    )?;

    assert_eq!(state.persisted_revision, Some(1));
    assert!(receipt.is_none());
    assert!(!super::has_import_recovery_receipt(&project.path)?);
    Ok(())
}

#[test]
fn import_known_old_cleans_only_owned_candidate_file() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Pre effect")?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let candidate = fixture
        .root
        .join("Pre effect/assets/meshes/mesh-import-1-r1.pmesh");
    fs::create_dir_all(candidate.parent().ok_or("mesh directory missing")?)?;
    fs::write(&candidate, b"candidate")?;
    let lease = super::WriteLease::acquire(&state)?;

    let error = lease
        .commit_import_with_hooks(
            &mut state,
            "import-1",
            &[(candidate.clone(), super::bytes_digest(b"candidate"))],
            || Ok(()),
            |_from, _to| Err(std::io::Error::other("before effect")),
            |path| fs::read(path),
        )
        .err()
        .ok_or("replace unexpectedly succeeded")?;

    assert!(matches!(error, ProjectError::Io(_)));
    assert!(!candidate.exists());
    assert!(!super::has_import_recovery_receipt(&project.path)?);
    Ok(())
}

#[test]
fn unknown_import_outcome_preserves_receipt_and_assets_and_freezes_writes()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Unknown")?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let candidate = fixture
        .root
        .join("Unknown/assets/meshes/mesh-import-1-r1.pmesh");
    fs::create_dir_all(candidate.parent().ok_or("mesh directory missing")?)?;
    fs::write(&candidate, b"candidate")?;
    let lease = super::WriteLease::acquire(&state)?;

    let error = lease
        .commit_import_with_hooks(
            &mut state,
            "import-1",
            &[(candidate.clone(), super::bytes_digest(b"candidate"))],
            || Ok(()),
            |_from, _to| Err(std::io::Error::other("replace status unavailable")),
            |_path| Err(std::io::Error::other("observation unavailable")),
        )
        .err()
        .ok_or("unknown outcome unexpectedly succeeded")?;

    assert_eq!(error.code(), "project.import_recovery_required");
    assert!(super::has_import_recovery_receipt(&project.path)?);
    assert!(candidate.is_file());
    drop(lease);
    let error = super::WriteLease::acquire(&state)
        .err()
        .ok_or("receipt did not freeze project writes")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    Ok(())
}

#[test]
fn recovery_never_deletes_a_manifest_named_by_a_receipt() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Untrusted path")?;
    let before = fs::read(&project.path)?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;
    let _ = lease.commit_import_with_hooks(
        &mut state,
        "import-1",
        &[(project.path.clone(), super::bytes_digest(b"unsafe"))],
        || Ok(()),
        |_from, _to| Err(std::io::Error::other("unknown")),
        |_path| Err(std::io::Error::other("unreadable")),
    );
    drop(lease);

    let error = super::recover_import_for_open(&project.path)
        .err()
        .ok_or("unsafe receipt unexpectedly reconciled")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    assert_eq!(fs::read(&project.path)?, before);
    assert!(super::has_import_recovery_receipt(&project.path)?);
    Ok(())
}

#[test]
fn recovery_freeze_does_not_block_creating_a_distinct_project()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    service.import_recovery_required = true;

    let created = service.create(&fixture.root, "Separate project")?;

    assert!(created.path.is_file());
    assert!(!service.import_recovery_required);
    Ok(())
}

#[cfg(unix)]
#[test]
fn recovery_through_symlinked_project_root_cleans_old_candidate_and_opens()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;

    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Linked root")?;
    let alias = fixture.root.join("project-alias");
    symlink(project.path.parent().ok_or("project root missing")?, &alias)?;
    let aliased_manifest = alias.join("Linked root.panta");
    let candidate = project
        .path
        .parent()
        .ok_or("project root missing")?
        .join("assets/meshes/mesh-import-1-r1.pmesh");
    fs::create_dir_all(candidate.parent().ok_or("mesh directory missing")?)?;
    fs::write(&candidate, b"candidate")?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;
    let error = lease
        .commit_import_with_hooks(
            &mut state,
            "import-1",
            &[(candidate.clone(), super::bytes_digest(b"candidate"))],
            || Ok(()),
            |_from, _to| Err(std::io::Error::other("replace outcome unavailable")),
            |_path| Err(std::io::Error::other("manifest observation unavailable")),
        )
        .err()
        .ok_or("unknown replacement outcome unexpectedly succeeded")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    drop(lease);

    let reopened = service.open(&aliased_manifest)?;
    assert_eq!(reopened.path, aliased_manifest);
    assert!(!candidate.exists());
    assert!(!super::has_import_recovery_receipt(&aliased_manifest)?);
    Ok(())
}

#[cfg(unix)]
#[test]
fn recovery_checks_containment_and_file_type_through_asset_directory_links()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;

    for layout in [
        "internal directory",
        "external directory",
        "linked file",
        "changed digest",
    ] {
        let fixture = temp_directory::Fixture::new()?;
        let mut service = ProjectService::new();
        let project = service.create(&fixture.root, "Asset link recovery")?;
        let root = project.path.parent().ok_or("project root missing")?;
        let directory = root.join("assets/meshes");
        let internal = root.join("stored-meshes");
        let external = fixture.root.join("external-meshes");
        let filename = "mesh-import-1-r1.pmesh";
        if matches!(layout, "internal directory" | "changed digest") {
            fs::create_dir_all(&internal)?;
            fs::create_dir_all(directory.parent().ok_or("asset parent missing")?)?;
            symlink(&internal, &directory)?;
        } else {
            fs::create_dir_all(&directory)?;
        }

        let candidate = super::resolve_asset_path(root, &format!("assets/meshes/{filename}"))?;
        fs::write(&candidate, b"candidate")?;
        fs::write(directory.join("unowned.pmesh"), b"unowned")?;
        let mut state = service.current.as_ref().ok_or("missing state")?.clone();
        state.revision += 1;
        let lease = super::WriteLease::acquire(&state)?;
        let error = lease
            .commit_import_with_hooks(
                &mut state,
                "import-1",
                &[(candidate.clone(), super::bytes_digest(b"candidate"))],
                || Ok(()),
                |_from, _to| Err(std::io::Error::other("replace outcome unavailable")),
                |_path| Err(std::io::Error::other("manifest observation unavailable")),
            )
            .err()
            .ok_or("unknown replacement outcome unexpectedly succeeded")?;
        assert_eq!(error.code(), "project.import_recovery_required");
        drop(lease);

        // 路径异常的候选保留相同字节，区分路径保护与摘要校验。
        let target = match layout {
            "internal directory" => internal.join(filename),
            "changed digest" => {
                fs::write(&candidate, b"changed")?;
                internal.join(filename)
            }
            "external directory" => {
                fs::rename(&directory, &external)?;
                symlink(&external, &directory)?;
                external.join(filename)
            }
            _ => {
                let target = root.join(filename);
                fs::rename(&candidate, &target)?;
                symlink(&target, &candidate)?;
                target
            }
        };
        let reopened = service.open(&project.path);
        if layout == "internal directory" {
            assert_eq!(reopened?.path, project.path);
            assert!(!target.exists());
            assert!(fs::symlink_metadata(&directory)?.is_symlink());
            assert!(!super::has_import_recovery_receipt(&project.path)?);
        } else {
            let error = reopened.err().ok_or("unsafe candidate recovered")?;
            assert_eq!(error.code(), "project.import_recovery_required");
            let expected: &[u8] = if layout == "changed digest" {
                b"changed"
            } else {
                b"candidate"
            };
            assert_eq!(fs::read(target)?, expected);
            assert!(super::has_import_recovery_receipt(&project.path)?);
        }
        assert_eq!(fs::read(directory.join("unowned.pmesh"))?, b"unowned");
    }
    Ok(())
}

#[test]
fn old_asset_logical_path_alias_is_treated_as_owned() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let asset = super::super::model::MeshAssetRef {
        id: "mesh-import-1".to_owned(),
        revision: 1,
        format_version: panta_mesh::MESH_ASSET_FORMAT_VERSION,
        kind: "surface".to_owned(),
        relative_path: "assets/meshes/../meshes/mesh-import-1-r1.pmesh".to_owned(),
        digest: super::bytes_digest(b"payload"),
        units: "millimeters".to_owned(),
        source_revision: None,
        step_generation: None,
        volume_import: None,
        geometry: None,
        indexed_import: None,
    };
    let target = fixture.root.join("assets/meshes/mesh-import-1-r1.pmesh");
    let parent = target.parent().ok_or("missing asset directory")?;
    fs::create_dir_all(parent)?;
    fs::write(&target, b"payload")?;
    let canonical = fs::canonicalize(&target)?;
    assert!(
        super::referenced_asset_paths(&fixture.root, std::iter::once(&asset))?.contains(&canonical)
    );
    Ok(())
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    miri,
    ignore = "publishes a compressed mesh sidecar through zstd native FFI"
)]
fn recovery_keeps_a_candidate_still_referenced_through_an_old_asset_link()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Referenced asset")?;
    let source = fixture.root.join("source.stl");
    fs::write(&source, b"vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\n")?;
    service.import_stl(&source, "millimeters", false)?;
    let directory = project
        .path
        .parent()
        .ok_or("project root missing")?
        .join("assets/meshes");
    let old_asset = directory.join("mesh-import-1-r1.pmesh");
    let candidate = directory.join("mesh-import-2-r1.pmesh");
    // 两条逻辑路径引用同一份资产，让文件名和摘要检查均通过。
    fs::rename(&old_asset, &candidate)?;
    std::os::unix::fs::symlink(&candidate, &old_asset)?;
    let asset_bytes = fs::read(&candidate)?;
    let old_manifest = fs::read(&project.path)?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;
    let error = lease
        .commit_import_with_hooks(
            &mut state,
            "import-2",
            &[(candidate, super::bytes_digest(&asset_bytes))],
            || Ok(()),
            |_from, _to| Err(std::io::Error::other("replace outcome unavailable")),
            |_path| Err(std::io::Error::other("manifest observation unavailable")),
        )
        .err()
        .ok_or("unknown replacement outcome unexpectedly succeeded")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    drop(lease);

    let receipt_path = project.path.with_extension("panta.import-recovery.json");
    let receipt = fs::read(&receipt_path)?;
    let error = ProjectService::new()
        .open(&project.path)
        .err()
        .ok_or("recovery accepted a candidate referenced by the old manifest")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    assert_eq!(fs::read(&project.path)?, old_manifest);
    assert_eq!(fs::read(&old_asset)?, asset_bytes);
    assert_eq!(fs::read(&receipt_path)?, receipt);
    Ok(())
}

#[test]
fn recovery_accepts_a_candidate_directory_removed_before_retry()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_directory::Fixture::new()?;
    let mut service = ProjectService::new();
    let project = service.create(&fixture.root, "Missing candidate")?;
    let candidate = fixture
        .root
        .join("Missing candidate/assets/meshes/mesh-import-1-r1.pmesh");
    fs::create_dir_all(candidate.parent().ok_or("mesh directory missing")?)?;
    fs::write(&candidate, b"candidate")?;
    let mut state = service.current.as_ref().ok_or("missing state")?.clone();
    state.revision += 1;
    let lease = super::WriteLease::acquire(&state)?;
    let error = lease
        .commit_import_with_hooks(
            &mut state,
            "import-1",
            &[(candidate.clone(), super::bytes_digest(b"candidate"))],
            || Ok(()),
            |_from, _to| Err(std::io::Error::other("replace outcome unavailable")),
            |_path| Err(std::io::Error::other("manifest observation unavailable")),
        )
        .err()
        .ok_or("unknown replacement outcome unexpectedly succeeded")?;
    assert_eq!(error.code(), "project.import_recovery_required");
    drop(lease);
    fs::remove_file(&candidate)?;
    fs::remove_dir(candidate.parent().ok_or("missing candidate directory")?)?;

    let reopened = service.open(&project.path)?;

    assert_eq!(reopened.path, project.path);
    assert!(!super::has_import_recovery_receipt(&project.path)?);
    Ok(())
}
