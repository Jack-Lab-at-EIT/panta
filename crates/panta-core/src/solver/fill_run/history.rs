//! 从工程运行目录恢复已归档的 Fill 历史作业与终态摘要。

use super::{
    FillProgress, FillStage, FillUpdate, JOB_STATE, JobState, MeshProvenance, open_project,
    result_frames, run_activity, terminal_stage, unix_millis,
};
use crate::project::ProjectService;
use crate::solver::gate::fill_directory;
use crate::solver::{
    FillRunParameters, SolverResult, SolverStatus, Summary, finalized_result, invalid,
    read_metadata, read_result_summary,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 从工程运行目录恢复的 Fill 结果及日志。
pub struct FillHistoryRun {
    pub started_ms: i64,
    pub finished_ms: i64,
    pub mesh_revision: Option<u64>,
    pub mesh_asset: Option<String>,
    pub mesh_reuses_source: bool,
    pub unavailable_reason: Option<String>,
    pub update: FillUpdate,
}

impl FillHistoryRun {
    /// 从工程包读取指定零件的已结束作业。此操作访问磁盘，桌面应在后台调用。
    /// 工程或历史根目录不可读时返回错误，损坏的单项保留诊断且不发布帧。
    pub fn load(project_path: &Path, part: &str) -> io::Result<Vec<Self>> {
        let project = open_project(project_path)?;
        let Some(record) = project
            .imported_parts()
            .map_err(io::Error::other)?
            .iter()
            .find(|record| record.id == part)
        else {
            return Ok(Vec::new());
        };
        Self::load_from_project(&project, record)
    }

    /// 使用调用方已打开的工程校验已归档作业的来源修订。
    pub(crate) fn load_from_project(
        project: &ProjectService,
        part: &crate::project::ImportRecord,
    ) -> io::Result<Vec<Self>> {
        let part = part.id.as_str();
        let root = fill_directory(project, part)?;
        for parent in root.ancestors().take(3) {
            match fs::symlink_metadata(parent) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(invalid("充填历史目录无效")),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(error),
            }
        }
        let mut runs: Vec<_> = fs::read_dir(root)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter_map(|entry| Self::read(project, part, entry.path()))
            .collect();
        runs.sort_by(|left, right| {
            (left.started_ms, &left.update.directory)
                .cmp(&(right.started_ms, &right.update.directory))
        });
        Ok(runs)
    }

    fn read(project: &ProjectService, part: &str, directory: PathBuf) -> Option<Self> {
        let name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("run-"))?;
        let ArchiveHeader { provenance, state } = read_archive_header(&directory)?;
        let mesh_revision = provenance.as_ref().ok().map(|entry| entry.mesh_revision);
        let job = directory.join("run");
        let terminal = state
            .as_ref()
            .ok()
            .filter(|state| state.stage.is_terminal());
        let detail = terminal.map_or_else(String::new, |state| state.detail.clone());
        let mut stage = terminal.map_or(FillStage::Failed, |state| state.stage);
        let mut finished = terminal.map(|state| state.finished_ms);
        let mut mesh_asset = None;
        let result = (|| {
            let provenance = provenance?;
            validate_archive_provenance(project, part, &provenance)?;
            mesh_asset = Some(provenance.asset_id.clone());
            let recorded_stage = recorded_archive_terminal(&provenance, &state)?;
            if matches!(
                recorded_stage,
                Some(FillStage::Failed | FillStage::Cancelled)
            ) {
                return Ok((Vec::new(), None));
            }
            let (result_stage, result) = archived_result(&job)?;
            if recorded_stage.is_some_and(|stage| stage != result_stage) {
                return Err(invalid(
                    "The archived job state does not match the solver summary.",
                ));
            }
            stage = result_stage;
            if finished.is_none() {
                finished = fs::metadata(job.join("results/run-summary.json"))?
                    .modified()
                    .ok()
                    .and_then(unix_millis);
            }
            project
                .require_generated_volume_mesh_file(&provenance.asset_id)
                .map_err(|_| invalid("The archived job's volume mesh is unavailable."))?;
            let frames = result_frames(&result).map_err(|error| {
                if error.kind() == io::ErrorKind::NotFound {
                    invalid("The archived job is missing an indexed result frame.")
                } else {
                    error
                }
            })?;
            if frames.is_empty() {
                return Err(invalid("The archived job has no readable result frames."));
            }
            Ok((frames, result_progress(&result)))
        })();
        let (frames, final_progress, unavailable_reason) = match result {
            Ok((frames, progress)) => (frames, progress, None),
            Err(error) => (Vec::new(), None, Some(error.to_string())),
        };
        let started_ms = name
            .split('-')
            .nth(1)
            .and_then(|stamp| stamp.parse::<u128>().ok())
            .and_then(|stamp| i64::try_from(stamp / 1_000_000).ok())
            .or_else(|| {
                fs::metadata(&directory)
                    .ok()?
                    .created()
                    .ok()
                    .and_then(unix_millis)
            })
            .or(finished)
            .unwrap_or_default();
        let finished_ms = finished.unwrap_or(started_ms).max(started_ms);
        let (recent_progress, diagnostics, last_step) = [job, directory.join("check")]
            .into_iter()
            .find(|path| fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()))
            .map_or_default(|path| run_activity(&path));
        let input = directory.join("input");
        let parameters = if fs::symlink_metadata(&input).is_ok_and(|metadata| metadata.is_dir()) {
            read_metadata(&input.join("case.json"), 4 * 1024 * 1024)
                .map(|case| FillRunParameters::from_case(&case))
                .unwrap_or_default()
        } else {
            FillRunParameters::default()
        };
        Some(Self {
            started_ms,
            finished_ms,
            mesh_revision,
            mesh_reuses_source: mesh_asset
                .as_deref()
                .is_some_and(|asset| project.volume_mesh_reuses_source(asset)),
            mesh_asset,
            unavailable_reason,
            update: FillUpdate {
                stage,
                cancellable: false,
                archived: true,
                detail,
                progress: final_progress.or(last_step),
                parameters,
                recent_progress,
                diagnostics,
                directory: Some(directory),
                frames,
            },
        })
    }
}

