use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub category: String,
    pub status: String,
    pub homepage: String,
    pub search: bool,
    #[serde(default)]
    pub aggregation: String,
    #[serde(default)]
    pub unrated_archive: bool,
}

impl Provider {
    pub fn can_join_hybrid(&self) -> bool {
        self.search && self.aggregation != "indexed_subset"
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Media {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub author: Option<String>,
    pub preview_url: Option<String>,
    pub source_url: String,
    pub original_url: Option<String>,
    pub license: Option<String>,
    pub attribution: Option<String>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub download_allowed: bool,
}

impl Media {
    pub fn key(&self) -> String {
        format!("{}:{}", self.provider, self.id)
    }
}

#[derive(Default, Deserialize)]
pub struct SearchResponse {
    #[serde(default)]
    pub results: Vec<Media>,
    #[serde(default)]
    pub errors: Vec<serde_json::Value>,
    #[serde(default)]
    pub next_pages: std::collections::BTreeMap<String, u32>,
}

pub fn public_https(value: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(value).map_err(|_| "Invalid URL")?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|port| port != 443)
    {
        return Err("Only public HTTPS links are accepted".into());
    }
    match url.host() {
        Some(url::Host::Domain(host))
            if host.contains('.')
                && !host.ends_with(".local")
                && !host.ends_with(".localhost")
                && !host.ends_with('.')
                && host != "localhost" =>
        {
            Ok(url)
        }
        _ => Err("Local addresses and IP literals are rejected".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_unsafe_external_links() {
        for value in [
            "file:///etc/passwd",
            "http://example.com",
            "https://127.0.0.1/a",
            "https://a:b@example.com",
            "https://localhost/a",
            "https://host.local/a",
        ] {
            assert!(public_https(value).is_err(), "{value}");
        }
        assert!(public_https("https://images.nasa.gov/details/PIA").is_ok());
    }
}
