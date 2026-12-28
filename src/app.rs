use crate::{
    AppWindow, MediaCard, ProviderCard, ProviderRow, SectionHeader,
    models::{Media, Provider, SearchResponse, public_https, website_url},
    storage,
};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

const MAX_THUMBNAIL_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone)]
struct Context {
    ui: slint::Weak<AppWindow>,
    runtime: tokio::runtime::Handle,
    media: Arc<Mutex<Vec<Media>>>,
    providers: Arc<Vec<Provider>>,
    selected: Arc<Mutex<String>>,
    generation: Arc<AtomicU64>,
    next_pages: Arc<Mutex<std::collections::BTreeMap<String, u32>>>,
    browser: Arc<Mutex<crate::browsing::Browser>>,
    search_slots: Arc<tokio::sync::Semaphore>,
    viewer: Arc<Mutex<usize>>,
    viewer_post: Arc<Mutex<usize>>,
    viewer_revision: Arc<AtomicU64>,
    viewer_open_revision: Arc<AtomicU64>,
    viewer_cancellation: Arc<Mutex<yasomi_engine::CancellationToken>>,
    suggestion_revision: Arc<AtomicU64>,
    collection_revision: Arc<AtomicU64>,
    collection_filter: Arc<Mutex<String>>,
    active_collection: Arc<Mutex<String>>,
    collection_cancellation: Arc<Mutex<yasomi_engine::CancellationToken>>,
    clipboard: Arc<crate::clipboard::Service>,
    clipboard_slots: Arc<tokio::sync::Semaphore>,
    image_slots: Arc<tokio::sync::Semaphore>,
    engine: yasomi_engine::Engine,
    cancellation: Arc<Mutex<yasomi_engine::CancellationToken>>,
    favorites: Arc<Mutex<std::collections::HashSet<String>>>,
    thumbnails: Arc<Mutex<std::collections::HashMap<String, Thumbnail>>>,
    pending_thumbnails: Arc<Mutex<crate::preview_jobs::Jobs>>,
    preview_animations: Arc<Mutex<crate::preview_animation::Previews>>,
    preferences: Arc<Mutex<storage::Preferences>>,
    downloads: Arc<crate::downloads::Queue>,
    playback: Arc<Mutex<Option<crate::animation::Playback>>>,
    metrics: Arc<Mutex<Metrics>>,
    render_revision: Arc<AtomicU64>,
    result_filter: Arc<Mutex<String>>,
    current_query: Arc<Mutex<String>>,
    result_groups:
        Arc<Mutex<std::collections::HashMap<String, Arc<yasomi_engine::results::ResultGroup>>>>,
    display_order: Arc<Mutex<Vec<usize>>>,
    presentation_slots: Arc<tokio::sync::Semaphore>,
    startup: Arc<crate::startup::Gate>,
    preference_writes: Arc<Mutex<()>>,
    preference_revision: Arc<AtomicU64>,
    motion_pending: Arc<AtomicBool>,
}

#[derive(Default, serde::Serialize)]
struct Metrics {
    startup_event_loop_ms: Option<u128>,
    search_first_response_ms: Option<u128>,
    search_first_thumbnail_bytes_ms: Option<u128>,
    search_first_thumbnail_ms: Option<u128>,
    results: usize,
    #[serde(skip)]
    search_started: Option<std::time::Instant>,
}

#[derive(Clone)]
struct Thumbnail {
    width: u32,
    height: u32,
    pixels: Arc<Vec<u8>>,
}
impl Metrics {
    fn report(&self) -> Result<serde_json::Value, serde_json::Error> {
        let mut report = serde_json::to_value(self)?;
        report["schema_version"] = 2.into();
        report["metric_definitions"] = serde_json::json!({
            "startup_event_loop_ms":"first Slint event-loop callback relative to app::run entry (excludes OS loader); not first paint",
            "search_first_response_ms":"first normalized engine search response ready before UI delivery, relative to submitted search; current generation and provider epoch only",
            "search_first_thumbnail_bytes_ms":"first complete permitted thumbnail byte payload returned by cache/network before decoding, relative to submitted search; current visible request only",
            "search_first_thumbnail_ms":"legacy native metric: first thumbnail decoded and accepted into the image cache before UI rendering; not comparable to historical Flutter bytes-arrival values",
            "results":"source records retained in the current bounded provider page windows"
        });
        Ok(report)
    }
}
impl Thumbnail {
    fn image(&self) -> slint::Image {
        slint::Image::from_rgba8(
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &self.pixels,
                self.width,
                self.height,
            ),
        )
    }
}

