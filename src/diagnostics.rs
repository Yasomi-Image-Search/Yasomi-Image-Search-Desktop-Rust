use crate::storage::Preferences;

pub fn report(p: &Preferences) -> serde_json::Value {
    let engine = include_str!("../Cargo.toml")
        .lines()
        .find(|line| line.starts_with("yasomi-engine ="))
        .and_then(|line| line.split("rev = \"").nth(1))
        .and_then(|tail| tail.split('"').next())
        .filter(|rev| rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or("unavailable");
    let renderer = std::env::var("SLINT_BACKEND").unwrap_or_default();
    let renderer = match renderer.as_str() {
        "winit-software" => "winit-software",
        "winit-femtovg" => "winit-femtovg",
        _ => "platform default or custom",
    };
    serde_json::json!({
        "format_version":1,
        "application_version":env!("CARGO_PKG_VERSION"),
        "source_commit":option_env!("YASOMI_SOURCE_COMMIT").unwrap_or("not embedded"),
        "engine_revision":engine,"engine_protocol":1,
        "platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,
        "requested_renderer":renderer,
        "native_search_providers":yasomi_engine::providers::registry().iter().filter(|p|p.search).count(),
        "active_session_settings":{"provider_concurrency":p.network_concurrency,"download_concurrency":p.download_concurrency,"encoded_cache_mb":p.media_cache_mb,"cache_ttl_seconds":p.media_cache_ttl,"performance":p.performance,"manual_reduced_motion":p.reduced_motion,"system_motion_reading":crate::motion::system_reduced_motion(),"glass_intensity":p.glass_intensity},
        "network_policy":{"connect_timeout_seconds":8,"provider_timeout_seconds":25,"media_timeout_seconds":40},
        "excluded":"queries, source URLs, filesystem paths, account labels, credentials and authentication-service trust"
    })
}
pub fn export(p: &Preferences) -> Result<std::path::PathBuf, String> {
    let folder = crate::storage::data_dir()?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let path = folder.join(format!("yasomi-diagnostics-{nonce}.json"));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    use std::io::Write;
    file.write_all(
        serde_json::to_string_pretty(&report(p))
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exported_diagnostics_exclude_user_content_and_trust_configuration() {
        let p = Preferences {
            auth_service: "https://private-auth.example.org".into(),
            blocklist: "sensitive query".into(),
            download_directory: "private user directory".into(),
            ..Default::default()
        };
        let value = report(&p);
        let raw = value.to_string();
        for secret in [&p.auth_service, &p.blocklist, &p.download_directory] {
            assert!(!raw.contains(secret));
        }
        assert_eq!(value["engine_revision"].as_str().unwrap().len(), 40);
        assert_eq!(value["active_session_settings"]["provider_concurrency"], 4);
    }
}
