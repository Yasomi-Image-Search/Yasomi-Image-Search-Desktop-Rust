//! Reviewed, bounded read-only Pinterest presentation. Never stored in the library/cache.
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub preview: Option<String>,
    pub board: bool,
}
fn text(value: &Value, key: &str, fallback: &str, limit: usize) -> String {
    value[key]
        .as_str()
        .unwrap_or(fallback)
        .chars()
        .take(limit)
        .collect()
}
pub fn id(value: &str) -> Option<String> {
    (!value.is_empty() && value.len() <= 32 && value.bytes().all(|c| c.is_ascii_digit()))
        .then(|| value.to_owned())
}
pub fn preview(value: &str) -> Option<String> {
    let url = crate::models::public_https(value).ok()?;
    let host = url.host_str()?;
    // Account images never become arbitrary fetch capabilities, exports or public search results.
    (host == "i.pinimg.com" || host.ends_with(".pinimg.com")).then(|| url.to_string())
}
pub fn item(value: &Value, board: bool) -> Option<Item> {
    let id = id(value["id"].as_str()?)?;
    let preview = if board {
        value
            .pointer("/media/image_cover_url")
            .and_then(Value::as_str)
            .and_then(preview)
    } else {
        // Official image variants, smallest first. No original/video download for a preview.
        ["150x150", "400x300", "600x"].iter().find_map(|size| {
            value["media"]["images"][size]["url"]
                .as_str()
                .and_then(preview)
        })
    };
    let title = if board {
        text(value, "name", "Untitled board", 256)
    } else {
        text(value, "title", "Untitled Pin", 256)
    };
    let count = value["pin_count"]
        .as_u64()
        .map(|n| format!(" · {n} Pins"))
        .unwrap_or_default();
    Some(Item {
        id: id.clone(),
        title,
        detail: format!(
            "{} · ID {id}{count}\n{}",
            if board { "Board" } else { "Pin" },
            text(value, "description", "No description supplied", 2048)
        ),
        preview,
        board,
    })
}
pub async fn image(
    url: &str,
    cancel: &yasomi_engine::CancellationToken,
) -> Result<(u32, u32, Vec<u8>), String> {
    let url = preview(url).ok_or("Unsupported Pinterest preview host")?;
    let bytes = yasomi_engine::network::media_bytes(&url, 2 * 1024 * 1024, cancel)
        .await
        .map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(16 * 1024 * 1024);
        reader.limits(limits);
        let pixels = reader
            .decode()
            .map_err(|e| e.to_string())?
            .thumbnail(240, 240)
            .into_rgba8();
        Ok((pixels.width(), pixels.height(), pixels.into_raw()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_views_only_use_reviewed_fields_variants_and_hosts() {
        let pin = serde_json::json!({"id":"1234","title":"A Pin","access_token":"secret","media":{"images":{"150x150":{"url":"https://i.pinimg.com/small.jpg"},"originals":{"url":"https://i.pinimg.com/original.jpg"}}}});
        let item = item(&pin, false).unwrap();
        assert_eq!(
            item.preview.as_deref(),
            Some("https://i.pinimg.com/small.jpg")
        );
        assert!(!item.detail.contains("secret"));
        assert!(!item.detail.contains("original"));
        assert!(super::item(&serde_json::json!({"id":"../bad"}), false).is_none());
        for bad in [
            "https://pinimg.com.evil.example/a",
            "https://127.0.0.1/a",
            "file:///a",
            "https://evil.example/a",
        ] {
            assert!(preview(bad).is_none());
        }
        assert!(
            super::item(
                &serde_json::json!({"id":"1","name":"My board","pin_count":3}),
                true
            )
            .unwrap()
            .detail
            .contains("3 Pins")
        );
    }
}
