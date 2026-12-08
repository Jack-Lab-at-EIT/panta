//! 导入的共用状态图。只有写入 worker 与取消请求需要原子竞争。

use std::sync::atomic::{AtomicU8, Ordering};

use super::import_states::{EventKind, State, TRANSITIONS};

#[derive(Debug)]
pub(super) struct ImportFlow(AtomicU8);

impl ImportFlow {
    pub(super) fn new(state: State) -> Self {
        Self(AtomicU8::new(state as u8))
    }

    pub(super) fn is(&self, state: State) -> bool {
        self.0.load(Ordering::Acquire) == state as u8
    }

    pub(super) fn apply(&self, state: State, event: EventKind) -> bool {
        TRANSITIONS
            .iter()
            .find(|edge| edge.from == state && edge.on == event)
            .is_some_and(|edge| {
                self.0
                    .compare_exchange(
                        state as u8,
                        edge.to as u8,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
            })
    }
}
