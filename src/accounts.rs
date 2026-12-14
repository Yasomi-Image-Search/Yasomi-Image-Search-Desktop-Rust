//! Account data stays in memory; only profile labels and OS-vault session IDs persist.
use crate::account_requests::{Operation, Request};
use crate::{AppWindow, storage};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use yasomi_engine::{
    CancellationToken, EngineError,
    accounts::{AccountPage, AccountProfile, ConnectTransaction, PinterestClient},
};

pub enum FixtureReply {
    Page(AccountPage),
    Http(u16),
    Wait(u64),
    Invalid,
    MissingAuthorization,
}

pub struct Manager {
    ui: slint::Weak<AppWindow>,
    runtime: tokio::runtime::Handle,
    profiles: Mutex<Vec<AccountProfile>>,
    active: Mutex<String>,
    generation: Arc<AtomicU64>,
    cancel: Mutex<CancellationToken>,
    content: Mutex<Vec<serde_json::Value>>,
    bookmark: Mutex<Option<String>>,
    operation: Mutex<String>,
    board: Mutex<String>,
    persistence: Mutex<()>,
    saved_generations: Mutex<std::collections::HashMap<String, u64>>,
    startup: Arc<crate::startup::Gate>,
    local_page: Mutex<usize>,
    view_cancel: Mutex<CancellationToken>,
    image_slots: Arc<tokio::sync::Semaphore>,
    labels_loaded: AtomicBool,
    busy: AtomicBool,
    retry: Mutex<crate::account_requests::Retry>,
    fixture_replies: Mutex<std::collections::VecDeque<(FixtureReply, u64)>>,
    fixture_calls: Mutex<Vec<Request>>,
    profile_epoch: Arc<AtomicU64>,
    profile_cancel: Mutex<CancellationToken>,
}
impl Manager {
    pub fn labels_ready(&self) -> bool {
        self.labels_loaded.load(Ordering::SeqCst)
    }
    pub fn seed_fixture(self: &Arc<Self>, boards: bool) {
        assert!(
            std::env::args().any(|a| matches!(a.as_str(), "--ux-smoke" | "--account-error-smoke"))
                && storage::isolated_run()
        );
        let (generation, _) = self.begin();
        let profiles = ["A", "B"].map(|name| AccountProfile {
            id: format!("fixture-{name}"),
            username: format!("Synthetic account {name}"),
            avatar_url: None,
        });
        *self.active.lock().unwrap() = profiles[usize::from(!boards)].id.clone();
        *self.profiles.lock().unwrap() = profiles.to_vec();
        self.refresh_names();
        *self.operation.lock().unwrap() = if boards { "boards" } else { "pins" }.into();
        *self.content.lock().unwrap()=(1..=7).map(|id|if boards {serde_json::json!({"id":id.to_string(),"name":format!("Fixture board {id}"),"pin_count":3,"description":"Synthetic authorized read-only board schema"})}else{serde_json::json!({"id":id.to_string(),"title":format!("Fixture Pin {id}"),"description":"Synthetic private Pin schema; never written to library"})}).collect();
        self.show_profile(generation, profiles[usize::from(!boards)].clone());
        let current = self.generation.clone();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if current.load(Ordering::SeqCst) == generation {
                ui.set_account_avatar(slint::Image::from_rgba8(slint::SharedPixelBuffer::<
                    slint::Rgba8Pixel,
                >::clone_from_slice(
                    &[139, 92, 246, 255], 1, 1
                )));
            }
        });
        self.render_for(generation, "");
    }
    pub fn bind(
        ui: &AppWindow,
        runtime: tokio::runtime::Handle,
        startup: Arc<crate::startup::Gate>,
    ) -> Arc<Self> {
        let manager = Arc::new(Self {
            ui: ui.as_weak(),
            runtime,
            profiles: Mutex::default(),
            active: Mutex::default(),
            generation: Arc::default(),
            cancel: Mutex::new(CancellationToken::new()),
            content: Mutex::default(),
            bookmark: Mutex::default(),
            operation: Mutex::default(),
            board: Mutex::default(),
            persistence: Mutex::default(),
            saved_generations: Mutex::default(),
            startup,
            local_page: Mutex::default(),
            view_cancel: Mutex::new(CancellationToken::new()),
            image_slots: Arc::new(tokio::sync::Semaphore::new(2)),
            labels_loaded: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            retry: Mutex::default(),
            fixture_replies: Mutex::default(),
            fixture_calls: Mutex::default(),
            profile_epoch: Arc::default(),
            profile_cancel: Mutex::new(CancellationToken::new()),
        });
        let m = manager.clone();
        ui.on_connect_account(move || {
            if let Some(ui) = m.ui.upgrade() {
                m.connect(ui.get_auth_service().to_string());
            }
        });
        let m = manager.clone();
        ui.on_cancel_account(move || {
            m.clear();
            m.message("Connection cancelled. Existing stored accounts were preserved.");
        });
        let m = manager.clone();
        ui.on_switch_account(move || {
            if let Some(ui) = m.ui.upgrade() {
                m.switch(ui.get_account_index().max(0) as usize);
            }
        });
        let m = manager.clone();
        ui.on_disconnect_account(move || {
            if let Some(ui) = m.ui.upgrade() {
                m.disconnect(ui.get_account_index().max(0) as usize);
            }
        });
        let m = manager.clone();
        ui.on_account_request(move |operation| {
            if let Some(ui) = m.ui.upgrade() {
                m.request(operation.to_string(), ui.get_account_board().to_string());
            }
        });
        let m = manager.clone();
        ui.on_filter_account(move || {
            if let Some(ui) = m.ui.upgrade() {
                m.render(&ui.get_account_filter());
            }
        });
        let m = manager.clone();
        ui.on_account_turn(move |delta| {
            let mut page = m.local_page.lock().unwrap();
            *page = page.saturating_add_signed(delta.clamp(-1, 1) as isize);
            drop(page);
            if let Some(ui) = m.ui.upgrade() {
                m.render(&ui.get_account_filter());
            }
        });
        let m = manager.clone();
        ui.on_account_open(move |id, board| {
            if !m.startup.is_ready() {
                return;
            }
            let Some(id) = crate::account_view::id(&id) else {
                return;
            };
            // An action may only refer to an item in the currently loaded account page.
            if !m
                .content
                .lock()
                .unwrap()
                .iter()
                .any(|v| v["id"].as_str() == Some(&id))
            {
                return;
            }
            if board {
                if let Some(ui) = m.ui.upgrade() {
                    ui.set_account_board(id.clone().into());
                }
                m.request("pins".into(), id);
            } else {
                let manager = m.clone();
                let generation = m.generation.load(Ordering::SeqCst);
                m.runtime.spawn_blocking(move || {
                    if open::that(format!("https://www.pinterest.com/pin/{id}/")).is_err() {
                        manager.message_for(
                            generation,
                            "Could not open Pinterest in the system browser.",
                        );
                    }
                });
            }
        });
        let m = manager.clone();
        manager.runtime.spawn_blocking(move || {
            let _gate = m.persistence.lock().unwrap();
            match storage::account_profiles() {
                Ok(profiles) => {
                    *m.profiles.lock().unwrap() = profiles;
                    m.refresh_names();
                }
                _ => m.message("Could not load local account labels. Credentials were preserved."),
            }
            m.labels_loaded.store(true, Ordering::SeqCst);
        });
        manager
    }
    fn message(&self, text: impl Into<String>) {
        self.message_for(self.generation.load(Ordering::SeqCst), text);
    }
    fn message_for(&self, expected: u64, text: impl Into<String>) {
        let text = text.into();
        let generation = self.generation.clone();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if generation.load(Ordering::SeqCst) == expected {
                ui.set_account_content(text.into());
            }
        });
    }
    fn refresh_names(&self) {
        let expected = self.generation.load(Ordering::SeqCst);
        let generation = self.generation.clone();
        let profiles = self.profiles.lock().unwrap().clone();
        let active = self.active.lock().unwrap().clone();
        let selected = profiles.iter().position(|p| p.id == active);
        let names = profiles
            .into_iter()
            .map(|p| p.username.into())
            .collect::<Vec<_>>();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if generation.load(Ordering::SeqCst) == expected {
                ui.set_pinterest_accounts(names.len() as i32);
                ui.set_account_names(ModelRc::new(VecModel::from(names)));
                ui.set_account_index(selected.map(|index| index as i32).unwrap_or(-1));
            }
        });
    }
    pub fn clear(&self) {
        let mut cancel = self.cancel.lock().unwrap();
        self.generation.fetch_add(1, Ordering::SeqCst);
        cancel.cancel();
        *cancel = CancellationToken::new();
        *self.content.lock().unwrap() = vec![];
        *self.bookmark.lock().unwrap() = None;
        self.busy.store(false, Ordering::SeqCst);
        self.retry.lock().unwrap().clear();
        self.invalidate_profile();
        self.view_cancel.lock().unwrap().cancel();
        *self.local_page.lock().unwrap() = 0;
        let generation = self.generation.clone();
        let expected = generation.load(Ordering::SeqCst);
        let clear_ui = move |ui: AppWindow| {
            if generation.load(Ordering::SeqCst) == expected {
                ui.set_account_cards(ModelRc::default());
                ui.set_account_avatar(slint::Image::default());
                ui.set_account_board("".into());
                ui.set_account_filter("".into());
                ui.set_account_scroll_y(0.);
                ui.set_confirm_disconnect(false);
                ui.set_account_busy(false);
                ui.set_account_retry_enabled(false);
                ui.set_account_retry_seconds(0);
                ui.set_account_has_next(false);
                ui.set_account_request_status("".into());
                ui.set_account_profile(
                    "Private view cleared. Select or refresh the account to load its profile."
                        .into(),
                );
            }
        };
        if let Some(ui) = self.ui.upgrade() {
            clear_ui(ui);
        } else {
            let _ = self.ui.upgrade_in_event_loop(clear_ui);
        }
        self.message(
            "Private account content was cleared. Select an account and request boards or Pins.",
        );
    }
    fn begin(&self) -> (u64, CancellationToken) {
        self.clear();
        (
            self.generation.load(Ordering::SeqCst),
            self.cancel.lock().unwrap().clone(),
        )
    }
    fn invalidate_profile(&self) {
        self.profile_epoch.fetch_add(1, Ordering::SeqCst);
        let mut token = self.profile_cancel.lock().unwrap();
        token.cancel();
        *token = CancellationToken::new();
    }
    fn finish_activity(self: &Arc<Self>, generation: u64) {
        let guard = self.cancel.lock().unwrap();
        if !self.current(generation) {
            return;
        }
        self.busy.store(false, Ordering::SeqCst);
        drop(guard);
        self.publish_request_state(generation, None);
    }
    pub fn tick(self: &Arc<Self>) {
        self.publish_request_state(self.generation.load(Ordering::SeqCst), None);
    }
    fn publish_request_state(self: &Arc<Self>, expected: u64, message: Option<String>) {
        let manager = self.clone();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if !manager.current(expected) {
                return;
            }
            let account = manager.active.lock().unwrap().clone();
            let retry = manager.retry.lock().unwrap();
            let now = std::time::Instant::now();
            let busy = manager.busy.load(Ordering::SeqCst);
            ui.set_account_busy(busy);
            ui.set_account_retry_enabled(!busy && retry.ready(&account, now).is_some());
            ui.set_account_retry_seconds(retry.remaining(now).min(i32::MAX as u64) as i32);
            ui.set_account_has_next(manager.bookmark.lock().unwrap().is_some());
            if let Some(message) = message {
                ui.set_account_request_status(message.into());
            }
        });
    }
    fn begin_request(
        self: &Arc<Self>,
        request: &Request,
        preserve: bool,
    ) -> (u64, CancellationToken) {
        let mut token = self.cancel.lock().unwrap();
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        token.cancel();
        *token = CancellationToken::new();
        self.view_cancel.lock().unwrap().cancel();
        self.retry.lock().unwrap().clear();
        self.busy.store(true, Ordering::SeqCst);
        *self.operation.lock().unwrap() = request.operation.name().into();
        *self.board.lock().unwrap() = request.board.clone();
        if !preserve {
            self.content.lock().unwrap().clear();
            *self.bookmark.lock().unwrap() = None;
            *self.local_page.lock().unwrap() = 0;
            let current = self.generation.clone();
            let _ = self.ui.upgrade_in_event_loop(move |ui| {
                if current.load(Ordering::SeqCst) == generation {
                    ui.set_account_cards(ModelRc::default());
                    ui.set_account_scroll_y(0.);
                }
            });
        }
        self.publish_request_state(generation, Some(if preserve {
            "Loading the committed account page; the last successful page remains available."
        } else { "Loading account content…" }.into()));
        (generation, token.clone())
    }
    fn finish_request(
        self: &Arc<Self>,
        generation: u64,
        request: Request,
        result: Result<AccountPage, EngineError>,
        authorizing: bool,
    ) {
        let guard = self.cancel.lock().unwrap();
        if !self.current(generation) || *self.active.lock().unwrap() != request.account {
            return;
        }
        self.busy.store(false, Ordering::SeqCst);
        let result = result.and_then(|page| {
            if page.bookmark.as_ref().is_some_and(|s| s.len() > 2048) {
                Err(EngineError::Invalid(
                    "account pagination bookmark exceeds limit".into(),
                ))
            } else {
                Ok(page)
            }
        });
        match result {
            Ok(page) => {
                *self.content.lock().unwrap() = page.items;
                *self.bookmark.lock().unwrap() = page.bookmark;
                *self.local_page.lock().unwrap() = 0;
                self.retry.lock().unwrap().clear();
                drop(guard);
                let manager = self.clone();
                let _ = self.ui.upgrade_in_event_loop(move |ui| {
                    if manager.current(generation) {
                        manager.render_for(generation, &ui.get_account_filter());
                    }
                });
                self.publish_request_state(generation, Some(String::new()));
            }
            Err(error) => {
                let notice = crate::account_requests::failure(&error, authorizing);
                self.retry
                    .lock()
                    .unwrap()
                    .record(request, &notice, std::time::Instant::now());
                if notice.reauthorize {
                    self.content.lock().unwrap().clear();
                    *self.bookmark.lock().unwrap() = None;
                    self.view_cancel.lock().unwrap().cancel();
                    self.invalidate_profile();
                    let current = self.generation.clone();
                    let _ = self.ui.upgrade_in_event_loop(move |ui| {
                        if current.load(Ordering::SeqCst) == generation {
                            ui.set_account_cards(ModelRc::default());
                            ui.set_account_avatar(slint::Image::default());
                            ui.set_account_profile("Reconnect the selected account to load its private profile and content.".into());
                        }
                    });
                }
                drop(guard);
                self.publish_request_state(generation, Some(notice.message));
            }
        }
    }
    fn show_profile(self: &Arc<Self>, generation: u64, profile: AccountProfile) {
        if !self.current(generation) {
            return;
        }
        let epoch = self.profile_epoch.load(Ordering::SeqCst);
        let current = self.profile_epoch.clone();
        let name = profile.username;
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if current.load(Ordering::SeqCst) == epoch {
                ui.set_account_profile(
                    format!("{name} · Pinterest · authorized read-only account view").into(),
                );
            }
        });
        if let Some(url) = profile.avatar_url {
            let manager = self.clone();
            let cancel = self.profile_cancel.lock().unwrap().child_token();
            self.runtime.spawn(async move {
                if let Ok((width, height, pixels)) = crate::account_view::image(&url, &cancel).await
                {
                    manager.publish_avatar(epoch, cancel, width, height, pixels);
                }
            });
        }
    }
    fn publish_avatar(
        &self,
        epoch: u64,
        cancel: CancellationToken,
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) {
        let current = self.profile_epoch.clone();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if !cancel.is_cancelled() && current.load(Ordering::SeqCst) == epoch {
                ui.set_account_avatar(slint::Image::from_rgba8(slint::SharedPixelBuffer::<
                    slint::Rgba8Pixel,
                >::clone_from_slice(
                    &pixels, width, height
                )));
            }
        });
    }
    pub fn delayed_avatar_fixture(self: &Arc<Self>, width: u32, delay_ms: u64) {
        assert!(std::env::args().any(|a| a == "--account-error-smoke") && matches!(width, 1 | 2));
        let epoch = self.profile_epoch.load(Ordering::SeqCst);
        let cancel = self.profile_cancel.lock().unwrap().child_token();
        let manager = self.clone();
        self.runtime.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            manager.publish_avatar(
                epoch,
                cancel,
                width,
                width,
                vec![139; (width * width * 4) as usize],
            );
        });
    }
    fn current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }
    fn connect(self: &Arc<Self>, service: String) {
        if !self.startup.is_ready() {
            self.message("Saved preferences are not ready; account operations remain locked.");
            return;
        }
        let (generation, cancel) = self.begin();
        self.busy.store(true, Ordering::SeqCst);
        self.publish_request_state(generation, None);
        let manager = self.clone();
        self.message("Starting authorized Pinterest sign-in in your system browser…");
        self.runtime.spawn(async move{
            let result=async{
                let(transaction,url)=ConnectTransaction::start(&service,&cancel).await.map_err(|e|e.to_string())?;
                tokio::task::spawn_blocking(move||open::that(url)).await.map_err(|_|"Browser worker stopped")?.map_err(|_|"Could not open the system browser")?;
                for _ in 0..180{
                    if let Some(tokens)=transaction.poll(&cancel).await.map_err(|e|e.to_string())?{
                        let client=PinterestClient::new(tokens).map_err(|e|e.to_string())?;
                        let profile=client.profile(&cancel).await.map_err(|e|e.to_string())?;
                        let saved=profile.clone();let service=transaction.service().to_owned();let commit=manager.clone();
                        tokio::task::spawn_blocking(move||commit.commit_connection(generation,client,saved,&service)).await.map_err(|_|"Credential worker stopped")??;
                        manager.show_profile(generation,profile.clone());
                        manager.refresh_names();
                        return Ok::<_,String>(format!("Connected {}. Tokens are held by the operating-system credential vault.",profile.username));
                    }
                    tokio::select!{_=cancel.cancelled()=>return Err("Connection cancelled".into()),_=tokio::time::sleep(std::time::Duration::from_secs(2))=>{}}
                }
                Err("Sign-in expired. Start a new connection.".into())
            }.await;
            if manager.current(generation){manager.message_for(generation,result.unwrap_or_else(|e|format!("Pinterest connection unavailable: {e}")));manager.finish_activity(generation);}
        });
    }
    fn commit_connection(
        &self,
        generation: u64,
        client: PinterestClient,
        profile: AccountProfile,
        service: &str,
    ) -> Result<(), String> {
        // Only credential workers take this gate; UI cancellation remains immediate.
        let _gate = self.persistence.lock().unwrap();
        if !self.current(generation) {
            return Err("Connection superseded".into());
        }
        let previous_profiles = self.profiles.lock().unwrap().clone();
        let previous = yasomi_engine::auth::CredentialVault::get("pinterest", &profile.id);
        if previous_profiles.iter().any(|p| p.id == profile.id) && previous.is_err() {
            return Err(
                "Existing credentials are unavailable; reconnect did not replace them".into(),
            );
        }
        let previous = previous.ok();
        client.save(&profile, service).map_err(|e| e.to_string())?;
        let mut profiles = previous_profiles.clone();
        profiles.retain(|p| p.id != profile.id);
        profiles.push(profile.clone());
        let result = (|| {
            if !self.current(generation) {
                return Err("Connection superseded".into());
            }
            storage::save_account_profiles(&profiles)?;
            let _guard = self.cancel.lock().unwrap();
            if !self.current(generation) {
                return Err("Connection superseded".into());
            }
            *self.profiles.lock().unwrap() = profiles;
            *self.active.lock().unwrap() = profile.id.clone();
            self.saved_generations
                .lock()
                .unwrap()
                .insert(profile.id.clone(), generation);
            Ok(())
        })();
        if result.is_err() {
            let restored = if let Some(previous) = previous {
                yasomi_engine::auth::CredentialVault::set("pinterest", &profile.id, &previous)
            } else {
                yasomi_engine::auth::CredentialVault::remove("pinterest", &profile.id)
            };
            if restored.is_err() || storage::save_account_profiles(&previous_profiles).is_err() {
                self.message(
                    "Connection rollback failed. Review stored accounts before reconnecting.",
                );
                return Err("Could not restore the previous account state".into());
            }
        }
        result
    }
    fn switch(self: &Arc<Self>, index: usize) {
        if !self.startup.is_ready() {
            return;
        }
        let Some(profile) = self.profiles.lock().unwrap().get(index).cloned() else {
            self.message("Connect a Pinterest account first.");
            return;
        };
        let (generation, cancel) = self.begin();
        self.busy.store(true, Ordering::SeqCst);
        self.publish_request_state(generation, None);
        *self.active.lock().unwrap() = profile.id.clone();
        let manager = self.clone();
        self.runtime.spawn(async move {
            let result = async {
                let client = PinterestClient::load(&profile.id, &cancel)
                    .await
                    .map_err(|e| e.to_string())?;
                let profile = client.profile(&cancel).await.map_err(|e| e.to_string())?;
                manager.show_profile(generation, profile.clone());
                Ok::<_, String>(format!(
                    "Selected {}. Request accessible boards or saved Pins below.",
                    profile.username
                ))
            }
            .await;
            if manager.current(generation) {
                manager.message_for(
                    generation,
                    result.unwrap_or_else(|e| format!("Account needs reconnection: {e}")),
                );
                manager.finish_activity(generation);
            }
        });
    }
    fn disconnect(self: &Arc<Self>, index: usize) {
        if !self.startup.is_ready() {
            return;
        }
        let Some(profile) = self.profiles.lock().unwrap().get(index).cloned() else {
            return;
        };
        self.clear();
        let generation = self.generation.load(Ordering::SeqCst);
        self.active.lock().unwrap().clear();
        let manager = self.clone();
        self.runtime.spawn_blocking(move||{
            let _gate=manager.persistence.lock().unwrap();
            if manager.saved_generations.lock().unwrap().get(&profile.id).is_some_and(|&saved|saved>generation){return;}
            if let Err(error)=yasomi_engine::auth::CredentialVault::remove("pinterest",&profile.id){manager.message_for(generation,error.to_string());return;}
            let mut profiles=manager.profiles.lock().unwrap().clone();profiles.retain(|p|p.id!=profile.id);
            if let Err(error)=storage::save_account_profiles(&profiles){manager.message_for(generation,error);return;}
            *manager.profiles.lock().unwrap()=profiles;manager.refresh_names();manager.message_for(generation,"Account disconnected from this device. Review authorization on Pinterest to revoke provider access.");
        });
    }
    fn render(self: &Arc<Self>, filter: &str) {
        self.render_for(self.generation.load(Ordering::SeqCst), filter);
    }
    fn render_for(self: &Arc<Self>, generation: u64, filter: &str) {
        let query = filter.to_lowercase();
        let all = self
            .content
            .lock()
            .unwrap()
            .iter()
            .filter_map(|v| {
                crate::account_view::item(v, self.operation.lock().unwrap().as_str() == "boards")
            })
            .filter(|item| {
                format!("{} {}", item.title, item.detail)
                    .to_lowercase()
                    .contains(&query)
            })
            .take(100)
            .collect::<Vec<_>>();
        let mut section = self.local_page.lock().unwrap();
        *section = (*section).min(all.len().saturating_sub(1) / 4);
        let page = *section;
        drop(section);
        let more = all.len() > (page + 1) * 4;
        let shown = all.into_iter().skip(page * 4).take(4).collect::<Vec<_>>();
        self.view_cancel.lock().unwrap().cancel();
        let cancel = self.cancel.lock().unwrap().child_token();
        *self.view_cancel.lock().unwrap() = cancel.clone();
        let cards = shown.clone();
        let current = self.generation.clone();
        let view_cancel = cancel.clone();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if current.load(Ordering::SeqCst) == generation && !view_cancel.is_cancelled() {
                let cards = cards
                    .into_iter()
                    .map(|item| crate::AccountCard {
                        id: item.id.into(),
                        title: item.title.into(),
                        detail: item.detail.into(),
                        board: item.board,
                        preview: slint::Image::default(),
                    })
                    .collect::<Vec<_>>();
                ui.set_account_cards(ModelRc::new(VecModel::from(cards)));
                ui.set_account_local_page(page as i32);
                ui.set_account_local_more(more);
            }
        });
        self.message_for(
            generation,
            if shown.is_empty() {
                "No matching account content on this page."
            } else {
                "Private account content · four items per section; previews are neither cached nor exported."
            },
        );
        for item in shown {
            let Some(url) = item.preview else {
                continue;
            };
            let manager = self.clone();
            let cancel = cancel.clone();
            self.runtime.spawn(async move {
                let permit=tokio::select! {biased;_=cancel.cancelled()=>return,p=manager.image_slots.clone().acquire_owned()=>p};let Ok(_permit)=permit else{return;};
                let Ok((width,height,pixels))=crate::account_view::image(&url,&cancel).await else{return;};
                let current=manager.generation.clone();let _=manager.ui.upgrade_in_event_loop(move |ui| {
                    if cancel.is_cancelled() || current.load(Ordering::SeqCst)!=generation {return;}
                    let mut cards=ui.get_account_cards().iter().collect::<Vec<_>>();
                    if let Some(card)=cards.iter_mut().find(|c|c.id.as_str()==item.id){card.preview=slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&pixels,width,height));ui.set_account_cards(ModelRc::new(VecModel::from(cards)));}
                });
            });
        }
    }
    fn request(self: &Arc<Self>, operation: String, board: String) {
        if !self.startup.is_ready() || self.busy.load(Ordering::SeqCst) {
            return;
        }
        let account = self.active.lock().unwrap().clone();
        if account.is_empty() {
            self.message("Select a connected account first.");
            return;
        }
        let now = std::time::Instant::now();
        if self.retry.lock().unwrap().remaining(now) > 0 {
            self.tick();
            return;
        }
        let (request, preserve) = match operation.as_str() {
            "retry" => {
                let retry = self.retry.lock().unwrap().ready(&account, now);
                let Some(request) = retry else {
                    self.tick();
                    return;
                };
                (request, true)
            }
            "next" => {
                let bookmark = self.bookmark.lock().unwrap().clone();
                if bookmark.is_none() {
                    self.message("This account response did not supply another page.");
                    return;
                }
                let operation = if self.operation.lock().unwrap().as_str() == "boards" {
                    Operation::Boards
                } else {
                    Operation::Pins
                };
                (
                    Request {
                        account,
                        operation,
                        board: self.board.lock().unwrap().clone(),
                        bookmark,
                    },
                    true,
                )
            }
            "boards" => (
                Request {
                    account,
                    operation: Operation::Boards,
                    board: String::new(),
                    bookmark: None,
                },
                false,
            ),
            "pins" => {
                let board = board.trim().to_owned();
                if !board.is_empty() && crate::account_view::id(&board).is_none() {
                    self.publish_request_state(
                        self.generation.load(Ordering::SeqCst),
                        Some(
                            "Use a numeric Pinterest board ID, or leave it blank for saved Pins."
                                .into(),
                        ),
                    );
                    return;
                }
                (
                    Request {
                        account,
                        operation: Operation::Pins,
                        board,
                        bookmark: None,
                    },
                    false,
                )
            }
            _ => return,
        };
        self.dispatch_request(request, preserve);
    }
    fn dispatch_request(self: &Arc<Self>, request: Request, preserve: bool) {
        let (generation, cancel) = self.begin_request(&request, preserve);
        let manager = self.clone();
        if std::env::args().any(|a| a == "--account-error-smoke") {
            assert!(storage::isolated_run() && request.account.starts_with("fixture-"));
            self.fixture_calls.lock().unwrap().push(request.clone());
            assert!(self.fixture_calls.lock().unwrap().len() <= 32);
            let (reply, delay) = self
                .fixture_replies
                .lock()
                .unwrap()
                .pop_front()
                .expect("Unscripted synthetic account request");
            self.runtime.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                let authorizing = matches!(&reply, FixtureReply::MissingAuthorization);
                let result = match reply {
                    FixtureReply::Page(page) => Ok(page),
                    FixtureReply::Http(status) => Err(EngineError::Http(status)),
                    FixtureReply::Wait(retry_after_secs) => Err(EngineError::RetryAfter {
                        status: 429,
                        retry_after_secs,
                    }),
                    FixtureReply::MissingAuthorization => Err(EngineError::Invalid(
                        "synthetic secret must never be shown".into(),
                    )),
                    FixtureReply::Invalid => Err(EngineError::Parse(
                        serde_json::from_str::<serde_json::Value>("[").unwrap_err(),
                    )),
                };
                manager.finish_request(generation, request, result, authorizing);
            });
            return;
        }
        self.runtime.spawn(async move {
            let client = match PinterestClient::load(&request.account, &cancel).await {
                Ok(client) => client,
                Err(error) => {
                    manager.finish_request(generation, request, Err(error), true);
                    return;
                }
            };
            let result = match request.operation {
                Operation::Boards => client.boards(request.bookmark.as_deref(), &cancel).await,
                Operation::Pins => {
                    client
                        .pins(
                            if request.board.is_empty() {
                                None
                            } else {
                                Some(request.board.as_str())
                            },
                            request.bookmark.as_deref(),
                            &cancel,
                        )
                        .await
                }
            };
            manager.finish_request(generation, request, result, false);
        });
    }
    pub fn queue_fixture(&self, reply: FixtureReply, delay_ms: u64) {
        assert!(std::env::args().any(|a| a == "--account-error-smoke") && storage::isolated_run());
        self.fixture_replies
            .lock()
            .unwrap()
            .push_back((reply, delay_ms));
    }
    pub fn fixture_calls(&self) -> Vec<Request> {
        assert!(std::env::args().any(|a| a == "--account-error-smoke"));
        self.fixture_calls.lock().unwrap().clone()
    }
}

