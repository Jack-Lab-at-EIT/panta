//! 按稳定资产身份捕获已提交数据并原子发布外部文件。

mod fill_series;

use super::step_mesh::decode_digest;
use super::{GridDataset, ProjectError, ProjectService, mesh_assets, resolve_asset_path};
use crate::solver::FillHistoryRun;
use fill_series::FillSeries;
use panta_file_exchange::export::{
    self, NativeEncoder, Output, VtkOutput, VtuOutput, VtuProvenance,
};
use panta_file_exchange::import::read_source_checked;
use panta_mesh::{SurfaceMesh, TetMesh};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Geometry,
    Surface,
    Volume,
    Grid,
    ImportedResult,
    FillFrame,
}

impl ExportKind {
    /// 资产可写出的扩展名，第一项为默认值。
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Geometry => &["step", "stp"],
            Self::Surface => &["stl"],
            Self::Volume | Self::Grid | Self::ImportedResult => &["vtu", "vtk"],
            Self::FillFrame => &["vtu", "pvd"],
        }
    }
}

pub struct ExportSelection<'a> {
    pub kind: ExportKind,
    pub part: &'a str,
    pub key: &'a str,
    /// 单帧导出的零基帧序号。PVD 使用已归档作业的全部帧。
    pub frame: usize,
}

pub struct ExportChoice {
    pub kind: ExportKind,
    pub part: String,
    pub part_name: String,
    pub key: String,
    pub revision: u64,
    pub analysis: bool,
    pub started_ms: i64,
    pub times: Vec<f64>,
    fill_series_available: bool,
}

impl ExportChoice {
    /// 此资产当前可写出的扩展名，第一项为默认值。
    pub fn extensions(&self) -> &'static [&'static str] {
        if self.kind == ExportKind::FillFrame && !self.fill_series_available {
            &["vtu"]
        } else {
            self.kind.extensions()
        }
    }
}

enum Input {
    Geometry(Vec<u8>),
    Surface(SurfaceMesh),
    Volume(TetMesh, Vec<u32>, [u8; 32]),
    Grid(GridDataset),
    FillFrame { bytes: Vec<u8>, time_s: f64 },
    FillSeries(FillSeries),
}

pub struct ExportJob {
    destination: ExportDestination,
    input: Input,
    revision: u64,
}

pub struct ExportDestination {
    path: PathBuf,
    project: PathBuf,
    kind: ExportKind,
    existing: Option<OutputStamp>,
}

impl ExportDestination {
    /// 保存面板接受路径时记录文件身份。清单与源资产由后台准备步骤读取。
    pub fn capture(
        project_path: &Path,
        kind: ExportKind,
        output: &Path,
    ) -> Result<Self, ProjectError> {
        let project = project_path.canonicalize().map_err(io_error)?;
        let root = project
            .parent()
            .ok_or_else(|| invalid("Invalid project directory."))?;
        let path = export_path(output, root, kind)?;
        Ok(Self {
            existing: output_stamp(&path)?,
            path,
            project,
            kind,
        })
    }

    pub fn exists(&self) -> bool {
        self.existing.is_some()
    }

    fn has_extension(&self, expected: &str) -> bool {
        self.path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
    }

    fn publish(
        &self,
        write: impl FnOnce(&mut io::BufWriter<&mut fs::File>) -> io::Result<()>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        let before_publish = || {
            check_cancelled(cancelled)?;
            if output_stamp(&self.path)? == self.existing {
                Ok(())
            } else {
                Err(invalid("The export destination changed. Choose it again."))
            }
        };
        if self.exists() {
            mesh_assets::publish_file(&self.path, write, before_publish)
        } else {
            mesh_assets::publish_new_file(&self.path, write, before_publish)
        }
    }
}

#[derive(PartialEq, Eq)]
struct OutputStamp {
    len: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
    identity: Option<yuki_platform::FileIdentity>,
}

