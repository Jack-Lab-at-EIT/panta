//! 网格计算进程的 CPU 准入与回收。额度包含 Gmsh 调用线程。
use super::{POLL_INTERVAL, ProjectError, check_cancelled, failure};
use std::io;
use std::sync::atomic::AtomicBool;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};

const THREADS_ENV: &str = "PANTA_MESH_THREADS";
// 复杂 STEP 的端到端对照见任务 220。
const DEFAULT_OPENMP_THREADS: u32 = 6;

pub(super) fn configured_threads(openmp: bool, preference: u32) -> io::Result<u32> {
    select_threads(
        std::env::var(THREADS_ENV),
        openmp,
        preference,
        budget().limit,
    )
}

pub(super) fn thread_limits(openmp: bool) -> (u32, u32) {
    let limit = if openmp { budget().limit } else { 1 };
    (limit, limit.min(DEFAULT_OPENMP_THREADS))
}

fn select_threads(
    configured: Result<String, std::env::VarError>,
    openmp: bool,
    preference: u32,
    limit: u32,
) -> io::Result<u32> {
    let threads = match configured {
        Ok(value) => value.parse::<u32>().ok(),
        Err(std::env::VarError::NotPresent) if !openmp => Some(1),
        Err(std::env::VarError::NotPresent) if preference == 0 => {
            Some(limit.min(DEFAULT_OPENMP_THREADS))
        }
        Err(std::env::VarError::NotPresent) => Some(preference.min(limit)),
        Err(std::env::VarError::NotUnicode(_)) => None,
    };
    threads
        .filter(|&value| (1..=limit).contains(&value))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{THREADS_ENV} must be an integer from 1 to {limit}"),
            )
        })
}

pub(super) fn budget() -> &'static MeshCpuBudget {
    static BUDGET: OnceLock<MeshCpuBudget> = OnceLock::new();
    BUDGET.get_or_init(|| {
        let available = std::thread::available_parallelism().map_or(1, usize::from);
        let limit = available.saturating_sub(1).clamp(1, i32::MAX as usize) as u32;
        MeshCpuBudget::new(limit)
    })
}

pub(super) struct MeshCpuBudget {
    limit: u32,
    // None 表示有无法确认停止的子进程。此时拒绝启动新的网格计算。
    free: Mutex<Option<u32>>,
    changed: Condvar,
}

impl MeshCpuBudget {
    fn new(limit: u32) -> Self {
        Self {
            limit,
            free: Mutex::new(Some(limit)),
            changed: Condvar::new(),
        }
    }

    pub(super) fn reserve(
        &self,
        threads: u32,
        cancelled: &AtomicBool,
    ) -> Result<MeshCpuPermit<'_>, ProjectError> {
        if !(1..=self.limit).contains(&threads) {
            return Err(failure("mesh worker CPU budget", "invalid thread limit"));
        }
        let mut state = self.lock();
        loop {
            check_cancelled(cancelled)?;
            let free = state.as_mut().ok_or_else(|| {
                failure(
                    "mesh worker CPU budget",
                    "a previous worker could not be reaped",
                )
            })?;
            if *free >= threads {
                *free -= threads;
                return Ok(MeshCpuPermit {
                    budget: self,
                    threads,
                });
            }
            (state, _) = self
                .changed
                .wait_timeout(state, POLL_INTERVAL)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub(super) fn release(&self, threads: u32) {
        if let Some(free) = self.lock().as_mut() {
            *free += threads;
        }
        self.changed.notify_all();
    }

    pub(super) fn disable(&self) {
        *self.lock() = None;
        self.changed.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, Option<u32>> {
        self.free.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct MeshCpuPermit<'a> {
    budget: &'a MeshCpuBudget,
    threads: u32,
}

impl MeshCpuPermit<'_> {
    /// 可能仍在运行的进程交给 reaper 时，额度也一并转交。
    pub(super) fn transfer_to_reaper(self) -> u32 {
        std::mem::ManuallyDrop::new(self).threads
    }
}

impl Drop for MeshCpuPermit<'_> {
    fn drop(&mut self) {
        self.budget.release(self.threads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn openmp_caps_automatic_threads_and_keeps_explicit_overrides() -> io::Result<()> {
        let unset = || Err(std::env::VarError::NotPresent);
        assert_eq!(select_threads(unset(), true, 0, 8)?, 6);
        assert_eq!(select_threads(unset(), false, 0, 8)?, 1);
        assert_eq!(select_threads(unset(), true, 0, 4)?, 4);
        assert_eq!(select_threads(unset(), true, 0, 1)?, 1);
        assert_eq!(select_threads(unset(), true, 2, 8)?, 2);
        assert_eq!(select_threads(unset(), true, 8, 4)?, 4);
        assert_eq!(select_threads(Ok("1".to_owned()), true, 4, 8)?, 1);
        assert_eq!(select_threads(Ok("8".to_owned()), true, 4, 8)?, 8);
        assert!(select_threads(Ok("9".to_owned()), true, 4, 8).is_err());
        Ok(())
    }

    #[test]
    fn waiting_worker_cancels_and_returned_capacity_can_be_reused()
    -> Result<(), Box<dyn std::error::Error>> {
        let budget = MeshCpuBudget::new(3);
        let first_cancelled = AtomicBool::new(false);
        let first = budget.reserve(2, &first_cancelled)?;
        assert_eq!(*budget.lock(), Some(1));
        let second = budget.reserve(1, &first_cancelled)?;
        assert_eq!(*budget.lock(), Some(0));
        let waiting_cancelled = AtomicBool::new(false);
        let (finished, completion) = mpsc::channel();
        std::thread::scope(|scope| -> Result<(), mpsc::RecvTimeoutError> {
            scope.spawn(|| {
                let result = budget.reserve(2, &waiting_cancelled);
                let _ = finished.send(matches!(result, Err(ProjectError::VolumeMeshCancelled)));
            });
            let still_waiting = completion.recv_timeout(Duration::from_millis(50));
            waiting_cancelled.store(true, Ordering::Release);
            assert!(matches!(
                still_waiting,
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            assert!(completion.recv_timeout(Duration::from_secs(2))?);
            Ok(())
        })?;
        drop(first);
        assert_eq!(*budget.lock(), Some(2));
        drop(second);
        assert_eq!(*budget.lock(), Some(3));
        Ok(())
    }
}
