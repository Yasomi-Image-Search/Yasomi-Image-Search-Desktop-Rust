use crate::models::{Media, public_https};
use serde_json::Value;

fn text(value: &Value, limit: usize, nullable: bool) -> bool {
    (nullable && value.is_null())
        || value
            .as_str()
            .is_some_and(|s| s.len() <= limit && !s.contains('\0'))
}
fn url(value: &Value, nullable: bool) -> bool {
    (nullable && value.is_null())
        || value.as_str().is_some_and(|s| {
            s.len() <= 8192
                && !s.chars().any(char::is_control)
                && public_https(s).is_ok_and(|parsed| {
                    !parsed.query_pairs().any(|(key, _)| {
                        [
                            "access_token",
                            "refresh_token",
                            "id_token",
                            "client_secret",
                            "password",
                            "api_key",
                            "apikey",
                            "authorization",
                            "session_cookie",
                        ]
                        .contains(&key.to_ascii_lowercase().as_str())
                    })
                })
        })
}
fn unsigned(value: &Value, max: u64, positive: bool) -> bool {
    value.is_null()
        || value
            .as_u64()
            .is_some_and(|n| n <= max && (!positive || n > 0))
}
pub fn public_link(value: &Value) -> Option<&str> {
    if url(value, false) {
        value.as_str()
    } else {
        None
    }
}
fn metadata(provider: &str, value: &Value) -> bool {
    let Some(fields) = value.as_object() else {
        return false;
    };
    fields.len() <= 16
        && fields
            .iter()
            .all(|(key, value)| match (provider, key.as_str()) {
                ("openverse", "license_url")
                | ("safebooru" | "wallhaven" | "yandere" | "konachan", "artist_source_url")
                | ("lemmy", "poster_url") => url(value, false),
                ("met" | "artic", "artwork_date") => text(value, 1024, false),
                ("nasa", "publisher_center") | ("lemmy", "posted_by") => text(value, 2048, false),
                ("nasa", "creation_date") => text(value, 128, false),
                ("yandere" | "konachan", "published_unix_seconds") => {
                    value.as_u64().is_some_and(|n| n <= 253402300799)
                }
                ("yandere" | "konachan", "provider_md5") | ("safebooru", "provider_hash") => {
                    value.as_str().is_some_and(|s| {
                        matches!(s.len(), 32 | 40 | 64) && s.chars().all(|c| c.is_ascii_hexdigit())
                    })
                }
                ("met", "additional_images") => value.as_array().is_some_and(|images| {
                    images.len() <= 128 && images.iter().all(|image| url(image, false))
                }),
                _ => false,
            })
}

/// A library record is a reviewed public schema, not an arbitrary JSON envelope.
/// The transport model remains forward-readable; persistence rejects new fields
/// until their public meaning and bounds have been reviewed.
pub fn validate(media: &Media) -> Result<(), String> {
    if !yasomi_engine::providers::registry()
        .iter()
        .any(|p| p.id == media.provider && p.policy.store_public_metadata)
        || media.id.is_empty()
        || media.id.len() > 256
        || media.id.chars().any(char::is_control)
        || media.title.len() > 8192
        || media.title.contains('\0')
        || media
            .author
            .as_ref()
            .is_some_and(|s| s.len() > 2048 || s.contains('\0'))
        || media
            .license
            .as_ref()
            .is_some_and(|s| s.len() > 1024 || s.contains('\0'))
        || media
            .attribution
            .as_ref()
            .is_some_and(|s| s.len() > 16384 || s.contains('\0'))
        || !url(&Value::String(media.source_url.clone()), false)
        || [&media.preview_url, &media.original_url]
            .into_iter()
            .flatten()
            .any(|s| !url(&Value::String(s.clone()), false))
    {
        return Err("Unsupported, oversized or non-public saved media record".into());
    }
    for (key, value) in &media.extra {
        let valid = match key.as_str() {
            "description" => text(value, 65536, true),
            "author_url" => url(value, true),
            "width" | "height" => unsigned(value, 1_000_000, true),
            "file_size" => unsigned(value, 1024 * 1024 * 1024 * 1024, false),
            "format" => text(value, 64, true),
            "media_type" => value
                .as_str()
                .is_some_and(|s| matches!(s, "image" | "gif" | "video" | "sticker" | "unknown")),
            "rating" => value
                .as_str()
                .is_some_and(|s| matches!(s, "safe" | "sensitive" | "explicit" | "unknown")),
            "published_at" => text(value, 128, true),
            "tags" => value.as_array().is_some_and(|tags| {
                tags.len() <= 512 && tags.iter().all(|tag| text(tag, 256, false))
            }),
            "metadata" => metadata(&media.provider, value),
            _ => false,
        };
        if !valid {
            return Err(
                "Saved media contains an unsupported field, type or metadata structure".into(),
            );
        }
    }
    if serde_json::to_vec(media)
        .map_err(|_| "Invalid saved media")?
        .len()
        > 256 * 1024
    {
        return Err("Saved media record exceeds its 256 KiB metadata limit".into());
    }
    Ok(())
}