impl ExportJob {
    /// 将已捕获的工程资产写到确认的目标。取消、编码失败或目标变化时保留旧文件。
    pub fn publish(
        self,
        encoder: &impl NativeEncoder,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), ProjectError> {
        check_cancelled(&cancelled)?;
        let legacy = self.destination.has_extension("vtk");
        let publish = |output| {
            self.destination.publish(
                |writer| {
                    export::write(
                        &mut Cancellable {
                            writer,
                            cancelled: &cancelled,
                        },
                        output,
                        encoder,
                    )
                },
                &cancelled,
            )
        };
        match &self.input {
            Input::Surface(mesh) => publish(Output::Stl(mesh)),
            Input::Volume(mesh, face_ids, _) if legacy => {
                publish(Output::Vtk(VtkOutput::Tetrahedral(mesh, face_ids)))
            }
            Input::Volume(mesh, face_ids, source_sha256) => {
                publish(Output::Vtu(VtuOutput::Tetrahedral(
                    mesh,
                    VtuProvenance {
                        mesh_revision: self.revision,
                        source_sha256,
                        boundary_group_face_ids: face_ids,
                    },
                )))
            }
            Input::Grid(dataset) if legacy => publish(Output::Vtk(VtkOutput::Indexed(dataset))),
            Input::Grid(dataset) => {
                publish(Output::Vtu(VtuOutput::Indexed(dataset, self.revision)))
            }
            Input::Geometry(brep) => publish(Output::Step(brep)),
            Input::FillFrame { bytes, time_s } => publish(Output::FillFrame {
                source: bytes,
                time_s: *time_s,
                mesh_revision: self.revision,
            }),
            Input::FillSeries(series) => {
                series.publish(&self.destination, self.revision, encoder, &cancelled)
            }
        }
    }
}

struct Cancellable<'a, W, F> {
    writer: W,
    cancelled: &'a F,
}

impl<W: Write, F: Fn() -> bool> Write for Cancellable<'_, W, F> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if (self.cancelled)() {
            return Err(io::Error::other("Export cancelled."));
        }
        self.writer.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

