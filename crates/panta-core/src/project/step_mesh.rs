//! 已冻结的 STEP 内容、工程网格发布和只读检查入口。
use super::compute_budget::{budget, resolve_thread_preference};
use super::model::{MeshAssetRef, next_revision};
use super::{ProjectError, ProjectService, mesh_assets, resolve_asset_path};
use crate::fsm::open_saved_stl::ActivationCoordinator;
use panta_file_exchange::export::{self, VtuOutput, VtuProvenance};
use panta_mesh::{MeshAsset, TetMesh, TetQuality, section_tet_mesh, tet_quality_with_threads};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) mod section;

#[derive(Debug)]
pub struct PreparedStepMesh {
    project: Arc<ActivationCoordinator>,
    generation: u64,
    project_revision: u64,
    bytes: Vec<u8>,
    source_digest: String,
    source_name: String,
    max_length_mm: f64,
}

impl PreparedStepMesh {
    pub fn source(&self) -> &[u8] {
        &self.bytes
    }

    pub fn max_length_mm(&self) -> f64 {
        self.max_length_mm
    }

    fn generation(
        &self,
        source_face_count: u32,
        boundary_group_face_ids: Vec<u32>,
        mesher: Option<String>,
    ) -> StepGeneration {
        StepGeneration {
            source_name: self.source_name.clone(),
            source_size_bytes: self.bytes.len() as u64,
            max_length_mm: self.max_length_mm,
            source_face_count,
            boundary_group_face_ids,
            mesher,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct StepGeneration {
    pub source_name: String,
    pub source_size_bytes: u64,
    pub max_length_mm: f64,
    pub source_face_count: u32,
    pub boundary_group_face_ids: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mesher: Option<String>,
}

impl StepGeneration {
    pub(super) fn is_valid(&self) -> bool {
        !self.source_name.is_empty()
            && self.source_size_bytes != 0
            && valid_size(self.max_length_mm)
            && self.mapping_is_complete()
    }

    fn mapping_is_complete(&self) -> bool {
        self.source_face_count != 0
            && self.boundary_group_face_ids.len() == self.source_face_count as usize
            && self
                .boundary_group_face_ids
                .iter()
                .all(|&face| face < self.source_face_count)
            && self
                .boundary_group_face_ids
                .iter()
                .collect::<BTreeSet<_>>()
                .len()
                == self.boundary_group_face_ids.len()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedStepMesh {
    pub id: String,
    pub revision: u64,
    pub source_digest: String,
    generation: StepGeneration,
}

impl GeneratedStepMesh {
    fn vtu_provenance<'a>(&'a self, digest: &'a [u8; 32]) -> VtuProvenance<'a> {
        VtuProvenance {
            mesh_revision: self.revision,
            source_sha256: digest,
            boundary_group_face_ids: &self.generation.boundary_group_face_ids,
        }
    }
}

/// 已保存资产的读取条件。查找记录与后台打开文件分开。
#[derive(Debug)]
struct StepMeshSource {
    root: PathBuf,
    relative_path: String,
    digest: String,
    record: GeneratedStepMesh,
}

impl StepMeshSource {
    fn read(&self) -> Result<TetMesh, ProjectError> {
        self.read_with_volume().map(|(mesh, _)| mesh)
    }

    fn read_with_volume(&self) -> Result<(TetMesh, f64), ProjectError> {
        let asset_id = &self.record.id;
        let path = resolve_asset_path(&self.root, &self.relative_path)?;
        let asset = mesh_assets::read_verified_mesh_report(&path, &self.digest)?;
        let (MeshAsset::Volume(mesh), Some(volume)) = (asset.mesh, asset.volume_mm3) else {
            return Err(invalid(format!("mesh asset {asset_id} is not a volume")));
        };
        if mesh.region_count != 1
            || mesh.boundary_group_count as usize
                != self.record.generation.boundary_group_face_ids.len()
        {
            return Err(invalid(format!(
                "mesh asset {asset_id} does not match the manifest"
            )));
        }
        Ok((mesh, volume))
    }
}

/// 返回四面体质量统计可选线程上限及 Auto 档位。
pub fn tet_quality_thread_limits() -> (u32, u32) {
    let maximum = budget().limit().min(6);
    let automatic = crate::settings::cpu_thread_preset().tet_quality.get();
    (maximum, maximum.min(automatic))
}

impl ProjectService {
    /// 冻结实际交给 OCCT 的字节及当前工程会话。丢弃请求可取消尚未提交的生成。
    pub fn prepare_step_mesh(
        &self,
        source: &Path,
        max_length_mm: f64,
    ) -> Result<PreparedStepMesh, ProjectError> {
        self.ensure_project_writable()?;
        let current = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        next_revision(current.revision)?;
        if !valid_size(max_length_mm) {
            return Err(invalid(
                "maximum mesh size must be finite and positive in millimeters",
            ));
        }
        if !extension_is(source, "step") && !extension_is(source, "stp") {
            return Err(invalid("choose a .step or .stp source"));
        }
        if !source.is_file() {
            return Err(ProjectError::FileMissing(source.display().to_string()));
        }
        let bytes = fs::read(source).map_err(|error| io_error(source, error))?;
        if bytes.is_empty() {
            return Err(invalid("STEP source is empty"));
        }
        Ok(PreparedStepMesh {
            project: Arc::clone(&self.activation),
            generation: self.session_generation()?,
            project_revision: current.revision,
            source_digest: panta_file_exchange::import::source_digest(&bytes),
            source_name: source
                .file_name()
                .ok_or_else(|| invalid("STEP source has no filename"))?
                .to_string_lossy()
                .into_owned(),
            max_length_mm,
            bytes,
        })
    }

    /// 用桌面共用的 Gmsh 进程生成并提交不可变 STEP 网格。
    pub fn generate_step_mesh(
        &mut self,
        source: &Path,
        max_length_mm: f64,
    ) -> Result<GeneratedStepMesh, ProjectError> {
        self.generate_step_mesh_with_threads(source, max_length_mm, 0, 0)
    }

    /// CLI 可传入与桌面共用的边界及体网格偏好；0 使用宿主预设。
    pub fn generate_step_mesh_with_threads(
        &mut self,
        source: &Path,
        max_length_mm: f64,
        boundary_preference: u32,
        volume_preference: u32,
    ) -> Result<GeneratedStepMesh, ProjectError> {
        let request = self.prepare_step_mesh(source, max_length_mm)?;
        let result = super::mesh_worker::run_step(
            request.source(),
            request.max_length_mm(),
            boundary_preference,
            volume_preference,
        )?;
        let faces = result.mesh.boundary_group_count;
        let generation =
            request.generation(faces, (0..faces).collect(), Some(result.metadata.recipe));
        self.publish_step_mesh(request, result.mesh, generation, || false)
    }

    /// 仅在工程会话、修订和提交裁决都有效时发布新的不可变网格资产。
    pub fn commit_step_mesh(
        &mut self,
        request: PreparedStepMesh,
        mesh: TetMesh,
        source_face_count: u32,
        boundary_group_face_ids: Vec<u32>,
        cancelled: impl Fn() -> bool,
    ) -> Result<GeneratedStepMesh, ProjectError> {
        let generation = request.generation(source_face_count, boundary_group_face_ids, None);
        self.publish_step_mesh(request, mesh, generation, cancelled)
    }

    fn publish_step_mesh(
        &mut self,
        request: PreparedStepMesh,
        mesh: TetMesh,
        generation: StepGeneration,
        cancelled: impl Fn() -> bool,
    ) -> Result<GeneratedStepMesh, ProjectError> {
        self.ensure_project_writable()?;
        let current = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        if !Arc::ptr_eq(&request.project, &self.activation)
            || request.generation != self.session_generation()?
            || request.project_revision != current.revision
        {
            return Err(invalid("STEP mesh request has a stale project revision"));
        }
        if cancelled() {
            return Err(invalid("STEP mesh commit cancelled"));
        }
        drop(request.bytes);
        if mesh.region_count != 1
            || mesh.boundary_group_count as usize != generation.boundary_group_face_ids.len()
            || !generation.mapping_is_complete()
        {
            return Err(invalid(
                "expected one volume region and complete STEP face mapping",
            ));
        }
        let (candidate, id) = mesh_assets::publish_generated_volume(
            current.clone(),
            mesh,
            mesh_assets::VolumeOrigin::Step {
                digest: request.source_digest.clone(),
                generation: generation.clone(),
            },
            || {
                if cancelled() {
                    Err(invalid("STEP mesh commit cancelled"))
                } else {
                    Ok(())
                }
            },
        )?;
        let record = GeneratedStepMesh {
            id,
            revision: candidate.revision,
            source_digest: request.source_digest,
            generation,
        };
        self.current = Some(candidate);
        Ok(record)
    }

    pub fn generated_step_meshes(&self) -> Result<Vec<GeneratedStepMesh>, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let mut records: Vec<_> = state.mesh_assets.values().filter_map(step_record).collect();
        records.sort_unstable_by_key(|record| record.revision);
        Ok(records)
    }

    /// 返回已保存的同一网格修订与其完整体网格。
    pub fn read_generated_step_mesh(
        &self,
        asset_id: &str,
    ) -> Result<(GeneratedStepMesh, TetMesh), ProjectError> {
        let source = self.generated_step_mesh_source(asset_id)?;
        let mesh = source.read()?;
        Ok((source.record, mesh))
    }

    /// 核对已提交的体网格文件，桌面据此判断分析入口是否可用。
    pub fn require_generated_step_mesh_file(&self, asset_id: &str) -> Result<(), ProjectError> {
        let source = self.generated_step_mesh_source(asset_id)?;
        let path = resolve_asset_path(&source.root, &source.relative_path)?;
        mesh_assets::require_volume_file(&path)
    }

    fn generated_step_mesh_source(&self, asset_id: &str) -> Result<StepMeshSource, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let (asset, record) = state
            .mesh_assets
            .get(asset_id)
            .and_then(|asset| step_record(asset).map(|record| (asset, record)))
            .ok_or_else(|| invalid(format!("unknown generated mesh asset {asset_id}")))?;
        let root = state
            .path
            .parent()
            .ok_or_else(|| invalid("project has no package directory"))?;
        Ok(StepMeshSource {
            root: root.to_path_buf(),
            relative_path: asset.relative_path.clone(),
            digest: asset.digest.clone(),
            record,
        })
    }

    pub fn generated_step_mesh_quality(
        &self,
        asset_id: &str,
    ) -> Result<(TetQuality, f64, usize), ProjectError> {
        self.generated_step_mesh_quality_with_threads(asset_id, 0)
    }

    /// 在允许范围内应用质量统计线程偏好，0 使用宿主预设。
    pub fn generated_step_mesh_quality_with_threads(
        &self,
        asset_id: &str,
        preference: u32,
    ) -> Result<(TetQuality, f64, usize), ProjectError> {
        let source = self.generated_step_mesh_source(asset_id)?;
        let acquire = |max_threads| {
            budget().reserve(1, max_threads, || false).map_err(|error| {
                invalid(format!(
                    "cannot reserve CPU for tetrahedron quality: {error}"
                ))
            })
        };
        let decode = acquire(1)?;
        let (mesh, volume) = source.read_with_volume()?;
        // 小网格沿用解码额度。大网格先归还额度，再排队申请并行计算。
        let (limit, automatic) = tet_quality_thread_limits();
        let preferred = resolve_thread_preference(preference, limit, automatic);
        let permit = if mesh.tets.len() < 10_000 || preferred == 1 {
            decode
        } else {
            drop(decode);
            acquire(preferred)?
        };
        let threads = std::num::NonZeroUsize::new(permit.threads() as usize)
            .ok_or_else(|| invalid("CPU permit did not include a calling thread"))?;
        let quality =
            tet_quality_with_threads(&mesh, threads).map_err(ProjectError::CommandInvalid)?;
        Ok((quality, volume, mesh.tets.len()))
    }

    pub fn export_generated_step_mesh_vtu(
        &self,
        asset_id: &str,
        output: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        let (record, mesh, digest) = self.step_mesh_vtu_input(asset_id, output, &cancelled)?;
        mesh_assets::publish_file(
            output,
            |writer| {
                export::write_vtu(
                    writer,
                    VtuOutput::Tetrahedral(&mesh, record.vtu_provenance(&digest)),
                )
            },
            || check_vtu_cancelled(&cancelled),
        )
    }

    /// 提取已保存网格的截面，原子写出 VTU 并保留其来源修订。
    pub fn export_generated_step_mesh_section_vtu(
        &self,
        asset_id: &str,
        normal: [f64; 3],
        fraction: f64,
        output: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        let (record, mesh, digest) = self.step_mesh_vtu_input(asset_id, output, &cancelled)?;
        let section = section_tet_mesh(&mesh, normal, fraction, &cancelled)
            .map_err(ProjectError::CommandInvalid)?;
        mesh_assets::publish_file(
            output,
            |writer| {
                export::write_vtu(
                    writer,
                    VtuOutput::Section(&section, record.vtu_provenance(&digest)),
                )
            },
            || check_vtu_cancelled(&cancelled),
        )
    }

    fn step_mesh_vtu_input(
        &self,
        asset_id: &str,
        output: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(GeneratedStepMesh, TetMesh, [u8; 32]), ProjectError> {
        if !extension_is(output, "vtu") {
            return Err(invalid("choose a .vtu output file"));
        }
        check_vtu_cancelled(cancelled)?;
        let (record, mesh) = self.read_generated_step_mesh(asset_id)?;
        let digest =
            decode_digest(&record.source_digest).ok_or_else(|| invalid("invalid STEP digest"))?;
        Ok((record, mesh, digest))
    }

    pub(super) fn session_generation(&self) -> Result<u64, ProjectError> {
        self.runtime_context()
            .map(crate::runtime::RuntimeContext::generation)
            .ok_or(ProjectError::NoProject)
    }
}

fn check_vtu_cancelled(cancelled: &impl Fn() -> bool) -> Result<(), ProjectError> {
    if cancelled() {
        return Err(invalid("VTU export cancelled"));
    }
    Ok(())
}

fn valid_size(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn extension_is(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

fn step_record(asset: &MeshAssetRef) -> Option<GeneratedStepMesh> {
    Some(GeneratedStepMesh {
        id: asset.id.clone(),
        revision: asset.revision,
        source_digest: asset.source_revision.clone()?,
        generation: asset.step_generation.clone()?,
    })
}

pub(super) fn decode_digest(value: &str) -> Option<[u8; 32]> {
    let hex = value.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

fn invalid(detail: impl Into<String>) -> ProjectError {
    ProjectError::CommandInvalid(detail.into())
}

fn io_error(path: &Path, error: std::io::Error) -> ProjectError {
    ProjectError::Io(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;
