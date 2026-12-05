//! 来源快照、后台取消和工程修订的共用契约。

use super::{ProjectError, ProjectService, import};
use crate::fsm::open_saved_stl::ActivationCoordinator;
use panta_file_exchange::import::{ImportFormat, SourceSnapshot};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct NativeImportScope {
    activation: Arc<ActivationCoordinator>,
    generation: u64,
    revision: u64,
    cancelled: Arc<AtomicBool>,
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
}

pub(super) fn verify_source(
    source: &SourceSnapshot,
    cancelled: impl Fn() -> bool,
) -> Result<(), ProjectError> {
    let current = panta_file_exchange::import::read_source_checked(&source.path, cancelled)
        .map_err(|error| match error {
            panta_file_exchange::import::CheckedReadError::Cancelled(_) => {
                import::import_cancelled()
            }
            panta_file_exchange::import::CheckedReadError::Failed(_) => {
                ProjectError::ImportSourceChanged(source.path.display().to_string())
            }
        })?;
    if current.bytes != source.bytes {
        return Err(ProjectError::ImportSourceChanged(
            source.path.display().to_string(),
        ));
    }
    Ok(())
}

pub struct NativeImportSource {
    pub(super) scope: NativeImportScope,
    pub(super) snapshot: SourceSnapshot,
}

impl ProjectService {
    pub fn native_import_scope(&self) -> Result<NativeImportScope, ProjectError> {
        self.ensure_project_writable()?;
        Ok(NativeImportScope {
            activation: Arc::clone(&self.activation),
            generation: self.session_generation()?,
            revision: self.current()?.revision,
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }
}

impl NativeImportSource {
    pub fn read(scope: NativeImportScope, path: &Path) -> Result<Self, ProjectError> {
        let format =
            panta_file_exchange::import::detect_format(path).map_err(import::map_import_error)?;
        if !matches!(format, ImportFormat::Step | ImportFormat::Vtu) {
            return Err(ProjectError::ImportInvalidFile(path.display().to_string()));
        }
        if format == ImportFormat::Vtu
            && std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > 256 * 1024 * 1024)
        {
            return Err(ProjectError::ImportParseFailed(
                "VTU source exceeds the import limit".to_owned(),
            ));
        }
        let cancellation = scope.cancellation();
        if cancellation.is_cancelled() {
            return Err(import::import_cancelled());
        }
        let snapshot =
            panta_file_exchange::import::read_source_checked(path, || cancellation.is_cancelled())
                .map_err(|error| match error {
                    panta_file_exchange::import::CheckedReadError::Failed(error) => {
                        import::map_import_error(error)
                    }
                    panta_file_exchange::import::CheckedReadError::Cancelled(_) => {
                        import::import_cancelled()
                    }
                })?;
        Ok(Self { scope, snapshot })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.snapshot.bytes
    }
}

impl NativeImportScope {
    pub(super) fn verify(&self, service: &ProjectService) -> Result<(), ProjectError> {
        if self.cancellation().is_cancelled()
            || !Arc::ptr_eq(&self.activation, &service.activation)
            || self.generation != service.session_generation()?
            || self.revision != service.current()?.revision
        {
            return Err(ProjectError::CommandInvalid(
                "import preview has a stale project revision".to_owned(),
            ));
        }
        Ok(())
    }
}
