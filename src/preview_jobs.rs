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
    failed: HashSet<String>,
    pub cancelled: usize,
}
impl Jobs {
    pub fn active_count(&self) -> usize {
        self.active.len()
    }
    pub fn retain(&mut self, visible: &HashSet<String>) {
        self.failed.retain(|key| visible.contains(key));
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
    pub fn failed_keys(&self) -> &HashSet<String> {
        &self.failed
    }
    pub fn mark_failed(&mut self, key: &str, ticket: &Ticket) -> bool {
        if self.publish(key, ticket, || {}) {
            self.failed.insert(key.to_owned());
            true
        } else {
            false
        }
    }
    pub fn retry(&mut self, key: &str) -> bool {
        if !self.failed.remove(key) {
            return false;
        }
        if let Some(ticket) = self.active.remove(key) {
            ticket.cancel.cancel();
        }
        true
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
    fn failed_preview_can_be_retried_without_reusing_its_ticket() {
        let mut jobs = Jobs::default();
        let old = jobs.request("preview").unwrap();
        assert!(jobs.mark_failed("preview", &old));
        assert!(jobs.failed_keys().contains("preview"));
        assert!(jobs.retry("preview"));
        let fresh = jobs.request("preview").unwrap();
        assert!(!jobs.mark_failed("preview", &old));
        assert!(!jobs.failed_keys().contains("preview"));
        assert!(jobs.publish("preview", &fresh, || {}));
    }
    #[test]
    fn obsolete_waiter_releases_without_waiting_for_a_decode_slot() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let slots = std::sync::Arc::new(tokio::sync::Semaphore::new(0));
            let mut jobs = Jobs::default();
            let ticket = jobs.request("a").unwrap();
            let queued = std::sync::Arc::new(tokio::sync::Notify::new());
            let worker_slots = slots.clone();
            let worker_queued = queued.clone();
            let cancelled_ticket = ticket.clone();
            let worker = tokio::spawn(async move {
                worker_queued.notify_one();
                tokio::select! { biased; _ = cancelled_ticket.cancel.cancelled() => true, _ = worker_slots.acquire() => false }
            });
            queued.notified().await;
            jobs.clear();
            assert!(tokio::time::timeout(std::time::Duration::from_secs(1),worker).await.unwrap().unwrap());
            let fresh = jobs.request("a").unwrap();
            slots.add_permits(1);
            let permit = tokio::select! { biased; _=fresh.cancel.cancelled()=>panic!("fresh request was cancelled"), p=slots.acquire()=>p.unwrap() };
            drop(permit);
            assert!(!jobs.publish("a",&ticket,||panic!("old queued request replaced new request")));
            assert!(jobs.publish("a",&fresh,||{}));
        });
    }
}
