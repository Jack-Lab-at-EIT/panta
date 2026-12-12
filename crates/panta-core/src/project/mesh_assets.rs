//! Mesh sidecar 的工程内发布与安全读取边界。

use super::import_volume_mesh::VolumeImport;
use super::model::{self, next_revision};
use super::repository::{WriteLease, bytes_digest};
use super::step_mesh::StepGeneration;
use super::{ProjectError, ProjectState, resolve_asset_path};
use panta_mesh::{
    DecodedMeshAsset, MESH_ASSET_FORMAT_VERSION, MeshAsset, MeshAssetRef, TetMesh,
    VolumeAssetMetadata, VolumeMeshCounts, decode_mesh_asset_report, encode_mesh_asset_ref,
    orient_cavity_boundary, read_indexed_mesh_counts, read_volume_asset_metadata,
};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

pub(super) enum VolumeOrigin {
    Step {
        digest: String,
        generation: StepGeneration,
    },
    Import {
        digest: String,
        generation: VolumeImport,
    },
}

/// 校验体单元及外边界，再在同一个写租约中发布不可变资产和来源记录。
pub(super) fn publish_generated_volume(
    candidate: ProjectState,
    mesh: TetMesh,
    origin: VolumeOrigin,
    before_replace: impl FnOnce() -> Result<(), ProjectError>,
) -> Result<(ProjectState, String), ProjectError> {
    let encoded = encode_generated_volume(mesh)?;
    let lease = WriteLease::acquire(&candidate)?;
    publish_encoded_volume(candidate, encoded, origin, &lease, before_replace)
}

pub(super) struct EncodedVolume {
    bytes: Vec<u8>,
    digest: String,
}

pub(super) fn encode_generated_volume(mut mesh: TetMesh) -> Result<EncodedVolume, ProjectError> {
    if mesh.region_count != 1 || mesh.boundary_group_count == 0 {
        return Err(ProjectError::CommandInvalid(
            "expected one volume region with an external boundary".to_owned(),
        ));
    }
    orient_cavity_boundary(&mut mesh).map_err(ProjectError::CommandInvalid)?;
    let (bytes, digest) = encode_mesh_asset_ref(MeshAssetRef::Volume(&mesh)).map_err(|error| {
        ProjectError::CommandInvalid(format!("invalid generated mesh: {error}"))
    })?;
    Ok(EncodedVolume { bytes, digest })
}

pub(super) fn publish_encoded_volume(
    mut candidate: ProjectState,
    encoded: EncodedVolume,
    origin: VolumeOrigin,
    lease: &WriteLease,
    before_replace: impl FnOnce() -> Result<(), ProjectError>,
) -> Result<(ProjectState, String), ProjectError> {
    let EncodedVolume { bytes, digest } = encoded;
    candidate.revision = next_revision(candidate.revision)?;
    candidate.dirty = false;
    let (kind, source_revision, step_generation, volume_import) = match origin {
        VolumeOrigin::Step { digest, generation } => ("step", digest, Some(generation), None),
        VolumeOrigin::Import { digest, generation } => ("stl", digest, None, Some(generation)),
    };
    let base_id = format!("mesh-{kind}-r{}", candidate.revision);
    let root = project_root(&candidate)?;
    for attempt in 0..32 {
        let id = if attempt == 0 {
            base_id.clone()
        } else {
            format!("{base_id}-recovery-{attempt}")
        };
        if candidate.mesh_assets.contains_key(&id) {
            continue;
        }
        let relative_path = format!("assets/meshes/{id}.pmesh");
        let path = resolve_asset_path(root, &relative_path)?;
        let Some(created) = write_mesh_bytes_or_reuse(&path, &bytes)? else {
            continue;
        };
        let mut published = MeshAssetPublication {
            path,
            created,
            receipt_digest: None,
            committed: false,
        };
        candidate.mesh_assets.insert(
            id.clone(),
            model::MeshAssetRef {
                id: id.clone(),
                revision: candidate.revision,
                format_version: MESH_ASSET_FORMAT_VERSION,
                kind: "volume".to_owned(),
                relative_path,
                digest,
                units: "millimeters".to_owned(),
                source_revision: Some(source_revision),
                step_generation,
                volume_import,
                geometry: None,
                indexed_import: None,
            },
        );
        lease.commit_with_before_replace(&mut candidate, before_replace)?;
        published.committed = true;
        return Ok((candidate, id));
    }
    Err(ProjectError::Io(
        "volume mesh asset recovery path limit reached".to_owned(),
    ))
}