impl FillHistoryRun {
    /// 列出归档作业身份，不读取结果帧索引或载荷。
    pub(crate) fn capability_jobs(
        project: &ProjectService,
        part: &str,
    ) -> Vec<(String, u64, String)> {
        let Ok(root) = fill_directory(project, part) else {
            return Vec::new();
        };
        for parent in root.ancestors().take(3) {
            match fs::symlink_metadata(parent) {
                Ok(metadata) if metadata.is_dir() => {}
                _ => return Vec::new(),
            }
        }
        let Ok(entries) = fs::read_dir(root) else {
            return Vec::new();
        };
        let mut jobs = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let directory = entry.path();
            let Some(ArchiveHeader {
                provenance: Ok(provenance),
                state,
            }) = read_archive_header(&directory)
            else {
                continue;
            };
            if validate_archive_provenance(project, part, &provenance).is_err() {
                continue;
            }
            let has_terminal_evidence = match recorded_archive_terminal(&provenance, &state) {
                Ok(Some(_)) => true,
                Ok(None) => archived_summary(&directory.join("run"))
                    .is_ok_and(|(_, summary, _)| summary.valid_final_state().is_some()),
                Err(_) => false,
            };
            if has_terminal_evidence {
                jobs.push((
                    provenance.asset_id,
                    provenance.mesh_revision,
                    directory.to_string_lossy().into_owned(),
                ));
            }
        }
        jobs.sort_by(|a, b| (a.1, &a.0, &a.2).cmp(&(b.1, &b.0, &b.2)));
        jobs
    }
}