impl Context {
    fn refresh_system_motion(&self) {
        if self.motion_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let ctx = self.clone();
        self.runtime.spawn_blocking(move|| {
            let value=crate::motion::system_reduced_motion();ctx.motion_pending.store(false,Ordering::SeqCst);
            let _=ctx.ui.upgrade_in_event_loop(move |ui|match value {
                Some(reduced)=>{ui.set_system_motion_known(true);ui.set_system_motion_observed(true);ui.set_system_reduced_motion(reduced);ui.set_system_motion_status(if reduced {"System reduced motion is enabled."} else {"System animations are enabled; the manual restriction remains available."}.into());}
                None=>{ui.set_system_motion_known(false);if !ui.get_system_motion_observed() {ui.set_system_reduced_motion(false);}ui.set_system_motion_status("System motion preference is unavailable on this desktop. Manual and last known restrictions remain active.".into());}
            });
        });
    }
    fn close_viewer(&self, ui: &AppWindow) {
        self.viewer_open_revision.fetch_add(1, Ordering::SeqCst);
        self.viewer_revision.fetch_add(1, Ordering::SeqCst);
        self.viewer_cancellation.lock().unwrap().cancel();
        *self.playback.lock().unwrap() = None;
        ui.set_show_viewer(false);
        ui.window().set_fullscreen(false);
        ui.set_viewer_key("".into());
        ui.set_zoom(1.);
    }
    fn copy_image(&self) {
        if !self.require_preferences() {
            return;
        }
        let index = *self.viewer.lock().unwrap();
        let Some(media) = self.media.lock().unwrap().get(index).cloned() else {
            return;
        };
        if !crate::downloads::download_permitted(&media) {
            self.status("This provider and license do not permit copying image bytes.");
            return;
        }
        let Some(url) = crate::post_images::urls(&media)
            .get(*self.viewer_post.lock().unwrap())
            .cloned()
        else {
            return;
        };
        let Ok(permit) = self.clipboard_slots.clone().try_acquire_owned() else {
            self.status("An image copy is already in progress.");
            return;
        };
        let ctx = self.clone();
        let cancel = self.viewer_cancellation.lock().unwrap().clone();
        self.runtime.spawn(async move {
            let _permit = permit;
            let result = async {
                let (width, height, pixels) = if std::env::args().any(|a| a == "--library-smoke") {
                    (2, 2, vec![255u8; 16])
                } else {
                    let bytes = fetch_bounded(&url, 32 * 1024 * 1024, &cancel).await?;
                    tokio::task::spawn_blocking(move || decode_scaled(&bytes, 2400, 2400))
                        .await
                        .map_err(|e| e.to_string())??
                };
                if cancel.is_cancelled() {
                    return Err("Image copy cancelled".into());
                }
                ctx.clipboard
                    .image(width as usize, height as usize, pixels)
                    .await
            }
            .await;
            match result {
                Ok(()) => {
                    ctx.status("Image copied to clipboard (static, maximum 2400 pixels per side).")
                }
                Err(error) => ctx.status(format!("Clipboard unavailable: {error}")),
            }
        });
    }
    fn suggest_history(&self) {
        let revision = self.suggestion_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        ui.set_search_suggestions(ModelRc::default());
        let query = ui.get_query().to_string();
        if !self.startup.is_ready()
            || ui.get_private_mode()
            || self.preferences.lock().unwrap().private
            || !matches!(ui.get_page(), 1 | 7)
            || (ui.get_page() == 7 && !ui.get_search_enabled())
            || query.trim().len() < 2
            || query.len() > 512
        {
            return;
        }
        let ctx = self.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(180)).await;
            if ctx.suggestion_revision.load(Ordering::SeqCst) != revision {
                return;
            }
            let prefix = query.clone();
            let Ok(Ok(items)) =
                tokio::task::spawn_blocking(move || storage::search_history(&prefix)).await
            else {
                return;
            };
            let _ = ctx.ui.clone().upgrade_in_event_loop(move |ui| {
                if ctx.suggestion_revision.load(Ordering::SeqCst) == revision
                    && ctx.startup.is_ready()
                    && !ui.get_private_mode()
                    && !ctx.preferences.lock().unwrap().private
                    && ui.get_query().as_str() == query.as_str()
                    && matches!(ui.get_page(), 1 | 7)
                    && (ui.get_page() != 7 || ui.get_search_enabled())
                {
                    ui.set_search_suggestions(ModelRc::new(VecModel::from(
                        items
                            .into_iter()
                            .take(6)
                            .map(Into::into)
                            .collect::<Vec<_>>(),
                    )));
                }
            });
        });
    }
    fn require_preferences(&self) -> bool {
        if self.startup.is_ready() {
            return true;
        }
        self.status(
            "Saved preferences are not ready. Search, settings and accounts remain locked.",
        );
        false
    }
    fn hydrate_preferences(&self) {
        if !self.startup.begin_load() {
            return;
        }
        let context = self.clone();
        let _ = self.ui.upgrade_in_event_loop(|ui| {
            ui.set_preferences_ready(false);
            ui.set_preferences_failed(false);
            ui.set_status("Loading saved privacy and provider preferences…".into());
        });
        self.runtime.spawn(async move {
            let result = async {
                if std::env::args().any(|a| a == "--startup-smoke") {
                    tokio::task::spawn_blocking(|| {
                        let preferences = storage::Preferences {
                            private: true,
                            disabled: yasomi_engine::providers::registry().iter().map(|p| p.id.to_owned()).collect(),
                            ..Default::default()
                        };
                        storage::save_preferences(&preferences)
                    }).await.map_err(|_| "Preference fixture worker stopped".to_owned())??;
                    context.startup.test_release.notified().await;
                }
                let (mut preferences, favorites) = tokio::task::spawn_blocking(|| {
                    Ok::<_, String>((storage::preferences()?, storage::favorites("")?))
                }).await.map_err(|_| "Preference worker stopped".to_owned())??;
                if std::env::args().any(|a| a == "--live-smoke") {
                    preferences.download_directory = storage::data_dir()?.join("downloads").to_string_lossy().to_string();
                }
                yasomi_engine::api::configure_media_cache(preferences.media_cache_mb as usize * 1024 * 1024, preferences.media_cache_ttl as u64)?;
                Ok::<_, String>((preferences, favorites))
            }.await;
            match result {
                Ok((preferences, favorites)) => {
                    *context.preferences.lock().unwrap() = preferences.clone();
                    *context.favorites.lock().unwrap() = favorites.into_iter().map(|m| m.key()).collect();
                    let _ = context.ui.clone().upgrade_in_event_loop(move |ui| {
                        apply_preferences(&ui, &preferences);
                        context.startup.ready();
                        ui.set_preferences_ready(true);
                        ui.set_status("Choose a source. Follow your curiosity.".into());
                        context.provider_cards_now(&ui);
                    });
                }
                Err(error) => {
                    if storage::isolated_run() {
                        eprintln!("Isolated preference hydration failed: {error}");
                    }
                    context.startup.fail();
                    let _ = context.ui.upgrade_in_event_loop(|ui| {
                        ui.set_preferences_ready(false);
                        ui.set_preferences_failed(true);
                        ui.set_status("Saved preferences could not be loaded. Existing data was preserved; search and accounts remain locked.".into());
                    });
                }
            }
        });
    }
    fn persist_preferences(&self) {
        if !self.require_preferences() {
            return;
        }
        let context = self.clone();
        let revision = self.preference_revision.fetch_add(1, Ordering::SeqCst) + 1;
        self.runtime.spawn_blocking(move || {
            let _write = context.preference_writes.lock().unwrap();
            let preferences = context.preferences.lock().unwrap().clone();
            let result=storage::save_preferences(&preferences);
            drop(_write);
            let _=context.ui.clone().upgrade_in_event_loop(move |ui| {
                if context.preference_revision.load(Ordering::SeqCst)!=revision {return;}
                match result {
                    Ok(())=>{ui.set_preference_write_failed(false);ui.set_preference_save_status("Preferences saved.".into());}
                    Err(error)=>{ui.set_preference_write_failed(true);ui.set_preference_save_status(format!("Preferences were not saved; edited values apply only to this session. {error}").into());}
                }
            });
        });
    }
    fn provider_cards(&self) {
        let context = self.clone();
        let _ = self
            .ui
            .upgrade_in_event_loop(move |ui| context.provider_cards_now(&ui));
    }
    fn provider_cards_now(&self, ui: &AppWindow) {
        let context = self;
        let p = context.preferences.lock().unwrap().clone();
        apply_recent_provider(ui, &p);
        ui.set_enabled_provider_count(
            context
                .providers
                .iter()
                .filter(|v| v.can_join_hybrid() && !p.disabled.contains(&v.id))
                .count() as i32,
        );
        let category = ui.get_category();
        let mut providers: Vec<_> = context
            .providers
            .iter()
            .filter(|v| {
                (ui.get_show_hidden() || !p.hidden.contains(&v.id))
                    && (v.search || v.id == "pinterest" || ui.get_show_external_sources())
                    && (category.is_empty()
                        || category == "All sources"
                        || v.category == category.as_str())
            })
            .collect();
        providers.sort_by_key(|v| {
            (
                !v.search,
                !p.pinned.contains(&v.id),
                p.order
                    .iter()
                    .position(|id| id == &v.id)
                    .unwrap_or(usize::MAX),
                v.id != "openverse",
            )
        });
        let home_source = context
            .providers
            .iter()
            .filter(|v| v.search && !v.unrated_archive && !p.hidden.contains(&v.id))
            .min_by_key(|v| v.id != "openverse");
        ui.set_home_source_id(home_source.map_or("", |p| p.id.as_str()).into());
        ui.set_home_source_name(home_source.map_or("", |p| p.name.as_str()).into());
        let cards: Vec<_> = providers
            .into_iter()
            .map(|v| ProviderCard {
                id: v.id.clone().into(),
                badge: v
                    .id
                    .chars()
                    .take(3)
                    .collect::<String>()
                    .to_uppercase()
                    .into(),
                name: format!(
                    "{}{}{}",
                    if p.pinned.contains(&v.id) {
                        "Pinned · "
                    } else {
                        ""
                    },
                    if p.favorite_providers.contains(&v.id) {
                        "Saved · "
                    } else {
                        ""
                    },
                    v.name
                )
                .into(),
                category: v.category.clone().into(),
                status: if v.unrated_archive && p.safe_only {
                    "Unrated results · review before searching".into()
                } else if v.search {
                    "Search in Yasomi".into()
                } else if v.id == "pinterest" {
                    if cfg!(windows) {
                        "Search opens inside Yasomi".into()
                    } else {
                        "Search opens in your browser".into()
                    }
                } else {
                    v.status.clone().into()
                },
                usable: v.search,
            })
            .collect();
        let columns = ui.get_columns().max(1) as usize;
        ui.set_provider_rows(ModelRc::new(VecModel::from(
            cards
                .chunks(columns)
                .map(|row| ProviderRow {
                    cards: ModelRc::new(VecModel::from(row.to_vec())),
                })
                .collect::<Vec<_>>(),
        )));
        let selected = context.selected.lock().unwrap().clone();
        ui.set_provider_pinned(p.pinned.contains(&selected));
        ui.set_provider_hidden(p.hidden.contains(&selected));
        ui.set_provider_favorite(p.favorite_providers.contains(&selected));
        ui.set_provider_enabled(!p.disabled.contains(&selected));
    }
    fn status(&self, text: impl Into<String>) {
        let text = text.into();
        let _ = self
            .ui
            .upgrade_in_event_loop(move |ui| ui.set_status(text.into()));
    }
    fn load_collection(&self, name: String, filter: String) {
        if !self.require_preferences() {
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        {
            let mut cancel = self.cancellation.lock().unwrap();
            cancel.cancel();
            *cancel = yasomi_engine::CancellationToken::new();
        }
        self.pending_thumbnails.lock().unwrap().clear();
        self.media.lock().unwrap().clear();
        self.result_filter.lock().unwrap().clear();
        *self.active_collection.lock().unwrap() = name.clone();
        *self.current_query.lock().unwrap() = filter.clone();
        if let Some(ui) = self.ui.upgrade() {
            self.close_viewer(&ui);
            ui.set_page(8);
            ui.set_heading(name.clone().into());
            ui.set_query(filter.clone().into());
            ui.set_can_load_more(false);
            ui.set_busy(false);
            ui.set_show_search_options(false);
            ui.set_show_metadata_filters(false);
            ui.set_show_source_pages(false);
            ui.set_result_provider_filter("".into());
            ui.set_media_cards(ModelRc::default());
            ui.set_status("Reading this collection's public metadata…".into());
        }
        let ctx = self.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                if std::env::args().any(|a| a == "--library-smoke") {
                    std::thread::sleep(Duration::from_millis(200));
                }
                storage::collection_media(&name, &filter)
            })
            .await;
            let _ = ctx.ui.clone().upgrade_in_event_loop(move |ui| {
                if ctx.generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                match result {
                    Ok(Ok(media)) => {
                        *ctx.media.lock().unwrap() = media;
                        ctx.render(generation);
                        ui.set_status(
                            "Filtered saved metadata on this device. No provider search request was made."
                                .into(),
                        );
                    }
                    _ => ui.set_status(
                        "Could not read the collection. Stored data was preserved.".into(),
                    ),
                }
            });
        });
    }

    fn render(&self, generation: u64) {
        let items = self.media.lock().unwrap().clone();
        let context = self.clone();
        let revision = self.render_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let preferences = self.preferences.lock().unwrap().clone();
        let filter = self.result_filter.lock().unwrap().clone();
        let query = self.current_query.lock().unwrap().clone();
        let pixels = self
            .thumbnails
            .lock()
            .unwrap()
            .iter()
            .map(|(key, v)| (key.clone(), (v.width, v.height, v.pixels.clone())))
            .collect();
        let mut provider_order = preferences.order.clone();
        for id in self
            .providers
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<_>>()
        {
            if !provider_order.contains(&id) {
                provider_order.push(id);
            }
        }
        self.runtime.spawn(async move {
            let Ok(_permit) = context.presentation_slots.clone().acquire_owned().await else {
                return;
            };
            if context.render_revision.load(Ordering::SeqCst) != revision {
                return;
            }
            let _ = tokio::task::spawn_blocking(move || {
                let prepared = match crate::presentation::prepare(
                    &items,
                    &preferences,
                    &query,
                    &provider_order,
                    &pixels,
                ) {
                    Ok(v) => v,
                    Err(e) => {
                        context.status(e);
                        return;
                    }
                };
                let tabs = context
                    .providers
                    .iter()
                    .filter(|p| items.iter().any(|m| m.provider == p.id))
                    .map(|p| ProviderCard {
                        id: p.id.clone().into(),
                        name: p.name.clone().into(),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>();
                let prepared = prepared
                    .into_iter()
                    .filter_map(|mut p| {
                        if filter.is_empty() {
                            return Some(p);
                        }
                        let source = crate::presentation::provider_source(&p.group, &filter, &preferences)?;
                        p.index = items
                            .iter()
                            .position(|m| m.key() == yasomi_engine::results::media_key(&source))?;
                        p.media =
                            serde_json::from_value(serde_json::to_value(&source).ok()?).ok()?;
                        Some(p)
                    })
                    .collect::<Vec<_>>();
                let fetched_count = items.len();
                let mut media_types = vec!["Any reported type".into(), "Image".into()];
                if items.iter().any(|m| m.extra.get("media_type").and_then(|v| v.as_str()) == Some("gif")) || preferences.filters.media_types.iter().any(|t| t == "gif") {
                    media_types.push("GIF".into());
                }
                let _ = context.ui.clone().upgrade_in_event_loop(move |ui| {
                    if context.generation.load(Ordering::SeqCst) != generation
                        || context.render_revision.load(Ordering::SeqCst) != revision
                    {
                        return;
                    }
                    let mut group_map = std::collections::HashMap::new();
                    for item in &prepared {
                        for source in &item.group.sources {
                            group_map.insert(
                                yasomi_engine::results::media_key(source),
                                item.group.clone(),
                            );
                        }
                    }
                    *context.result_groups.lock().unwrap() = group_map;
                    *context.display_order.lock().unwrap() =
                        prepared.iter().map(|p| p.index).collect();
                    ui.set_result_summary(format!("{} displayed groups · {} fetched source records · filters use reported metadata", prepared.len(), fetched_count).into());
                    ui.set_filter_media_types(ModelRc::new(VecModel::from(media_types)));
                    ui.set_metadata_filters_active(crate::filter_controls::active(&preferences.filters));
                    ui.set_result_providers(ModelRc::new(VecModel::from(tabs)));
                    let columns = ui.get_columns().max(1) as usize;
                    let layout = crate::presentation::layout(
                        &prepared,
                        ui.get_grid_width(),
                        columns,
                        preferences.presentation,
                    );
                    ui.set_grid_height(layout.height);
                    ui.set_grid_content_width(layout.width);
                    ui.set_section_headers(ModelRc::new(VecModel::from(
                        layout
                            .headers
                            .into_iter()
                            .map(|(title, x, y)| SectionHeader {
                                title: title.into(),
                                px: x,
                                py: y,
                            })
                            .collect::<Vec<_>>(),
                    )));
                    let visible: Vec<_> = layout
                        .placements
                        .into_iter()
                        .filter(|p| {
                            crate::layout::visible(
                                *p,
                                ui.get_grid_top(),
                                ui.get_grid_viewport_height(),
                            ) && p.x + p.width >= ui.get_grid_left() - 100.
                                && p.x <= ui.get_grid_left() + ui.get_grid_width() + 100.
                        })
                        .collect();
                    let visible_keys: std::collections::HashSet<_> = visible
                        .iter()
                        .map(|p| prepared[p.index].media.key())
                        .collect();
                    let on_screen:std::collections::HashSet<_>=visible.iter().filter(|p|p.y+p.height>=ui.get_grid_top() && p.y<=ui.get_grid_top()+ui.get_grid_viewport_height()).map(|p|prepared[p.index].media.key()).collect();
                    let pending_keys:std::collections::HashSet<_>=visible.iter().filter(|p|!animation_candidate(&prepared[p.index].media) || on_screen.contains(&prepared[p.index].media.key())).map(|p|prepared[p.index].media.key()).collect();
                    let failed_previews = {
                        let mut pending = context.pending_thumbnails.lock().unwrap();
                        pending.retain(&pending_keys);
                        pending.failed_keys().clone()
                    };
                    context.preview_animations.lock().unwrap().retain(&on_screen);
                    let mut cards = Vec::with_capacity(visible.len());
                    let mut previews = Vec::new();
                    let mut cache = context.thumbnails.lock().unwrap();
                    let retained = (preferences.media_cache_mb as usize * 1024 * 1024
                        / (360 * 420 * 4))
                        .min(64);
                    if cache.len() > retained {
                        cache.retain(|key, _| visible_keys.contains(key));
                    }
                    for p in visible {
                        let item = &prepared[p.index];
                        let media = &item.media;
                        let key = media.key();
                        let thumbnail = cache.get(&key).map(Thumbnail::image).unwrap_or_default();
                        let preview_failed = failed_previews.contains(&key);
                        cards.push(MediaCard {
                            index: item.index as i32,
                            key: key.clone().into(),
                            revision: generation.to_string().into(),
                            downloadable: crate::downloads::download_permitted(media) && media.original_url.is_some(),
                            source_available: public_https(&media.source_url).is_ok(),
                            loading: !cache.contains_key(&key) && media.preview_url.is_some() && !preview_failed,
                            preview_unavailable: !cache.contains_key(&key) && (preview_failed || media.preview_url.is_none()),
                            preview_retryable: preview_failed,
                            title: media.title.clone().into(),
                            subtitle: format!(
                                "{} · {}{}",
                                media.provider,
                                media.author.as_deref().unwrap_or("Creator not supplied"),
                                if item.group.sources.len() > 1 {
                                    format!(
                                        " · {} sources{}",
                                        item.group.sources.len(),
                                        if item.group.visually_similar {
                                            " · Visually similar"
                                        } else {
                                            ""
                                        }
                                    )
                                } else {
                                    String::new()
                                }
                            )
                            .into(),
                            thumbnail,
                            favorite: context.favorites.lock().unwrap().contains(&key),
                            px: p.x,
                            py: p.y,
                            card_width: p.width,
                            card_height: p.height,
                        });
                        let animate=on_screen.contains(&key) && !ui.get_effective_reduced_motion() && animation_candidate(media);
                        if (!cache.contains_key(&key) || (animate && !context.preview_animations.lock().unwrap().items.contains_key(&key)))
                            && let Some(url) = media.preview_url.clone()
                        {
                            previews.push((key, url, animate));
                        }
                    }
                    drop(cache);
                    for (key, url, animate) in previews { context.load_thumbnail(key, url, generation, animate); }
                    ui.set_media_cards(ModelRc::new(VecModel::from(cards)));
                });
            })
            .await;
        });
    }

    fn load_thumbnail(&self, key: String, url: String, generation: u64, animate: bool) {
        let Some(ticket) = self.pending_thumbnails.lock().unwrap().request(&key) else {
            return;
        };
        let context = self.clone();
        self.runtime.spawn(async move {
            let permit = tokio::select! { biased; _ = ticket.cancel.cancelled() => return, permit = context.image_slots.clone().acquire_owned() => permit };
            let Ok(_permit) = permit else {
                return;
            };
            if context.generation.load(Ordering::SeqCst) != generation {
                return;
            }
            let result = async {
                if std::env::args().any(|a| matches!(a.as_str(),"--browsing-smoke"|"--shutdown-smoke"|"--library-smoke")) {
                    let delay=if std::env::args().any(|a|a=="--shutdown-smoke") {Duration::from_secs(30)} else {Duration::from_millis(500)};
                    tokio::select! { biased; _=ticket.cancel.cancelled()=>return Err("Thumbnail cancelled".into()), _=tokio::time::sleep(delay)=>{} }
                    return Ok(((120, 100, vec![120u8; 120 * 100 * 4]),vec![]));
                }
                let cancel = context.cancellation.lock().unwrap().clone();
                let provider=key.split(':').next().unwrap_or("").to_owned();
                let bytes = tokio::select!{biased; _=ticket.cancel.cancelled()=>return Err("Thumbnail cancelled".into()),_=cancel.cancelled()=>return Err("Thumbnail cancelled".into()),b=yasomi_engine::api::cached_media_bytes(provider,url,MAX_THUMBNAIL_BYTES)=>b?};
                context.pending_thumbnails.lock().unwrap().publish(&key,&ticket,|| {
                    if context.generation.load(Ordering::SeqCst)==generation {
                        let mut metrics=context.metrics.lock().unwrap();
                        if metrics.search_first_thumbnail_bytes_ms.is_none() {metrics.search_first_thumbnail_bytes_ms=metrics.search_started.map(|t|t.elapsed().as_millis());}
                    }
                });
                tokio::task::spawn_blocking(move || {
                    let still=decode_thumbnail(&bytes)?;
                    let frames=if animate {crate::animation::decode_preview(&bytes).unwrap_or_default()}else {vec![]};
                    Ok::<_,String>((still,frames))
                })
                    .await
                    .map_err(|e| e.to_string())?
            }
            .await;
            if let Ok(((width, height, pixels),frames)) = result {
                if context.generation.load(Ordering::SeqCst) != generation { return; }
                let published = context.pending_thumbnails.lock().unwrap().publish(&key, &ticket, || {
                context.preview_animations.lock().unwrap().insert(key.clone(),frames,generation);
                {
                    let mut metrics = context.metrics.lock().unwrap();
                    if metrics.search_first_thumbnail_ms.is_none() {
                        metrics.search_first_thumbnail_ms =
                            metrics.search_started.map(|t| t.elapsed().as_millis());
                    }
                }
                context.thumbnails.lock().unwrap().insert(
                    key.clone(),
                    Thumbnail {
                        width,
                        height,
                        pixels: Arc::new(pixels),
                    },
                );
                });
                if published { context.render(generation); }
            } else if context.generation.load(Ordering::SeqCst) == generation
                && context.pending_thumbnails.lock().unwrap().mark_failed(&key, &ticket) {
                context.render(generation);
            }
        });
    }

    fn browsing_controls(&self) {
        let browser = self.browser.lock().unwrap();
        let rows = browser
            .windows
            .iter()
            .map(|(id, w)| crate::BrowseRow {
                id: id.clone().into(),
                detail: format!(
                    "{} · {}{}{}{}",
                    id,
                    if w.page == 0 {
                        "No successful page".to_owned()
                    } else {
                        format!("page {}", w.page)
                    },
                    if w.busy { " · loading" } else { "" },
                    w.failed
                        .map(|page| format!(" · failed page {page}"))
                        .unwrap_or_default(),
                    if w.error.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", w.error)
                    }
                )
                .into(),
                previous: w.page > 1 && !w.busy,
                next: w.next.is_some() && !w.busy,
                retry: w.failed.is_some() && !w.busy,
            })
            .collect::<Vec<_>>();
        let busy = browser.busy();
        let failed = browser.windows.values().any(|w| !w.error.is_empty());
        let more = browser
            .windows
            .values()
            .any(|w| w.next.is_some() && !w.busy);
        drop(browser);
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            ui.set_browse_providers(ModelRc::new(VecModel::from(
                rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            )));
            ui.set_browse_rows(ModelRc::new(VecModel::from(rows)));
            if failed {
                ui.set_show_source_pages(true);
            }
            ui.set_busy(busy);
            ui.set_can_load_more(more);
        });
    }
    fn search(&self, query: String, append: bool, private: bool, safe_only: bool) {
        if !self.require_preferences() {
            return;
        }
        if append {
            let pages = self
                .browser
                .lock()
                .unwrap()
                .windows
                .iter()
                .filter_map(|(id, w)| {
                    (!w.busy)
                        .then_some(w.next)
                        .flatten()
                        .map(|p| (id.clone(), p))
                })
                .collect();
            self.request_pages(pages);
            return;
        }
        self.suggestion_revision.fetch_add(1, Ordering::SeqCst);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_search_suggestions(ModelRc::default());
        }
        if query.trim().is_empty() {
            self.status("Enter a search term to begin.");
            return;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        let cancellation = yasomi_engine::CancellationToken::new();
        {
            let mut active = self.cancellation.lock().unwrap();
            active.cancel();
            *active = cancellation;
        }
        self.pending_thumbnails.lock().unwrap().clear();
        self.next_pages.lock().unwrap().clear();
        self.media.lock().unwrap().clear();
        *self.current_query.lock().unwrap() = query.clone();
        let preferences = self.preferences.lock().unwrap().clone();
        let private = private || preferences.private;
        let selected = self.selected.lock().unwrap().clone();
        let include_unrated_archives = self
            .ui
            .upgrade()
            .is_some_and(|ui| ui.get_include_unrated_archives());
        let providers = self
            .providers
            .iter()
            .filter(|p| !safe_only || include_unrated_archives || !p.unrated_archive)
            .filter(|p| {
                if selected.is_empty() {
                    p.can_join_hybrid() && !preferences.disabled.contains(&p.id)
                } else {
                    p.search && p.id == selected
                }
            })
            .map(|p| (p.id.clone(), 1))
            .collect::<Vec<_>>();
        let mut browser = crate::browsing::Browser::new(
            query.clone(),
            safe_only,
            preferences
                .blocklist
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        );
        browser.include_unrated_archives = include_unrated_archives;
        *self.browser.lock().unwrap() = browser;
        {
            let mut metrics = self.metrics.lock().unwrap();
            metrics.search_started = Some(std::time::Instant::now());
            metrics.search_first_response_ms = None;
            metrics.search_first_thumbnail_bytes_ms = None;
            metrics.search_first_thumbnail_ms = None;
        }
        if !private {
            self.runtime
                .spawn_blocking(move || storage::history(Some(&query)));
        }
        if providers.is_empty() {
            if safe_only
                && self
                    .providers
                    .iter()
                    .any(|p| p.unrated_archive && p.id == selected)
            {
                self.status("This archive does not supply ratings. Choose whether to include its unrated results.");
            } else {
                self.status("No searchable providers are enabled for these content settings.");
            }
        }
        self.render(self.generation.load(Ordering::SeqCst));
        self.request_pages(providers);
    }
    fn browse_provider(&self, id: &str, action: &str) {
        if !self.require_preferences() {
            return;
        }
        let page = self.browser.lock().unwrap().windows.get(id).and_then(|w| {
            if w.busy {
                return None;
            }
            match action {
                "previous" => (w.page > 1).then(|| w.page - 1),
                "next" => w.next,
                "retry" => w.failed,
                _ => None,
            }
        });
        if let Some(page) = page {
            self.request_pages(vec![(id.into(), page)]);
        }
    }
    fn request_pages(&self, pages: Vec<(String, u32)>) {
        let generation = self.generation.load(Ordering::SeqCst);
        let cancel = self.cancellation.lock().unwrap().clone();
        let weight = 12
            / self
                .preferences
                .lock()
                .unwrap()
                .network_concurrency
                .clamp(1, 4) as u32;
        let mut browser = self.browser.lock().unwrap();
        let query = browser.query.clone();
        let safe_only = browser.safe_only;
        let include_unrated_archives = browser.include_unrated_archives;
        let excluded_tags = browser.excluded_tags.clone();
        let requests = pages
            .into_iter()
            .filter_map(|(id, page)| browser.begin(&id, page).map(|epoch| (id, page, epoch)))
            .collect::<Vec<_>>();
        drop(browser);
        self.browsing_controls();
        if !requests.is_empty() {
            self.status("Loading independent provider pages… Older pages are fetched again; each source keeps one bounded page.");
        }
        for (provider, page, epoch) in requests {
            let context = self.clone();
            let query = query.clone();
            let excluded_tags = excluded_tags.clone();
            let cancel = cancel.clone();
            self.runtime.spawn(async move {
                let result = async {
                    let _permit=tokio::select! { biased; _=cancel.cancelled()=>return Err("Cancelled".into()), p=context.search_slots.clone().acquire_many_owned(weight)=>p.map_err(|e|e.to_string())? };
                    if std::env::args().any(|a|a=="--browsing-smoke") {
                        assert_eq!(query,"committed fixture");
                        assert!(safe_only);
                        assert_eq!(excluded_tags,vec!["fixtureblocked"]);
                        if provider=="artic" { tokio::time::sleep(Duration::from_millis(250)).await; }
                        if provider=="wikimedia" && page==2 && epoch<6 { return Err("Fixture provider outage".into()); }
                        let items=(0..60).map(|n|Media {provider:provider.clone(),id:format!("{page}-{n}"),title:format!("{provider} page {page} record {n}"),source_url:format!("https://example.org/{provider}/{page}/{n}"),preview_url:Some(format!("https://example.org/preview/{provider}/{page}/{n}")),..Default::default()}).collect();
                        return Ok((items,Some(page+1)));
                    }
                    let safe_only = safe_only && !(include_unrated_archives && yasomi_engine::providers::is_unrated_archive(&provider));
                    let response=context.engine.search(yasomi_engine::SearchRequest {protocol_version:1,query,providers:vec![provider.clone()],page,safe_only,excluded_tags},cancel).await.map_err(|e|e.to_string())?;
                    let response=serde_json::from_value::<SearchResponse>(serde_json::to_value(response).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
                    if context.browser.lock().unwrap().owns(&provider,epoch) {
                        let mut metrics=context.metrics.lock().unwrap();
                        if context.generation.load(Ordering::SeqCst)==generation && metrics.search_first_response_ms.is_none() {metrics.search_first_response_ms=metrics.search_started.map(|t|t.elapsed().as_millis());}
                    }
                    if !response.errors.is_empty() { return Err(response.errors.iter().map(|error|error.get("message").and_then(|message|message.as_str()).or_else(||error.as_str()).unwrap_or("Provider request failed")).collect::<Vec<_>>().join(" · ")); }
                    Ok::<_,String>((response.results,response.next_pages.get(&provider).copied()))
                }.await;
                let _=context.ui.clone().upgrade_in_event_loop(move |ui| {
                    if context.generation.load(Ordering::SeqCst)!=generation { return; }
                    let mut browser=context.browser.lock().unwrap();
                    if !browser.complete(&provider,page,epoch,result) { return; }
                    let items=browser.items();
                    let next=browser.windows.iter().filter_map(|(id,w)|w.next.map(|p|(id.clone(),p))).collect();
                    drop(browser);
                    // Page replacement invalidates raw card indices. Close the viewer first.
                    context.close_viewer(&ui);
                    ui.set_media_cards(ModelRc::default());
                    context.display_order.lock().unwrap().clear();
                    *context.playback.lock().unwrap()=None;
                    *context.media.lock().unwrap()=items;
                    *context.next_pages.lock().unwrap()=next;
                    ui.set_status(format!("{} source records · One bounded page per source. Previous pages can be fetched again.",context.media.lock().unwrap().len()).into());
                    context.metrics.lock().unwrap().results=context.media.lock().unwrap().len();
                    context.browsing_controls();
                    context.render(generation);
                });
            });
        }
    }
    fn view(&self, index: usize) {
        let Some(media) = self.media.lock().unwrap().get(index).cloned() else {
            return;
        };
        *self.viewer.lock().unwrap() = index;
        let open_revision = self.viewer_open_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let generation = self.generation.load(Ordering::SeqCst);
        self.viewer_revision.fetch_add(1, Ordering::SeqCst);
        self.viewer_cancellation.lock().unwrap().cancel();
        *self.viewer_post.lock().unwrap() = 0;
        let post_urls = crate::post_images::urls(&media);
        *self.playback.lock().unwrap() = None;
        let group = self
            .result_groups
            .lock()
            .unwrap()
            .get(&media.key())
            .cloned();
        let sources = group
            .as_ref()
            .filter(|g| g.sources.len() > 1)
            .map(|g| {
                g.sources
                    .iter()
                    .map(|m| {
                        format!(
                            "{} · {} · {}\n{}\n{}",
                            m.provider,
                            m.author.as_deref().unwrap_or("Creator not supplied"),
                            m.license.as_deref().unwrap_or("License unknown"),
                            m.source_url,
                            m.attribution
                                .as_deref()
                                .unwrap_or("Attribution not supplied")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n")
            })
            .unwrap_or_default();
        let large_url = if std::env::args()
            .any(|a| matches!(a.as_str(), "--presentation-smoke" | "--library-smoke"))
        {
            None
        } else {
            post_urls.first().cloned()
        };
        let opening = self.clone();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if opening.viewer_open_revision.load(Ordering::SeqCst) != open_revision
                || opening.generation.load(Ordering::SeqCst) != generation
            {
                return;
            }
            ui.set_viewer_image(slint::Image::default());
            ui.set_animation_available(false);
            ui.set_animation_playing(true);
            ui.set_post_image_count(post_urls.len() as i32);
            ui.set_post_image_index(0);
            ui.set_copy_image_allowed(
                crate::downloads::download_permitted(&media) && !post_urls.is_empty(),
            );
            ui.set_viewer_group_count(group.as_ref().map(|g| g.sources.len() as i32).unwrap_or(1));
            ui.set_viewer_group_label(
                if group.as_ref().is_some_and(|g| g.visually_similar) {
                    "Visually similar sources"
                } else {
                    "Identical sources"
                }
                .into(),
            );
            let cards = ui.get_media_cards();
            for card in cards.iter() {
                if card.index == index as i32 {
                    ui.set_viewer_image(card.thumbnail);
                    break;
                }
            }
            ui.set_viewer_key(media.key().into());
            ui.set_viewer_index(index as i32);
            ui.set_viewer_favorite(opening.favorites.lock().unwrap().contains(&media.key()));
            ui.set_creator_available(crate::media_details::creator_url(&media).is_some());
            ui.set_viewer_source_available(!media.source_url.is_empty());
            ui.set_viewer_download_allowed(
                crate::downloads::download_permitted(&media) && media.original_url.is_some(),
            );
            let reported = crate::media_details::reported(&media);
            ui.set_viewer_title(media.title.into());
            ui.set_viewer_detail(
                format!(
                    "{} · {} · {}\n{}\n{}\n{}\n{}",
                    media.provider,
                    media.author.as_deref().unwrap_or("Creator not supplied"),
                    media.license.as_deref().unwrap_or("License unknown"),
                    media.source_url,
                    media
                        .attribution
                        .as_deref()
                        .unwrap_or("Attribution details not supplied"),
                    reported,
                    sources
                )
                .into(),
            );
            ui.set_show_viewer(true);
        });
        if let Some(url) = large_url {
            self.load_viewer_image(index, url);
        }
    }
    fn next_post_image(&self, direction: i32) {
        let index = *self.viewer.lock().unwrap();
        let Some(media) = self.media.lock().unwrap().get(index).cloned() else {
            return;
        };
        let urls = crate::post_images::urls(&media);
        if urls.len() < 2 {
            return;
        }
        let position = (*self.viewer_post.lock().unwrap() as i32 + direction)
            .rem_euclid(urls.len() as i32) as usize;
        *self.viewer_post.lock().unwrap() = position;
        *self.playback.lock().unwrap() = None;
        if let Some(ui) = self.ui.upgrade() {
            ui.set_post_image_index(position as i32);
            ui.set_animation_available(false);
        }
        self.load_viewer_image(index, urls[position].clone());
    }
    fn load_viewer_image(&self, index: usize, url: String) {
        let revision = self.viewer_revision.fetch_add(1, Ordering::SeqCst) + 1;
        let cancel = self.cancellation.lock().unwrap().child_token();
        {
            let mut previous = self.viewer_cancellation.lock().unwrap();
            previous.cancel();
            *previous = cancel.clone();
        }
        if std::env::args()
            .any(|a| matches!(a.as_str(), "--presentation-smoke" | "--library-smoke"))
        {
            return;
        }
        {
            let context = self.clone();
            let generation = self.generation.load(Ordering::SeqCst);
            self.runtime.spawn(async move {
                let result = async {
                    let bytes = fetch_bounded(&url, 32 * 1024 * 1024, &cancel).await?;
                    tokio::task::spawn_blocking(move || {
                        let still = decode_scaled(&bytes, 2400, 2400)?;
                        let frames = crate::animation::decode(&bytes);
                        Ok::<_, String>((still, frames))
                    })
                    .await
                    .map_err(|e| e.to_string())?
                }
                .await;
                if let Ok(((width, height, pixels), frames)) = result {
                    let _ = context.ui.clone().upgrade_in_event_loop(move |ui| {
                        if context.generation.load(Ordering::SeqCst) == generation
                            && context.viewer_revision.load(Ordering::SeqCst) == revision
                            && *context.viewer.lock().unwrap() == index
                            && ui.get_show_viewer()
                        {
                            ui.set_viewer_image(
                                Thumbnail {
                                    width,
                                    height,
                                    pixels: Arc::new(pixels),
                                }
                                .image(),
                            );
                            match frames {
                                Ok(frames) if frames.len() > 1 => {
                                    *context.playback.lock().unwrap() =
                                        Some(crate::animation::Playback {
                                            frames,
                                            position: 0,
                                            deadline: std::time::Instant::now(),
                                            media_index: index,
                                            generation,
                                        });
                                    ui.set_animation_available(true);
                                }
                                Err(e) => ui.set_viewer_detail(
                                    format!("{}\nStatic preview: {e}", ui.get_viewer_detail())
                                        .into(),
                                ),
                                _ => {}
                            }
                        }
                    });
                }
            });
        }
    }
}

async fn fetch_bounded(
    value: &str,
    limit: usize,
    cancel: &yasomi_engine::CancellationToken,
) -> Result<Vec<u8>, String> {
    yasomi_engine::network::media_bytes(value, limit, cancel)
        .await
        .map_err(|e| e.to_string())
}

fn decode_thumbnail(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    decode_scaled(bytes, 360, 420)
}
fn animation_candidate(media: &Media) -> bool {
    ["format", "mime_type", "media_type"].iter().any(|key| {
        media
            .extra
            .get(*key)
            .and_then(|v| v.as_str())
            .is_some_and(|s| {
                matches!(
                    s.to_ascii_lowercase().as_str(),
                    "gif" | "webp" | "image/gif" | "image/webp"
                )
            })
    }) || media
        .preview_url
        .as_deref()
        .and_then(|v| url::Url::parse(v).ok())
        .is_some_and(|url| {
            let path = url.path().to_ascii_lowercase();
            path.ends_with(".gif") || path.ends_with(".webp")
        })
}
fn decode_scaled(bytes: &[u8], width: u32, height: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| e.to_string())?
        .thumbnail(width, height)
        .into_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let boot = std::time::Instant::now();
    let storage_fixture = prepare_storage_fixture()?;
    crate::fonts::initialize()?;
    let ui = AppWindow::new()?;
    let render_observation = crate::render_observation::Observation::attach(ui.window());
    let providers: Vec<Provider> = serde_json::from_str(&yasomi_engine::api::providers_json())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let context = Context {
        ui: ui.as_weak(),
        runtime: runtime.handle().clone(),
        media: Arc::default(),
        providers: Arc::new(providers),
        selected: Arc::default(),
        generation: Arc::default(),
        next_pages: Arc::default(),
        browser: Arc::default(),
        search_slots: Arc::new(tokio::sync::Semaphore::new(12)),
        viewer: Arc::default(),
        viewer_post: Arc::default(),
        viewer_revision: Arc::default(),
        viewer_open_revision: Arc::default(),
        viewer_cancellation: Arc::new(Mutex::new(yasomi_engine::CancellationToken::new())),
        suggestion_revision: Arc::default(),
        collection_revision: Arc::default(),
        collection_filter: Arc::default(),
        active_collection: Arc::default(),
        collection_cancellation: Arc::new(Mutex::new(yasomi_engine::CancellationToken::new())),
        clipboard: crate::clipboard::Service::new(),
        clipboard_slots: Arc::new(tokio::sync::Semaphore::new(1)),
        image_slots: Arc::new(tokio::sync::Semaphore::new(4)),
        engine: yasomi_engine::Engine::new()?,
        cancellation: Arc::new(Mutex::new(yasomi_engine::CancellationToken::new())),
        favorites: Arc::default(),
        thumbnails: Arc::default(),
        pending_thumbnails: Arc::default(),
        preview_animations: Arc::default(),
        preferences: Arc::default(),
        downloads: crate::downloads::Queue::new(ui.as_weak()),
        playback: Arc::default(),
        metrics: Arc::default(),
        render_revision: Arc::default(),
        result_filter: Arc::default(),
        current_query: Arc::default(),
        result_groups: Arc::default(),
        display_order: Arc::default(),
        presentation_slots: Arc::new(tokio::sync::Semaphore::new(1)),
        startup: Arc::default(),
        preference_writes: Arc::default(),
        preference_revision: Arc::default(),
        motion_pending: Arc::default(),
    };
    let account_manager =
        crate::accounts::Manager::bind(&ui, context.runtime.clone(), context.startup.clone());
    let transition_ui = ui.as_weak();
    ui.on_prepare_page_transition(move || {
        if let Some(ui) = transition_ui.upgrade() {
            ui.set_page_ready(false);
        }
        let weak = transition_ui.clone();
        slint::Timer::single_shot(Duration::from_millis(1), move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_page_ready(true);
            }
        });
    });
    let ctx = context.clone();
    ui.on_report_content(move || {
        let media=ctx.media.lock().unwrap().get(*ctx.viewer.lock().unwrap()).cloned();
        if let Some(media)=media {
            match public_https(&media.source_url) {
                Ok(url)=>{
                    ctx.status("Opening the original source. Use its Report or contact/moderation options; no report has been submitted by Yasomi.");
                    let worker=ctx.clone();
                    ctx.runtime.spawn_blocking(move || {if open::that(url.as_str()).is_err(){worker.status("Could not open the original platform in your system browser. Copy its source URL and follow the platform's reporting/contact instructions.");}});
                }
                Err(error)=>ctx.status(error),
            }
        }
    });
    let account_shutdown = account_manager.clone();
    let account_fixture = account_manager.clone();
    let account_timer = slint::Timer::default();
    let account_clock = account_manager.clone();
    account_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(1),
        move || account_clock.tick(),
    );
    crate::updates::bind(&ui, context.runtime.clone());
    context.refresh_system_motion();
    let motion_timer = slint::Timer::default();
    let ctx = context.clone();
    motion_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(30),
        move || ctx.refresh_system_motion(),
    );
    let ctx = context.clone();
    ui.on_refresh_system_motion(move || ctx.refresh_system_motion());
    let ctx = context.clone();
    ui.on_close_viewer(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            ctx.close_viewer(&ui);
        }
    });
    let metrics = context.metrics.clone();
    slint::Timer::single_shot(Duration::ZERO, move || {
        metrics.lock().unwrap().startup_event_loop_ms = Some(boot.elapsed().as_millis())
    });
    context.provider_cards_now(&ui);
    let ctx = context.clone();
    ui.on_reflow(move || {
        if ctx.ui.upgrade().is_some() {
            ctx.provider_cards();
            ctx.render(ctx.generation.load(Ordering::SeqCst));
        }
    });
    context.hydrate_preferences();
    ui.set_license_text(format!("Yasomi: GPL-3.0-or-later. Slint distribution uses GPLv3. Dependency SBOM and notices accompany release bundles.\n\n{}\n\nNoto Sans font: SIL Open Font License 1.1\n{}\n\nMaterial Icons by Google: Apache License 2.0\n{}",include_str!("../LICENSE"),include_str!("../assets/fonts/OFL.txt"),include_str!("../LICENSES/Material-Icons-Apache-2.0.txt")).into());
    let ctx = context.clone();
    ui.on_export_diagnostics(move || {
        if !ctx.require_preferences() {return;}
        let p=ctx.preferences.lock().unwrap().clone();let worker=ctx.clone();
        ctx.runtime.spawn_blocking(move||match crate::diagnostics::export(&p) {
            Ok(path)=>{let _=worker.ui.upgrade_in_event_loop(move |ui| {ui.set_diagnostics_path(path.to_string_lossy().to_string().into());ui.set_diagnostics_status("Diagnostics exported. No queries, source URLs, account labels or credentials were included.".into());});}
            Err(error)=>{let _=worker.ui.upgrade_in_event_loop(move |ui|ui.set_diagnostics_status(format!("Could not export diagnostics: {error}").into()));}
        });
    });
    let ctx = context.clone();
    ui.on_retry_preferences(move || ctx.hydrate_preferences());
    let ctx = context.clone();
    ui.on_open_data_directory(move || {
        ctx.runtime.spawn_blocking(|| {
            if let Ok(directory) = storage::data_dir() {
                let _ = open::that(directory);
            }
        });
    });
    let ctx = context.clone();
    ui.on_navigate(move |page| {
        ctx.result_filter.lock().unwrap().clear();
        if page != 5 {
            account_manager.clear();
        }
        ctx.generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut cancel = ctx.cancellation.lock().unwrap();
            cancel.cancel();
            *cancel = yasomi_engine::CancellationToken::new();
        }
        ctx.pending_thumbnails.lock().unwrap().clear();
        if let Some(ui) = ctx.ui.upgrade() {
            ui.set_page(page);
            ui.set_grid_scroll_y(0.);
            ui.set_show_search_options(false);
            ui.set_show_metadata_filters(false);
            ui.set_show_source_pages(false);
            ui.set_busy(false);
            ui.set_can_load_more(false);
            ui.set_result_provider_filter("".into());
            ctx.close_viewer(&ui);
            ui.set_heading(
                match page {
                    0 => "Find your next inspiration.",
                    1 => "Hybrid Search",
                    2 => "Your favorites",
                    3 => "Collections",
                    4 => "Downloads",
                    5 => "Account Manager",
                    9 => "Search history",
                    _ => "Make it yours.",
                }
                .into(),
            );
            ui.set_status(
                match page {
                    0 => "Choose a source. Follow your curiosity.",
                    1 => "Search enabled public APIs together. Each source responds independently.",
                    2 => "Inspiration, kept on this device.",
                    _ => "Your data stays local.",
                }
                .into(),
            );
        }
        if page == 1 {
            ctx.selected.lock().unwrap().clear();
            ctx.media.lock().unwrap().clear();
            ctx.render(ctx.generation.load(Ordering::SeqCst));
        }
        // These pages open unfiltered, so do not leave the last search in their filter box.
        if (page == 2 || page == 9)
            && let Some(ui) = ctx.ui.upgrade()
        {
            ui.set_query("".into());
        }
        if page == 2 {
            load_favorites(&ctx, String::new());
        }
        if page == 3 || page == 4 {
            refresh_summary(&ctx, page == 4);
        }
        if page == 9 {
            refresh_history(&ctx, String::new());
        }
    });
    let ctx = context.clone();
    ui.on_select_provider(move |id| {
        if !ctx.require_preferences() {
            return;
        }
        ctx.result_filter.lock().unwrap().clear();
        if let Some(provider) = ctx.providers.iter().find(|p| p.id == id.as_str()) {
            *ctx.selected.lock().unwrap() = provider.id.clone();
            {
                let mut cancel = ctx.cancellation.lock().unwrap();
                cancel.cancel();
                *cancel = yasomi_engine::CancellationToken::new();
            }
            ctx.pending_thumbnails.lock().unwrap().clear();
            ctx.generation.fetch_add(1, Ordering::SeqCst);
            ctx.media.lock().unwrap().clear();
            if let Some(ui) = ctx.ui.upgrade() {
                ui.set_page(7);
                ui.set_grid_scroll_y(0.);
                let mut preferences = ctx.preferences.lock().unwrap();
                let remember =
                    preferences.remember_provider && !preferences.private && !ui.get_private_mode();
                if remember {
                    preferences.last_provider = provider.id.clone();
                }
                drop(preferences);
                if remember {
                    ctx.persist_preferences();
                }
                ui.set_result_provider_filter("".into());
                ui.set_search_enabled(provider.search);
                ui.set_provider_can_join_hybrid(provider.can_join_hybrid());
                ui.set_selected_unrated_archive(provider.unrated_archive);
                ui.set_heading(provider.name.clone().into());
                ui.set_status(format!("{} · {}", provider.category, provider.status).into());
                ui.set_media_rows(ModelRc::default());
                ui.set_media_cards(ModelRc::default());
                ui.set_selected_provider_id(provider.id.clone().into());
                ui.set_busy(false);
            }
            ctx.provider_cards();
            if provider.id == "pinterest" {
                ctx.status(if cfg!(windows) {
                    "Pinterest results open inside Yasomi."
                } else {
                    "Pinterest results open in your browser."
                });
            } else if !provider.search {
                ctx.status(format!(
                    "{} search is unavailable in Yasomi.",
                    provider.name
                ));
            }
        }
    });
    let ctx = context.clone();
    ui.on_search_home(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            let source = ui.get_home_source_id();
            let query = ui.get_home_query();
            if source.is_empty() || query.trim().is_empty() || !ctx.require_preferences() {
                return;
            }
            ui.invoke_select_provider(source);
            ui.set_query(query);
            ui.invoke_search();
        }
    });
    #[cfg(windows)]
    {
        ui.set_web_in_app(true);
        ui.on_web_back(crate::pinterest::back);
        ui.on_web_closed(crate::pinterest::close);
        let page = ui.as_weak();
        ui.on_web_resized(move || {
            if let Some(ui) = page.upgrade() {
                crate::pinterest::resize(&ui);
            }
        });
    }
    let ctx = context.clone();
    ui.on_open_provider(move || {
        let selected = ctx.selected.lock().unwrap().clone();
        if let Some(provider) = ctx.providers.iter().find(|p| p.id == selected) {
            let query = ctx
                .ui
                .upgrade()
                .map(|ui| ui.get_query().to_string())
                .unwrap_or_default();
            match website_url(&provider.id, &provider.homepage, &query) {
                Ok(url) => {
                    #[cfg(windows)]
                    if provider.id == "pinterest"
                        && let Some(ui) = ctx.ui.upgrade()
                    {
                        match crate::pinterest::open(&ui, url.as_str()) {
                            Ok(()) => return,
                            Err(error) => ctx.status(format!(
                                "Could not show Pinterest inside Yasomi, so it opens in your browser: {error}"
                            )),
                        }
                    }
                    let ctx = ctx.clone();
                    ctx.clone().runtime.spawn_blocking(move || {
                        if let Err(error) = open::that(url.as_str()) {
                            ctx.status(error.to_string());
                        }
                    });
                }
                Err(error) => ctx.status(error),
            }
        }
    });
    let ctx = context.clone();
    ui.on_search(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            ui.set_show_search_options(false);
            ui.set_show_metadata_filters(false);
            if ui.get_page() == 2 {
                load_favorites(&ctx, ui.get_query().to_string());
            } else if ui.get_page() == 8 {
                let name = ctx.active_collection.lock().unwrap().clone();
                ctx.load_collection(name, ui.get_query().to_string());
            } else {
                ctx.search(
                    ui.get_query().to_string(),
                    false,
                    ui.get_private_mode(),
                    ui.get_safe_only(),
                );
            }
        }
    });
    let ctx = context.clone();
    ui.on_suggest_history(move || ctx.suggest_history());
    let ctx = context.clone();
    ui.on_select_suggestion(move |query| {
        if !ctx.require_preferences() {
            return;
        }
        if let Some(ui) = ctx.ui.upgrade() {
            if ui.get_private_mode() || ctx.preferences.lock().unwrap().private {
                return;
            }
            ui.set_query(query);
            ctx.suggestion_revision.fetch_add(1, Ordering::SeqCst);
            ui.set_search_suggestions(ModelRc::default());
        }
    });
    let ctx = context.clone();
    ui.on_next_post_image(move |direction| ctx.next_post_image(direction));
    let ctx = context.clone();
    ui.on_viewer_visibility_changed(move || {
        if ctx.ui.upgrade().is_some_and(|ui| !ui.get_show_viewer()) {
            ctx.viewer_revision.fetch_add(1, Ordering::SeqCst);
            ctx.viewer_cancellation.lock().unwrap().cancel();
            *ctx.playback.lock().unwrap() = None;
        }
    });
    let ctx = context.clone();
    ui.on_load_more(move || {
        if let Some(ui) = ctx.ui.upgrade()
            && matches!(ui.get_page(), 1 | 7)
            && !ui.get_busy()
        {
            ctx.search(
                ui.get_query().to_string(),
                true,
                ui.get_private_mode(),
                ui.get_safe_only(),
            );
        }
    });
    let ctx = context.clone();
    ui.on_browse_provider(move |id, action| ctx.browse_provider(&id, &action));
    let ctx = context.clone();
    ui.on_retry_thumbnail(move |key, revision| {
        let generation = ctx.generation.load(Ordering::SeqCst);
        if revision.as_str() == generation.to_string()
            && ctx.pending_thumbnails.lock().unwrap().retry(&key)
        {
            ctx.render(generation);
        }
    });
    let ctx = context.clone();
    ui.on_combination(move |action| {
        if !ctx.require_preferences() {
            return;
        }
        let Some(ui) = ctx.ui.upgrade() else {
            return;
        };
        let name = ui.get_combination_name().trim().to_owned();
        let mut p = ctx.preferences.lock().unwrap();
        match action.as_str() {
            "save" => {
                let ids = ctx
                    .providers
                    .iter()
                    .filter(|s| s.can_join_hybrid() && !p.disabled.contains(&s.id))
                    .map(|s| s.id.clone())
                    .collect::<Vec<_>>();
                if let Err(error) = storage::validate_combination(&name, &ids) {
                    drop(p);
                    ctx.status(error);
                    return;
                }
                if p.provider_combinations.len() >= 32
                    && !p.provider_combinations.contains_key(&name)
                {
                    drop(p);
                    ctx.status("Save at most 32 provider combinations.");
                    return;
                }
                p.provider_combinations.insert(name.clone(), ids);
            }
            "use" => {
                let Some(ids) = p.provider_combinations.get(&name).cloned() else {
                    drop(p);
                    ctx.status("Choose a saved provider combination.");
                    return;
                };
                p.disabled = ctx
                    .providers
                    .iter()
                    .filter(|s| s.can_join_hybrid() && !ids.contains(&s.id))
                    .map(|s| s.id.clone())
                    .collect();
            }
            "delete" => {
                p.provider_combinations.remove(&name);
            }
            _ => return,
        }
        let names = p
            .provider_combinations
            .keys()
            .map(|s| s.clone().into())
            .collect::<Vec<_>>();
        drop(p);
        ui.set_combination_names(ModelRc::new(VecModel::from(names)));
        ctx.persist_preferences();
        ctx.provider_cards();
        ctx.status(format!(
            "Provider combination {name}: {action}. Changes apply to the next submitted search."
        ));
    });
    let ctx = context.clone();
    ui.on_apply_hybrid_group(move || {
        if !ctx.require_preferences() {return;}
        let Some(ui)=ctx.ui.upgrade() else {return;};let group=ui.get_hybrid_group().to_string();
        if !["All usable sources","Inspiration","Illustrations","GIFs","Community","Wallpapers","Photography","Open media"].contains(&group.as_str()) {ctx.status("Choose a registered provider category.");return;}
        let usable=ctx.providers.iter().filter(|p|p.can_join_hybrid() && (group=="All usable sources" || p.category==group)).map(|p|p.id.clone()).collect::<Vec<_>>();
        let mut p=ctx.preferences.lock().unwrap();p.disabled.retain(|id|!ctx.providers.iter().any(|v|v.id==*id && v.can_join_hybrid()));p.disabled.extend(ctx.providers.iter().filter(|v|v.can_join_hybrid() && !usable.contains(&v.id)).map(|v|v.id.clone()));drop(p);
        ui.set_enabled_provider_count(usable.len() as i32);
        ctx.persist_preferences();ctx.provider_cards();
        ctx.status(if usable.is_empty() {format!("{group} has no usable native search provider. Its sources remain available from the source directory in their documented access modes.")} else {format!("{} native providers in {group} enabled for the next submitted search.",usable.len())});
    });
    let ctx = context.clone();
    ui.on_view(move |index| ctx.view(index.max(0) as usize));
    let ctx = context.clone();
    ui.on_media_action(move |key,revision,action| {
        if !ctx.require_preferences() || revision.as_str()!=ctx.generation.load(Ordering::SeqCst).to_string() {ctx.status("This result menu belongs to an earlier page. Open the current result's menu again.");return;}
        let Some(index)=ctx.media.lock().unwrap().iter().position(|m|m.key()==key.as_str()) else {ctx.status("This result is no longer on the current page.");return;};
        let Some(ui)=ctx.ui.upgrade() else {return;};
        match action.as_str() {
            "view"=>ctx.view(index),
            "favorite"=>ui.invoke_favorite(index as i32),
            "source"|"copy-source"|"download"=>{
                *ctx.viewer.lock().unwrap()=index;*ctx.viewer_post.lock().unwrap()=0;
                match action.as_str() {"source"=>ui.invoke_open_source(),"copy-source"=>ui.invoke_copy_source(),_=>download(&ctx)}
            }
            "remove" if ui.get_page()==8=>ui.invoke_remove_collection_item(key),
            _=>{}
        }
    });
    let ctx = context.clone();
    ui.on_open_creator(move || {
        if !ctx.require_preferences() {
            return;
        }
        let media = ctx
            .media
            .lock()
            .unwrap()
            .get(*ctx.viewer.lock().unwrap())
            .cloned();
        if let Some(url) = media.as_ref().and_then(crate::media_details::creator_url) {
            let worker = ctx.clone();
            ctx.runtime.spawn_blocking(move || {
                if let Err(error) = open::that(url) {
                    worker.status(format!("Could not open creator: {error}"));
                }
            });
        } else {
            ctx.status("No public creator URL was reported.");
        }
    });
    let ctx = context.clone();
    ui.on_next_media(move |direction| {
        let order = ctx.display_order.lock().unwrap().clone();
        let len = order.len();
        if len > 0 {
            let current = *ctx.viewer.lock().unwrap();
            let media = ctx.media.lock().unwrap();
            let groups = ctx.result_groups.lock().unwrap();
            let current_group = media.get(current).and_then(|m| groups.get(&m.key()));
            let at = order
                .iter()
                .position(|&i| {
                    i == current
                        || current_group.is_some_and(|group| {
                            media
                                .get(i)
                                .and_then(|m| groups.get(&m.key()))
                                .is_some_and(|candidate| Arc::ptr_eq(group, candidate))
                        })
                })
                .unwrap_or(0);
            let index = (at as i32 + direction).rem_euclid(len as i32) as usize;
            drop(groups);
            drop(media);
            ctx.view(order[index]);
        }
    });
    let ctx = context.clone();
    ui.on_next_source(move || {
        let index = *ctx.viewer.lock().unwrap();
        let media = ctx.media.lock().unwrap().get(index).cloned();
        let group = media
            .as_ref()
            .and_then(|m| ctx.result_groups.lock().unwrap().get(&m.key()).cloned());
        if let Some(media) = media
            && let Some(group) = group
        {
            let position = group
                .sources
                .iter()
                .position(|m| yasomi_engine::results::media_key(m) == media.key())
                .unwrap_or(0);
            let key = yasomi_engine::results::media_key(
                &group.sources[(position + 1) % group.sources.len()],
            );
            let next = ctx
                .media
                .lock()
                .unwrap()
                .iter()
                .position(|m| m.key() == key);
            if let Some(next) = next {
                ctx.view(next);
            }
        }
    });
    let ctx = context.clone();
    ui.on_favorite(move |index| {
        let Some(media) = ctx
            .media
            .lock()
            .unwrap()
            .get(index.max(0) as usize)
            .cloned()
        else {
            return;
        };
        let ctx = ctx.clone();
        let generation = ctx.generation.load(Ordering::SeqCst);
        let key = media.key();
        ctx.clone().runtime.spawn(async move {
            let result =
                tokio::task::spawn_blocking(move || storage::toggle_favorite(&media)).await;
            match result {
                Ok(Ok(saved)) => {
                    if saved {
                        ctx.favorites.lock().unwrap().insert(key.clone());
                    } else {
                        ctx.favorites.lock().unwrap().remove(&key);
                    }
                    let _ = ctx.ui.upgrade_in_event_loop(move |ui| {
                        if ui.get_viewer_key() == key.as_str() {
                            ui.set_viewer_favorite(saved);
                        }
                    });
                    ctx.status(if saved {
                        "Added to local favorites"
                    } else {
                        "Removed from favorites"
                    });
                    ctx.render(generation);
                }
                _ => ctx.status("Could not update favorites"),
            };
        });
    });
    let ctx = context.clone();
    ui.on_open_source(move || {
        let media = ctx
            .media
            .lock()
            .unwrap()
            .get(*ctx.viewer.lock().unwrap())
            .cloned();
        if let Some(media) = media {
            match public_https(&media.source_url) {
                Ok(url) => {
                    let ctx = ctx.clone();
                    ctx.clone().runtime.spawn_blocking(move || {
                        if let Err(error) = open::that(url.as_str()) {
                            ctx.status(error.to_string());
                        }
                    });
                }
                Err(error) => ctx.status(error),
            }
        }
    });
    let ctx = context.clone();
    ui.on_download(move || download(&ctx));
    let ctx = context.clone();
    ui.on_copy_image(move || ctx.copy_image());
    let ctx = context.clone();
    ui.on_save_settings(move || {
        if !ctx.require_preferences() {
            return;
        }
        if let Some(ui) = ctx.ui.upgrade() {
            let mut preferences = ctx.preferences.lock().unwrap().clone();
            let cache_changed = preferences.media_cache_mb != ui.get_media_cache_mb()
                || preferences.media_cache_ttl != ui.get_media_cache_ttl();
            preferences.private = ui.get_private_mode();
            preferences.remember_provider = ui.get_remember_provider();
            if !preferences.remember_provider {
                preferences.last_provider.clear();
            }
            preferences.performance = ui.get_performance_mode();
            preferences.reduced_motion = ui.get_reduced_motion();
            preferences.light = ui.get_light_theme();
            preferences.columns = ui.get_column_preference();
            preferences.safe_only = ui.get_safe_only();
            preferences.blocklist = ui.get_blocklist().to_string();
            preferences.accent = ui.get_custom_accent().to_string();
            preferences.download_directory = ui.get_download_directory().to_string();
            preferences.filename_template = ui.get_filename_template().to_string();
            preferences.download_concurrency = ui.get_download_concurrency().max(1) as usize;
            preferences.auth_service = ui.get_auth_service().to_string();
            preferences.result_ordering = if ui.get_result_ordering().is_empty() {
                "Balanced".into()
            } else {
                ui.get_result_ordering().to_string()
            };
            preferences.presentation = ui.get_result_presentation();
            preferences.visual_matching = ui.get_visual_matching();
            preferences.media_cache_mb = ui.get_media_cache_mb();
            preferences.media_cache_ttl = ui.get_media_cache_ttl();
            preferences.update_channel = ui.get_update_channel().to_string();
            preferences.network_concurrency = ui.get_network_concurrency().max(1) as usize;
            preferences.glass_intensity = ui.get_glass_intensity();
            if let Err(error) = preferences.validate() {
                ctx.preference_revision.fetch_add(1, Ordering::SeqCst);
                ui.set_preference_write_failed(true);
                ui.set_preference_save_status(format!("Settings were not applied: {error}").into());
                ctx.status(error);
                return;
            }
            if cache_changed {
                let _ = yasomi_engine::api::configure_media_cache(
                    preferences.media_cache_mb as usize * 1024 * 1024,
                    preferences.media_cache_ttl as u64,
                );
                ctx.thumbnails.lock().unwrap().clear();
                ctx.pending_thumbnails.lock().unwrap().clear();
            }
            *ctx.preferences.lock().unwrap() = preferences;
            ctx.persist_preferences();
            ctx.provider_cards();
        }
    });
    let ctx = context.clone();
    ui.on_apply_appearance(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            if let Some(color) = parse_accent(&ui.get_custom_accent()) {
                ui.set_accent_color(color);
                let (background, foreground) = crate::colors::primary(color);
                ui.set_primary_color(background);
                ui.set_primary_text_color(foreground);
            } else {
                ctx.status("Accent colors must use #RRGGBB.");
            }
        }
    });
    let ctx = context.clone();
    ui.on_reset_settings(move || {
        if !ctx.require_preferences() {
            return;
        }
        let p = storage::Preferences::default();
        *ctx.preferences.lock().unwrap() = p.clone();
        if let Some(ui) = ctx.ui.upgrade() {
            apply_preferences(&ui, &p);
        }
        ctx.persist_preferences();
        ctx.provider_cards();
        ctx.status("Preferences reset. Favorites and collections were preserved.");
    });
    let ctx = context.clone();
    ui.on_export_settings(move || {
        let ctx = ctx.clone();
        ctx.clone().runtime.spawn_blocking(move || {
            let result = (|| {
                let p = ctx.preferences.lock().unwrap().clone();
                let path = storage::data_dir()?.join("preferences-export.json");
                std::fs::write(
                    &path,
                    serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
                Ok::<_, String>(path)
            })();
            match result {
                Ok(path) => ctx.status(format!(
                    "Exported non-sensitive preferences to {}",
                    path.display()
                )),
                Err(e) => ctx.status(e),
            }
        });
    });
    let ctx = context.clone();
    ui.on_filter_providers(move || ctx.provider_cards());
    let ctx = context.clone();
    ui.on_presentation_changed(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            ui.invoke_save_settings();
            *ctx.result_filter.lock().unwrap() = ui.get_result_provider_filter().to_string();
            ctx.render(ctx.generation.load(Ordering::SeqCst));
        }
    });
    let ctx = context.clone();
    ui.on_clear_cache(move || {
        let _ = yasomi_engine::api::clear_media_cache();
        ctx.thumbnails.lock().unwrap().clear();
        ctx.pending_thumbnails.lock().unwrap().clear();
        ctx.status("Public thumbnail cache cleared. Visible images may be loaded again.");
        ctx.render(ctx.generation.load(Ordering::SeqCst));
    });
    let ctx = context.clone();
    ui.on_apply_metadata_filters(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            match crate::filter_controls::read(&ui) {
                Ok(filters) => {
                    ctx.preferences.lock().unwrap().filters = filters;
                    ctx.persist_preferences();
                    ui.set_show_metadata_filters(false);
                    ctx.render(ctx.generation.load(Ordering::SeqCst));
                }
                Err(error) => ctx.status(error),
            }
        }
    });
    let ctx = context.clone();
    ui.on_clear_metadata_filters(move || {
        let filters = yasomi_engine::filters::MetadataFilters::default();
        if let Some(ui) = ctx.ui.upgrade() {
            crate::filter_controls::apply(&ui, &filters);
        }
        ctx.preferences.lock().unwrap().filters = filters;
        ctx.persist_preferences();
        ctx.render(ctx.generation.load(Ordering::SeqCst));
    });
    let ctx = context.clone();
    ui.on_filter_history(move || {
        if let Some(ui) = ctx.ui.upgrade() {
            refresh_history(&ctx, ui.get_query().to_string());
        }
    });
    let ctx = context.clone();
    ui.on_use_history(move |query| {
        if let Some(ui) = ctx.ui.upgrade() {
            ui.set_query(query);
            ui.invoke_navigate(0);
            ctx.status("Choose a source to run the selected history query.");
        }
    });
    let ctx = context.clone();
    ui.on_export_backup(move || {
        let path = ctx
            .ui
            .upgrade()
            .map(|ui| ui.get_backup_path().to_string())
            .unwrap_or_default();
        let ctx = ctx.clone();
        ctx.clone().runtime.spawn_blocking(move || {
            let result = (|| {
                let path = if path.trim().is_empty() {
                    storage::data_dir()?.join("yasomi-backup.json")
                } else {
                    std::path::PathBuf::from(path)
                };
                let raw = storage::export_backup()?;
                let mut file = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&path)
                    .map_err(|e| {
                        format!("Could not create backup (existing files are preserved): {e}")
                    })?;
                use std::io::Write;
                file.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
                file.sync_all().map_err(|e| e.to_string())?;
                Ok::<_, String>(path)
            })();
            match result {
                Ok(path) => ctx.status(format!("Backup exported to {}", path.display())),
                Err(e) => ctx.status(e),
            }
        });
    });
    let ctx = context.clone();
    ui.on_restore_backup(move || {
        if !ctx.require_preferences() || !ctx.startup.begin_restore() {return;}
        ctx.suggestion_revision.fetch_add(1,Ordering::SeqCst);
        if let Some(ui)=ctx.ui.upgrade() {
            ui.set_preferences_ready(false);
            ui.set_search_suggestions(ModelRc::default());
            ui.set_status("Merging library and saved policy; search, settings and accounts are temporarily locked.".into());
        }
        let path = ctx
            .ui
            .upgrade()
            .map(|ui| ui.get_backup_path().to_string())
            .unwrap_or_default();
        let ctx = ctx.clone();
        ctx.clone().runtime.spawn(async move {
            let worker=ctx.clone();
            let result = tokio::task::spawn_blocking(move || {
                let _write=worker.preference_writes.lock().unwrap();
                if path.trim().is_empty() {
                    return Err("Enter the backup file path before merging".into());
                }
                let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
                let mut raw = String::new();
                use std::io::Read;
                file.take(5 * 1024 * 1024 + 1)
                    .read_to_string(&mut raw)
                    .map_err(|_| "Backup is not readable UTF-8 metadata")?;
                let preferences=storage::restore_backup(&raw)?;
                *worker.preferences.lock().unwrap()=preferences.clone();
                worker.preference_revision.fetch_add(1,Ordering::SeqCst);
                Ok::<_,String>(preferences)
            })
            .await;
            match result {
                Ok(Ok(preferences)) => {
                    let ready=ctx.clone();
                    let _ = ctx
                        .ui
                        .upgrade_in_event_loop(move |ui| {
                            apply_preferences(&ui,&preferences);
                            ready.startup.ready();ui.set_preferences_ready(true);
                            ui.set_preference_write_failed(false);ui.set_preference_save_status("Restored preferences saved.".into());
                        });
                    if let Ok(Ok(items)) =
                        tokio::task::spawn_blocking(|| storage::favorites("")).await
                    {
                        *ctx.favorites.lock().unwrap() =
                            items.into_iter().map(|m| m.key()).collect();
                    }
                    ctx.provider_cards();
                    ctx.status(
                        "Backup merged. Existing media and account credentials were preserved.",
                    );
                }
                other => {
                    ctx.startup.ready();
                    let _=ctx.ui.upgrade_in_event_loop(|ui|ui.set_preferences_ready(true));
                    match other {Ok(Err(e))=>ctx.status(e),_=>ctx.status("Backup worker stopped; existing saved policy remains active.")}
                }
            }
        });
    });
    let ctx = context.clone();
    ui.on_provider_preference(move |action| {
        let selected = ctx.selected.lock().unwrap().clone();
        if selected.is_empty() {
            return;
        }
        let mut p = ctx.preferences.lock().unwrap();
        match action.as_str() {
            "pin" => toggle(&mut p.pinned, &selected),
            "favorite" => toggle(&mut p.favorite_providers, &selected),
            "hide" => toggle(&mut p.hidden, &selected),
            "enable" => toggle(&mut p.disabled, &selected),
            "earlier" => {
                // A saved order can predate providers added by an update.
                for provider in ctx.providers.iter() {
                    if !p.order.contains(&provider.id) {
                        p.order.push(provider.id.clone());
                    }
                }
                if let Some(index) = p.order.iter().position(|id| id == &selected)
                    && index > 0
                {
                    p.order.swap(index, index - 1);
                }
            }
            _ => return,
        }
        drop(p);
        ctx.persist_preferences();
        ctx.provider_cards();
    });
    for (image_url, register) in [(false, 0), (true, 1)] {
        let ctx = context.clone();
        let callback = move || {
            let selected = *ctx.viewer.lock().unwrap();
            let media = ctx.media.lock().unwrap().get(selected).cloned();
            if let Some(media) = media {
                let value = if image_url {
                    crate::post_images::urls(&media)
                        .get(*ctx.viewer_post.lock().unwrap())
                        .cloned()
                } else {
                    Some(media.source_url)
                };
                if let Some(value) = value {
                    let ctx = ctx.clone();
                    ctx.clone().runtime.spawn(async move {
                        let result = ctx.clipboard.text(value).await;
                        match result {
                            Ok(()) => ctx.status("Link copied to clipboard"),
                            Err(e) => ctx.status(format!("Clipboard unavailable: {e}")),
                        }
                    });
                }
            }
        };
        if register == 0 {
            ui.on_copy_source(callback);
        } else {
            ui.on_copy_image_url(callback);
        }
    }
    let weak = ui.as_weak();
    ui.on_toggle_fullscreen(move || {
        if let Some(ui) = weak.upgrade() {
            let window = ui.window();
            window.set_fullscreen(!window.is_fullscreen());
        }
    });
    let ctx = context.clone();
    ui.on_cancel_download(move |index| ctx.downloads.cancel(index.max(0) as usize));
    let ctx = context.clone();
    ui.on_retry_download(move |index| {
        ctx.downloads.retry(
            index.max(0) as usize,
            ctx.preferences.lock().unwrap().clone(),
            &ctx.runtime,
        )
    });
    let ctx = context.clone();
    ui.on_clear_history(move || {
        if !ctx.require_preferences() {
            return;
        }
        ctx.suggestion_revision.fetch_add(1, Ordering::SeqCst);
        if let Some(ui) = ctx.ui.upgrade() {
            ui.set_search_suggestions(ModelRc::default());
        }
        let ctx = ctx.clone();
        ctx.clone()
            .runtime
            .spawn_blocking(move || match storage::history(None) {
                Ok(()) => {
                    ctx.suggestion_revision.fetch_add(1, Ordering::SeqCst);
                    let _ = ctx
                        .ui
                        .upgrade_in_event_loop(|ui| ui.set_search_suggestions(ModelRc::default()));
                    ctx.status("Search history cleared.");
                    refresh_history(&ctx, String::new());
                }
                Err(error) => ctx.status(error),
            });
    });
    let ctx = context.clone();
    ui.on_create_collection(move |name| {
        let ctx = ctx.clone();
        ctx.clone()
            .runtime
            .spawn_blocking(move || match storage::create_collection(&name) {
                Ok(()) => {
                    ctx.status(format!("Created collection: {name}"));
                    refresh_summary(&ctx, false);
                }
                Err(error) => ctx.status(error),
            });
    });
    let ctx = context.clone();
    ui.on_turn_collection_page(move |direction| {
        if !ctx.require_preferences() {
            return;
        }
        if let Some(ui) = ctx.ui.upgrade() {
            refresh_collection_cards(
                &ctx,
                ui.get_collection_page().saturating_add(direction).max(0) as usize,
            );
        }
    });
    let ctx = context.clone();
    ui.on_filter_collections(move || {
        if !ctx.require_preferences() {
            return;
        }
        if let Some(ui) = ctx.ui.upgrade() {
            *ctx.collection_filter.lock().unwrap() = ui.get_collection_filter().to_string();
            refresh_collection_cards(&ctx, 0);
        }
    });
    let ctx = context.clone();
    ui.on_set_collection_cover(move || {
        if !ctx.require_preferences() {
            return;
        }
        let Some(ui) = ctx.ui.upgrade() else {
            return;
        };
        let name = ui.get_collection_name().to_string();
        let Some(media) = ctx
            .media
            .lock()
            .unwrap()
            .get(*ctx.viewer.lock().unwrap())
            .cloned()
        else {
            return;
        };
        let worker = ctx.clone();
        ctx.runtime.spawn_blocking(move || {
            match storage::set_collection_cover(&name, &media.key()) {
                Ok(()) => {
                    worker.status(format!("Collection cover set: {name}"));
                    refresh_collection_cards(&worker, 0);
                }
                Err(error) => worker.status(error),
            }
        });
    });
    let ctx = context.clone();
    ui.on_open_collection(move |name| {
        ctx.load_collection(name.to_string(), String::new());
    });
    let ctx = context.clone();
    ui.on_remove_collection_item(move |key| {
        if !ctx.require_preferences() {
            return;
        }
        let Some(ui) = ctx.ui.upgrade() else {
            return;
        };
        if ui.get_page() != 8 {
            return;
        }
        let name = ctx.active_collection.lock().unwrap().clone();
        let filter = ui.get_query().to_string();
        let worker = ctx.clone();
        let generation = ctx.generation.load(Ordering::SeqCst);
        ctx.close_viewer(&ui);
        ctx.runtime
            .spawn_blocking(move || match storage::remove_from_collection(&name, &key) {
                Ok(()) => {
                    let _ = worker.ui.clone().upgrade_in_event_loop(move |ui| {
                        if worker.generation.load(Ordering::SeqCst) == generation
                            && ui.get_page() == 8
                        {
                            worker.load_collection(name, filter);
                        }
                    });
                }
                Err(error) => worker.status(error),
            });
    });
    let ctx = context.clone();
    ui.on_add_to_collection(move |name| {
        let Some(media) = ctx
            .media
            .lock()
            .unwrap()
            .get(*ctx.viewer.lock().unwrap())
            .cloned()
        else {
            return;
        };
        let ctx = ctx.clone();
        ctx.clone().runtime.spawn_blocking(move || {
            match storage::add_to_collection(&name, &media) {
                Ok(()) => ctx.status(format!("Added to collection: {name}")),
                Err(error) => ctx.status(error),
            }
        });
    });
    let ctx = context.clone();
    ui.on_rename_collection(move |old, new| {
        let ctx = ctx.clone();
        ctx.clone()
            .runtime
            .spawn_blocking(move || match storage::rename_collection(&old, &new) {
                Ok(()) => {
                    ctx.status(format!("Renamed collection to {new}"));
                    refresh_summary(&ctx, false);
                }
                Err(error) => ctx.status(error),
            });
    });
    let navigation_timer = slint::Timer::default();
    if std::env::args().any(|arg| arg == "--smoke-test") {
        let weak = ui.as_weak();
        let started = std::cell::Cell::new(false);
        let waiting = std::time::Instant::now();
        navigation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                if let Some(ui) = weak.upgrade() {
                    assert!(
                        waiting.elapsed() < Duration::from_secs(20),
                        "Navigation/readiness timed out: ready={}, failed={}, status={}",
                        ui.get_preferences_ready(),
                        ui.get_preferences_failed(),
                        ui.get_status()
                    );
                    if !ui.get_preferences_ready() || started.replace(true) {
                        return;
                    }
                    assert!(
                        ui.get_provider_rows().row_count() > 0,
                        "provider directory empty; category={}",
                        ui.get_category()
                    );
                    ui.set_column_preference(0);
                    ui.invoke_navigate(1);
                    assert_eq!(ui.get_page(), 1);
                    ui.invoke_select_provider("nasa".into());
                    assert_eq!(ui.get_page(), 7);
                    assert_eq!(ui.get_heading(), "NASA Image and Video Library");
                    ui.invoke_navigate(6);
                    assert_eq!(ui.get_page(), 6);
                    if !ui.get_update_configured() {
                        ui.invoke_check_updates();
                        assert!(ui.get_update_status().contains("unconfigured"));
                        assert!(!ui.get_update_busy());
                    }
                    ui.set_performance_mode(true);
                    if std::env::args().any(|a| a == "--light-smoke") {
                        ui.set_light_theme(true);
                        ui.set_custom_accent("#FFFFFF".into());
                        ui.invoke_apply_appearance();
                        assert_eq!(
                            ui.get_primary_text_color(),
                            slint::Color::from_rgb_u8(0, 0, 0)
                        );
                    }
                    ui.window().set_size(slint::LogicalSize::new(900., 620.));
                    let weak = ui.as_weak();
                    slint::Timer::single_shot(Duration::from_millis(200), move || {
                        if let Some(ui) = weak.upgrade() {
                            assert_eq!(ui.get_columns(), 2);
                            ui.invoke_navigate(0);
                            assert_eq!(ui.get_page(), 0);
                            // Let the new page fade in, or the picture shows an empty one.
                            slint::Timer::single_shot(Duration::from_millis(400), move || {
                                if let Some(ui) = weak.upgrade() {
                                    if let Some(path) = snapshot_argument() {
                                        save_snapshot(&ui, &path).expect("native smoke snapshot");
                                    }
                                    let _ = ui.hide();
                                    let _ = slint::quit_event_loop();
                                }
                            });
                        }
                    });
                }
            },
        );
    }
    let live_timer = slint::Timer::default();
    let presentation_timer = slint::Timer::default();
    let browsing_timer = slint::Timer::default();
    let resume_timer = slint::Timer::default();
    let library_timer = slint::Timer::default();
    let keyboard_timer = slint::Timer::default();
    if let Some(original) = storage_fixture {
        let ctx = context.clone();
        let phase = std::cell::Cell::new(0u8);
        let started = std::time::Instant::now();
        presentation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Storage failure/retry fixture phase {}: {}",
                    phase.get(),
                    ui.get_status()
                );
                if phase.get() == 0 && ui.get_preferences_failed() {
                    assert!(!ctx.startup.is_ready());
                    assert!(!ui.get_preferences_ready());
                    ui.set_query("must-not-be-recorded-with-unreadable-policy".into());
                    ui.invoke_search();
                    ui.invoke_save_settings();
                    ui.invoke_connect_account();
                    assert!(ctx.current_query.lock().unwrap().is_empty());
                    assert!(!ui.get_busy());
                    let path = storage::data_dir().unwrap().join("desktop.db");
                    let preserved = path.with_extension("preserved");
                    assert_eq!(
                        std::fs::read(&path).unwrap(),
                        original,
                        "Failed startup altered the existing database"
                    );
                    assert!(
                        !preserved.exists(),
                        "Unexpected prior fixture file; refusing to overwrite"
                    );
                    if let Some(snapshot) = snapshot_argument() {
                        save_snapshot(&ui, &snapshot.with_extension("blocked.png"))
                            .expect("blocked policy snapshot");
                    }
                    // This simulates explicit user recovery on an isolated seeded file.
                    // Production startup never renames or deletes an unreadable database.
                    std::fs::rename(&path, &preserved).unwrap();
                    ui.invoke_retry_preferences();
                    ui.invoke_search();
                    assert!(ctx.current_query.lock().unwrap().is_empty());
                    phase.set(1);
                } else if phase.get() == 1 && ctx.startup.is_ready() {
                    assert!(ui.get_preferences_ready());
                    assert!(!ui.get_preferences_failed());
                    assert_eq!(
                        std::fs::read(storage::data_dir().unwrap().join("desktop.preserved"))
                            .unwrap(),
                        original
                    );
                    assert!(storage::search_history("").unwrap().is_empty());
                    if let Some(snapshot) = snapshot_argument() {
                        save_snapshot(&ui, &snapshot).expect("recovered startup snapshot");
                    }
                    let _ = ui.hide();
                    let _ = slint::quit_event_loop();
                }
            },
        );
    }
    if std::env::args().any(|a| a == "--offline-smoke") {
        let ctx = context.clone();
        let phase = std::cell::Cell::new(0u8);
        let started = std::time::Instant::now();
        presentation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(150),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(65),
                    "Offline fixture phase {}: {}",
                    phase.get(),
                    ui.get_status()
                );
                if !ctx.startup.is_ready() {
                    return;
                }
                let idle = ctx
                    .browser
                    .lock()
                    .unwrap()
                    .windows
                    .get("openverse")
                    .is_some_and(|window| !window.busy);
                if phase.get() == 0 {
                    ui.invoke_select_provider("openverse".into());
                    ui.set_private_mode(true);
                    ui.set_query("offline controller fixture".into());
                    ui.invoke_search();
                    phase.set(1);
                } else if !ui.get_busy() && idle && phase.get() == 1 {
                    let browser = ctx.browser.lock().unwrap();
                    let window = &browser.windows["openverse"];
                    assert_eq!(window.failed, Some(1));
                    assert!(!window.error.is_empty());
                    assert!(ctx.media.lock().unwrap().is_empty());
                    drop(browser);
                    ui.set_query("edited offline criteria without submitting".into());
                    ui.set_show_source_pages(true);
                    ui.invoke_browse_provider("openverse".into(), "retry".into());
                    phase.set(2);
                } else if !ui.get_busy() && idle && phase.get() == 2 {
                    let browser = ctx.browser.lock().unwrap();
                    let window = &browser.windows["openverse"];
                    assert_eq!(browser.query, "offline controller fixture");
                    assert_eq!(window.requests, 2);
                    assert_eq!(window.failed, Some(1));
                    assert!(window.next.is_none());
                    assert!(!window.error.is_empty());
                    drop(browser);
                    assert!(ctx.media.lock().unwrap().is_empty());
                    assert!(storage::search_history("").unwrap().is_empty());
                    let row = ui
                        .get_browse_rows()
                        .row_data(0)
                        .expect("failed provider row");
                    assert!(row.detail.contains("No successful page"));
                    assert!(row.detail.contains("failed page 1"));
                    assert!(
                        !row.detail.contains("{\""),
                        "Raw provider protocol JSON leaked into error copy"
                    );
                    if let Some(snapshot) = snapshot_argument() {
                        save_snapshot(&ui, &snapshot).expect("actual offline retry snapshot");
                    }
                    let _ = ui.hide();
                    let _ = slint::quit_event_loop();
                }
            },
        );
    }
    if std::env::args().any(|a| a == "--keyboard-smoke") {
        let ctx = context.clone();
        let phase = std::cell::Cell::new(0u8);
        let started = std::time::Instant::now();
        keyboard_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Keyboard fixture phase {}",
                    phase.get()
                );
                if !ctx.startup.is_ready() {
                    return;
                }
                match phase.get() {
                    0 => {
                        ui.invoke_focus_keyboard();
                        fixture_key(&ui, slint::platform::Key::F1.into());
                        assert!(ui.get_show_shortcuts());
                        fixture_key(&ui, slint::platform::Key::Escape.into());
                        assert!(!ui.get_show_shortcuts());
                        fixture_control(&ui, "2");
                        assert_eq!(ui.get_page(), 1);
                        *ctx.media.lock().unwrap() = ["one", "two"]
                            .into_iter()
                            .map(|id| Media {
                                provider: "openverse".into(),
                                id: id.into(),
                                title: format!("Synthetic keyboard fixture {id}"),
                                source_url: format!("https://example.org/{id}"),
                                ..Default::default()
                            })
                            .collect();
                        ctx.render(ctx.generation.load(Ordering::SeqCst));
                        phase.set(1);
                    }
                    1 if ctx.display_order.lock().unwrap().len() == 2 => {
                        ctx.view(0);
                        phase.set(2);
                    }
                    2 if ui.get_show_viewer() && ui.get_viewer_title().ends_with("one") => {
                        fixture_key(&ui, slint::platform::Key::RightArrow.into());
                        phase.set(3);
                    }
                    3 if ui.get_viewer_title().ends_with("two") => {
                        fixture_key(&ui, slint::platform::Key::F11.into());
                        phase.set(6);
                    }
                    6 if ui.window().is_fullscreen() => {
                        fixture_key(&ui, slint::platform::Key::LeftArrow.into());
                        fixture_key(&ui, slint::platform::Key::Escape.into());
                        phase.set(4);
                    }
                    4 => {
                        assert!(
                            !ui.get_show_viewer(),
                            "a queued viewer update reopened after Escape"
                        );
                        if ui.window().is_fullscreen() {
                            return;
                        }
                        fixture_control(&ui, "4");
                        assert_eq!(ui.get_page(), 6);
                        fixture_key(&ui, slint::platform::Key::F1.into());
                        phase.set(5);
                    }
                    5 => {
                        assert!(ui.get_show_shortcuts());
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path).expect("native keyboard help snapshot");
                        }
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
    }
    if std::env::args().any(|a| a == "--shutdown-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        keyboard_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Shutdown fixture timed out"
                );
                if !ctx.startup.is_ready() {
                    return;
                }
                if phase.get() == 0 {
                    for n in 0..4 {
                        ctx.load_thumbnail(
                            format!("openverse:closing-{n}"),
                            "https://example.org/synthetic.png".into(),
                            ctx.generation.load(Ordering::SeqCst),
                            false,
                        );
                    }
                    phase.set(1);
                } else {
                    assert_eq!(ctx.pending_thumbnails.lock().unwrap().active_count(), 4);
                    let _ = ui.hide();
                    let _ = slint::quit_event_loop();
                }
            },
        );
    }
    let settings_timer = slint::Timer::default();
    if std::env::args().any(|a| a == "--settings-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        let phase_time = std::cell::Cell::new(None::<std::time::Instant>);
        let expect_motion = std::env::args().any(|a| a == "--expect-system-reduced-motion");
        settings_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Settings fixture phase {}: {}",
                    phase.get(),
                    ui.get_preference_save_status()
                );
                if !ctx.startup.is_ready() {
                    return;
                }
                if expect_motion && !ui.get_system_motion_known() {
                    return;
                }
                if expect_motion {
                    assert!(ui.get_system_reduced_motion());
                    assert!(ui.get_effective_reduced_motion());
                }
                match phase.get() {
                    0 => {
                        ui.invoke_navigate(6);
                        ui.set_network_concurrency(2);
                        ui.set_glass_intensity(0);
                        ui.set_blocklist("sensitive fixture tags".into());
                        ui.invoke_save_settings();
                        assert_eq!(ctx.preferences.lock().unwrap().network_concurrency, 2);
                        assert_eq!(ctx.preferences.lock().unwrap().glass_intensity, 0);
                        ui.set_glass_intensity(101);
                        ui.invoke_save_settings();
                        assert_eq!(ctx.preferences.lock().unwrap().glass_intensity, 0);
                        assert!(ui.get_preference_write_failed());
                        ui.set_glass_intensity(0);
                        ui.invoke_save_settings();
                        phase.set(1);
                    }
                    1 if !ui.get_preference_write_failed()
                        && ui.get_preference_save_status() == "Preferences saved." =>
                    {
                        ui.invoke_export_diagnostics();
                        phase.set(2);
                    }
                    2 if !ui.get_diagnostics_path().is_empty() => {
                        let path = ui.get_diagnostics_path().to_string();
                        let worker = ctx.clone();
                        phase.set(3);
                        ctx.runtime.spawn_blocking(move || {
                            let persisted = storage::preferences().unwrap();
                            assert_eq!(persisted.network_concurrency, 2);
                            assert_eq!(persisted.glass_intensity, 0);
                            let raw = std::fs::read_to_string(path).unwrap();
                            assert!(!raw.contains("sensitive fixture tags"));
                            let report: serde_json::Value = serde_json::from_str(&raw).unwrap();
                            assert_eq!(
                                report["active_session_settings"]["provider_concurrency"],
                                2
                            );
                            if let Some(path) = snapshot_argument() {
                                std::fs::write(path.with_extension("diagnostics.json"), raw)
                                    .unwrap();
                            }
                            worker.status("Settings diagnostic fixture verified.");
                        });
                    }
                    3 if ui.get_status() == "Settings diagnostic fixture verified." => {
                        ui.window().set_size(slint::LogicalSize::new(900., 720.));
                        ui.set_show_licenses(true);
                        phase.set(4);
                    }
                    4 => {
                        assert!(ui.get_license_text().contains("GNU GENERAL PUBLIC LICENSE"));
                        assert!(ui.get_license_text().contains("OPEN FONT LICENSE"));
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("licenses.png"))
                                .expect("licenses snapshot");
                        }
                        ui.set_show_licenses(false);
                        ui.set_show_shortcuts(true);
                        phase.set(5);
                    }
                    5 => {
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("shortcuts.png"))
                                .expect("shortcut help snapshot");
                        }
                        ui.set_show_shortcuts(false);
                        ui.invoke_navigate(0);
                        phase.set(6);
                    }
                    6 => {
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path)
                                .expect("zero-intensity opaque panels snapshot");
                        }
                        if expect_motion {
                            ui.set_performance_mode(false);
                            ui.set_reduced_motion(false);
                            ui.set_show_viewer(true);
                            ui.set_animation_playing(true);
                            *ctx.playback.lock().unwrap() = Some(crate::animation::Playback {
                                frames: vec![
                                    crate::animation::Frame {
                                        width: 1,
                                        height: 1,
                                        pixels: vec![255; 4],
                                        delay: Duration::from_millis(10),
                                    },
                                    crate::animation::Frame {
                                        width: 1,
                                        height: 1,
                                        pixels: vec![120; 4],
                                        delay: Duration::from_millis(10),
                                    },
                                ],
                                position: 0,
                                deadline: std::time::Instant::now(),
                                media_index: *ctx.viewer.lock().unwrap(),
                                generation: ctx.generation.load(Ordering::SeqCst),
                            });
                            phase_time.set(Some(std::time::Instant::now()));
                            phase.set(7);
                        } else {
                            let _ = ui.hide();
                            let _ = slint::quit_event_loop();
                        }
                    }
                    7 if phase_time
                        .get()
                        .is_some_and(|time| time.elapsed() > Duration::from_millis(150)) =>
                    {
                        assert_eq!(
                            ctx.playback.lock().unwrap().as_ref().unwrap().position,
                            0,
                            "system reduced motion did not stop frame advancement"
                        );
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
    }
    if std::env::args().any(|a| a == "--library-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        let changed_at = std::cell::Cell::new(None::<std::time::Instant>);
        library_timer.start(slint::TimerMode::Repeated,Duration::from_millis(100),move || {
            let Some(ui)=ctx.ui.upgrade() else {return;};
            assert!(started.elapsed()<Duration::from_secs(20),"Library fixture phase {}: {}",phase.get(),ui.get_status());
            if !ctx.startup.is_ready() {assert_eq!(ui.get_search_suggestions().row_count(),0);return;}
            match phase.get() {
                0=>{
                    ui.set_private_mode(false);
                    ui.invoke_save_settings();
                    phase.set(1);
                    let worker=ctx.clone();
                    ctx.runtime.spawn(async move {
                        tokio::task::spawn_blocking(||storage::history(Some("moon"))).await.unwrap().unwrap();
                        let _=worker.ui.upgrade_in_event_loop(|ui|{ui.invoke_navigate(1);ui.set_query("mo".into());});
                    });
                }
                1 if ui.get_search_suggestions().row_count()==1=>{
                    assert_eq!(ui.get_search_suggestions().row_data(0).unwrap(),"moon");
                    ui.set_private_mode(true);
                    ui.invoke_select_suggestion("blocked private suggestion".into());
                    assert_eq!(ui.get_query(),"mo");
                    phase.set(2);
                }
                2 if ui.get_search_suggestions().row_count()==0=>{
                    assert!(ui.get_private_mode());
                    ui.set_private_mode(false);
                    ui.set_query("no matching local query".into());
                    changed_at.set(Some(std::time::Instant::now()));phase.set(3);
                }
                3 if changed_at.get().is_some_and(|t|t.elapsed()>Duration::from_millis(400))=>{
                    assert_eq!(ui.get_search_suggestions().row_count(),0,"stale history result leaked into edited query");
                    ui.set_query("mo".into());phase.set(4);
                }
                4 if ui.get_search_suggestions().row_count()==1=>{
                    ui.invoke_select_suggestion("moon".into());
                    assert_eq!(ui.get_query(),"moon");assert_eq!(ui.get_search_suggestions().row_count(),0);
                    assert!(ctx.current_query.lock().unwrap().is_empty(),"filling a suggestion executed a search");
                    let mut media=Media {provider:"met".into(),id:"fixture".into(),title:"Synthetic Met multi-image metadata fixture".into(),source_url:"https://www.metmuseum.org/art/collection/search/123".into(),original_url:Some("https://images.metmuseum.org/main.jpg".into()),download_allowed:true,license:Some("CC0-1.0".into()),..Default::default()};
                    media.extra.insert("metadata".into(),serde_json::json!({"artwork_date":"c. 1900","additional_images":["https://images.metmuseum.org/second.jpg","https://images.metmuseum.org/third.jpg"]}));
                    media.extra.insert("author_url".into(),"https://www.metmuseum.org/art/collection/search/123".into());
                    media.extra.insert("width".into(),1024.into());media.extra.insert("height".into(),768.into());media.extra.insert("tags".into(),serde_json::json!(["synthetic","fixture"]));
                    *ctx.media.lock().unwrap()=vec![media];ctx.view(0);phase.set(5);
                }
                5 if ui.get_show_viewer()=>{
                    assert_eq!(ui.get_post_image_count(),3);
                    ui.invoke_next_post_image(1);assert_eq!(ui.get_post_image_index(),1);
                    ui.invoke_next_post_image(-1);assert_eq!(ui.get_post_image_index(),0);
                    ui.invoke_next_post_image(-1);assert_eq!(ui.get_post_image_index(),2);
                    ui.invoke_copy_image();phase.set(14);
                }
                14 if ui.get_status().starts_with("Image copied to clipboard")=>{
                    let worker=ctx.clone();phase.set(15);
                    ctx.runtime.spawn_blocking(move|| {
                        let image=arboard::Clipboard::new().unwrap().get_image().unwrap();
                        assert_eq!((image.width,image.height),(2,2));
                        assert_eq!(image.bytes.as_ref(),&[255u8;16]);
                        worker.status("Own clipboard image round-trip verified.");
                    });
                }
                15 if ui.get_status().starts_with("Own clipboard image round-trip verified")=>{
                    phase.set(6);
                }
                6=>{
                    if let Some(path)=snapshot_argument() {save_snapshot(&ui,&path).expect("library fixture snapshot");}
                    ui.set_show_viewer(false);
                    let key=ctx.media.lock().unwrap()[0].key();
                    ui.invoke_media_action(key.clone().into(),ctx.generation.load(Ordering::SeqCst).saturating_sub(1).to_string().into(),"favorite".into());
                    assert!(ctx.favorites.lock().unwrap().is_empty(),"stale menu changed favorites");
                    ui.invoke_media_action("met:absent".into(),ctx.generation.load(Ordering::SeqCst).to_string().into(),"favorite".into());
                    assert!(ctx.favorites.lock().unwrap().is_empty(),"missing menu key targeted a replacement index");
                    // Windows' native menu runs a modal OS loop: the hosted
                    // process-scoped UIA helper activates it from outside.
                    phase.set(if cfg!(target_os="windows") {24} else {23});
                    ui.invoke_show_media_actions(key.into(),ctx.generation.load(Ordering::SeqCst).to_string().into(),true,true,200.,200.);
                }
                23=>{
                    fixture_key(&ui,slint::platform::Key::DownArrow.into());fixture_key(&ui,slint::platform::Key::Return.into());phase.set(24);
                }
                24 if ui.get_show_viewer()=>{
                    assert_eq!(ui.get_viewer_key(),"met:fixture");assert!(ui.get_viewer_detail().contains("Artwork date"));assert!(ui.get_creator_available());
                    ui.invoke_close_viewer();phase.set(7);
                }
                7=>{
                    assert!(ctx.viewer_cancellation.lock().unwrap().is_cancelled());
                    ui.set_collection_name("Fixture gallery".into());
                    ui.invoke_create_collection("Fixture gallery".into());phase.set(8);
                }
                8 if ui.get_local_summary().contains("Fixture gallery")=>{
                    ui.invoke_add_to_collection("Fixture gallery".into());phase.set(9);
                }
                9 if ui.get_status().starts_with("Added to collection:")=>{
                    ui.invoke_view(0);phase.set(10);
                }
                10 if ui.get_show_viewer()=>{
                    ui.invoke_set_collection_cover();phase.set(11);
                }
                11 if ui.get_status().starts_with("Collection cover set:")=>{
                    ui.set_show_viewer(false);ui.invoke_navigate(3);phase.set(12);
                }
                12 if ui.get_collection_cards().row_data(0).is_some_and(|c|c.cover.size().width>0)=>{
                    assert_eq!(ui.get_collection_cards().row_count(),1);
                    assert_eq!(ui.get_collection_cards().row_data(0).unwrap().name,"Fixture gallery");
                    if let Some(path)=snapshot_argument() {save_snapshot(&ui,&path.with_extension("covers.png")).expect("collection covers snapshot");}
                    ui.invoke_rename_collection("Fixture gallery".into(),"Renamed cover".into());phase.set(13);
                }
                13 if ui.get_collection_cards().row_data(0).is_some_and(|c|c.name=="Renamed cover" && c.cover.size().width>0)=>{
                    ui.set_collection_filter("missing name".into());ui.invoke_filter_collections();phase.set(16);
                }
                16 if ui.get_collection_cards().row_count()==0=>{
                    ui.set_collection_filter("renamed".into());ui.invoke_filter_collections();phase.set(17);
                }
                17 if ui.get_collection_cards().row_count()==1=>{
                    ui.invoke_open_collection("Renamed cover".into());ui.invoke_navigate(0);changed_at.set(Some(std::time::Instant::now()));phase.set(18);
                }
                18 if changed_at.get().is_some_and(|at|at.elapsed()>Duration::from_millis(400))=>{
                    assert_eq!(ui.get_page(),0,"stale collection read reopened after navigation");
                    ui.invoke_open_collection("Renamed cover".into());phase.set(19);
                }
                19 if ui.get_page()==8 && ctx.media.lock().unwrap().len()==1=>{
                    ui.set_query("missing item".into());ui.invoke_search();phase.set(20);
                }
                20 if ui.get_page()==8 && ctx.media.lock().unwrap().is_empty() && ui.get_status().contains("saved")=>{
                    ui.set_query("synthetic".into());ui.invoke_search();phase.set(21);
                }
                21 if ctx.media.lock().unwrap().len()==1=>{
                    if let Some(path)=snapshot_argument() {save_snapshot(&ui,&path.with_extension("collection-search.png")).expect("collection search snapshot");}
                    let key=ctx.media.lock().unwrap()[0].key();ui.invoke_remove_collection_item(key.into());phase.set(22);
                }
                22 if ctx.media.lock().unwrap().is_empty() && ui.get_status().contains("saved")=>{
                    let _=ui.hide();let _=slint::quit_event_loop();
                }
                _=>{}
            }
        });
    }
    if std::env::args().any(|a| a == "--resume-provider-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        resume_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Recent source fixture phase {}",
                    phase.get()
                );
                if !ctx.startup.is_ready() {
                    return;
                }
                match phase.get() {
                    0 => {
                        assert_eq!(ui.get_page(), 0);
                        assert!(!ui.get_remember_provider());
                        let shows = |id: &str| {
                            ui.get_provider_rows()
                                .iter()
                                .any(|row| row.cards.iter().any(|card| card.id == id))
                        };
                        assert!(shows("pinterest"));
                        assert!(!shows("tumblr"));
                        ui.set_show_external_sources(true);
                        ctx.provider_cards_now(&ui);
                        assert!(shows("tumblr"));
                        ui.invoke_select_provider("pinterest".into());
                        assert!(!ui.get_search_enabled());
                        ui.invoke_navigate(0);
                        ui.set_show_external_sources(false);
                        ctx.provider_cards_now(&ui);
                        ui.set_private_mode(false);
                        ui.set_remember_provider(true);
                        ui.invoke_save_settings();
                        ui.set_preference_save_status("".into());
                        ui.invoke_select_provider("openverse".into());
                        phase.set(1);
                    }
                    1 if ui.get_preference_save_status() == "Preferences saved." => {
                        ui.invoke_navigate(0);
                        ctx.hydrate_preferences();
                        phase.set(2);
                    }
                    2 if ui.get_recent_provider_id() == "openverse" => {
                        assert_eq!(
                            ui.get_page(),
                            0,
                            "Saved source changed the Home startup route"
                        );
                        let worker = ctx.clone();
                        phase.set(3);
                        ctx.runtime.spawn_blocking(move || {
                            let original = storage::preferences().unwrap();
                            assert_eq!(original.last_provider, "openverse");
                            let backup = storage::export_backup().unwrap();
                            storage::save_preferences(&storage::Preferences::default()).unwrap();
                            let restored = storage::restore_backup(&backup).unwrap();
                            assert!(restored.remember_provider);
                            assert_eq!(restored.last_provider, "openverse");
                            let _ = worker.ui.upgrade_in_event_loop(|ui| {
                                ui.set_status("Recent source backup restored".into())
                            });
                        });
                    }
                    3 if ui.get_status() == "Recent source backup restored" => {
                        ui.invoke_select_provider(ui.get_recent_provider_id());
                        assert_eq!(ui.get_page(), 7);
                        assert_eq!(ui.get_selected_provider_id(), "openverse");
                        ui.set_private_mode(true);
                        ui.invoke_save_settings();
                        ui.invoke_select_provider("nasa".into());
                        assert_eq!(ctx.preferences.lock().unwrap().last_provider, "openverse");
                        ui.invoke_navigate(0);
                        assert!(ctx.current_query.lock().unwrap().is_empty());
                        ui.set_private_mode(false);
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path).unwrap();
                        }
                        ui.set_remember_provider(false);
                        ui.invoke_save_settings();
                        assert!(ctx.preferences.lock().unwrap().last_provider.is_empty());
                        assert_eq!(ui.get_page(), 0);
                        phase.set(4);
                    }
                    4 if ui.get_recent_provider_id().is_empty()
                        && ui.get_preference_save_status() == "Preferences saved." =>
                    {
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
    }
    if std::env::args().any(|a| a == "--browsing-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        let scrolls = std::cell::Cell::new(0u32);
        let extended = std::env::args().any(|a| a == "--extended-browsing");
        browsing_timer.start(slint::TimerMode::Repeated,Duration::from_millis(100),move || {
            let Some(ui)=ctx.ui.upgrade() else {return;};
            assert!(started.elapsed()<Duration::from_secs(if extended {360} else {30}),"Browsing fixture phase {}: {}",phase.get(),ui.get_status());
            if !ctx.startup.is_ready() {return;}
            if phase.get()==0 {
                ui.invoke_navigate(1);
                ui.set_hybrid_group("GIFs".into());ui.invoke_apply_hybrid_group();assert_eq!(ui.get_enabled_provider_count(),0);
                ui.set_hybrid_group("Open media".into());ui.invoke_apply_hybrid_group();assert!(ui.get_enabled_provider_count()>0);
                let mut p=ctx.preferences.lock().unwrap();
                p.disabled=ctx.providers.iter().filter(|s| !["openverse","wikimedia","nasa","artic"].contains(&s.id.as_str())).map(|s|s.id.clone()).collect();
                p.blocklist="fixtureblocked".into();
                drop(p);
                ui.set_query("committed fixture".into());
                ui.set_safe_only(true);
                ui.set_include_unrated_archives(true);
                ui.invoke_search();
                phase.set(1);
            } else if phase.get()==1 && !ui.get_busy() && ctx.media.lock().unwrap().len()==240 {
                assert_eq!(ctx.media.lock().unwrap().iter().filter(|m|m.provider=="artic").count(),60);
                ui.set_combination_name("Fixture four".into());
                ui.invoke_combination("save".into());
                assert_eq!(ctx.preferences.lock().unwrap().provider_combinations["Fixture four"].len(),4);
                ctx.preferences.lock().unwrap().disabled=ctx.providers.iter().map(|p|p.id.clone()).collect();
                ui.invoke_combination("use".into());
                assert_eq!(ctx.providers.iter().filter(|p|p.can_join_hybrid() && !ctx.preferences.lock().unwrap().disabled.contains(&p.id)).count(),4);
                ui.set_query("edited without submitting".into());
                ui.set_safe_only(false);
                ui.set_blocklist("different criteria".into());
                ui.invoke_save_settings();
                ui.set_show_source_pages(true);
                ui.invoke_browse_provider("wikimedia".into(),"next".into());
                phase.set(2);
            } else if phase.get()==2 && !ui.get_busy() && ctx.browser.lock().unwrap().windows["wikimedia"].failed==Some(2) {
                let browser=ctx.browser.lock().unwrap();
                assert_eq!(browser.windows["nasa"].requests,1);
                assert_eq!(browser.windows["nasa"].next,Some(2));
                assert_eq!(browser.windows["wikimedia"].page,1);
                drop(browser);
                assert_eq!(ctx.media.lock().unwrap().len(),240);
                ui.invoke_browse_provider("wikimedia".into(),"retry".into());
                phase.set(3);
            } else if phase.get()==3 && !ui.get_busy() && ctx.browser.lock().unwrap().windows["wikimedia"].page==2 {
                let browser=ctx.browser.lock().unwrap();
                assert_eq!(browser.windows["wikimedia"].requests,3);
                assert_eq!(browser.windows["nasa"].requests,1);
                assert_eq!(browser.windows["nasa"].next,Some(2));
                drop(browser);
                ui.invoke_browse_provider("wikimedia".into(),"previous".into());
                phase.set(4);
            } else if phase.get()==4 && !ui.get_busy() && ctx.browser.lock().unwrap().windows["wikimedia"].page==1 {
                ui.invoke_load_more();
                phase.set(5);
            } else if phase.get()==5 && !ui.get_busy() && ctx.browser.lock().unwrap().windows.values().all(|w|w.page==2) {
                if scrolls.get()==0 { ui.window().set_size(slint::LogicalSize::new(900.,720.)); }
                ui.set_grid_scroll_y(-((scrolls.get()%12) as f32 * 250.));
                assert_eq!(ui.get_grid_top(), -ui.get_grid_scroll_y());
                scrolls.set(scrolls.get()+1);
                assert!(ui.get_media_cards().row_count()<60,"Viewport instantiated too many cards");
                assert!(ctx.pending_thumbnails.lock().unwrap().active_count()<60,"Preview request working set escaped the viewport bound");
                assert!(ctx.thumbnails.lock().unwrap().len()<=64,"Decoded thumbnail cache escaped its item bound");
                if scrolls.get()>=if extended {3000} else {120} {
                    assert!(ctx.pending_thumbnails.lock().unwrap().cancelled>0,"Scrolling did not cancel obsolete previews");
                    ui.set_grid_scroll_y(0.);
                    ui.set_show_source_pages(false);
                    ui.set_status("Synthetic paging proof: late source retained; retry preserved peers; previous/next pages use committed criteria.".into());
                    phase.set(6);
                }
            } else if phase.get()==6 && !ctx.display_order.lock().unwrap().is_empty() && !ctx.thumbnails.lock().unwrap().is_empty() {
                ui.invoke_clear_cache();assert!(ctx.thumbnails.lock().unwrap().is_empty());phase.set(8);
            } else if phase.get()==8 && !ctx.thumbnails.lock().unwrap().is_empty() && ui.get_media_cards().iter().any(|c|c.thumbnail.size().width>0) {
                if let Some(path)=snapshot_argument() {save_snapshot(&ui,&path).expect("browsing fixture snapshot");}
                ui.set_show_metadata_filters(true);
                phase.set(7);
            } else if phase.get()==7 {
                if let Some(path)=snapshot_argument() {save_snapshot(&ui,&path.with_extension("filters.png")).expect("small-window scrolling filter panel");}
                ui.set_show_metadata_filters(false);
                ui.set_backup_path(storage::data_dir().unwrap().join("provider-combinations-backup.json").to_string_lossy().to_string().into());
                ui.invoke_export_backup();phase.set(9);
            } else if phase.get()==9 && ui.get_status().starts_with("Backup exported to ") {
                assert!(ctx.preferences.lock().unwrap().provider_combinations.contains_key("Fixture four"));
                ui.invoke_reset_settings();
                assert!(ctx.preferences.lock().unwrap().provider_combinations.is_empty());
                assert_eq!(ui.get_combination_names().row_count(),0);
                phase.set(10);
            } else if phase.get()==10 {
                let requests=ctx.browser.lock().unwrap().windows.values().map(|w|w.requests).sum::<u32>();
                ui.set_confirm_restore(true);ui.invoke_restore_backup();
                assert!(!ctx.startup.is_ready());assert!(!ui.get_preferences_ready());
                ui.invoke_search();
                assert_eq!(ctx.browser.lock().unwrap().windows.values().map(|w|w.requests).sum::<u32>(),requests,"Search escaped the restore policy gate");
                phase.set(11);
            } else if phase.get()==11 && ui.get_combination_names().iter().any(|name|name=="Fixture four") {
                assert_eq!(ctx.preferences.lock().unwrap().provider_combinations["Fixture four"].len(),4);
                ui.set_combination_name("Fixture four".into());ui.invoke_combination("use".into());
                assert_eq!(ctx.providers.iter().filter(|p|p.can_join_hybrid() && !ctx.preferences.lock().unwrap().disabled.contains(&p.id)).count(),4);
                ui.invoke_combination("delete".into());
                assert!(!ctx.preferences.lock().unwrap().provider_combinations.contains_key("Fixture four"));
                let _=ui.hide();let _=slint::quit_event_loop();
            }
        });
    }
    if std::env::args().any(|arg| arg == "--startup-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        presentation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Delayed preference hydration did not finish"
                );
                if phase.get() == 0 {
                    assert!(!ctx.startup.is_ready());
                    ui.set_query("must-not-be-recorded-before-policy".into());
                    ui.invoke_search();
                    ui.invoke_save_settings();
                    ui.invoke_connect_account();
                    assert!(ctx.current_query.lock().unwrap().is_empty());
                    assert!(!ui.get_busy());
                    ctx.startup.test_release.notify_one();
                    phase.set(1);
                } else if phase.get() == 1 && ctx.startup.is_ready() {
                    phase.set(2);
                    assert!(ui.get_preferences_ready());
                    assert!(ui.get_private_mode());
                    assert!(!ctx.preferences.lock().unwrap().disabled.is_empty());
                    let weak = ui.as_weak();
                    ctx.runtime.spawn_blocking(move || {
                        assert!(
                            storage::search_history("")
                                .expect("isolated history read")
                                .is_empty()
                        );
                        let _ = weak.upgrade_in_event_loop(|ui| {
                            if let Some(path) = snapshot_argument() {
                                save_snapshot(&ui, &path).expect("startup policy snapshot");
                            }
                            let _ = ui.hide();
                            let _ = slint::quit_event_loop();
                        });
                    });
                }
            },
        );
    }
    #[cfg(windows)]
    if std::env::args().any(|arg| arg == "--web-smoke") {
        let page = ui.as_weak();
        let started = std::time::Instant::now();
        let loaded = std::cell::Cell::new(None::<std::time::Instant>);
        presentation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = page.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(45),
                    "The embedded page did not load"
                );
                if !ui.get_show_web() {
                    crate::pinterest::open(&ui, "https://example.com/").expect("embedded page");
                } else if ui.get_web_host() == "example.com" {
                    // Stay open long enough for the launcher to capture the real window.
                    let since = loaded.get().unwrap_or_else(std::time::Instant::now);
                    loaded.set(Some(since));
                    if since.elapsed() > Duration::from_secs(5) {
                        ui.invoke_close_web();
                        assert!(!ui.get_show_web());
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                }
            },
        );
    }
    if std::env::args().any(|arg| arg == "--ui-automation-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        presentation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "UI Automation did not complete navigation at phase {}",
                    phase.get()
                );
                match phase.get() {
                    0 if ui.get_page() == 1 => {
                        *ctx.media.lock().unwrap() = vec![Media {
                            provider: "openverse".into(),
                            id: "accessibility-fixture".into(),
                            title: "Accessibility fixture".into(),
                            source_url: "https://example.org/fixture".into(),
                            ..Default::default()
                        }];
                        ctx.render(ctx.generation.load(Ordering::SeqCst));
                        phase.set(1);
                    }
                    1 if ui.get_show_viewer() => phase.set(2),
                    2 if !ui.get_show_viewer() => phase.set(3),
                    3 if ui.get_page() == 0 => phase.set(4),
                    4 if ui.get_page() == 7 && ui.get_heading() == "Openverse" => phase.set(5),
                    5 if ui.get_page() == 6 => {
                        phase.set(6);
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path).expect("UI Automation native snapshot");
                        }
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
    }
    if std::env::args().any(|arg| arg == "--presentation-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        presentation_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(100),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "Offline presentation smoke timed out at phase {}: {}",
                    phase.get(),
                    ui.get_status()
                );
                if !ctx.startup.is_ready() {
                    return;
                }
                if phase.get() == 0 {
                    ui.invoke_navigate(1);
                    ui.set_heading("Offline fixture verification".into());
                    ui.set_status("Synthetic metadata fixtures; no live provider call.".into());
                    let base = Media {
                        provider: "openverse".into(),
                        id: "a".into(),
                        title: "Fixture artwork".into(),
                        author: Some("Alice".into()),
                        source_url: "https://example.org/a".into(),
                        original_url: Some("https://example.org/shared.jpg".into()),
                        license: Some("by".into()),
                        ..Default::default()
                    };
                    let mut second = base.clone();
                    second.provider = "wikimedia".into();
                    second.id = "b".into();
                    second.author = Some("Bob".into());
                    second.source_url = "https://example.org/b".into();
                    let mut third = second.clone();
                    third.id = "c".into();
                    third.original_url = Some("https://example.org/other.jpg".into());
                    let mut fourth = base.clone();
                    fourth.provider = "artic".into();
                    fourth.id = "d".into();
                    fourth.original_url = Some("https://example.org/third.jpg".into());
                    *ctx.media.lock().unwrap() = vec![base, second, third, fourth];
                    ctx.render(ctx.generation.load(Ordering::SeqCst));
                    phase.set(1);
                } else if phase.get() == 1 && ctx.display_order.lock().unwrap().len() == 3 {
                    ui.invoke_view(0);
                    phase.set(2);
                } else if phase.get() == 2 && ui.get_show_viewer() {
                    assert_eq!(ui.get_viewer_group_count(), 2);
                    assert!(
                        ui.get_viewer_detail().contains("Alice")
                            && ui.get_viewer_detail().contains("Bob")
                    );
                    ui.invoke_next_source();
                    phase.set(3);
                } else if phase.get() == 3 && *ctx.viewer.lock().unwrap() == 1 {
                    ui.set_show_viewer(false);
                    ui.set_result_presentation(1);
                    ui.invoke_presentation_changed();
                    phase.set(4);
                } else if phase.get() == 4 && ui.get_section_headers().row_count() == 3 {
                    ui.set_result_provider_filter("openverse".into());
                    ui.invoke_presentation_changed();
                    phase.set(5);
                } else if phase.get() == 5 && ctx.display_order.lock().unwrap().len() == 1 {
                    ui.set_result_provider_filter("".into());
                    ui.set_result_presentation(2);
                    ui.invoke_presentation_changed();
                    ui.window().set_size(slint::LogicalSize::new(900., 720.));
                    phase.set(6);
                } else if phase.get() == 6
                    && ui.get_section_headers().row_count() == 3
                    && ui.get_grid_content_width() > ui.get_grid_width()
                {
                    phase.set(7);
                    ui.set_media_cache_mb(0);
                    ui.set_media_cache_ttl(0);
                    ui.invoke_save_settings();
                    assert_eq!(ctx.preferences.lock().unwrap().media_cache_mb, 0);
                    ui.invoke_clear_cache();
                    if let Some(path) = snapshot_argument() {
                        save_snapshot(&ui, &path).expect("offline presentation snapshot");
                    }
                    ctx.next_pages.lock().unwrap().insert("wikimedia".into(), 2);
                    ui.set_filter_author("Bob".into());
                    ui.set_filter_min_width("0".into());
                    ui.invoke_apply_metadata_filters();
                    assert!(
                        ctx.preferences
                            .lock()
                            .unwrap()
                            .filters
                            .author_contains
                            .is_empty()
                    );
                    ui.set_filter_min_width("".into());
                    ui.set_filter_published_from("2024-02-30".into());
                    ui.invoke_apply_metadata_filters();
                    assert!(
                        ctx.preferences
                            .lock()
                            .unwrap()
                            .filters
                            .author_contains
                            .is_empty()
                    );
                    ui.set_filter_published_from("".into());
                    ui.set_filter_reusable(true);
                    ui.invoke_apply_metadata_filters();
                } else if phase.get() == 7 && ctx.display_order.lock().unwrap().len() == 2 {
                    assert_eq!(
                        ctx.preferences.lock().unwrap().filters.author_contains,
                        "Bob"
                    );
                    ui.set_result_provider_filter("openverse".into());
                    ui.invoke_presentation_changed();
                    phase.set(8);
                } else if phase.get() == 8 && ctx.display_order.lock().unwrap().is_empty() {
                    assert_eq!(ctx.next_pages.lock().unwrap().get("wikimedia"), Some(&2));
                    ui.set_result_provider_filter("".into());
                    ui.invoke_presentation_changed();
                    ui.invoke_clear_metadata_filters();
                    phase.set(9);
                } else if phase.get() == 9 && ctx.display_order.lock().unwrap().len() == 3 {
                    phase.set(10);
                    ui.set_show_metadata_filters(true);
                    if let Some(path) = snapshot_argument() {
                        save_snapshot(&ui, &path.with_extension("filters.png"))
                            .expect("metadata filter controls snapshot");
                    }
                    let _ = ui.hide();
                    let _ = slint::quit_event_loop();
                }
            },
        );
    }
    if std::env::args().any(|arg| arg == "--live-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        let searching = std::cell::Cell::new(false);
        live_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(150),
            move || {
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                assert!(
                    started.elapsed() < Duration::from_secs(55),
                    "native live smoke timed out: {}",
                    ui.get_status()
                );
                if !searching.get() {
                    if !ctx.startup.is_ready() {
                        return;
                    }
                    ui.set_private_mode(false);
                    ui.invoke_save_settings();
                    ui.set_home_query("moon".into());
                    ui.invoke_search_home();
                    searching.set(true);
                    return;
                }
                if phase.get() == 0
                    && !ui.get_busy()
                    && ui
                        .get_media_cards()
                        .iter()
                        .any(|c| c.thumbnail.size().width > 0)
                {
                    assert!(!ctx.media.lock().unwrap().is_empty());
                    if let Some(path) = snapshot_argument() {
                        save_snapshot(&ui, &path).expect("live native search screenshot");
                    }
                    ui.invoke_view(0);
                    phase.set(1);
                } else if phase.get() == 1 && ui.get_show_viewer() {
                    ui.invoke_favorite(0);
                    phase.set(2);
                } else if phase.get() == 2 && !ctx.favorites.lock().unwrap().is_empty() {
                    ui.set_show_viewer(false);
                    ui.invoke_navigate(2);
                    phase.set(3);
                } else if phase.get() == 3 && !ctx.media.lock().unwrap().is_empty() {
                    assert_eq!(ui.get_page(), 2);
                    ui.invoke_navigate(3);
                    ui.invoke_create_collection("Smoke gallery".into());
                    phase.set(4);
                } else if phase.get() == 4 && ui.get_local_summary().contains("Smoke gallery") {
                    ui.invoke_add_to_collection("Smoke gallery".into());
                    phase.set(5);
                } else if phase.get() == 5 && ui.get_status().starts_with("Added to collection:") {
                    ui.invoke_open_collection("Smoke gallery".into());
                    phase.set(6);
                } else if phase.get() == 6
                    && ui.get_page() == 8
                    && !ctx.media.lock().unwrap().is_empty()
                {
                    assert_eq!(
                        std::path::PathBuf::from(
                            &ctx.preferences.lock().unwrap().download_directory
                        ),
                        storage::data_dir().unwrap().join("downloads")
                    );
                    ui.invoke_download();
                    ui.invoke_navigate(4);
                    phase.set(7);
                } else if phase.get() == 7 {
                    assert!(
                        ctx.downloads.failure().is_none(),
                        "download failed: {:?}",
                        ctx.downloads.failure()
                    );
                    if !ctx.downloads.completed() {
                        return;
                    }
                    assert!(ui.get_download_jobs().row_count() > 0);
                    ui.set_backup_path(
                        storage::data_dir()
                            .unwrap()
                            .join("smoke-backup.json")
                            .to_string_lossy()
                            .to_string()
                            .into(),
                    );
                    ui.invoke_export_backup();
                    phase.set(8);
                } else if phase.get() == 8 && ui.get_status().starts_with("Backup exported to ") {
                    ui.invoke_restore_backup();
                    phase.set(9);
                } else if phase.get() == 9 && ui.get_status().starts_with("Backup merged.") {
                    ui.invoke_navigate(9);
                    phase.set(10);
                } else if phase.get() == 10 && ui.get_history_items().row_count() > 0 {
                    assert!(ui.get_history_items().iter().any(|q| q == "moon"));
                    let metrics = ctx.metrics.lock().unwrap();
                    let response = metrics
                        .search_first_response_ms
                        .expect("normalized response metric");
                    let bytes = metrics
                        .search_first_thumbnail_bytes_ms
                        .expect("thumbnail bytes metric");
                    let decoded = metrics
                        .search_first_thumbnail_ms
                        .expect("decoded thumbnail metric");
                    assert!(
                        response <= bytes && bytes <= decoded,
                        "invalid search metric boundaries"
                    );
                    drop(metrics);
                    let _ = ui.hide();
                    let _ = slint::quit_event_loop();
                }
            },
        );
    }
    if std::env::args().any(|arg| arg == "--snapshot-only") {
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(1200), move || {
            if let Some(ui) = weak.upgrade() {
                let path = snapshot_argument().expect("--snapshot PATH required");
                save_snapshot(&ui, &path).expect("native snapshot");
                let _ = ui.hide();
                let _ = slint::quit_event_loop();
            }
        });
    }
    let animation_timer = slint::Timer::default();
    let account_error_timer = slint::Timer::default();
    if std::env::args().any(|a| a == "--account-error-smoke") {
        let ctx = context.clone();
        let manager = account_fixture.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        let switched_at = std::cell::Cell::new(None::<std::time::Instant>);
        let page = |first: u32, bookmark: Option<&str>| {
            yasomi_engine::accounts::AccountPage {
            items: (first..first+7).map(|id|serde_json::json!({"id":id.to_string(),"title":format!("Injected account fixture Pin {id}"),"description":"Synthetic typed response; never a live Pinterest result"})).collect(),
            bookmark: bookmark.map(str::to_owned),
        }
        };
        account_error_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(150),
            move || {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "Account error fixture phase {}",
                    phase.get()
                );
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                if !ctx.startup.is_ready() || !manager.labels_ready() {
                    return;
                }
                match phase.get() {
                    0 => {
                        ui.invoke_navigate(5);
                        ui.set_account_filter("".into());
                        manager.seed_fixture(true);
                        phase.set(1);
                    }
                    1 if ui.get_account_avatar().size().width == 1 => {
                        ui.set_account_board("123".into());
                        ui.set_account_avatar(slint::Image::default());
                        manager.delayed_avatar_fixture(2, 300);
                        manager.queue_fixture(
                            crate::accounts::FixtureReply::Page(page(101, Some("cursor-2"))),
                            100,
                        );
                        ui.invoke_account_request("pins".into());
                        phase.set(2);
                    }
                    2 if !ui.get_account_busy()
                        && ui
                            .get_account_cards()
                            .row_data(0)
                            .is_some_and(|c| c.id == "101")
                        && ui.get_account_avatar().size().width == 2 =>
                    {
                        assert!(ui.get_account_has_next());
                        assert!(ui.get_account_profile().contains("Synthetic account A"));
                        manager.queue_fixture(crate::accounts::FixtureReply::Http(503), 100);
                        ui.invoke_account_request("next".into());
                        phase.set(3);
                    }
                    3 if !ui.get_account_busy()
                        && ui.get_account_request_status().contains("503") =>
                    {
                        assert_eq!(ui.get_account_cards().row_count(), 4);
                        assert_eq!(ui.get_account_cards().row_data(0).unwrap().id, "101");
                        assert_eq!(ui.get_account_avatar().size().width, 2);
                        assert!(ui.get_account_retry_enabled());
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("outage.png")).unwrap();
                        }
                        ui.set_account_board("999".into());
                        manager.queue_fixture(
                            crate::accounts::FixtureReply::Page(page(201, Some("cursor-3"))),
                            100,
                        );
                        ui.invoke_account_request("retry".into());
                        phase.set(4);
                    }
                    4 if !ui.get_account_busy()
                        && ui
                            .get_account_cards()
                            .row_data(0)
                            .is_some_and(|c| c.id == "201") =>
                    {
                        let calls = manager.fixture_calls();
                        let last = calls.last().unwrap();
                        assert_eq!(last.board, "123");
                        assert_eq!(last.bookmark.as_deref(), Some("cursor-2"));
                        assert_eq!(ui.get_account_board(), "999");
                        manager.queue_fixture(crate::accounts::FixtureReply::Wait(2), 100);
                        ui.invoke_account_request("next".into());
                        phase.set(5);
                    }
                    5 if !ui.get_account_busy()
                        && ui.get_account_request_status().contains("retry delay") =>
                    {
                        assert_eq!(ui.get_account_cards().row_data(0).unwrap().id, "201");
                        assert!(ui.get_account_retry_seconds() > 0);
                        assert!(!ui.get_account_retry_enabled());
                        let count = manager.fixture_calls().len();
                        ui.invoke_account_request("retry".into());
                        assert_eq!(
                            manager.fixture_calls().len(),
                            count,
                            "retry bypassed source delay"
                        );
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("rate-limit.png")).unwrap();
                        }
                        phase.set(6);
                    }
                    6 if ui.get_account_retry_enabled() => {
                        manager.queue_fixture(
                            crate::accounts::FixtureReply::Page(
                                yasomi_engine::accounts::AccountPage {
                                    items: vec![],
                                    bookmark: None,
                                },
                            ),
                            100,
                        );
                        ui.invoke_account_request("retry".into());
                        phase.set(7);
                    }
                    7 if !ui.get_account_busy()
                        && ui.get_account_cards().row_count() == 0
                        && ui.get_account_content().contains("No matching") =>
                    {
                        let calls = manager.fixture_calls();
                        let last = calls.last().unwrap();
                        assert_eq!(last.board, "123");
                        assert_eq!(last.bookmark.as_deref(), Some("cursor-3"));
                        assert_eq!(ui.get_account_avatar().size().width, 2);
                        manager.queue_fixture(crate::accounts::FixtureReply::Http(401), 100);
                        ui.invoke_account_request("pins".into());
                        phase.set(8);
                    }
                    8 if ui
                        .get_account_request_status()
                        .contains("Authorization expired") =>
                    {
                        assert_eq!(ui.get_account_cards().row_count(), 0);
                        assert_eq!(ui.get_account_avatar().size().width, 0);
                        assert!(!ui.get_account_retry_enabled());
                        assert!(!ui.get_account_has_next());
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("expired.png")).unwrap();
                        }
                        manager.queue_fixture(
                            crate::accounts::FixtureReply::MissingAuthorization,
                            100,
                        );
                        ui.invoke_account_request("pins".into());
                        phase.set(9);
                    }
                    9 if ui
                        .get_account_request_status()
                        .contains("Stored authorization") =>
                    {
                        assert!(!ui.get_account_request_status().contains("synthetic secret"));
                        manager.queue_fixture(crate::accounts::FixtureReply::Invalid, 100);
                        ui.invoke_account_request("pins".into());
                        phase.set(10);
                    }
                    10 if ui.get_account_request_status().contains("invalid response") => {
                        assert!(ui.get_account_retry_enabled());
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("invalid.png")).unwrap();
                        }
                        manager.seed_fixture(true);
                        manager.delayed_avatar_fixture(2, 500);
                        manager.queue_fixture(crate::accounts::FixtureReply::Http(503), 600);
                        ui.invoke_account_request("pins".into());
                        phase.set(11);
                    }
                    11 if ui.get_account_busy() => {
                        ui.set_account_board("888".into());
                        ui.set_account_filter("private-A-filter".into());
                        manager.seed_fixture(false);
                        switched_at.set(Some(std::time::Instant::now()));
                        phase.set(12);
                    }
                    12 if switched_at
                        .get()
                        .is_some_and(|t| t.elapsed() > Duration::from_millis(900)) =>
                    {
                        assert!(ui.get_account_profile().contains("Synthetic account B"));
                        assert_eq!(ui.get_account_index(), 1);
                        assert_eq!(ui.get_account_avatar().size().width, 1);
                        assert!(ui.get_account_board().is_empty());
                        assert!(ui.get_account_filter().is_empty());
                        assert!(!ui.get_account_request_status().contains("503"));
                        assert!(!ui.get_account_retry_enabled());
                        assert!(!ui.get_account_busy());
                        let worker = ctx.clone();
                        phase.set(13);
                        ctx.runtime.spawn_blocking(move || {
                            let backup = storage::export_backup().unwrap();
                            assert!(!backup.contains("Synthetic account"));
                            assert!(!backup.contains("Injected account"));
                            assert!(!backup.contains("cursor-"));
                            assert!(storage::favorites("").unwrap().is_empty());
                            assert!(storage::search_history("").unwrap().is_empty());
                            assert!(storage::account_profiles().unwrap().is_empty());
                            worker.status("Account fixture privacy/export boundary verified.");
                        });
                    }
                    13 if ui
                        .get_status()
                        .starts_with("Account fixture privacy/export boundary verified") =>
                    {
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("isolated.png")).unwrap();
                        }
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
    }
    let ux_timer = slint::Timer::default();
    if std::env::args().any(|a| a == "--ux-smoke") {
        let ctx = context.clone();
        let started = std::time::Instant::now();
        let phase = std::cell::Cell::new(0u8);
        let frozen = std::cell::Cell::new(0u64);
        ux_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(150),
            move || {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "Native UX fixture timed out at {}",
                    phase.get()
                );
                let Some(ui) = ctx.ui.upgrade() else {
                    return;
                };
                if !ctx.startup.is_ready() {
                    return;
                }
                if !account_fixture.labels_ready() {
                    return;
                }
                let animation_advanced = ctx.preview_animations.lock().unwrap().advanced;
                let animations_empty = ctx.preview_animations.lock().unwrap().items.is_empty();
                match phase.get() {
                    0 => {
                        ui.set_preferences_ready(false);
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("splash.png")).unwrap();
                        }
                        ui.set_preferences_ready(true);
                        ui.invoke_navigate(5);
                        account_fixture.seed_fixture(true);
                        phase.set(1);
                    }
                    1 if ui.get_account_cards().row_count() == 4 => {
                        assert!(ui.get_account_cards().row_data(0).unwrap().board);
                        assert!(ui.get_account_profile().contains("Synthetic"));
                        assert_eq!(ui.get_pinterest_accounts(), 2);
                        assert_eq!(ui.get_account_index(), 0);
                        assert_eq!(
                            ui.get_account_names().row_data(0).unwrap(),
                            "Synthetic account A"
                        );
                        assert!(ui.get_account_avatar().size().width > 0);
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("boards.png")).unwrap();
                        }
                        ui.window()
                            .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
                                position: slint::LogicalPosition::new(800., 650.),
                                delta_x: 0.,
                                delta_y: -180.,
                            });
                        phase.set(11);
                    }
                    11 if ui.get_account_scroll_y() < 0. => {
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("boards-scrolled.png"))
                                .unwrap();
                        }
                        ui.invoke_account_turn(1);
                        phase.set(2);
                    }
                    2 if ui.get_account_local_page() == 1 => {
                        assert_eq!(ui.get_account_cards().row_count(), 3);
                        assert_eq!(ui.get_account_cards().row_data(0).unwrap().id, "5");
                        account_fixture.seed_fixture(false);
                        phase.set(3);
                    }
                    3 if ui
                        .get_account_cards()
                        .row_data(0)
                        .is_some_and(|card| !card.board) =>
                    {
                        assert_eq!(ui.get_account_index(), 1);
                        assert_eq!(
                            ui.get_account_names().row_data(1).unwrap(),
                            "Synthetic account B"
                        );
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("pins.png")).unwrap();
                        }
                        ui.set_account_filter("Fixture Pin 7".into());
                        ui.invoke_filter_account();
                        phase.set(4);
                    }
                    4 if ui.get_account_cards().row_count() == 1 => {
                        assert_eq!(ui.get_account_cards().row_data(0).unwrap().id, "7");
                        ui.invoke_navigate(0);
                        phase.set(5);
                    }
                    5 if ui.get_account_cards().row_count() == 0 && ui.get_page_ready() => {
                        assert_eq!(ui.get_account_avatar().size().width, 0);
                        assert_eq!(ui.get_pinterest_accounts(), 2);
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("connected.png")).unwrap();
                        }
                        ui.set_busy(true);
                        ui.set_page(1);
                        ui.set_media_cards(ModelRc::default());
                        phase.set(6);
                    }
                    6 if ui.get_page_ready() => {
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("skeleton.png")).unwrap();
                        }
                        ui.set_busy(false);
                        ui.set_page(2);
                        ui.set_system_reduced_motion(false);
                        ui.set_reduced_motion(false);
                        ui.set_performance_mode(false);
                        *ctx.media.lock().unwrap() = vec![Media {
                            provider: "openverse".into(),
                            id: "animated-fixture".into(),
                            title: "Synthetic GIF decoder and native model fixture".into(),
                            source_url: "https://openverse.org/".into(),
                            license: Some("cc0".into()),
                            extra: [
                                ("content_rating".into(), "safe".into()),
                                ("mime_type".into(), "image/gif".into()),
                                ("media_type".into(), "gif".into()),
                            ]
                            .into(),
                            ..Default::default()
                        }];
                        ctx.thumbnails.lock().unwrap().insert(
                            "openverse:animated-fixture".into(),
                            Thumbnail {
                                width: 1,
                                height: 1,
                                pixels: Arc::new(vec![139, 92, 246, 255]),
                            },
                        );
                        ctx.render(ctx.generation.load(Ordering::SeqCst));
                        phase.set(7);
                    }
                    7 if ui.get_media_cards().row_count() == 1 => {
                        let mut bytes = Vec::new();
                        {
                            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
                            for color in [[139, 92, 246, 255], [196, 168, 255, 255]] {
                                encoder
                                    .encode_frame(image::Frame::from_parts(
                                        image::RgbaImage::from_pixel(2, 2, image::Rgba(color)),
                                        0,
                                        0,
                                        image::Delay::from_numer_denom_ms(80, 1),
                                    ))
                                    .unwrap();
                            }
                        }
                        let frames = crate::animation::decode_preview(&bytes).unwrap();
                        assert_eq!(frames.len(), 2);
                        ctx.preview_animations.lock().unwrap().insert(
                            "openverse:animated-fixture".into(),
                            frames,
                            ctx.generation.load(Ordering::SeqCst),
                        );
                        phase.set(8);
                    }
                    8 if animation_advanced > 0 => {
                        assert!(
                            ui.get_media_cards()
                                .row_data(0)
                                .unwrap()
                                .thumbnail
                                .size()
                                .width
                                > 0
                        );
                        frozen.set(animation_advanced);
                        ui.set_show_metadata_filters(true);
                        phase.set(12);
                    }
                    12 => {
                        assert_eq!(animation_advanced, frozen.get());
                        assert!(!animations_empty);
                        ui.set_show_metadata_filters(false);
                        phase.set(13);
                    }
                    13 if animation_advanced > frozen.get() => {
                        ui.invoke_view(0);
                        phase.set(14);
                    }
                    14 if ui.get_show_viewer() => {
                        frozen.set(animation_advanced);
                        phase.set(16);
                    }
                    16 => {
                        assert_eq!(animation_advanced, frozen.get());
                        assert!(!animations_empty);
                        if let Some(path) = snapshot_argument() {
                            save_snapshot(&ui, &path.with_extension("viewer.png")).unwrap();
                        }
                        ui.invoke_close_viewer();
                        phase.set(15);
                    }
                    15 if !ui.get_show_viewer() && animation_advanced > frozen.get() => {
                        ui.set_reduced_motion(true);
                        frozen.set(animation_advanced);
                        phase.set(9);
                    }
                    9 => {
                        assert_eq!(animation_advanced, frozen.get());
                        ui.set_grid_scroll_y(-1000.);
                        phase.set(10);
                    }
                    10 if animations_empty => {
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
    }
    let ctx = context.clone();
    animation_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(20),
        move || {
            let Some(ui) = ctx.ui.upgrade() else {
                return;
            };
            {
                let mut previews = ctx.preview_animations.lock().unwrap();
                if !matches!(ui.get_page(), 1 | 2 | 7 | 8) {
                    previews.items.clear();
                } else {
                    let model = ui.get_media_cards();
                    previews.items.retain(|key, p| {
                        p.generation == ctx.generation.load(Ordering::SeqCst)
                            && model.iter().any(|card| {
                                card.key.as_str() == key
                                    && card.py + card.card_height >= ui.get_grid_top()
                                    && card.py <= ui.get_grid_top() + ui.get_grid_viewport_height()
                            })
                    });
                    let mut advanced = 0;
                    for (key, p) in &mut previews.items {
                        if ui.get_effective_reduced_motion()
                            || ui.get_show_viewer()
                            || ui.get_show_metadata_filters()
                            || ui.get_show_search_options()
                        {
                            p.deadline = std::time::Instant::now();
                            continue;
                        }
                        if std::time::Instant::now() < p.deadline {
                            continue;
                        }
                        if let Some((index, mut card)) = model
                            .iter()
                            .enumerate()
                            .find(|(_, card)| card.key.as_str() == key)
                        {
                            let frame = &p.frames[p.position];
                            card.thumbnail = slint::Image::from_rgba8(slint::SharedPixelBuffer::<
                                slint::Rgba8Pixel,
                            >::clone_from_slice(
                                &frame.pixels,
                                frame.width,
                                frame.height,
                            ));
                            model.set_row_data(index, card);
                            advanced += 1;
                            p.position = (p.position + 1) % p.frames.len();
                            p.deadline = std::time::Instant::now() + frame.delay;
                        }
                    }
                    previews.advanced += advanced;
                }
            }
            let mut state = ctx.playback.lock().unwrap();
            let Some(playback) = state.as_mut() else {
                return;
            };
            if !ui.get_show_viewer()
                || playback.generation != ctx.generation.load(Ordering::SeqCst)
                || playback.media_index != *ctx.viewer.lock().unwrap()
            {
                *state = None;
                return;
            }
            if ui.get_effective_reduced_motion() || !ui.get_animation_playing() {
                playback.deadline = std::time::Instant::now();
                return;
            }
            if std::time::Instant::now() < playback.deadline {
                return;
            }
            let frame = &playback.frames[playback.position];
            ui.set_viewer_image(slint::Image::from_rgba8(slint::SharedPixelBuffer::<
                slint::Rgba8Pixel,
            >::clone_from_slice(
                &frame.pixels,
                frame.width,
                frame.height,
            )));
            playback.deadline = std::time::Instant::now() + frame.delay;
            playback.position = (playback.position + 1) % playback.frames.len();
        },
    );
    ui.run()?;
    #[cfg(windows)]
    crate::pinterest::close();
    if let Some(observation) = render_observation {
        observation.save()?;
    }
    drop(navigation_timer);
    drop(presentation_timer);
    drop(live_timer);
    drop(browsing_timer);
    drop(resume_timer);
    drop(library_timer);
    drop(keyboard_timer);
    drop(settings_timer);
    drop(animation_timer);
    drop(ux_timer);
    drop(account_timer);
    drop(account_error_timer);
    drop(motion_timer);
    context.cancellation.lock().unwrap().cancel();
    context.pending_thumbnails.lock().unwrap().clear();
    context.viewer_cancellation.lock().unwrap().cancel();
    context.collection_cancellation.lock().unwrap().cancel();
    context.downloads.cancel_all();
    account_shutdown.clear();
    context.clipboard.shutdown();
    let args: Vec<_> = std::env::args().collect();
    if let Some(pair) = args.windows(2).find(|p| p[0] == "--metrics") {
        let path = std::path::Path::new(&pair[1]);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(
            path,
            serde_json::to_string_pretty(&context.metrics.lock().unwrap().report()?)?,
        )?;
    }
    drop(ui);
    drop(context);
    runtime.shutdown_timeout(Duration::from_secs(3));
    Ok(())
}

