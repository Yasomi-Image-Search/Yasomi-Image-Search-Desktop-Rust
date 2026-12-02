use crate::models::Media;

#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Assign each image to the shortest column. Coordinates remain stable while scrolling.
pub fn masonry(items: &[Media], width: f32, columns: usize) -> (Vec<Placement>, f32) {
    let gap = 14.;
    let columns = columns
        .clamp(1, 8)
        .min(((width + gap) / (100. + gap)).floor().max(1.) as usize);
    let card_width = ((width - gap * (columns - 1) as f32) / columns as f32).max(100.);
    let mut bottoms = vec![0f32; columns];
    let mut placements = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let column = bottoms
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap_or(0);
        let ratio = match (
            item.extra.get("width").and_then(|v| v.as_f64()),
            item.extra.get("height").and_then(|v| v.as_f64()),
        ) {
            (Some(w), Some(h)) if w > 0. && h > 0. => (w / h) as f32,
            _ => 1.2,
        };
        let height = (card_width / ratio).clamp(120., 420.) + 84.;
        placements.push(Placement {
            index,
            x: column as f32 * (card_width + gap),
            y: bottoms[column],
            width: card_width,
            height,
        });
        bottoms[column] += height + gap;
    }
    let total = bottoms.into_iter().fold(0., f32::max);
    (placements, total)
}

pub fn visible(p: Placement, top: f32, height: f32) -> bool {
    p.y + p.height >= top - 300. && p.y <= top + height + 300.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortest_column_layout_preserves_ratios_and_has_no_overlap() {
        let mut items = vec![Media::default(); 6];
        for (i, m) in items.iter_mut().enumerate() {
            m.extra.insert(
                "width".into(),
                serde_json::json!(if i % 2 == 0 { 400 } else { 900 }),
            );
            m.extra.insert("height".into(), serde_json::json!(600));
        }
        let (p, h) = masonry(&items, 900., 3);
        assert_eq!(p.len(), 6);
        assert!(p[0].height > p[1].height);
        assert!(h > 0.);
        for (a, b) in p.iter().flat_map(|a| {
            p.iter()
                .filter(move |b| a.index != b.index)
                .map(move |b| (a, b))
        }) {
            assert!(
                a.x + a.width <= b.x + 0.1
                    || b.x + b.width <= a.x + 0.1
                    || a.y + a.height <= b.y + 0.1
                    || b.y + b.height <= a.y + 0.1
            );
        }
    }
    #[test]
    fn viewport_excludes_distant_cards() {
        let p = Placement {
            index: 0,
            x: 0.,
            y: 10000.,
            width: 100.,
            height: 100.,
        };
        assert!(!visible(p, 0., 600.));
        assert!(visible(p, 9900., 600.));
    }
    #[test]
    fn preferred_columns_cannot_overflow_a_narrow_viewport() {
        let (items, _) = masonry(&vec![Media::default(); 12], 260., 6);
        assert!(items.iter().all(|p| p.x + p.width <= 260.1));
    }
}
