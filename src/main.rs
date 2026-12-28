#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod account_requests;
mod account_view;
mod accounts;
mod animation;
mod app;
mod browsing;
mod clipboard;
mod colors;
mod diagnostics;
mod downloads;
mod filter_controls;
mod fonts;
mod layout;
mod media_details;
mod models;
mod motion;
#[cfg(windows)]
mod pinterest;
mod post_images;
mod presentation;
mod preview_animation;
mod preview_jobs;
mod public_media;
mod render_observation;
mod startup;
mod storage;
mod updates;
slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    app::run()
}
