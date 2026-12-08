use std::collections::{HashMap, HashSet};
use yasomi_engine::CancellationToken;

#[derive(Clone)]
pub struct Ticket {
    pub epoch: u64,
    pub cancel: CancellationToken,
}
#[derive(Default)]
pub struct Jobs {
    epoch: u64,
    active: HashMap<String, Ticket>,
    pub cancelled: usize,
}
impl Jobs {
    pub fn retain(&mut self, visible: &HashSet<String>) {
        let before = self.active.len();
        self.active.retain(|key, ticket| {
            if visible.contains(key) {
                true
            } else {
                ticket.cancel.cancel();
                false
            }
        });
        self.cancelled += before - self.active.len();
    }
    pub fn clear(&mut self) {
        self.retain(&HashSet::new());
    }
    pub fn request(&mut self, key: &str) -> Option<Ticket> {
        if self.active.contains_key(key) {
            return None;
        }
        self.epoch += 1;
        let ticket = Ticket {
            epoch: self.epoch,
            cancel: CancellationToken::new(),
        };
        self.active.insert(key.to_owned(), ticket.clone());
        Some(ticket)
    }
    // Completed and failed jobs remain suppressed until they leave the viewport.
    pub fn publish(&self, key: &str, ticket: &Ticket, publish: impl FnOnce()) -> bool {
        if self
            .active
            .get(key)
            .is_some_and(|current| current.epoch == ticket.epoch && !current.cancel.is_cancelled())
        {
            publish();
            true
        } else {
            false
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_old_job_cannot_publish_or_suppress_rerequest() {
        let mut jobs = Jobs::default();
        let old = jobs.request("a").unwrap();
        assert!(jobs.request("a").is_none());
        jobs.retain(&HashSet::from(["b".into()]));
        assert!(old.cancel.is_cancelled());
        let new = jobs.request("a").unwrap();
        assert!(new.epoch > old.epoch);
        assert!(!jobs.publish("a", &old, || panic!("obsolete preview published")));
        let mut published = false;
        assert!(jobs.publish("a", &new, || published = true));
        assert!(published);
        assert!(jobs.request("a").is_none());
    }
    #[test]
    fn obsolete_waiter_releases_without_waiting_for_a_decode_slot() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let slots = tokio::sync::Semaphore::new(0);
            let mut jobs = Jobs::default();
            let ticket = jobs.request("a").unwrap();
            jobs.clear();
            let cancelled = tokio::select! { biased; _ = ticket.cancel.cancelled() => true, _ = slots.acquire() => false };
            assert!(cancelled);
            assert!(jobs.request("a").is_some());
        });
    }
}
