use crate::models::{Media, public_https};

pub fn urls(media: &Media) -> Vec<String> {
    let mut urls = Vec::new();
    if let Some(first) = media.original_url.as_ref().or(media.preview_url.as_ref())
        && public_https(first).is_ok()
    {
        urls.push(first.clone());
    }
    // The pinned Met adapter preserves its documented additionalImages array.
    // Other providers have no normalized multi-image contract yet.
    if media.provider == "met"
        && media
            .license
            .as_deref()
            .is_some_and(yasomi_engine::providers::reusable_license)
        && let Some(additional) = media
            .extra
            .get("metadata")
            .and_then(|m| m.get("additional_images"))
            .and_then(|m| m.as_array())
    {
        for value in additional.iter().take(32) {
            if let Some(url) = value.as_str()
                && public_https(url).is_ok()
                && !urls.iter().any(|u| u == url)
            {
                urls.push(url.to_owned());
            }
        }
    }
    urls
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_reviewed_normalized_met_images_are_navigable_and_urls_are_bounded() {
        let mut media = Media {
            provider: "met".into(),
            original_url: Some("https://images.metmuseum.org/main.jpg".into()),
            download_allowed: true,
            license: Some("CC0-1.0".into()),
            ..Default::default()
        };
        media.extra.insert("metadata".into(),serde_json::json!({"additional_images":["https://images.metmuseum.org/other.jpg","file:///private","https://images.metmuseum.org/main.jpg"]}));
        assert_eq!(urls(&media).len(), 2);
        media.provider = "giphy".into();
        assert_eq!(urls(&media).len(), 1);
        media.provider = "met".into();
        media.download_allowed = false;
        assert_eq!(urls(&media).len(), 2);
        media.license = Some("All rights reserved".into());
        assert_eq!(urls(&media).len(), 1);
        media.license = Some("CC0-1.0".into());
        media.download_allowed = true;
        media.extra.insert("metadata".into(),serde_json::json!({"additional_images":(0..100).map(|n|format!("https://images.metmuseum.org/{n}.jpg")).collect::<Vec<_>>()}));
        assert_eq!(urls(&media).len(), 33);
    }
}
