//! Account data stays in memory; only profile labels and OS-vault session IDs persist.
use crate::{AppWindow, storage};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use yasomi_engine::{
    CancellationToken,
    accounts::{AccountProfile, ConnectTransaction, PinterestClient},
};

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
}
impl Manager {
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
        manager.runtime.spawn_blocking(move || {
            let _gate = m.persistence.lock().unwrap();
            match storage::account_profiles() {
                Ok(profiles) => {
                    *m.profiles.lock().unwrap() = profiles;
                    m.refresh_names();
                }
                _ => m.message("Could not load local account labels. Credentials were preserved."),
            }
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
        let names = self
            .profiles
            .lock()
            .unwrap()
            .iter()
            .map(|p| p.username.clone().into())
            .collect::<Vec<_>>();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            if generation.load(Ordering::SeqCst) == expected {
                ui.set_account_names(ModelRc::new(VecModel::from(names)));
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
    fn current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }
    fn connect(self: &Arc<Self>, service: String) {
        if !self.startup.is_ready() {
            self.message("Saved preferences are not ready; account operations remain locked.");
            return;
        }
        let (generation, cancel) = self.begin();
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
                        manager.refresh_names();
                        return Ok::<_,String>(format!("Connected {}. Tokens are held by the operating-system credential vault.",profile.username));
                    }
                    tokio::select!{_=cancel.cancelled()=>return Err("Connection cancelled".into()),_=tokio::time::sleep(std::time::Duration::from_secs(2))=>{}}
                }
                Err("Sign-in expired. Start a new connection.".into())
            }.await;
            if manager.current(generation){manager.message_for(generation,result.unwrap_or_else(|e|format!("Pinterest connection unavailable: {e}")));}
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
        *self.active.lock().unwrap() = profile.id.clone();
        let manager = self.clone();
        self.runtime.spawn(async move {
            let result = async {
                let client = PinterestClient::load(&profile.id, &cancel)
                    .await
                    .map_err(|e| e.to_string())?;
                let profile = client.profile(&cancel).await.map_err(|e| e.to_string())?;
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
    fn render(&self, filter: &str) {
        self.render_for(self.generation.load(Ordering::SeqCst), filter);
    }
    fn render_for(&self, generation: u64, filter: &str) {
        let query = filter.to_lowercase();
        let text = self
            .content
            .lock()
            .unwrap()
            .iter()
            .map(format_item)
            .filter(|s| s.to_lowercase().contains(&query))
            .collect::<Vec<_>>()
            .join("\n\n");
        self.message_for(
            generation,
            if text.is_empty() {
                "No matching account content on this page.".into()
            } else {
                text
            },
        );
    }
    fn request(self: &Arc<Self>, mut operation: String, mut board: String) {
        if !self.startup.is_ready() {
            return;
        }
        let account = self.active.lock().unwrap().clone();
        if account.is_empty() {
            self.message("Select a connected account first.");
            return;
        }
        let next = operation == "next";
        let bookmark = if next {
            self.bookmark.lock().unwrap().clone()
        } else {
            None
        };
        if next {
            board = self.board.lock().unwrap().clone();
            operation = self.operation.lock().unwrap().clone();
            if bookmark.is_none() {
                self.message("This account response did not supply another page.");
                return;
            }
        }
        let (generation, cancel) = self.begin();
        *self.operation.lock().unwrap() = operation.clone();
        *self.board.lock().unwrap() = board.clone();
        let manager = self.clone();
        self.runtime.spawn(async move {
            let result = async {
                let client = PinterestClient::load(&account, &cancel)
                    .await
                    .map_err(|e| e.to_string())?;
                let page = if operation == "boards" {
                    client.boards(bookmark.as_deref(), &cancel).await
                } else {
                    client
                        .pins(
                            if board.trim().is_empty() {
                                None
                            } else {
                                Some(board.trim())
                            },
                            bookmark.as_deref(),
                            &cancel,
                        )
                        .await
                }
                .map_err(|e| e.to_string())?;
                let _guard = manager.cancel.lock().unwrap();
                if manager.current(generation) {
                    *manager.bookmark.lock().unwrap() = page.bookmark;
                    *manager.content.lock().unwrap() = page.items;
                    manager.render_for(generation, "");
                }
                Ok::<_, String>(())
            }
            .await;
            if manager.current(generation)
                && let Err(error) = result
            {
                manager.message_for(generation, format!("Pinterest request failed: {error}"));
            }
        });
    }
}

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
