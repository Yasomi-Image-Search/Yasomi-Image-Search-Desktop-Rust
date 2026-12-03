use crate::AppWindow;
use slint::ComponentHandle;
use yasomi_installer::updates::{Channel, UpdateRelease};

const RELEASES: &str =
    "https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Installer/releases";
const UNCONFIGURED: &str = "Update checking is unconfigured: this build has no authenticated publisher public key. Release packages can be reviewed manually.";

fn valid_key(key: &str) -> bool {
    key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit())
}
fn architecture_matches(asset: &str, host: &str) -> bool {
    asset == host || matches!((asset, host), ("amd64", "x86_64") | ("arm64", "aarch64"))
}
fn summary(release: &UpdateRelease, platform: &str, architecture: &str) -> (String, String) {
    let assets = release
        .assets
        .iter()
        .filter(|a| {
            a.edition == "rust"
                && a.platform == platform
                && architecture_matches(&a.architecture, architecture)
        })
        .collect::<Vec<_>>();
    let status = if assets.is_empty() {
        format!(
            "Authenticated release {} is available; it has no Rust package for {platform}/{architecture}.",
            release.version
        )
    } else {
        format!(
            "Authenticated update {} is available ({} package(s) for {platform}/{architecture}). Review packages before installing.",
            release.version,
            assets.len()
        )
    };
    let mut notes = release
        .release_notes
        .chars()
        .take(16384)
        .collect::<String>();
    for asset in assets {
        notes.push_str(&format!(
            "\n\n{} · {} bytes · package signing: {}\nSHA-256: {}",
            asset.file, asset.bytes, asset.signing, asset.sha256
        ));
    }
    (status, notes)
}
pub fn bind(ui: &AppWindow, runtime: tokio::runtime::Handle) {
    let key = option_env!("YASOMI_UPDATE_PUBLIC_KEY").unwrap_or("");
    let configured = valid_key(key);
    ui.set_update_configured(configured);
    ui.set_update_status(if configured {
        "Manual checks authenticate signed metadata from the Installer repository. No package is downloaded or executed."
    } else { UNCONFIGURED }.into());
    let weak = ui.as_weak();
    let worker = runtime.clone();
    ui.on_check_updates(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        if !configured {
            ui.set_update_status(UNCONFIGURED.into());
            return;
        }
        if ui.get_update_busy() {
            return;
        }
        let channel = if ui.get_update_channel() == "Prerelease" {
            Channel::Prerelease
        } else {
            Channel::Stable
        };
        ui.set_update_busy(true);
        ui.set_update_status("Checking authenticated release metadata…".into());
        ui.set_update_notes("".into());
        let weak = ui.as_weak();
        worker.spawn_blocking(move || {
            let result = yasomi_installer::updates::check(env!("CARGO_PKG_VERSION"), channel, key);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_update_busy(false);
                let (status, notes) = match result {
                    Ok(Some(release)) => {
                        summary(&release, std::env::consts::OS, std::env::consts::ARCH)
                    }
                    Ok(None) => (
                        "No newer authenticated release is available in this channel.".into(),
                        String::new(),
                    ),
                    Err(error) => (format!("Update check failed: {error}"), String::new()),
                };
                ui.set_status(status.clone().into());
                ui.set_update_status(status.into());
                ui.set_update_notes(notes.into());
            });
        });
    });
    let weak = ui.as_weak();
    ui.on_open_releases(move || {
        let weak = weak.clone();
        runtime.spawn_blocking(move || {
            if let Err(error) = open::that(RELEASES) {
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_update_status(format!("Could not open release page: {error}").into())
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publisher_key_is_build_time_trust_and_must_be_well_formed() {
        assert!(!valid_key(""));
        assert!(!valid_key(&"z".repeat(64)));
        assert!(valid_key(&"ab".repeat(32)));
    }
    #[test]
    fn notice_requires_matching_rust_platform_and_preserves_signing_status() {
        let mut release = UpdateRelease {
            schema: 1,
            version: "0.2.0".into(),
            engine_protocol: 1,
            channel: Channel::Stable,
            release_notes: "Notes".into(),
            assets: vec![yasomi_installer::updates::UpdateAsset {
                file: "rust.zip".into(),
                edition: "rust".into(),
                platform: "windows".into(),
                architecture: "amd64".into(),
                url: "unused in presentation".into(),
                sha256: "a".repeat(64),
                bytes: 42,
                signing: "unsigned".into(),
            }],
        };
        let (status, notes) = summary(&release, "windows", "x86_64");
        assert!(status.contains("1 package"));
        assert!(notes.contains("unsigned"));
        assert!(
            summary(&release, "linux", "x86_64")
                .0
                .contains("no Rust package")
        );
        release.assets[0].edition = "flutter".into();
        assert!(
            summary(&release, "windows", "x86_64")
                .0
                .contains("no Rust package")
        );
    }
}