#[cfg(test)]
fn format_item(item: &serde_json::Value) -> String {
    let title = item["name"]
        .as_str()
        .or_else(|| item["title"].as_str())
        .unwrap_or("Untitled");
    let id = item["id"].as_str().unwrap_or("Not supplied");
    let description = item["description"].as_str().unwrap_or("");
    let count = item["pin_count"]
        .as_u64()
        .map(|n| format!(" · {n} Pins"))
        .unwrap_or_default();
    format!("{title}{count}\nID: {id}\n{description}")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_queued_connection_cannot_persist_after_cancellation() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let manager = Manager {
            ui: slint::Weak::default(),
            runtime: runtime.handle().clone(),
            profiles: Mutex::default(),
            active: Mutex::default(),
            generation: Arc::new(AtomicU64::new(1)),
            cancel: Mutex::new(CancellationToken::new()),
            content: Mutex::default(),
            bookmark: Mutex::default(),
            operation: Mutex::default(),
            board: Mutex::default(),
            persistence: Mutex::default(),
            saved_generations: Mutex::default(),
            startup: Arc::default(),
            local_page: Mutex::default(),
            view_cancel: Mutex::new(CancellationToken::new()),
            image_slots: Arc::new(tokio::sync::Semaphore::new(2)),
            labels_loaded: AtomicBool::new(true),
            busy: AtomicBool::new(false),
            retry: Mutex::default(),
            fixture_replies: Mutex::default(),
            fixture_calls: Mutex::default(),
            profile_epoch: Arc::default(),
            profile_cancel: Mutex::new(CancellationToken::new()),
        };
        let client = PinterestClient::new(yasomi_engine::accounts::TokenSet {
            access_token: "synthetic-test-token".into(),
            refresh_token: None,
            token_type: "bearer".into(),
            expires_in: 60,
            scope: String::new(),
            refresh_token_expires_in: None,
        })
        .unwrap();
        let profile = AccountProfile {
            id: "test-stale".into(),
            username: "fixture".into(),
            avatar_url: None,
        };
        let gate = manager.persistence.lock().unwrap();
        let (ready, waiting) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                ready.send(()).unwrap();
                manager.commit_connection(1, client, profile, "invalid-test-service")
            });
            waiting.recv().unwrap();
            manager.generation.store(2, Ordering::SeqCst);
            drop(gate);
            assert_eq!(worker.join().unwrap().unwrap_err(), "Connection superseded");
        });
        assert!(manager.profiles.lock().unwrap().is_empty());
    }
    #[test]
    fn account_content_is_human_readable_and_unknowns_stay_unknown() {
        assert_eq!(
            format_item(
                &serde_json::json!({"id":"123","name":"Space","pin_count":2,"description":"My inspiration"})
            ),
            "Space · 2 Pins\nID: 123\nMy inspiration"
        );
        assert!(format_item(&serde_json::json!({})).contains("Not supplied"));
    }
}