fn snapshot_argument() -> Option<std::path::PathBuf> {
    let args: Vec<_> = std::env::args().collect();
    args.windows(2)
        .find(|a| a[0] == "--snapshot")
        .map(|a| a[1].clone().into())
}
fn prepare_storage_fixture() -> Result<Option<Vec<u8>>, Box<dyn std::error::Error>> {
    let corrupt = std::env::args().any(|a| a == "--corrupt-store-smoke");
    if !corrupt && !std::env::args().any(|a| a == "--future-store-smoke") {
        return Ok(None);
    }
    assert!(storage::isolated_run());
    let directory = storage::owned_fixture_directory()?;
    std::fs::create_dir_all(&directory)?;
    let path = directory.join("desktop.db");
    if path.exists() {
        return Err("Unexpected existing fixture database; refusing to overwrite".into());
    }
    if corrupt {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?
            .write_all(b"Synthetic corrupt SQLite fixture; preserve these bytes.")?;
    } else {
        let db = rusqlite::Connection::open(&path)?;
        db.execute_batch("CREATE TABLE future_sentinel(value TEXT); INSERT INTO future_sentinel VALUES('Preserve future data'); PRAGMA user_version=999;")?;
    }
    Ok(Some(std::fs::read(path)?))
}
fn fixture_key(ui: &AppWindow, text: slint::SharedString) {
    ui.window()
        .dispatch_event_with_result(slint::platform::WindowEvent::KeyPressed { text: text.clone() })
        .expect("native key press dispatch");
    ui.window()
        .dispatch_event_with_result(slint::platform::WindowEvent::KeyReleased { text })
        .expect("native key release dispatch");
}
fn fixture_control(ui: &AppWindow, key: &str) {
    ui.window()
        .dispatch_event_with_result(slint::platform::WindowEvent::KeyPressed {
            text: slint::platform::Key::Control.into(),
        })
        .expect("native control press");
    fixture_key(ui, key.into());
    ui.window()
        .dispatch_event_with_result(slint::platform::WindowEvent::KeyReleased {
            text: slint::platform::Key::Control.into(),
        })
        .expect("native control release");
}
fn save_snapshot(ui: &AppWindow, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let image = ui.window().take_snapshot()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    image::save_buffer(
        path,
        image.as_bytes(),
        image.width(),
        image.height(),
        image::ColorType::Rgba8,
    )?;
    Ok(())
}