/// Keep unsafe legacy rows removable without exposing their URLs or metadata.
/// This is only an in-memory UI projection; the stored row is never rewritten.
pub fn for_display(media: Media) -> Media {
    if validate(&media).is_ok() {
        return media;
    }
    Media {
        provider: media.provider,
        id: media.id,
        title: format!(
            "Unsupported saved metadata · {}",
            media.title.chars().take(160).collect::<String>()
        ),
        source_url: String::new(),
        ..Default::default()
    }
}
pub fn matches(media: &Media, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let direct = [
        Some(media.id.as_str()),
        Some(media.provider.as_str()),
        Some(media.title.as_str()),
        media.author.as_deref(),
        media.license.as_deref(),
        media.attribution.as_deref(),
        Some(media.source_url.as_str()),
    ];
    if direct
        .into_iter()
        .flatten()
        .any(|text| text.to_lowercase().contains(&query))
    {
        return true;
    }
    for key in ["description", "published_at"] {
        if media
            .extra
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|text| text.to_lowercase().contains(&query))
        {
            return true;
        }
    }
    if media
        .extra
        .get("tags")
        .and_then(Value::as_array)
        .is_some_and(|tags| {
            tags.iter()
                .filter_map(Value::as_str)
                .any(|tag| tag.to_lowercase().contains(&query))
        })
    {
        return true;
    }
    media
        .extra
        .get("metadata")
        .and_then(Value::as_object)
        .is_some_and(|fields| {
            [
                "artwork_date",
                "publisher_center",
                "creation_date",
                "posted_by",
            ]
            .iter()
            .filter_map(|key| fields.get(*key).and_then(Value::as_str))
            .any(|text| text.to_lowercase().contains(&query))
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn unsafe_legacy_projection_is_removable_without_network_or_secret_payloads() {
        let mut media = legacy();
        media.preview_url = Some("https://example.org/private?access_token=PRIVATE_SECRET".into());
        media
            .extra
            .insert("access_token".into(), "PRIVATE_SECRET".into());
        let key = media.key();
        let display = super::for_display(media);
        assert_eq!(display.key(), key);
        assert!(display.source_url.is_empty());
        assert!(display.preview_url.is_none());
        assert!(display.original_url.is_none());
        assert!(!display.download_allowed);
        assert!(
            !serde_json::to_string(&display)
                .unwrap()
                .contains("PRIVATE_SECRET")
        );
        assert!(!super::matches(&display, "PRIVATE_SECRET"));
        let mut valid = legacy();
        valid.author = Some("Élodie".into());
        assert!(super::matches(&valid, "élodie"));
        assert!(!super::matches(&valid, "author"));
    }
    use super::*;
    fn legacy() -> Media {
        Media {
            provider: "openverse".into(),
            id: "legacy".into(),
            source_url: "https://openverse.org/image/legacy".into(),
            attribution: Some("Original creator · CC BY".into()),
            ..Default::default()
        }
    }
    #[test]
    fn credential_fields_nested_structures_and_bad_types_are_rejected_without_dropping_data() {
        let base = legacy();
        assert!(validate(&base).is_ok());
        for extra in [
            serde_json::json!({"access_token":"secret"}),
            serde_json::json!({"metadata":{"refresh_token":"secret"}}),
            serde_json::json!({"metadata":{"license_url":{"access_token":"secret"}}}),
            serde_json::json!({"tags":[{"password":"secret"}]}),
            serde_json::json!({"width":"1024"}),
            serde_json::json!({"author_url":"https://example.org/artist?access_token=PRIVATE_SECRET"}),
        ] {
            let mut media = base.clone();
            media.extra = serde_json::from_value(extra).unwrap();
            assert!(validate(&media).is_err());
        }
    }
    #[test]
    fn normalized_public_fields_and_met_gallery_are_preserved() {
        let mut media = legacy();
        media.extra=serde_json::from_value(serde_json::json!({"description":"Public description","author_url":null,"width":1024,"height":768,"file_size":1234,"format":"jpg","media_type":"image","rating":"safe","tags":["moon"],"published_at":null,"metadata":{"license_url":"https://creativecommons.org/licenses/by/4.0/"}})).unwrap();
        validate(&media).unwrap();
        media.provider = "met".into();
        media.extra.insert("metadata".into(),serde_json::json!({"artwork_date":"c. 1900","additional_images":["https://images.metmuseum.org/a.jpg","https://images.metmuseum.org/b.jpg"]}));
        validate(&media).unwrap();
        assert_eq!(
            media.extra["metadata"]["additional_images"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
}