pub(super) fn project_root(state: &ProjectState) -> Result<&Path, ProjectError> {
    state
        .path
        .parent()
        .ok_or_else(|| ProjectError::Io("project has no package directory".to_owned()))
}

pub(super) fn read_verified_mesh(
    path: &Path,
    expected_digest: &str,
) -> Result<MeshAsset, ProjectError> {
    read_verified_mesh_report(path, expected_digest).map(|asset| asset.mesh)
}

pub(super) fn read_verified_mesh_report(
    path: &Path,
    expected_digest: &str,
) -> Result<DecodedMeshAsset, ProjectError> {
    let bytes =
        fs::read(path).map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
    let asset = decode_mesh_asset_report(&bytes).map_err(|error| {
        ProjectError::CommandInvalid(format!(
            "cannot read mesh asset {}: {error}",
            path.display()
        ))
    })?;
    if asset.digest != expected_digest {
        return Err(ProjectError::CommandInvalid(format!(
            "mesh asset {} does not match the manifest",
            path.display()
        )));
    }
    Ok(asset)
}

pub(super) fn require_volume_file(path: &Path) -> Result<(), ProjectError> {
    volume_file_length(path).map(|_| ())
}

pub(super) fn read_volume_metadata(
    path: &Path,
    expected_digest: &str,
) -> Result<VolumeAssetMetadata, ProjectError> {
    let file_length = volume_file_length(path)?;
    let file = File::open(path)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
    read_volume_asset_metadata(file, file_length, expected_digest).map_err(|error| {
        ProjectError::ManifestInvalid(format!(
            "cannot read volume mesh metadata {}: {error}",
            path.display()
        ))
    })
}

pub(super) fn read_imported_mesh_counts(
    path: &Path,
    expected_digest: &str,
) -> Result<VolumeMeshCounts, ProjectError> {
    let file_length = volume_file_length(path)?;
    let file = File::open(path)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
    read_indexed_mesh_counts(file, file_length, expected_digest).map_err(|error| {
        ProjectError::ManifestInvalid(format!(
            "cannot read indexed mesh metadata {}: {error}",
            path.display()
        ))
    })
}

fn volume_file_length(path: &Path) -> Result<u64, ProjectError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(ProjectError::CommandInvalid(
            "generated volume mesh is not a nonempty file".to_owned(),
        ));
    }
    Ok(metadata.len())
}

/// 崩溃后重试可复用内容完全相同的孤立 sidecar；不同内容不得覆盖不可变路径。
pub(super) fn write_mesh_asset_or_reuse(
    path: &Path,
    mesh: MeshAssetRef<'_>,
) -> Result<Option<(String, MeshAssetPublication)>, ProjectError> {
    let (bytes, digest) = encode_mesh_asset_ref(mesh).map_err(|error| {
        ProjectError::ImportAssetWriteFailed(format!("encode mesh asset: {error}"))
    })?;
    Ok(write_mesh_bytes_or_reuse(path, &bytes)?.map(|created| {
        (
            digest,
            MeshAssetPublication {
                path: path.to_path_buf(),
                created,
                receipt_digest: created.then(|| bytes_digest(&bytes)),
                committed: false,
            },
        )
    }))
}

pub(super) fn write_mesh_bytes_or_reuse(
    path: &Path,
    bytes: &[u8],
) -> Result<Option<bool>, ProjectError> {
    if path.exists() {
        let existing_len = fs::metadata(path)
            .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?
            .len();
        if usize::try_from(existing_len).ok() == Some(bytes.len()) {
            let existing = fs::read(path)
                .map_err(|error| ProjectError::Io(format!("{}: {error}", path.display())))?;
            if existing == bytes {
                return Ok(Some(false));
            }
        }
        return Ok(None);
    }
    publish_mesh_bytes(path, bytes)?;
    Ok(Some(true))
}

fn publish_mesh_bytes(path: &Path, bytes: &[u8]) -> Result<(), ProjectError> {
    let parent = path
        .parent()
        .ok_or_else(|| ProjectError::Io("mesh asset has no parent directory".to_owned()))?;
    fs::create_dir_all(parent)
        .map_err(|error| ProjectError::Io(format!("{}: {error}", parent.display())))?;
    publish_file(
        path,
        |writer| writer.write_all(bytes),
        || {
            if path.exists() {
                return Err(ProjectError::Io(format!(
                    "immutable mesh asset already exists: {}",
                    path.display()
                )));
            }
            Ok(())
        },
    )
}

