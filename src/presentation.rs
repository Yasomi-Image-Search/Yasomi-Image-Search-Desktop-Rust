use crate::{models::Media, storage::Preferences};
use std::{collections::HashMap, sync::Arc};
use yasomi_engine::results::{Evidence, Ordering, ResultGroup};

pub struct Presented {
    pub index: usize,
    pub media: Media,
    pub group: Arc<ResultGroup>,
}
pub type Pixels = HashMap<String, (u32, u32, Arc<Vec<u8>>)>;
pub fn provider_source(
    group: &ResultGroup,
    provider: &str,
    preferences: &Preferences,
) -> Option<yasomi_engine::Media> {
    let sources = group
        .sources
        .iter()
        .filter(|s| s.provider == provider)
        .cloned()
        .collect::<Vec<_>>();
    let mut selected = vec![ResultGroup {
        representative: sources.first()?.clone(),
        sources,
        visually_similar: group.visually_similar,
    }];
    preferences.filters.apply(&mut selected).ok()?;
    selected.pop().map(|g| g.representative)
}
fn normalized(media: &Media) -> Result<yasomi_engine::Media, String> {
    let defaults = yasomi_engine::Media::empty(
        &media.provider,
        media.id.clone(),
        media.title.clone(),
        media.source_url.clone(),
    );
    let mut value = serde_json::to_value(defaults).map_err(|e| e.to_string())?;
    let fields = serde_json::to_value(media).map_err(|e| e.to_string())?;
    value
        .as_object_mut()
        .expect("media object")
        .extend(fields.as_object().expect("media object").clone());
    serde_json::from_value(value).map_err(|e| e.to_string())
}
pub fn prepare(
    items: &[Media],
    p: &Preferences,
    query: &str,
    provider_order: &[String],
    pixels: &Pixels,
) -> Result<Vec<Presented>, String> {
    let normalized = items
        .iter()
        .map(normalized)
        .collect::<Result<Vec<_>, _>>()?;
    let mut evidence = HashMap::new();
    if p.visual_matching {
        for media in &normalized {
            let key = yasomi_engine::results::media_key(media);
            if let Some((w, h, bytes)) = pixels.get(&key)
                && let Ok(fingerprint) = yasomi_engine::results::fingerprint(media, *w, *h, bytes)
            {
                evidence.insert(
                    key,
                    Evidence {
                        sha256: None,
                        fingerprint: Some(fingerprint),
                    },
                );
            }
        }
    }
    let mut groups = yasomi_engine::results::group(normalized, &evidence, p.visual_matching)
        .map_err(|e| e.to_string())?;
    p.filters.apply(&mut groups).map_err(|e| e.to_string())?;
    let ordering = match p.result_ordering.as_str() {
        "Local relevance" => Ordering::LocalRelevance,
        "Provider order" => Ordering::ProviderOrder,
        "Newest reported day" => Ordering::NewestReportedDate,
        _ => Ordering::Balanced,
    };
    yasomi_engine::results::order(&mut groups, query, ordering, provider_order)
        .map_err(|e| e.to_string())?;
    groups
        .into_iter()
        .map(|group| {
            let index = items
                .iter()
                .position(|m| m.key() == yasomi_engine::results::media_key(&group.representative))
                .ok_or("Grouped result lost its source identity")?;
            let media = serde_json::from_value(
                serde_json::to_value(&group.representative).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok(Presented {
                index,
                media,
                group: Arc::new(group),
            })
        })
        .collect()
}

pub struct Layout {
    pub placements: Vec<crate::layout::Placement>,
    pub height: f32,
    pub width: f32,
    pub headers: Vec<(String, f32, f32)>,
}
pub fn layout(items: &[Presented], width: f32, columns: usize, mode: i32) -> Layout {
    let media = items.iter().map(|p| p.media.clone()).collect::<Vec<_>>();
    if mode == 0 {
        let (p, h) = crate::layout::masonry(&media, width, columns);
        return Layout {
            placements: p,
            height: h,
            width,
            headers: vec![],
        };
    }
    let mut providers = Vec::<String>::new();
    for item in items {
        if !providers.contains(&item.media.provider) {
            providers.push(item.media.provider.clone());
        }
    }
    let mut placements = Vec::new();
    let mut headers = Vec::new();
    let mut height = 0f32;
    for (column, provider) in providers.iter().enumerate() {
        let selected = items
            .iter()
            .enumerate()
            .filter(|(_, m)| m.media.provider == *provider)
            .collect::<Vec<_>>();
        let media = selected
            .iter()
            .map(|(_, m)| m.media.clone())
            .collect::<Vec<_>>();
        let w = if mode == 2 { 300. } else { width };
        let offset_x = if mode == 2 { column as f32 * 314. } else { 0. };
        let offset_y = if mode == 2 { 0. } else { height };
        headers.push((provider.clone(), offset_x, offset_y));
        let (group, h) = crate::layout::masonry(&media, w, if mode == 2 { 1 } else { columns });
        placements.extend(group.into_iter().map(|mut p| {
            p.index = selected[p.index].0;
            p.x += offset_x;
            p.y += offset_y + 36.;
            p
        }));
        if mode == 2 {
            height = height.max(h + 36.);
        } else {
            height += h + 50.;
        }
    }
    let content_width = if mode == 2 {
        width.max(providers.len() as f32 * 314. - 14.)
    } else {
        width
    };
    Layout {
        placements,
        height,
        width: content_width,
        headers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_filters_choose_matching_sources_without_losing_aliases_or_tab_constraints() {
        let a = Media {
            provider: "openverse".into(),
            id: "a".into(),
            author: Some("Alice".into()),
            source_url: "https://example.org/a".into(),
            original_url: Some("https://example.org/shared.jpg".into()),
            extra: std::collections::BTreeMap::from([
                ("width".into(), 1000.into()),
                ("height".into(), 600.into()),
            ]),
            ..Default::default()
        };
        let mut b = a.clone();
        b.provider = "wikimedia".into();
        b.id = "b".into();
        b.author = Some("Bob".into());
        b.source_url = "https://example.org/b".into();
        b.extra.insert("width".into(), 2000.into());
        b.extra.insert("published_at".into(), "2024-02-29".into());
        let mut c = b.clone();
        c.id = "c".into();
        c.source_url = "https://example.org/c".into();
        c.original_url = Some("https://example.org/new.jpg".into());
        c.extra.insert("published_at".into(), "2026-01-01".into());
        let p = Preferences {
            result_ordering: "Newest reported day".into(),
            filters: yasomi_engine::filters::MetadataFilters {
                min_width: Some(2000),
                author_contains: "Bob".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let groups = prepare(&[a, b, c], &p, "", &[], &HashMap::new()).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].index, 2);
        assert_eq!(groups[1].index, 1);
        assert_eq!(groups[1].group.sources.len(), 2);
        assert!(provider_source(&groups[1].group, "openverse", &p).is_none());
        assert_eq!(
            provider_source(&groups[1].group, "wikimedia", &p)
                .unwrap()
                .author
                .as_deref(),
            Some("Bob")
        );
    }
    #[test]
    fn optional_visual_matching_requires_permitted_rights_and_labels_similarity() {
        let a = Media {
            provider: "openverse".into(),
            id: "a".into(),
            source_url: "https://example.org/a".into(),
            license: Some("CC0-1.0".into()),
            ..Default::default()
        };
        let mut b = a.clone();
        b.provider = "wikimedia".into();
        b.id = "b".into();
        b.source_url = "https://example.org/b".into();
        let pixels = HashMap::from([
            (a.key(), (9, 8, Arc::new(vec![128; 9 * 8 * 4]))),
            (b.key(), (9, 8, Arc::new(vec![128; 9 * 8 * 4]))),
        ]);
        let p = Preferences {
            visual_matching: true,
            ..Default::default()
        };
        let groups = prepare(&[a.clone(), b.clone()], &p, "", &[], &pixels).unwrap();
        assert_eq!(groups.len(), 1);
        assert!(groups[0].group.visually_similar);
        b.license = None;
        assert_eq!(prepare(&[a, b], &p, "", &[], &pixels).unwrap().len(), 2);
    }
    #[test]
    fn grouping_keeps_every_source_and_maps_back_to_original_indices() {
        let mut a = Media {
            provider: "openverse".into(),
            id: "a".into(),
            title: "Moon".into(),
            source_url: "https://example.org/a".into(),
            original_url: Some("https://example.org/image.jpg".into()),
            author: Some("Alice".into()),
            ..Default::default()
        };
        a.license = Some("by".into());
        let mut b = a.clone();
        b.provider = "wikimedia".into();
        b.id = "b".into();
        b.source_url = "https://example.org/b".into();
        b.author = Some("Bob".into());
        let groups = prepare(
            &[a, b],
            &Preferences::default(),
            "moon",
            &[],
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].index, 0);
        assert_eq!(groups[0].group.sources.len(), 2);
        assert_eq!(groups[0].group.sources[1].author.as_deref(), Some("Bob"));
    }
    #[test]
    fn grouped_and_side_by_side_keep_provider_sections_separate() {
        let items = [
            Media {
                provider: "openverse".into(),
                id: "a".into(),
                source_url: "https://example.org/a".into(),
                ..Default::default()
            },
            Media {
                provider: "artic".into(),
                id: "b".into(),
                source_url: "https://example.org/b".into(),
                ..Default::default()
            },
        ];
        let prepared = prepare(&items, &Preferences::default(), "", &[], &HashMap::new()).unwrap();
        let grouped = layout(&prepared, 400., 2, 1);
        assert_eq!(grouped.headers.len(), 2);
        assert!(grouped.headers[1].2 > grouped.placements[0].y + grouped.placements[0].height);
        let side = layout(&prepared, 400., 2, 2);
        assert_eq!(side.headers.len(), 2);
        assert!(side.width > 400.);
        assert_eq!(side.placements[0].y, side.placements[1].y);
        assert!(side.placements[0].x + side.placements[0].width < side.placements[1].x);
    }
}
