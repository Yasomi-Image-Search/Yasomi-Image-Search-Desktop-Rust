use crate::models::Media;
use std::collections::BTreeMap;

// Every native adapter currently requests at most 50 records per page. Retain one
// bounded page per provider; previous pages are explicitly fetched again.
pub const PAGE_RECORDS: usize = 60;
#[derive(Default)]
pub struct Window {
    pub page: u32,
    pub next: Option<u32>,
    pub failed: Option<u32>,
    pub error: String,
    pub busy: bool,
    pub requests: u32,
    epoch: u64,
    items: Vec<Media>,
}
#[derive(Default)]
pub struct Browser {
    pub query: String,
    pub windows: BTreeMap<String, Window>,
    pub safe_only: bool,
    pub include_unrated_archives: bool,
    pub excluded_tags: Vec<String>,
    epoch: u64,
}
impl Browser {
    pub fn owns(&self, provider: &str, epoch: u64) -> bool {
        self.windows
            .get(provider)
            .is_some_and(|window| window.busy && window.epoch == epoch)
    }
    pub fn new(query: String, safe_only: bool, excluded_tags: Vec<String>) -> Self {
        Self {
            query,
            safe_only,
            excluded_tags,
            ..Default::default()
        }
    }
    pub fn begin(&mut self, provider: &str, page: u32) -> Option<u64> {
        let window = self.windows.entry(provider.to_owned()).or_default();
        if window.busy || page == 0 {
            return None;
        }
        self.epoch += 1;
        window.epoch = self.epoch;
        window.busy = true;
        window.requests += 1;
        window.error.clear();
        Some(window.epoch)
    }
    pub fn complete(
        &mut self,
        provider: &str,
        page: u32,
        epoch: u64,
        result: Result<(Vec<Media>, Option<u32>), String>,
    ) -> bool {
        let Some(window) = self.windows.get_mut(provider) else {
            return false;
        };
        if window.epoch != epoch || !window.busy {
            return false;
        }
        window.busy = false;
        match result {
            Ok((items, next)) => {
                let mut keys = std::collections::HashSet::new();
                window.items = items
                    .into_iter()
                    .filter(|m| m.provider == provider && keys.insert(m.key()))
                    .take(PAGE_RECORDS)
                    .collect();
                window.page = page;
                window.next = next.filter(|&n| n > page && n <= 500);
                window.failed = None;
            }
            Err(error) => {
                window.failed = Some(page);
                window.error = error;
            }
        }
        true
    }
    pub fn items(&self) -> Vec<Media> {
        self.windows
            .values()
            .flat_map(|w| w.items.iter().cloned())
            .collect()
    }
    pub fn busy(&self) -> bool {
        self.windows.values().any(|w| w.busy)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn page(provider: &str, number: u32) -> Vec<Media> {
        (0..60)
            .map(|id| Media {
                provider: provider.into(),
                id: format!("{number}-{id}"),
                ..Default::default()
            })
            .collect()
    }
    #[test]
    fn late_provider_keeps_its_page_after_fast_sources_fill_old_global_cap() {
        let mut b = Browser::default();
        for id in ["a", "b", "c", "late"] {
            let epoch = b.begin(id, 1).unwrap();
            assert!(b.complete(id, 1, epoch, Ok((page(id, 1), Some(2)))));
        }
        assert_eq!(b.items().len(), 240);
        assert_eq!(
            b.items().iter().filter(|m| m.provider == "late").count(),
            60
        );
        for n in 2..40 {
            let epoch = b.begin("a", n).unwrap();
            b.complete("a", n, epoch, Ok((page("a", n), Some(n + 1))));
            assert_eq!(b.items().len(), 240);
        }
        assert_eq!(b.windows["late"].next, Some(2));
        let epoch = b.begin("a", 38).unwrap();
        b.complete("a", 38, epoch, Ok((page("a", 38), Some(39))));
        assert_eq!(b.windows["a"].page, 38);
    }
    #[test]
    fn failed_page_retry_preserves_other_sources_and_rejects_late_completion() {
        let mut b = Browser::default();
        for id in ["a", "b"] {
            let e = b.begin(id, 1).unwrap();
            b.complete(id, 1, e, Ok((page(id, 1), Some(2))));
        }
        let old = b.begin("a", 2).unwrap();
        b.complete("a", 2, old, Err("offline".into()));
        assert_eq!(b.windows["a"].failed, Some(2));
        assert_eq!(b.windows["a"].page, 1);
        let retry = b.begin("a", 2).unwrap();
        assert!(!b.complete("a", 2, old, Ok((page("a", 99), None))));
        b.complete("a", 2, retry, Ok((page("a", 2), Some(3))));
        assert_eq!(b.windows["b"].items[0].id, "1-0");
        assert_eq!(b.windows["b"].next, Some(2));
        assert_eq!(b.windows["a"].page, 2);
        assert_eq!(b.windows["a"].next, Some(3));
    }
}