fn load_favorites(context: &Context, filter: String) {
    let ctx = context.clone();
    let generation = ctx.generation.load(Ordering::SeqCst);
    *ctx.current_query.lock().unwrap() = filter.clone();
    ctx.media.lock().unwrap().clear();
    ctx.render(generation);
    context.runtime.spawn(async move {
        let query = filter.clone();
        match tokio::task::spawn_blocking(move || storage::favorites(&filter)).await {
            Ok(Ok(media)) => {
                // A slower read for an earlier filter must not replace newer results.
                if ctx.generation.load(Ordering::SeqCst) != generation
                    || *ctx.current_query.lock().unwrap() != query
                {
                    return;
                }
                *ctx.media.lock().unwrap() = media;
                ctx.render(generation);
            }
            _ => ctx.status("Could not read favorites. The database was preserved."),
        }
    });
}

fn refresh_history(context: &Context, query: String) {
    let context = context.clone();
    context.clone().runtime.spawn(async move {
        match tokio::task::spawn_blocking(move || storage::search_history(&query)).await {
            Ok(Ok(items)) => {
                let _ = context.ui.upgrade_in_event_loop(move |ui| {
                    ui.set_history_items(ModelRc::new(VecModel::from(
                        items.into_iter().map(Into::into).collect::<Vec<_>>(),
                    )))
                });
            }
            _ => context.status("Could not read local history"),
        }
    });
}

