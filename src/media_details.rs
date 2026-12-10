use crate::models::Media;

fn bounded(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}

pub fn creator_url(media: &Media) -> Option<String> {
    media
        .extra
        .get("author_url")
        .and_then(crate::public_media::public_link)
        .map(str::to_owned)
}

/// Display only documented public values; never dump the transport JSON envelope.
pub fn reported(media: &Media) -> String {
    let mut lines = Vec::new();
    if let (Some(width), Some(height)) = (
        media.extra.get("width").and_then(|v| v.as_u64()),
        media.extra.get("height").and_then(|v| v.as_u64()),
    ) && width > 0
        && height > 0
    {
        lines.push(format!("Reported dimensions: {width} × {height} px"));
    }
    for (field, label, max) in [
        ("format", "Format", 64),
        ("media_type", "Type", 64),
        ("rating", "Rating", 64),
        ("published_at", "Reported publication", 128),
    ] {
        if let Some(value) = media
            .extra
            .get(field)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            lines.push(format!("{label}: {}", bounded(value, max)));
        }
    }
    if let Some(bytes) = media.extra.get("file_size").and_then(|v| v.as_u64()) {
        lines.push(format!("Reported file size: {bytes} bytes"));
    }
    if let Some(tags) = media.extra.get("tags").and_then(|v| v.as_array()) {
        let text = tags
            .iter()
            .filter_map(|v| v.as_str())
            .take(32)
            .map(|s| bounded(s, 80))
            .collect::<Vec<_>>()
            .join(", ");
        if !text.is_empty() {
            lines.push(format!(
                "Tags{}: {text}",
                if tags.len() > 32 { " (first 32)" } else { "" }
            ));
        }
    }
    if let Some(fields) = media.extra.get("metadata").and_then(|v| v.as_object()) {
        let reviewed: &[(&str, &str)] = match media.provider.as_str() {
            "met" | "artic" => &[("artwork_date", "Artwork date")],
            "nasa" => &[
                ("creation_date", "Reported creation"),
                ("publisher_center", "Publisher center"),
            ],
            "lemmy" => &[("posted_by", "Posted by")],
            _ => &[],
        };
        for (field, label) in reviewed {
            if let Some(value) = fields.get(*field).and_then(|v| v.as_str()) {
                lines.push(format!("{label}: {}", bounded(value, 512)));
            }
        }
    }
    if let Some(description) = media
        .extra
        .get("description")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        lines.push(format!("Description: {}", bounded(description, 4096)));
    }
    if lines.is_empty() {
        "No additional reported metadata.".into()
    } else {
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_details_are_bounded_and_unknown_or_credential_fields_are_never_dumped() {
        let mut media = Media {
            provider: "nasa".into(),
            ..Default::default()
        };
        media.extra=serde_json::from_value(serde_json::json!({"width":1024,"height":768,"file_size":1234,"format":"jpeg","published_at":"2020-01-01","tags":["moon"],"description":"x".repeat(9000),"access_token":"PRIVATE_SECRET","metadata":{"refresh_token":"PRIVATE_SECRET","publisher_center":"JPL","posted_by":"WRONG_PROVIDER_FIELD"}})).unwrap();
        let text = reported(&media);
        assert!(text.contains("1024 × 768"));
        assert!(text.contains("1234 bytes"));
        assert!(text.contains("Tags: moon"));
        assert!(text.contains("Publisher center: JPL"));
        assert!(text.len() < 5000);
        assert!(!text.contains("PRIVATE_SECRET"));
        assert!(!text.contains("WRONG_PROVIDER_FIELD"));
        for url in [
            "file:///private",
            "https://127.0.0.1/creator",
            "https://user:password@example.org/artist",
            "https://example.org/artist?access_token=PRIVATE_SECRET",
        ] {
            media.extra.insert("author_url".into(), url.into());
            assert!(creator_url(&media).is_none());
        }
        media
            .extra
            .insert("author_url".into(), "https://example.org/artist".into());
        assert_eq!(
            creator_url(&media).as_deref(),
            Some("https://example.org/artist")
        );
    }
}
