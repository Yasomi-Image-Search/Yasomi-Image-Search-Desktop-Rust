use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Default)]
pub struct Gate {
    state: AtomicU8,
    pub test_release: tokio::sync::Notify,
}
impl Gate {
    pub fn begin_load(&self) -> bool {
        [0, 3].into_iter().any(|from| {
            self.state
                .compare_exchange(from, 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        })
    }
    pub fn is_ready(&self) -> bool {
        self.state.load(Ordering::SeqCst) == 2
    }
    pub fn begin_restore(&self) -> bool {
        self.state
            .compare_exchange(2, 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }
    pub fn ready(&self) {
        self.state.store(2, Ordering::SeqCst);
    }
    pub fn fail(&self) {
        self.state.store(3, Ordering::SeqCst);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pending_or_failed_policy_cannot_authorize_effects_and_retry_is_explicit() {
        let gate = Gate::default();
        let mut history_writes = 0;
        assert!(gate.begin_load());
        assert!(!gate.begin_load());
        if gate.is_ready() {
            history_writes += 1;
        }
        gate.fail();
        if gate.is_ready() {
            history_writes += 1;
        }
        assert_eq!(history_writes, 0);
        assert!(gate.begin_load());
        gate.ready();
        assert!(gate.is_ready());
        assert!(!gate.begin_load());
        assert!(gate.begin_restore());
        assert!(!gate.is_ready());
        assert!(!gate.begin_restore());
        gate.ready();
        assert!(gate.is_ready());
    }
}