impl ProjectService {
    pub fn export_choices(&self, results: bool) -> Result<Vec<ExportChoice>, ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let mut choices = Vec::new();
        for part in &state.imports {
            let Some(surface) = state.mesh_assets.get(&part.mesh_asset_id) else {
                continue;
            };
            let choice = |kind, key, revision| ExportChoice {
                kind,
                part: part.id.clone(),
                part_name: part.display_name.clone(),
                key,
                revision,
                analysis: false,
                started_ms: 0,
                times: Vec::new(),
                fill_series_available: false,
            };
            if results {
                if surface
                    .indexed_import
                    .as_ref()
                    .is_some_and(|refs| !refs.fields.is_empty() || refs.series.is_some())
                {
                    let mut row =
                        choice(ExportKind::ImportedResult, String::new(), surface.revision);
                    row.times = self.imported_vtu_times(&part.id);
                    choices.push(row);
                }
                let runs = FillHistoryRun::load_from_project(self, part)
                    .map_err(|error| ProjectError::Io(error.to_string()))?;
                for run in runs {
                    if run.update.frames.is_empty() {
                        continue;
                    }
                    let Some(key) = run.update.directory.as_deref().and_then(Path::file_name)
                    else {
                        continue;
                    };
                    let mut row = choice(
                        ExportKind::FillFrame,
                        key.to_string_lossy().into_owned(),
                        run.mesh_revision.unwrap_or_default(),
                    );
                    row.started_ms = run.started_ms;
                    row.times = run.update.frames.iter().map(|frame| frame.time_s).collect();
                    row.fill_series_available = FillSeries::is_exportable(&run);
                    choices.push(row);
                }
                continue;
            }
            if surface.geometry.is_some() {
                choices.push(choice(
                    ExportKind::Geometry,
                    String::new(),
                    surface.revision,
                ));
            }
            choices.push(choice(ExportKind::Surface, String::new(), surface.revision));
            if surface.indexed_import.is_some() {
                choices.push(choice(ExportKind::Grid, String::new(), surface.revision));
            }
            let analysis = crate::solver::FillMeshPlan::for_part(self, &part.id)
                .ok()
                .flatten()
                .map(|plan| plan.asset);
            for mesh in state.mesh_assets.values().filter(|mesh| {
                mesh.volume_import
                    .as_ref()
                    .is_some_and(|origin| origin.import_id == part.id)
            }) {
                let mut row = choice(ExportKind::Volume, mesh.id.clone(), mesh.revision);
                row.analysis = analysis.as_ref() == Some(&mesh.id);
                choices.push(row);
            }
        }
        if !results {
            for mesh in state
                .mesh_assets
                .values()
                .filter(|mesh| mesh.step_generation.is_some())
            {
                choices.push(ExportChoice {
                    kind: ExportKind::Volume,
                    part: String::new(),
                    part_name: state.name.clone(),
                    key: mesh.id.clone(),
                    revision: mesh.revision,
                    analysis: false,
                    started_ms: 0,
                    times: Vec::new(),
                    fill_series_available: false,
                });
            }
        }
        Ok(choices)
    }

    pub fn prepare_export(
        &self,
        selection: ExportSelection<'_>,
        destination: ExportDestination,
        overwrite: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<ExportJob, ProjectError> {
        check_cancelled(&cancelled)?;
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let root = mesh_assets::project_root(state)?;
        if state.path.canonicalize().map_err(io_error)? != destination.project
            || selection.kind != destination.kind
        {
            return Err(invalid(
                "The export destination belongs to a different request.",
            ));
        }
        if destination.exists() && !overwrite {
            return Err(invalid("The export destination already exists."));
        }
        if output_stamp(&destination.path)? != destination.existing {
            return Err(invalid("The export destination changed. Choose it again."));
        }
        let (revision, input) = match selection.kind {
            ExportKind::Geometry | ExportKind::Surface => {
                let part = state
                    .imports
                    .iter()
                    .find(|part| part.id == selection.part)
                    .ok_or_else(|| ProjectError::ImportRecordMissing(selection.part.to_owned()))?;
                let asset = state
                    .mesh_assets
                    .get(&part.mesh_asset_id)
                    .ok_or_else(|| invalid("The part has no committed mesh."))?;
                let input = if selection.kind == ExportKind::Geometry {
                    let geometry = asset
                        .geometry
                        .as_ref()
                        .ok_or_else(|| invalid("The part has no B-rep geometry."))?;
                    Input::Geometry(geometry.read(root)?)
                } else {
                    let path = resolve_asset_path(root, &asset.relative_path)?;
                    let mesh = mesh_assets::read_verified_mesh(&path, &asset.digest)?
                        .into_surface()
                        .map_err(|error| invalid(&error.to_string()))?;
                    Input::Surface(mesh)
                };
                (asset.revision, input)
            }
            ExportKind::Volume => self.export_volume(selection.part, selection.key)?,
            ExportKind::Grid => {
                let (revision, dataset) =
                    self.read_imported_vtu_dataset_frame(selection.part, false, 0)?;
                (revision, Input::Grid(dataset))
            }
            ExportKind::ImportedResult => {
                let (revision, dataset) =
                    self.read_imported_vtu_dataset_frame(selection.part, true, selection.frame)?;
                (revision, Input::Grid(dataset))
            }
            ExportKind::FillFrame => {
                let part = state
                    .imports
                    .iter()
                    .find(|part| part.id == selection.part)
                    .ok_or_else(|| invalid("The selected Fill job does not exist."))?;
                let run = FillHistoryRun::load_from_project(self, part)
                    .map_err(|error| ProjectError::Io(error.to_string()))?
                    .into_iter()
                    .find(|run| {
                        run.update
                            .directory
                            .as_deref()
                            .and_then(Path::file_name)
                            .is_some_and(|name| name == selection.key)
                    })
                    .ok_or_else(|| invalid("The selected Fill job does not exist."))?;
                let revision = run
                    .mesh_revision
                    .ok_or_else(|| invalid("The job has no mesh revision."))?;
                let input = if destination.has_extension("pvd") {
                    Input::FillSeries(FillSeries::capture(run, &cancelled)?)
                } else {
                    let frame = run
                        .update
                        .frames
                        .get(selection.frame)
                        .ok_or_else(|| invalid("The selected Fill frame is unavailable."))?;
                    let source = read_source_checked(&frame.path, &cancelled)
                        .map_err(|_| invalid("The selected Fill frame could not be read."))?;
                    Input::FillFrame {
                        bytes: source.bytes,
                        time_s: frame.time_s,
                    }
                };
                (revision, input)
            }
        };
        check_cancelled(&cancelled)?;
        Ok(ExportJob {
            destination,
            input,
            revision,
        })
    }

    fn export_volume(&self, part: &str, asset_id: &str) -> Result<(u64, Input), ProjectError> {
        let state = self.current.as_ref().ok_or(ProjectError::NoProject)?;
        let asset = state
            .mesh_assets
            .get(asset_id)
            .ok_or_else(|| invalid("Unknown volume mesh."))?;
        if !part.is_empty() && self.volume_asset_import_id(asset_id) != Some(part) {
            return Err(invalid("The volume mesh belongs to a different part."));
        }
        let mesh = self.read_generated_volume_mesh(asset_id)?;
        let source_digest = asset
            .source_revision
            .as_deref()
            .and_then(decode_digest)
            .ok_or_else(|| invalid("The volume mesh has no usable source digest."))?;
        let face_ids = asset.step_generation.as_ref().map_or_else(
            || {
                if asset.volume_import.as_ref().is_some_and(|origin| {
                    origin.surface_strategy == Some(super::mesh_worker::MeshSurfaceStrategy::Cad)
                }) {
                    // Gmsh 候选在发布前已把每个分组映射到原 CAD 面索引。
                    (0..mesh.boundary_group_count).collect()
                } else {
                    Vec::new()
                }
            },
            |step| step.boundary_group_face_ids.clone(),
        );
        Ok((asset.revision, Input::Volume(mesh, face_ids, source_digest)))
    }
}

