//! 来源快照、后台取消和工程修订的共用契约。

use super::{ProjectError, ProjectService, import};
use crate::fsm::open_saved_stl::ActivationCoordinator;
use panta_file_exchange::import::{
    CheckedReadError, ImportFormat, ImportInput, ParsedImport, SourceSnapshot, parse,
    read_native_source_checked, verify_source_unchanged,
};
use panta_mesh::SurfaceSummary;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub struct NativeImportScope {
    activation: Arc<ActivationCoordinator>,
    project: Option<ImportProjectRevision>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImportProjectRevision {
    generation: u64,
    revision: u64,
}

#[derive(Clone)]
pub struct NativeImportCancellation(Arc<AtomicBool>);

impl NativeImportCancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl NativeImportScope {
    pub fn cancellation(&self) -> NativeImportCancellation {
        NativeImportCancellation(Arc::clone(&self.cancelled))
    }

    pub(super) fn same_request(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.cancelled, &other.cancelled)
    }
}

pub(super) fn verify_source(
    source: &SourceSnapshot,
    cancelled: impl Fn() -> bool,
) -> Result<(), ProjectError> {
    if cancelled() {
        return Err(import::import_cancelled());
    }
    verify_source_unchanged(&source.path, &source.bytes, cancelled)
        .map(|_| ())
        .map_err(|error| match error {
            CheckedReadError::Cancelled(_) => import::import_cancelled(),
            CheckedReadError::Failed(_) => {
                ProjectError::ImportSourceChanged(source.path.display().to_string())
            }
        })
}

pub(super) fn read_source_snapshot(
    path: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<SourceSnapshot, ProjectError> {
    read_native_source_checked(path, cancelled).map_err(|error| match error {
        CheckedReadError::Failed(error) => import::map_import_error(error),
        CheckedReadError::Cancelled(_) => import::import_cancelled(),
    })
}

pub(super) fn source_root(index: &Path) -> Result<PathBuf, ProjectError> {
    index
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .ok_or_else(|| ProjectError::ImportFileMissing(index.display().to_string()))
}

pub struct NativeImportSource {
    pub(super) scope: NativeImportScope,
    pub(super) snapshot: SourceSnapshot,
}

impl ProjectService {
    pub fn native_import_scope(&self) -> Result<NativeImportScope, ProjectError> {
        let scope = self.import_preview_scope()?;
        if scope.project.is_none() {
            return Err(ProjectError::NoProject);
        }
        Ok(scope)
    }

    pub(super) fn import_preview_scope(&self) -> Result<NativeImportScope, ProjectError> {
        self.ensure_project_writable()?;
        Ok(NativeImportScope {
            activation: Arc::clone(&self.activation),
            project: self.import_project_revision()?,
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }

    fn import_project_revision(&self) -> Result<Option<ImportProjectRevision>, ProjectError> {
        self.current
            .as_ref()
            .map(|project| {
                Ok(ImportProjectRevision {
                    generation: self.session_generation()?,
                    revision: project.revision,
                })
            })
            .transpose()
    }
}

impl NativeImportSource {
    pub fn read(scope: NativeImportScope, path: &Path) -> Result<Self, ProjectError> {
        let cancellation = scope.cancellation();
        let snapshot = read_source_snapshot(path, || cancellation.is_cancelled())?;
        Ok(Self { scope, snapshot })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.snapshot.bytes
    }

    pub fn format(&self) -> ImportFormat {
        self.snapshot.format()
    }

    pub(super) fn parsed_summary(
        &self,
        input: ImportInput<'_>,
    ) -> Result<SurfaceSummary, ProjectError> {
        match self.parse(input)? {
            ParsedImport::Native(summary) => Ok(summary),
            ParsedImport::Stl(_) | ParsedImport::Vtk(..) => {
                unreachable!("geometry and VTU imports require decoded input")
            }
        }
    }

    pub(super) fn parse(&self, input: ImportInput<'_>) -> Result<ParsedImport, ProjectError> {
        if self.scope.cancellation().is_cancelled() {
            return Err(import::import_cancelled());
        }
        let parsed = parse(&self.snapshot, input).map_err(import::map_import_error)?;
        if self.scope.cancellation().is_cancelled() {
            return Err(import::import_cancelled());
        }
        Ok(parsed)
    }
}

impl NativeImportScope {
    pub(super) fn verify(&self, service: &ProjectService) -> Result<(), ProjectError> {
        if self.cancellation().is_cancelled()
            || !Arc::ptr_eq(&self.activation, &service.activation)
            || self.project != service.import_project_revision()?
        {
            return Err(ProjectError::CommandInvalid(
                "import preview has a stale project revision".to_owned(),
            ));
        }
        Ok(())
    }
}
