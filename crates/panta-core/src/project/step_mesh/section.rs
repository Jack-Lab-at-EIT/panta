//! 一个工程视口持有一个体网格快照及一个可替换的切片请求。
use super::{StepMeshSource, invalid};
use crate::execution::Executor;
use crate::project::{ProjectError, ProjectService};
use panta_mesh::{TetMesh, TetSection, section_tet_mesh};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};

#[derive(Debug)]
pub struct StepMeshSectionCompletion {
    pub request: u64,
    pub mesh_asset_id: String,
    pub mesh_revision: u64,
    pub section: Result<TetSection, ProjectError>,
}

#[derive(Debug)]
struct SelectedMesh {
    selection: u64,
    source: Arc<StepMeshSource>,
    snapshot: Option<Arc<TetMesh>>,
}

impl SelectedMesh {
    fn complete(
        &self,
        request: u64,
        section: Result<TetSection, ProjectError>,
    ) -> StepMeshSectionCompletion {
        StepMeshSectionCompletion {
            request,
            mesh_asset_id: self.source.record.id.clone(),
            mesh_revision: self.source.record.revision,
            section,
        }
    }
}

#[derive(Debug)]
struct SectionRequest {
    id: u64,
    normal: [f64; 3],
    fraction: f64,
}

type WorkerResult = Result<(Arc<TetMesh>, Result<TetSection, ProjectError>), ProjectError>;

#[derive(Debug)]
struct RunningSection {
    selection: u64,
    request: u64,
    cancelled: Arc<AtomicBool>,
    receiver: Option<Receiver<WorkerResult>>,
    finished: Receiver<()>,
}

impl RunningSection {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    fn retire(&mut self) {
        self.cancel();
        // 去掉结果通道，避免宿主停止轮询后仍持有排队的网格。
        self.receiver = None;
    }
}

impl Drop for RunningSection {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Debug, Default)]
pub(in crate::project) struct StepMeshSections {
    last_request: u64,
    selected: Option<SelectedMesh>,
    pending: Option<SectionRequest>,
    running: Option<RunningSection>,
}

impl StepMeshSections {
    fn poll(&mut self, executor: &Executor) -> Option<StepMeshSectionCompletion> {
        if let Some(job) = self.running.take() {
            if matches!(job.finished.try_recv(), Err(TryRecvError::Empty)) {
                self.running = Some(job);
                return None;
            }
            if let Some(receiver) = &job.receiver
                && let Some(selected) = self
                    .selected
                    .as_mut()
                    .filter(|selected| selected.selection == job.selection)
            {
                let result = receiver.try_recv().unwrap_or_else(|_| {
                    Err(ProjectError::Io(
                        "STEP section worker disconnected".to_owned(),
                    ))
                });
                match result {
                    Ok((mesh, section)) => {
                        // 拖动期间已加载的同修订快照可复用，旧平面结果则丢弃。
                        selected.snapshot = Some(mesh);
                        if self.pending.is_none() {
                            return Some(selected.complete(job.request, section));
                        }
                    }
                    Err(error) => {
                        let request = self
                            .pending
                            .take()
                            .map_or(job.request, |pending| pending.id);
                        return Some(selected.complete(request, Err(error)));
                    }
                }
            }
        }

        let request = self.pending.take()?;
        let selected = self.selected.as_ref()?;
        let source = Arc::clone(&selected.source);
        let snapshot = selected.snapshot.clone();
        let (sender, receiver) = mpsc::channel();
        let (worker, finished) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let SectionRequest {
            id,
            normal,
            fraction,
        } = request;
        let submitted = executor.submit(move || {
            // 执行结束或 unwind 都会断开完成通道。释放选择后仍用它等待槽位。
            let _worker = worker;
            let mesh = match snapshot {
                Some(mesh) => Ok(mesh),
                None => source.read().map(Arc::new),
            };
            let result = mesh.map(|mesh| {
                let section = section_tet_mesh(&mesh, normal, fraction, || {
                    worker_cancelled.load(Ordering::Acquire)
                })
                .map_err(ProjectError::CommandInvalid);
                (mesh, section)
            });
            let _ = sender.send(result);
        });
        if let Err(error) = submitted {
            return Some(selected.complete(
                id,
                Err(ProjectError::Io(format!("start STEP section: {error}"))),
            ));
        }
        self.running = Some(RunningSection {
            selection: selected.selection,
            request: id,
            cancelled,
            receiver: Some(receiver),
            finished,
        });
        None
    }
}

impl ProjectService {
    /// 替换待算平面。首次选择新资产时记录读取条件，文件仅由后台作业打开。
    /// 编号在服务实例内递增。调用方轮询直到收到该编号、替换请求或释放切片。
    pub fn request_generated_step_mesh_section(
        &mut self,
        asset_id: &str,
        normal: [f64; 3],
        fraction: f64,
    ) -> Result<u64, ProjectError> {
        let id = self
            .step_mesh_sections
            .last_request
            .checked_add(1)
            .ok_or_else(|| invalid("STEP section request exhausted"))?;
        let matches_selection = self
            .step_mesh_sections
            .selected
            .as_ref()
            .is_some_and(|selected| selected.source.record.id == asset_id);
        if !matches_selection {
            let source = self.generated_step_mesh_source(asset_id)?;
            self.step_mesh_sections.selected = Some(SelectedMesh {
                selection: id,
                source: Arc::new(source),
                snapshot: None,
            });
        }
        let sections = &mut self.step_mesh_sections;
        if let Some(running) = &mut sections.running {
            if matches_selection {
                running.cancel();
            } else {
                running.retire();
            }
        }
        sections.last_request = id;
        sections.pending = Some(SectionRequest {
            id,
            normal,
            fraction,
        });
        Ok(id)
    }

    /// 拉取最新结果并推进后台队列。过期工程、修订或请求的结果不会交付。
    pub fn poll_generated_step_mesh_section(&mut self) -> Option<StepMeshSectionCompletion> {
        self.step_mesh_sections.poll(&self.execution.reads)
    }

    /// 释放选择和待算请求。在途作业退出前仍占一个槽位，避免反复切换堆积作业。
    pub fn release_generated_step_mesh_section(&mut self) {
        let sections = &mut self.step_mesh_sections;
        sections.selected = None;
        sections.pending = None;
        if let Some(running) = &mut sections.running {
            running.retire();
        }
    }
}

#[cfg(test)]
mod tests;