struct ArchiveHeader {
    provenance: io::Result<MeshProvenance>,
    state: io::Result<JobState>,
}

fn read_archive_header(directory: &Path) -> Option<ArchiveHeader> {
    if !directory
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("run-"))
        || !fs::symlink_metadata(directory).ok()?.is_dir()
    {
        return None;
    }
    let provenance =
        read_metadata::<MeshProvenance>(&directory.join("mesh-provenance.json"), 64 * 1024);
    let state = read_metadata::<JobState>(&directory.join(JOB_STATE), 64 * 1024);
    // 终态尚未落盘的目录仍归运行中的作业所有，已落盘的损坏记录交给归档校验。
    if matches!(&state, Err(error) if error.kind() == io::ErrorKind::NotFound) {
        match &provenance {
            Ok(entry) if entry.requires_terminal_state => return None,
            Ok(_) => {}
            // 旧归档可凭摘要文件保留诊断，避免把刚创建的作业目录当成历史。
            Err(_) if has_archived_summary_evidence(directory) => {}
            Err(_) => return None,
        }
    }
    Some(ArchiveHeader { provenance, state })
}

fn has_archived_summary_evidence(directory: &Path) -> bool {
    let job = directory.join("run");
    let results = job.join("results");
    let summary = results.join("run-summary.json");
    fs::symlink_metadata(&job).is_ok_and(|metadata| metadata.is_dir())
        && fs::symlink_metadata(&results).is_ok_and(|metadata| metadata.is_dir())
        && fs::symlink_metadata(summary).is_ok_and(|metadata| metadata.is_file())
}

fn validate_archive_provenance(
    project: &ProjectService,
    part: &str,
    provenance: &MeshProvenance,
) -> io::Result<()> {
    if project.generated_volume_provenance(&provenance.asset_id)
        != Some((provenance.mesh_revision, provenance.source_digest.clone()))
        || project
            .volume_asset_import_id(&provenance.asset_id)
            .is_some_and(|owner| owner != part)
    {
        return Err(invalid(
            "The archived job does not match this part's mesh provenance.",
        ));
    }
    Ok(())
}

fn recorded_archive_terminal(
    provenance: &MeshProvenance,
    state: &io::Result<JobState>,
) -> io::Result<Option<FillStage>> {
    match state {
        Ok(state) if state.stage.is_terminal() => Ok(Some(state.stage)),
        Ok(_) => Err(invalid("The archived job has an invalid terminal state.")),
        Err(error)
            if error.kind() == io::ErrorKind::NotFound && !provenance.requires_terminal_state =>
        {
            Ok(None)
        }
        Err(_) => Err(invalid("The archived job has no readable terminal state.")),
    }
}

fn archived_result(job: &Path) -> io::Result<(FillStage, SolverResult)> {
    let result = (|| -> io::Result<_> {
        let (output, summary, status) = archived_summary(job)?;
        Ok((
            terminal_stage(&status)?,
            finalized_result(job, &output, &summary, status)?,
        ))
    })();
    result.map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            invalid("The archived job is missing its result summary or final frame.")
        } else {
            error
        }
    })
}

fn archived_summary(job: &Path) -> io::Result<(PathBuf, Summary, SolverStatus)> {
    if !fs::symlink_metadata(job)?.is_dir() {
        return Err(invalid("充填作业结果目录无效"));
    }
    let (output, summary) = read_result_summary(job)?;
    let status = summary
        .run_status()
        .filter(|_| {
            summary
                .schema
                .as_ref()
                .is_some_and(|schema| !schema.is_empty())
        })
        .ok_or_else(|| invalid("充填作业没有有效的终态摘要"))?;
    Ok((output, summary, status))
}

pub(super) fn result_progress(result: &SolverResult) -> Option<FillProgress> {
    result
        .final_time_s
        .zip(result.fill_fraction)
        .map(|(time_s, fill_fraction)| FillProgress {
            time_s,
            fill_fraction,
        })
}
