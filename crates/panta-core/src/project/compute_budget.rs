//! CPU 额度覆盖当前进程计算及其受控网格子进程。
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// 将 0 表示的 Auto 档转换为实际偏好，并限制显式档位到后端上限。
pub(super) fn resolve_thread_preference(preference: u32, maximum: u32, automatic: u32) -> u32 {
    if preference == 0 {
        automatic.min(maximum)
    } else {
        preference.min(maximum)
    }
}

pub(super) fn budget() -> &'static ComputeBudget {
    static BUDGET: OnceLock<ComputeBudget> = OnceLock::new();
    BUDGET.get_or_init(|| {
        let available = std::thread::available_parallelism().map_or(1, usize::from);
        let limit = available.saturating_sub(1).clamp(1, i32::MAX as usize) as u32;
        ComputeBudget::new(limit)
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum AdmissionError {
    Cancelled,
    InvalidThreads,
    Disabled,
}

impl std::fmt::Display for AdmissionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Cancelled => "CPU reservation cancelled",
            Self::InvalidThreads => "invalid CPU thread limit",
            Self::Disabled => "previous mesh worker could not be reaped",
        })
    }
}

impl std::error::Error for AdmissionError {}

pub(super) struct ComputeBudget {
    limit: u32,
    // 无法确认子进程退出时停止分配，避免重复使用其额度。
    state: Mutex<BudgetState>,
    changed: Condvar,
}

struct BudgetState {
    free: Option<u32>,
    next_ticket: u64,
    waiters: VecDeque<u64>,
}

impl ComputeBudget {
    fn new(limit: u32) -> Self {
        Self {
            limit,
            state: Mutex::new(BudgetState {
                free: Some(limit),
                next_ticket: 0,
                waiters: VecDeque::new(),
            }),
            changed: Condvar::new(),
        }
    }

    pub(super) fn limit(&self) -> u32 {
        self.limit
    }

    /// 阻塞到满足最小额度或取消。网格 worker 以相同最小值和最大值预约。
    pub(super) fn reserve(
        &self,
        min: u32,
        max: u32,
        cancelled: impl Fn() -> bool,
    ) -> Result<ComputePermit<'_>, AdmissionError> {
        if min == 0 || min > max || max > self.limit {
            return Err(AdmissionError::InvalidThreads);
        }

        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ticket = state.next_ticket;
        state.next_ticket = ticket.wrapping_add(1);
        state.waiters.push_back(ticket);
        loop {
            let error = if cancelled() {
                Some(AdmissionError::Cancelled)
            } else if state.free.is_none() {
                Some(AdmissionError::Disabled)
            } else {
                None
            };
            if let Some(error) = error {
                state.waiters.retain(|&waiting| waiting != ticket);
                self.changed.notify_all();
                return Err(error);
            }
            if state.waiters.front() == Some(&ticket)
                && let Some(free) = state.free
                && free >= min
            {
                let threads = free.min(max);
                state.free = Some(free - threads);
                state.waiters.pop_front();
                self.changed.notify_all();
                return Ok(ComputePermit {
                    budget: self,
                    threads,
                });
            }
            (state, _) = self
                .changed
                .wait_timeout(state, CANCEL_POLL_INTERVAL)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    pub(super) fn release(&self, threads: u32) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(free) = &mut state.free {
            *free += threads;
        }
        self.changed.notify_all();
    }

    pub(super) fn disable(&self) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .free = None;
        self.changed.notify_all();
    }
}

pub(super) struct ComputePermit<'a> {
    budget: &'a ComputeBudget,
    threads: u32,
}

impl ComputePermit<'_> {
    pub(super) fn threads(&self) -> u32 {
        self.threads
    }

    /// 交给回收器的子进程在确认退出前继续占用额度。
    pub(super) fn transfer_to_reaper(self) -> u32 {
        std::mem::ManuallyDrop::new(self).threads
    }
}

impl Drop for ComputePermit<'_> {
    fn drop(&mut self) {
        self.budget.release(self.threads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;

    #[test]
    fn thread_preference_uses_auto_and_explicit_caps_consistently() {
        assert_eq!(resolve_thread_preference(0, 8, 6), 6);
        assert_eq!(resolve_thread_preference(0, 4, 6), 4);
        assert_eq!(resolve_thread_preference(3, 8, 6), 3);
        assert_eq!(resolve_thread_preference(8, 4, 6), 4);
    }

    #[test]
    fn exact_worker_and_elastic_computation_share_capacity()
    -> Result<(), Box<dyn std::error::Error>> {
        let budget = ComputeBudget::new(3);
        let worker = budget.reserve(2, 2, || false)?;
        let elastic = budget.reserve(1, 3, || false)?;
        assert_eq!(worker.threads(), 2);
        assert_eq!(elastic.threads(), 1);

        let cancelled = AtomicBool::new(false);
        let (finished, completion) = mpsc::channel();
        std::thread::scope(|scope| -> Result<(), mpsc::RecvTimeoutError> {
            scope.spawn(|| {
                let result = budget.reserve(2, 2, || cancelled.load(Ordering::Acquire));
                let _ = finished.send(matches!(result, Err(AdmissionError::Cancelled)));
            });
            let waiting = completion.recv_timeout(Duration::from_millis(50));
            cancelled.store(true, Ordering::Release);
            assert_eq!(waiting, Err(mpsc::RecvTimeoutError::Timeout));
            assert!(completion.recv_timeout(Duration::from_secs(2))?);
            Ok(())
        })?;

        drop(elastic);
        budget.release(worker.transfer_to_reaper());
        assert_eq!(budget.reserve(3, 3, || false)?.threads(), 3);
        budget.disable();
        assert!(matches!(
            budget.reserve(1, 1, || false),
            Err(AdmissionError::Disabled)
        ));
        Ok(())
    }
    #[test]
    fn queued_worker_cannot_be_overtaken_by_smaller_requests()
    -> Result<(), Box<dyn std::error::Error>> {
        let budget = ComputeBudget::new(3);
        let occupied = budget.reserve(2, 2, || false)?;
        std::thread::scope(|scope| {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            let exact = scope.spawn({
                let budget = &budget;
                move || budget.reserve(3, 3, || std::time::Instant::now() >= deadline)
            });
            let wait_deadline = std::time::Instant::now() + Duration::from_secs(1);
            let is_queued = loop {
                if !budget
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .waiters
                    .is_empty()
                {
                    break true;
                }
                if std::time::Instant::now() >= wait_deadline {
                    break false;
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            let smaller_deadline = std::time::Instant::now() + Duration::from_millis(50);
            let smaller = budget.reserve(1, 1, || std::time::Instant::now() >= smaller_deadline);
            drop(occupied);
            let exact = exact
                .join()
                .map_err(|_| "budget fixture worker panicked")??;
            assert!(is_queued);
            assert!(matches!(smaller, Err(AdmissionError::Cancelled)));
            assert_eq!(exact.threads(), 3);
            Ok(())
        })
    }
}