fn export_path(
    path: &Path,
    project_root: &Path,
    kind: ExportKind,
) -> Result<PathBuf, ProjectError> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if !kind
        .extensions()
        .iter()
        .any(|suffix| extension.eq_ignore_ascii_case(suffix))
    {
        return Err(invalid(
            "The file extension does not match the selected export format.",
        ));
    }
    let name = path
        .file_name()
        .ok_or_else(|| invalid("Choose an export file name."))?;
    let path = std::path::absolute(path).map_err(io_error)?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Choose an export directory."))?;
    let parent = parent.canonicalize().map_err(io_error)?;
    if ["assets", "runs"].iter().any(|directory| {
        let protected = project_root.join(directory);
        parent.starts_with(protected.canonicalize().unwrap_or(protected))
    }) {
        return Err(invalid(
            "Choose a destination outside the project's asset and run directories.",
        ));
    }
    Ok(parent.join(name))
}

fn output_stamp(path: &Path) -> Result<Option<OutputStamp>, ProjectError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return Err(invalid("The export destination is not a regular file.")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    Ok(Some(OutputStamp {
        len: metadata.len(),
        modified: metadata.modified().map_err(io_error)?,
        created: metadata.created().ok(),
        identity: yuki_platform::file_identity(&metadata),
    }))
}

fn check_cancelled(cancelled: &impl Fn() -> bool) -> Result<(), ProjectError> {
    if cancelled() {
        Err(invalid("Export cancelled."))
    } else {
        Ok(())
    }
}

fn invalid(detail: &str) -> ProjectError {
    ProjectError::CommandInvalid(detail.to_owned())
}

fn io_error(error: io::Error) -> ProjectError {
    ProjectError::Io(error.to_string())
}

#[cfg(test)]
#[path = "../../../../tests/support/rust/test_native_encoder.rs"]
mod test_native_encoder;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::temp_directory::Fixture;
    use panta_file_exchange::parser::stl::parse_stl;
    use test_native_encoder::TestNativeEncoder;

    #[test]
    #[cfg_attr(
        miri,
        ignore = "round-trips a compressed mesh sidecar through zstd native FFI"
    )]
    fn surface_export_round_trips_and_preserves_existing_targets()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = Fixture::new()?;
        let mut service = ProjectService::new();
        let project = service.create(&fixture.root, "Synthetic")?;
        let source = fixture.root.join("source.stl");
        fs::write(&source, b"vertex 0 0 0\nvertex 2 0 0\nvertex 0 3 0\n")?;
        let id = service.import_stl(&source, "millimeters", false)?.id;
        let selection = || ExportSelection {
            kind: ExportKind::Surface,
            part: &id,
            key: "",
            frame: 0,
        };
        let committed = fs::read(&project.path)?;
        fs::remove_file(source)?;
        let output = fixture.root.join("export.stl");
        let target = || ExportDestination::capture(&project.path, ExportKind::Surface, &output);
        let encoder = TestNativeEncoder::default();
        let job = service.prepare_export(selection(), target()?, false, || false)?;
        job.publish(&encoder, || false)?;
        let bytes = fs::read(&output)?;
        let surface = parse_stl(&bytes)?;
        assert_eq!(
            surface.triangles,
            vec![[[0., 0., 0.], [2., 0., 0.], [0., 3., 0.]]]
        );
        assert!(
            service
                .prepare_export(selection(), target()?, false, || false)
                .is_err()
        );
        assert_eq!(fs::read(&output)?, bytes);

        let before = target()?;
        fs::write(&output, b"changed since confirmation")?;
        assert!(
            service
                .prepare_export(selection(), before, true, || false)
                .is_err()
        );
        let job = service.prepare_export(selection(), target()?, true, || false)?;
        assert!(job.publish(&encoder, || true).is_err());
        assert_eq!(fs::read(&output)?, b"changed since confirmation");
        service
            .prepare_export(selection(), target()?, true, || false)?
            .publish(&encoder, || false)?;
        assert_eq!(fs::read(&output)?, bytes);

        let concurrent = fixture.root.join("concurrent.stl");
        let target = ExportDestination::capture(&project.path, ExportKind::Surface, &concurrent)?;
        let job = service.prepare_export(selection(), target, false, || false)?;
        fs::write(&concurrent, b"another writer won")?;
        assert!(job.publish(&encoder, || false).is_err());
        assert_eq!(fs::read(concurrent)?, b"another writer won");
        assert!(
            ExportDestination::capture(
                &project.path,
                ExportKind::Surface,
                &fixture.root.join("bad.vtu")
            )
            .is_err()
        );
        assert_eq!(fs::read(project.path)?, committed);
        Ok(())
    }
}