fn toggle(values: &mut Vec<String>, id: &str) {
    if let Some(index) = values.iter().position(|s| s == id) {
        values.remove(index);
    } else {
        values.push(id.into());
    }
}
fn parse_accent(value: &str) -> Option<slint::Color> {
    if value.len() != 7 || !value.starts_with('#') {
        return None;
    }
    let n = u32::from_str_radix(&value[1..], 16).ok()?;
    Some(slint::Color::from_rgb_u8(
        (n >> 16) as u8,
        (n >> 8) as u8,
        n as u8,
    ))
}
fn apply_preferences(ui: &AppWindow, p: &storage::Preferences) {
    ui.set_network_concurrency(p.network_concurrency as i32);
    ui.set_glass_intensity(p.glass_intensity);
    ui.set_combination_names(ModelRc::new(VecModel::from(
        p.provider_combinations
            .keys()
            .map(|s| s.clone().into())
            .collect::<Vec<_>>(),
    )));
    crate::filter_controls::apply(ui, &p.filters);
    ui.set_private_mode(p.private);
    ui.set_remember_provider(p.remember_provider);
    apply_recent_provider(ui, p);
    ui.set_performance_mode(p.performance);
    ui.set_reduced_motion(p.reduced_motion);
    ui.set_light_theme(p.light);
    ui.set_safe_only(p.safe_only);
    ui.set_column_preference(p.columns);
    ui.set_blocklist(p.blocklist.clone().into());
    ui.set_custom_accent(p.accent.clone().into());
    ui.set_download_directory(p.download_directory.clone().into());
    ui.set_filename_template(p.filename_template.clone().into());
    ui.set_download_concurrency(p.download_concurrency as i32);
    ui.set_auth_service(p.auth_service.clone().into());
    ui.set_result_ordering(p.result_ordering.clone().into());
    ui.set_result_presentation(p.presentation);
    ui.set_visual_matching(p.visual_matching);
    ui.set_media_cache_mb(p.media_cache_mb);
    ui.set_media_cache_ttl(p.media_cache_ttl);
    ui.set_update_channel(p.update_channel.clone().into());
    let _ = yasomi_engine::api::configure_media_cache(
        p.media_cache_mb as usize * 1024 * 1024,
        p.media_cache_ttl as u64,
    );
    if let Some(color) = parse_accent(&p.accent) {
        ui.set_accent_color(color);
        let (background, foreground) = crate::colors::primary(color);
        ui.set_primary_color(background);
        ui.set_primary_text_color(foreground);
    }
}

