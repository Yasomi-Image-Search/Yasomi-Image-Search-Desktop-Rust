//! Only two visible previews retain animation; offscreen or superseded jobs cannot publish.
use crate::animation::Frame;
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};
pub struct Preview {
    pub frames: Vec<Frame>,
    pub position: usize,
    pub deadline: Instant,
    pub generation: u64,
}
#[derive(Default)]
pub struct Previews {
    pub items: HashMap<String, Preview>,
    pub advanced: u64,
}
impl Previews {
    pub fn retain(&mut self, visible: &HashSet<String>) {
        self.items.retain(|key, _| visible.contains(key));
    }
    pub fn insert(&mut self, key: String, frames: Vec<Frame>, generation: u64) {
        if frames.len() > 1 && (self.items.len() < 2 || self.items.contains_key(&key)) {
            self.items.insert(
                key,
                Preview {
                    frames,
                    position: 0,
                    deadline: Instant::now(),
                    generation,
                },
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn frames() -> Vec<Frame> {
        (0..2)
            .map(|p| Frame {
                width: 1,
                height: 1,
                pixels: vec![p, 0, 0, 255],
                delay: std::time::Duration::from_millis(100),
            })
            .collect()
    }
    #[test]
    fn animation_slots_are_bounded_and_offscreen_frames_are_released() {
        let mut previews = Previews::default();
        for key in ["a", "b", "c"] {
            previews.insert(key.into(), frames(), 1);
        }
        assert_eq!(previews.items.len(), 2);
        previews.retain(&HashSet::from(["b".into()]));
        assert!(!previews.items.contains_key("a"));
        previews.insert("c".into(), frames(), 2);
        assert_eq!(previews.items.len(), 2);
        assert_eq!(previews.items["c"].generation, 2);
        previews.retain(&HashSet::new());
        assert!(previews.items.is_empty());
    }
}