/// 在目标目录写完并同步候选文件，经提交裁决后原子发布。
pub(super) fn publish_file(
    target: &Path,
    write_content: impl FnOnce(&mut std::io::BufWriter<&mut File>) -> std::io::Result<()>,
    before_replace: impl FnOnce() -> Result<(), ProjectError>,
) -> Result<(), ProjectError> {
    publish_file_with_replace(target, write_content, before_replace, true)
}

pub(super) fn publish_new_file(
    target: &Path,
    write_content: impl FnOnce(&mut std::io::BufWriter<&mut File>) -> std::io::Result<()>,
    before_replace: impl FnOnce() -> Result<(), ProjectError>,
) -> Result<(), ProjectError> {
    publish_file_with_replace(target, write_content, before_replace, false)
}

fn publish_file_with_replace(
    target: &Path,
    write_content: impl FnOnce(&mut std::io::BufWriter<&mut File>) -> std::io::Result<()>,
    before_replace: impl FnOnce() -> Result<(), ProjectError>,
    replace: bool,
) -> Result<(), ProjectError> {
    let (path, file) = create_temporary(target)?;
    let mut guard = TemporaryAsset {
        path,
        file: Some(file),
        committed: false,
    };
    let file = guard
        .file
        .as_mut()
        .ok_or_else(|| ProjectError::Io("mesh staging file closed".to_owned()))?;
    let error = |error| ProjectError::Io(format!("{}: {error}", target.display()));
    {
        let mut writer = std::io::BufWriter::new(&mut *file);
        write_content(&mut writer)
            .and_then(|()| writer.flush())
            .map_err(error)?;
    }
    file.sync_all().map_err(error)?;
    drop(guard.file.take());
    before_replace()?;
    if replace {
        fs::rename(&guard.path, target).map_err(error)?;
        guard.committed = true;
    } else {
        yuki_platform::file_publication::publish_without_replace(&guard.path, target)
            .map_err(error)?;
    }
    Ok(())
}

fn create_temporary(target: &Path) -> Result<(PathBuf, File), ProjectError> {
    for _ in 0..32 {
        let id = NEXT_TEMPORARY
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| ProjectError::Io("mesh staging identifiers exhausted".to_owned()))?;
        let name = target
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                ProjectError::ManifestInvalid("invalid mesh asset filename".to_owned())
            })?;
        let path = target.with_file_name(format!(".{name}-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(ProjectError::Io(format!("{}: {error}", path.display()))),
        }
    }
    Err(ProjectError::Io(
        "mesh staging collision limit reached".to_owned(),
    ))
}

struct TemporaryAsset {
    path: PathBuf,
    file: Option<File>,
    committed: bool,
}

pub(super) struct MeshAssetPublication {
    pub(super) path: PathBuf,
    pub(super) created: bool,
    pub(super) receipt_digest: Option<String>,
    pub(super) committed: bool,
}

impl Drop for MeshAssetPublication {
    fn drop(&mut self) {
        if self.created && !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Drop for TemporaryAsset {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::temp_directory::Fixture;

    #[test]
    fn interrupted_asset_publication_cleans_staging_and_preserves_existing_bytes()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new()?;
        let fresh = fixture.root.join("fresh.pmesh");
        let failure = publish_new_file(
            &fresh,
            |writer| {
                writer.write_all(b"partial candidate")?;
                writer.flush()?;
                Err(std::io::Error::other("interrupted asset write"))
            },
            || panic!("a failed write reached the publication callback"),
        );
        assert!(
            matches!(failure, Err(ProjectError::Io(detail)) if detail.contains("interrupted asset write"))
        );
        assert_eq!(fs::read_dir(&fixture.root)?.count(), 0);

        let existing = fixture.root.join("existing.pmesh");
        fs::write(&existing, b"published mesh")?;
        let cancelled = publish_file(
            &existing,
            |writer| writer.write_all(b"replacement candidate"),
            || Err(ProjectError::VolumeMeshCancelled),
        );
        assert!(matches!(cancelled, Err(ProjectError::VolumeMeshCancelled)));
        assert_eq!(fs::read(&existing)?, b"published mesh");
        assert_eq!(fs::read_dir(&fixture.root)?.count(), 1);
        Ok(())
    }
}