fn apply_recent_provider(ui: &AppWindow, preferences: &storage::Preferences) {
    let provider = yasomi_engine::providers::registry().into_iter().find(|p| {
        preferences.remember_provider
            && p.search
            && p.id == preferences.last_provider
            && !preferences.hidden.iter().any(|id| id == p.id)
    });
    ui.set_recent_provider_id(provider.as_ref().map_or("", |p| p.id).into());
    ui.set_recent_provider_name(provider.as_ref().map_or("", |p| p.name).into());
}

fn refresh_summary(context: &Context, downloads: bool) {
    if !downloads {
        refresh_collection_cards(context, 0);
    }
    let ctx = context.clone();
    context
        .runtime
        .spawn_blocking(move || match storage::local_summary(downloads) {
            Ok(summary) => {
                let _ = ctx
                    .ui
                    .upgrade_in_event_loop(move |ui| ui.set_local_summary(summary.into()));
            }
            Err(error) => ctx.status(error),
        });
}

fn refresh_collection_cards(context: &Context, page: usize) {
    if !context.startup.is_ready() {
        return;
    }
    let revision = context.collection_revision.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel = context.cancellation.lock().unwrap().child_token();
    {
        let mut previous = context.collection_cancellation.lock().unwrap();
        previous.cancel();
        *previous = cancel.clone();
    }
    let ctx = context.clone();
    let filter = context.collection_filter.lock().unwrap().clone();
    context.runtime.spawn(async move {
        let data=tokio::task::spawn_blocking(move||storage::collection_page(page,&filter)).await;
        let Ok(Ok((cards,more)))=data else {ctx.status("Could not load collection covers. Existing data was preserved.");return;};
        if ctx.collection_revision.load(Ordering::SeqCst)!=revision || cancel.is_cancelled() {return;}
        let model=cards.iter().map(|card|(card.name.clone(),format!("{} images{}",card.count,card.cover.as_ref().map(|m|format!(" · {} · {} · {}",m.provider,m.author.as_deref().unwrap_or("Creator not supplied"),m.license.as_deref().unwrap_or("License unknown"))).unwrap_or_default()))).collect::<Vec<_>>();
        let ready=ctx.clone();
        let _=ctx.ui.upgrade_in_event_loop(move|ui| {
            if ready.collection_revision.load(Ordering::SeqCst)==revision {
                ui.set_collection_cards(ModelRc::new(VecModel::from(model.into_iter().map(|(name,detail)|crate::CollectionCard {name:name.into(),detail:detail.into(),cover:slint::Image::default()}).collect::<Vec<_>>())));
                ui.set_collection_page(page as i32);ui.set_collection_more(more);
            }
        });
        let preview=ctx.clone();
        let _=ctx.ui.upgrade_in_event_loop(move |ui| {
        if ui.get_page()!=3 || preview.collection_revision.load(Ordering::SeqCst)!=revision || cancel.is_cancelled() {return;}
        for card in cards {
            let Some(media)=card.cover else {continue;};
            let Some(url)=media.preview_url.or(media.original_url) else {continue;};
            let worker=preview.clone();let cancel=cancel.clone();
            preview.runtime.spawn(async move {
                let _permit=tokio::select! {biased;_=cancel.cancelled()=>return,p=worker.image_slots.clone().acquire_owned()=>match p {Ok(p)=>p,Err(_)=>return}};
                let result=async {
                    if std::env::args().any(|a|a=="--library-smoke") {return Ok::<_,String>((120,100,vec![120;120*100*4]));}
                    let bytes=tokio::select! {biased;_=cancel.cancelled()=>return Err("Cancelled".into()),b=yasomi_engine::api::cached_media_bytes(media.provider,url,MAX_THUMBNAIL_BYTES)=>b?};
                    tokio::task::spawn_blocking(move||decode_scaled(&bytes,180,180)).await.map_err(|e|e.to_string())?
                }.await;
                let Ok((width,height,pixels))=result else {return;};
                if cancel.is_cancelled() {return;}
                let _=worker.ui.clone().upgrade_in_event_loop(move |ui| {
                    if worker.collection_revision.load(Ordering::SeqCst)!=revision {return;}
                    let model=ui.get_collection_cards();
                    if let Some((index,mut row))=model.iter().enumerate().find(|(_,row)|row.name.as_str()==card.name.as_str()) {
                        row.cover=Thumbnail {width,height,pixels:Arc::new(pixels)}.image();model.set_row_data(index,row);
                    }
                });
            });
        }
        });
    });
}

fn download(context: &Context) {
    let index = *context.viewer.lock().unwrap();
    let Some(mut media) = context.media.lock().unwrap().get(index).cloned() else {
        return;
    };
    if !crate::downloads::download_permitted(&media) || media.original_url.is_none() {
        context.status("This image has no permitted downloadable original.");
        return;
    }
    if let Some(url) = crate::post_images::urls(&media)
        .get(*context.viewer_post.lock().unwrap())
        .cloned()
    {
        media.original_url = Some(url);
    }
    if !media.download_allowed || media.original_url.is_none() {
        context.status("This image has no permitted downloadable original.");
        return;
    }
    context.downloads.enqueue(
        media,
        context.preferences.lock().unwrap().clone(),
        &context.runtime,
    );
    context.status("Added to the download queue. Progress and cancellation are in Downloads.");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn benchmark_payload_distinguishes_bytes_decoded_and_ui_boundaries() {
        let report = Metrics::default().report().unwrap();
        assert_eq!(report["schema_version"], 2);
        assert!(report["search_first_thumbnail_bytes_ms"].is_null());
        assert!(
            report["metric_definitions"]["search_first_response_ms"]
                .as_str()
                .unwrap()
                .contains("before UI delivery")
        );
        assert!(
            report["metric_definitions"]["search_first_thumbnail_bytes_ms"]
                .as_str()
                .unwrap()
                .contains("before decoding")
        );
        assert!(
            report["metric_definitions"]["search_first_thumbnail_ms"]
                .as_str()
                .unwrap()
                .contains("decoded")
        );
        assert!(report.get("search_started").is_none());
    }
    #[test]
    fn thumbnail_rejects_untrusted_non_images() {
        assert!(decode_thumbnail(b"not an image").is_err());
    }
    #[test]
    fn thumbnail_is_bounded() {
        let input = image::RgbaImage::new(1000, 1000);
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(input)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let (width, height, pixels) = decode_thumbnail(bytes.get_ref()).unwrap();
        assert!(width <= 360 && height <= 420);
        assert_eq!(pixels.len(), (width * height * 4) as usize);
    }
}
