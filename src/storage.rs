use crate::models::Media;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub auth_service: String,
    pub download_directory: String,
    pub filename_template: String,
    pub download_concurrency: usize,
    pub private: bool,
    pub remember_provider: bool,
    pub last_provider: String,
    pub performance: bool,
    pub reduced_motion: bool,
    pub light: bool,
    pub safe_only: bool,
    pub columns: i32,
    pub accent: String,
    pub blocklist: String,
    pub pinned: Vec<String>,
    pub hidden: Vec<String>,
    pub disabled: Vec<String>,
    pub order: Vec<String>,
    pub favorite_providers: Vec<String>,
    pub result_ordering: String,
    pub presentation: i32,
    pub visual_matching: bool,
    pub media_cache_mb: i32,
    pub media_cache_ttl: i32,
    pub update_channel: String,
    pub filters: yasomi_engine::filters::MetadataFilters,
    pub provider_combinations: std::collections::BTreeMap<String, Vec<String>>,
    pub network_concurrency: usize,
    pub glass_intensity: i32,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            auth_service: String::new(),
            download_directory: String::new(),
            filename_template: "{provider}-{id}".into(),
            download_concurrency: 2,
            private: true,
            remember_provider: false,
            last_provider: String::new(),
            performance: false,
            reduced_motion: false,
            light: false,
            safe_only: true,
            columns: 0,
            accent: "#8B5CF6".into(),
            blocklist: String::new(),
            pinned: vec![],
            hidden: vec![],
            disabled: vec![],
            order: vec![],
            favorite_providers: vec![],
            result_ordering: "Balanced".into(),
            presentation: 0,
            visual_matching: false,
            media_cache_mb: 32,
            media_cache_ttl: 300,
            update_channel: "Stable".into(),
            filters: Default::default(),
            provider_combinations: Default::default(),
            network_concurrency: 4,
            glass_intensity: 55,
        }
    }
}
impl Preferences {
    pub fn validate(&self) -> Result<(), String> {
        let registered = yasomi_engine::providers::registry();
        if !self.last_provider.is_empty()
            && (!self.remember_provider || !registered.iter().any(|p| p.id == self.last_provider))
        {
            return Err(
                "The recent source must be a registered provider with remembrance enabled".into(),
            );
        }
        for ids in [
            &self.pinned,
            &self.hidden,
            &self.disabled,
            &self.order,
            &self.favorite_providers,
        ] {
            let mut seen = std::collections::HashSet::new();
            if ids.len() > registered.len()
                || ids
                    .iter()
                    .any(|id| !seen.insert(id) || !registered.iter().any(|p| p.id == id.as_str()))
            {
                return Err(
                    "Provider preferences must contain unique registered provider IDs".into(),
                );
            }
        }
        if !(1..=4).contains(&self.network_concurrency)
            || !(0..=100).contains(&self.glass_intensity)
        {
            return Err("Choose 1–4 provider requests and 0–100 percent glass intensity".into());
        }
        if self.provider_combinations.len() > 32 {
            return Err("Save at most 32 provider combinations".into());
        }
        for (name, ids) in &self.provider_combinations {
            validate_combination(name, ids)?;
        }
        self.filters.validate().map_err(|e| e.to_string())?;
        if !matches!(self.update_channel.as_str(), "Stable" | "Prerelease") {
            return Err("Choose the stable or prerelease update channel".into());
        }
        if !matches!(
            self.result_ordering.as_str(),
            "Balanced" | "Local relevance" | "Provider order" | "Newest reported day"
        ) || !(0..=2).contains(&self.presentation)
            || !(0..=512).contains(&self.media_cache_mb)
            || !(0..=86400).contains(&self.media_cache_ttl)
        {
            return Err("Invalid result-presentation or cache preferences".into());
        }
        if !self.auth_service.is_empty() {
            let origin = crate::models::public_https(&self.auth_service)?;
            if origin.path() != "/" || origin.query().is_some() || origin.fragment().is_some() {
                return Err("The trusted authentication service must be an HTTPS origin".into());
            }
        }
        if !(1..=4).contains(&self.download_concurrency)
            || self.download_directory.len() > 1024
            || self.filename_template.len() > 120
            || self.filename_template.trim().is_empty()
        {
            return Err("Invalid download preferences".into());
        }
        if !(0..=6).contains(&self.columns)
            || self.accent.len() != 7
            || !self.accent.starts_with('#')
            || !self.accent[1..].chars().all(|c| c.is_ascii_hexdigit())
            || self.blocklist.len() > 12000
        {
            return Err("Use a #RRGGBB accent, 0–6 columns and a bounded blocklist".into());
        }
        let blocked = self
            .blocklist
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        if blocked.len() > 100 || blocked.iter().any(|t| t.len() > 128) {
            return Err("Use at most 100 blocked tags, each at most 128 bytes".into());
        }
        Ok(())
    }
}

pub fn validate_combination(name: &str, ids: &[String]) -> Result<(), String> {
    let registry = yasomi_engine::providers::registry();
    if name.trim() != name
        || name.is_empty()
        || name.len() > 64
        || name.chars().any(char::is_control)
        || ids.is_empty()
        || ids.len() > registry.len()
    {
        return Err("Use a name of 1–64 bytes and at least one usable native provider".into());
    }
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        if !seen.insert(id) || !registry.iter().any(|p| p.id == id && p.capabilities.search) {
            return Err(
                "Provider combinations may contain only unique usable native providers".into(),
            );
        }
    }
    Ok(())
}

pub fn isolated_run() -> bool {
    std::env::args().any(|arg| {
        matches!(
            arg.as_str(),
            "--smoke-test"
                | "--ux-smoke"
                | "--account-error-smoke"
                | "--resume-provider-smoke"
                | "--live-smoke"
                | "--presentation-smoke"
                | "--ui-automation-smoke"
                | "--startup-smoke"
                | "--browsing-smoke"
                | "--library-smoke"
                | "--settings-smoke"
                | "--keyboard-smoke"
                | "--shutdown-smoke"
                | "--offline-smoke"
                | "--corrupt-store-smoke"
                | "--future-store-smoke"
        )
    })
}
pub fn data_dir() -> Result<PathBuf, String> {
    if isolated_run() {
        static FIXTURE_DIRECTORY: std::sync::OnceLock<Result<PathBuf, String>> =
            std::sync::OnceLock::new();
        return FIXTURE_DIRECTORY
            .get_or_init(|| create_fixture_directory(&std::env::temp_dir()))
            .clone();
    }
    directories::ProjectDirs::from("org", "Yasomi", "Yasomi")
        .map(|p| p.data_local_dir().to_owned())
        .ok_or_else(|| "No local application data directory is available".into())
}
fn fixture_marker() -> String {
    format!(
        "Yasomi isolated native fixture v1\nowner_pid={}\n",
        std::process::id()
    )
}
fn create_fixture_directory(parent: &Path) -> Result<PathBuf, String> {
    use std::io::Write;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    for attempt in 0..32 {
        let directory = parent.join(format!(
            "yasomi-native-fixture-{}-{stamp}-{attempt}",
            std::process::id()
        ));
        match std::fs::create_dir(&directory) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))
                        .map_err(|e| e.to_string())?;
                }
                let mut marker = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(directory.join(".yasomi-fixture-owner"))
                    .map_err(|e| e.to_string())?;
                marker
                    .write_all(fixture_marker().as_bytes())
                    .map_err(|e| e.to_string())?;
                marker.sync_all().map_err(|e| e.to_string())?;
                return Ok(directory);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create fresh owned fixture directory: {error}"
                ));
            }
        }
    }
    Err("Could not allocate a fresh owned fixture directory".into())
}
pub fn owned_fixture_directory() -> Result<PathBuf, String> {
    if !isolated_run() {
        return Err("Fixture mutation is unavailable in normal application mode".into());
    }
    let directory = data_dir()?;
    if std::fs::read_to_string(directory.join(".yasomi-fixture-owner"))
        .map_err(|e| e.to_string())?
        != fixture_marker()
    {
        return Err("Fixture directory ownership marker does not match this process".into());
    }
    Ok(directory)
}

fn connection() -> Result<Connection, String> {
    let dir = data_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    open_database(&dir.join("desktop.db"))
}
fn open_database(path: &Path) -> Result<Connection, String> {
    static DATABASE_INITIALIZATION: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _initialization = DATABASE_INITIALIZATION
        .lock()
        .map_err(|_| "Database initialization worker stopped".to_owned())?;
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    db.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    migrate(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

fn migrate(db: &Connection) -> rusqlite::Result<()> {
    let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version > 2 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if version == 2 {
        return db.execute_batch("PRAGMA foreign_keys=ON;");
    }
    if version == 0 {
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS favorites(key TEXT PRIMARY KEY,media TEXT NOT NULL); CREATE TABLE IF NOT EXISTS preferences(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE IF NOT EXISTS history(query TEXT PRIMARY KEY,used_at TEXT DEFAULT CURRENT_TIMESTAMP); CREATE TABLE IF NOT EXISTS collections(name TEXT PRIMARY KEY); CREATE TABLE IF NOT EXISTS collection_items(collection TEXT NOT NULL REFERENCES collections(name) ON UPDATE CASCADE, key TEXT NOT NULL, media TEXT NOT NULL,PRIMARY KEY(collection,key)); CREATE TABLE IF NOT EXISTS downloads(path TEXT PRIMARY KEY,source TEXT NOT NULL,created_at TEXT DEFAULT CURRENT_TIMESTAMP); PRAGMA user_version=1;")?;
    }
    db.execute_batch("PRAGMA foreign_keys=ON; BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS collection_covers(collection TEXT PRIMARY KEY, key TEXT NOT NULL, FOREIGN KEY(collection,key) REFERENCES collection_items(collection,key) ON UPDATE CASCADE ON DELETE CASCADE); PRAGMA user_version=2; COMMIT;")
}

pub struct CollectionCardData {
    pub name: String,
    pub count: i64,
    pub cover: Option<Media>,
}
pub fn collection_page(
    page: usize,
    filter: &str,
) -> Result<(Vec<CollectionCardData>, bool), String> {
    collection_page_from(&connection()?, page, filter)
}
fn collection_page_from(
    db: &Connection,
    page: usize,
    filter: &str,
) -> Result<(Vec<CollectionCardData>, bool), String> {
    if filter.len() > 512 {
        return Err("Collection name filter exceeds 512 bytes".into());
    }
    let offset = page
        .checked_mul(12)
        .and_then(|n| i64::try_from(n).ok())
        .ok_or("Collection page is too large")?;
    let mut statement = db
        .prepare("SELECT name FROM collections ORDER BY name")
        .map_err(|e| e.to_string())?;
    let mut names = statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|name| name.to_lowercase().contains(&filter.to_lowercase()))
        .skip(offset as usize)
        .take(13)
        .collect::<Vec<_>>();
    let more = names.len() > 12;
    names.truncate(12);
    use rusqlite::OptionalExtension;
    let mut cards = Vec::new();
    for name in names {
        let count = db
            .query_row(
                "SELECT count(*) FROM collection_items WHERE collection=?1",
                [&name],
                |r| r.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())?;
        let cover=db.query_row("SELECT i.media FROM collection_items i LEFT JOIN collection_covers c ON c.collection=i.collection AND c.key=i.key WHERE i.collection=?1 ORDER BY c.key IS NULL,i.key LIMIT 1",[&name],|r|r.get::<_,String>(0)).optional().map_err(|e|e.to_string())?.map(|raw|serde_json::from_str::<Media>(&raw).map(crate::public_media::for_display).map_err(|e|e.to_string())).transpose()?;
        cards.push(CollectionCardData { name, count, cover });
    }
    Ok((cards, more))
}
pub fn set_collection_cover(name: &str, key: &str) -> Result<(), String> {
    let mut db = connection()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    set_cover_in(&tx, name, key)?;
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())
}
fn set_cover_in(db: &Connection, name: &str, key: &str) -> Result<(), String> {
    let changed=db.execute("INSERT INTO collection_covers(collection,key) SELECT collection,key FROM collection_items WHERE collection=?1 AND key=?2 ON CONFLICT(collection) DO UPDATE SET key=excluded.key",params![name,key]).map_err(|e|e.to_string())?;
    if changed == 0 {
        return Err("Add this image to the collection before selecting it as its cover".into());
    }
    Ok(())
}

fn constraint_error(error: rusqlite::Error, message: &str) -> String {
    if error.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
        message.into()
    } else {
        error.to_string()
    }
}
fn duplicate_collection(error: rusqlite::Error) -> String {
    constraint_error(error, "A collection with this name already exists")
}

pub fn add_to_collection(name: &str, media: &Media) -> Result<(), String> {
    if !metadata_permitted(&media.provider) {
        return Err("This provider prohibits local media persistence".into());
    }
    let mut db = connection()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    insert_media(&tx, Some(name), media)?;
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn collection_media(name: &str, filter: &str) -> Result<Vec<Media>, String> {
    let db = connection()?;
    let mut stmt = db
        .prepare("SELECT media FROM collection_items WHERE collection=?1 ORDER BY key")
        .map_err(|e| e.to_string())?;
    stmt.query_map([name], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|row| {
            serde_json::from_str::<Media>(&row.map_err(|e| e.to_string())?)
                .map(crate::public_media::for_display)
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|items| {
            items
                .into_iter()
                .filter(|m| crate::public_media::matches(m, filter))
                .collect()
        })
}
pub fn remove_from_collection(name: &str, key: &str) -> Result<(), String> {
    remove_from_collection_in(&connection()?, name, key)
}
fn remove_from_collection_in(db: &Connection, name: &str, key: &str) -> Result<(), String> {
    let changed = db
        .execute(
            "DELETE FROM collection_items WHERE collection=?1 AND key=?2",
            params![name, key],
        )
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("This item is no longer in the selected collection".into());
    }
    Ok(())
}

pub fn rename_collection(old: &str, new: &str) -> Result<(), String> {
    if new.trim().is_empty() || new.len() > 120 {
        return Err("Use a collection name between 1 and 120 bytes".into());
    }
    let mut db = connection()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let count = tx
        .execute(
            "UPDATE collections SET name=?2 WHERE name=?1",
            params![old, new.trim()],
        )
        .map_err(duplicate_collection)?;
    if count == 0 {
        return Err("Collection not found".into());
    }
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn local_summary(downloads: bool) -> Result<String, String> {
    let db = connection()?;
    let mut statement = db
        .prepare(if downloads {
            "SELECT path || char(10) || source FROM downloads ORDER BY created_at DESC LIMIT 500"
        } else {
            "SELECT name FROM collections ORDER BY name"
        })
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(if rows.is_empty() {
        if downloads {
            "No downloads yet.".into()
        } else {
            "No collections yet.".into()
        }
    } else {
        rows.join("\n\n")
    })
}

pub fn favorites(filter: &str) -> Result<Vec<Media>, String> {
    let db = connection()?;
    let mut statement = db
        .prepare("SELECT media FROM favorites ORDER BY key")
        .map_err(|e| e.to_string())?;
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|value| {
            serde_json::from_str::<Media>(&value.map_err(|e| e.to_string())?)
                .map(crate::public_media::for_display)
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|items| {
            items
                .into_iter()
                .filter(|m| crate::public_media::matches(m, filter))
                .collect()
        })
}

pub fn toggle_favorite(media: &Media) -> Result<bool, String> {
    let mut db = connection()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    if tx
        .execute("DELETE FROM favorites WHERE key=?1", [media.key()])
        .map_err(|e| e.to_string())?
        > 0
    {
        tx.commit().map_err(|e| e.to_string())?;
        return Ok(false);
    }
    insert_media(&tx, None, media)?;
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn preferences() -> Result<Preferences, String> {
    let db = connection()?;
    use rusqlite::OptionalExtension;
    let json: Option<String> = db
        .query_row(
            "SELECT value FROM preferences WHERE key='client'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match json {
        Some(json) => {
            let p: Preferences = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            p.validate()?;
            Ok(p)
        }
        None => Ok(Preferences::default()),
    }
}

pub fn save_preferences(preferences: &Preferences) -> Result<(), String> {
    preferences.validate()?;
    let mut db = connection()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO preferences(key,value) VALUES('client',?1)",
        [serde_json::to_string(preferences).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn history(query: Option<&str>) -> Result<(), String> {
    let db = connection()?;
    match query {
        Some(query) => {
            if query.len() > 512 {
                return Err("History query exceeds limit".into());
            }
            db.execute("INSERT OR REPLACE INTO history(query) VALUES(?1)", [query])
                .map_err(|e| e.to_string())?;
            db.execute("DELETE FROM history WHERE query NOT IN (SELECT query FROM history ORDER BY used_at DESC LIMIT 1000)",[]).map_err(|e|e.to_string())?;
        }
        None => {
            db.execute("DELETE FROM history", [])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn create_collection(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err("Use a collection name between 1 and 120 bytes".into());
    }
    let mut db = connection()?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute("INSERT INTO collections(name) VALUES(?1)", [name])
        .map_err(duplicate_collection)?;
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn record_download(path: &str, source: &str) -> Result<(), String> {
    connection()?
        .execute(
            "INSERT INTO downloads(path,source) VALUES(?1,?2)",
            params![path, source],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn account_profiles() -> Result<Vec<yasomi_engine::accounts::AccountProfile>, String> {
    use rusqlite::OptionalExtension;
    let json: Option<String> = connection()?
        .query_row(
            "SELECT value FROM preferences WHERE key='account-profiles'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match json {
        Some(json) => {
            let mut profiles: Vec<yasomi_engine::accounts::AccountProfile> =
                serde_json::from_str(&json).map_err(|e| e.to_string())?;
            if profiles.iter().any(|p| p.avatar_url.is_some()) {
                for profile in &mut profiles {
                    profile.avatar_url = None;
                }
                save_account_profiles(&profiles)?;
            }
            Ok(profiles)
        }
        None => Ok(vec![]),
    }
}
pub fn save_account_profiles(
    profiles: &[yasomi_engine::accounts::AccountProfile],
) -> Result<(), String> {
    let mut labels = profiles.to_vec();
    for profile in &mut labels {
        profile.avatar_url = None;
    }
    connection()?
        .execute(
            "INSERT OR REPLACE INTO preferences(key,value) VALUES('account-profiles',?1)",
            [serde_json::to_string(&labels).map_err(|e| e.to_string())?],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    format_version: u32,
    preferences: Preferences,
    favorites: Vec<Media>,
    collections: Vec<CollectionBackup>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CollectionBackup {
    name: String,
    items: Vec<Media>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover_key: Option<String>,
}

pub fn export_backup() -> Result<String, String> {
    export_from(&connection()?)
}
fn export_from(db: &Connection) -> Result<String, String> {
    use rusqlite::OptionalExtension;
    let json: Option<String> = db
        .query_row(
            "SELECT value FROM preferences WHERE key='client'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let mut preferences: Preferences = json
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or_default();
    // Trust configuration is intentionally established per device, never imported from a backup.
    preferences.auth_service.clear();
    let mut favorites_statement = db
        .prepare("SELECT media FROM favorites ORDER BY key")
        .map_err(|e| e.to_string())?;
    let favorites = favorites_statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|s| serde_json::from_str(&s.map_err(|e| e.to_string())?).map_err(|e| e.to_string()))
        .collect::<Result<Vec<Media>, String>>()?;
    let mut names_statement = db
        .prepare("SELECT name FROM collections ORDER BY name")
        .map_err(|e| e.to_string())?;
    let names = names_statement
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| e.to_string())?;
    let mut collections = Vec::new();
    for name in names {
        let mut stmt = db
            .prepare("SELECT media FROM collection_items WHERE collection=?1 ORDER BY key")
            .map_err(|e| e.to_string())?;
        let items = stmt
            .query_map([&name], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .map(|s| {
                serde_json::from_str(&s.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<Media>, String>>()?;
        let cover_key = db
            .query_row(
                "SELECT key FROM collection_covers WHERE collection=?1",
                [&name],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        collections.push(CollectionBackup {
            name,
            items,
            cover_key,
        });
    }
    let raw = serde_json::to_string_pretty(&Backup {
        format_version: 2,
        preferences,
        favorites,
        collections,
    })
    .map_err(|e| e.to_string())?;
    validate_backup(&raw)?;
    Ok(raw)
}
fn validate_backup(raw: &str) -> Result<Backup, String> {
    if raw.len() > 5 * 1024 * 1024 {
        return Err("Backup exceeds the 5 MiB metadata limit".into());
    }
    let backup: Backup = serde_json::from_str(raw).map_err(|_| "Invalid Yasomi metadata backup")?;
    if !matches!(backup.format_version, 1 | 2)
        || backup.collections.len() > 500
        || backup.favorites.len()
            + backup
                .collections
                .iter()
                .map(|c| c.items.len())
                .sum::<usize>()
            > 5000
    {
        return Err("Unsupported or oversized metadata backup".into());
    }
    backup.preferences.validate()?;
    for collection in &backup.collections {
        if collection.name.trim().is_empty() || collection.name.len() > 120 {
            return Err("Invalid collection name in backup".into());
        }
        if collection
            .cover_key
            .as_ref()
            .is_some_and(|key| !collection.items.iter().any(|m| m.key() == *key))
        {
            return Err("Collection cover must reference an included public media record".into());
        }
    }
    for media in backup
        .favorites
        .iter()
        .chain(backup.collections.iter().flat_map(|c| c.items.iter()))
    {
        crate::public_media::validate(media)?;
    }
    Ok(backup)
}
pub fn restore_backup(raw: &str) -> Result<Preferences, String> {
    restore_into(&mut connection()?, raw)
}
fn restore_into(db: &mut Connection, raw: &str) -> Result<Preferences, String> {
    let backup = validate_backup(raw)?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    use rusqlite::OptionalExtension;
    let current: Option<String> = tx
        .query_row(
            "SELECT value FROM preferences WHERE key='client'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let current: Preferences = current
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or_default();
    let mut preferences = backup.preferences;
    preferences.auth_service = current.auth_service;
    for media in backup.favorites {
        insert_media(&tx, None, &media)?;
    }
    for collection in backup.collections {
        tx.execute(
            "INSERT OR IGNORE INTO collections(name) VALUES(?1)",
            [&collection.name],
        )
        .map_err(|e| e.to_string())?;
        for media in collection.items {
            insert_media(&tx, Some(&collection.name), &media)?;
        }
        if let Some(key) = collection.cover_key {
            tx.execute(
                "INSERT OR IGNORE INTO collection_covers(collection,key) VALUES(?1,?2)",
                params![collection.name, key],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.execute(
        "INSERT OR REPLACE INTO preferences(key,value) VALUES('client',?1)",
        [serde_json::to_string(&preferences).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    export_from(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(preferences)
}
fn insert_media(db: &Connection, collection: Option<&str>, media: &Media) -> Result<(), String> {
    crate::public_media::validate(media)?;
    if !metadata_permitted(&media.provider) {
        return Err("This provider prohibits local media persistence".into());
    }
    use rusqlite::OptionalExtension;
    let prior = if let Some(name) = collection {
        db.query_row(
            "SELECT media FROM collection_items WHERE collection=?1 AND key=?2",
            params![name, media.key()],
            |r| r.get::<_, String>(0),
        )
    } else {
        db.query_row(
            "SELECT media FROM favorites WHERE key=?1",
            [media.key()],
            |r| r.get::<_, String>(0),
        )
    }
    .optional()
    .map_err(|e| e.to_string())?;
    if let Some(prior) = prior {
        let prior: Media = serde_json::from_str(&prior).map_err(|e| e.to_string())?;
        if serde_json::to_value(prior).map_err(|e| e.to_string())?
            != serde_json::to_value(media).map_err(|e| e.to_string())?
        {
            return Err("Conflicting saved media metadata: existing and incoming source/attribution records differ. No library changes were committed.".into());
        }
        return Ok(());
    }
    let raw = serde_json::to_string(media).map_err(|e| e.to_string())?;
    if let Some(name) = collection {
        db.execute(
            "INSERT INTO collection_items(collection,key,media) VALUES(?1,?2,?3)",
            params![name, media.key(), raw],
        )
    } else {
        db.execute(
            "INSERT INTO favorites(key,media) VALUES(?1,?2)",
            params![media.key(), raw],
        )
    }
    .map_err(|e| constraint_error(e, "Create this collection before adding images to it"))?;
    Ok(())
}
pub fn search_history(query: &str) -> Result<Vec<String>, String> {
    let db = connection()?;
    let mut stmt=db.prepare("SELECT query FROM history WHERE instr(lower(query),lower(?1))>0 ORDER BY used_at DESC LIMIT 100").map_err(|e|e.to_string())?;
    stmt.query_map([query], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<String>, _>>()
        .map_err(|e| e.to_string())
}
fn metadata_permitted(provider: &str) -> bool {
    yasomi_engine::providers::registry()
        .iter()
        .any(|p| p.id == provider && p.policy.store_public_metadata)
}

#[cfg(test)]
mod tests {
    #[test]
    fn fixture_directories_are_fresh_owned_and_do_not_reuse_existing_data() {
        let parent = std::env::temp_dir();
        let first = super::create_fixture_directory(&parent).unwrap();
        let sentinel = first.join("existing-user-data");
        std::fs::write(&sentinel, b"preserve").unwrap();
        let second = super::create_fixture_directory(&parent).unwrap();
        assert_ne!(first, second);
        for directory in [&first, &second] {
            assert_eq!(
                std::fs::read_to_string(directory.join(".yasomi-fixture-owner")).unwrap(),
                super::fixture_marker()
            );
            assert!(directory.starts_with(&parent));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    std::fs::metadata(directory).unwrap().permissions().mode() & 0o777,
                    0o700
                );
            }
        }
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"preserve");
        std::fs::remove_file(sentinel).unwrap();
        for directory in [first, second] {
            std::fs::remove_file(directory.join(".yasomi-fixture-owner")).unwrap();
            std::fs::remove_dir(directory).unwrap();
        }
    }
    #[test]
    fn network_and_glass_preferences_roundtrip_and_reject_out_of_range_values() {
        let mut p = Preferences {
            network_concurrency: 2,
            glass_intensity: 0,
            ..Default::default()
        };
        p.validate().unwrap();
        let restored: Preferences =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(restored.network_concurrency, 2);
        assert_eq!(restored.glass_intensity, 0);
        p.glass_intensity = 101;
        assert!(p.validate().is_err());
        p.glass_intensity = 50;
        p.network_concurrency = 5;
        assert!(p.validate().is_err());
    }
    #[test]
    fn malicious_media_fields_never_reach_library_or_export_and_legacy_public_records_survive() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        let good = public_media("legacy-public");
        let mut legacy: serde_json::Value =
            serde_json::from_str(&backup_with(good.clone())).unwrap();
        legacy["format_version"] = 1.into();
        restore_into(&mut db, &legacy.to_string()).unwrap();
        let before = export_from(&db).unwrap();
        for extra in [
            serde_json::json!({"access_token":"PRIVATE_SECRET"}),
            serde_json::json!({"metadata":{"refresh_token":"PRIVATE_SECRET"}}),
            serde_json::json!({"metadata":{"artwork_date":{"password":"PRIVATE_SECRET"}}}),
            serde_json::json!({"metadata":{"additional_images":[{"access_token":"PRIVATE_SECRET"}]}}),
        ] {
            let mut bad = public_media("malicious");
            bad.extra = serde_json::from_value(extra).unwrap();
            assert!(insert_media(&db, None, &bad).is_err());
            let raw = backup_with(bad.clone());
            assert!(validate_backup(&raw).is_err());
            assert!(restore_into(&mut db, &raw).is_err());
            assert_eq!(export_from(&db).unwrap(), before);
            assert!(!export_from(&db).unwrap().contains("PRIVATE_SECRET"));
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM favorites WHERE key='met:malicious'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                0
            );
            // Older unsafe records are blocked from export rather than silently
            // stripped or copied into a new backup.
            db.execute(
                "INSERT INTO favorites(key,media) VALUES('met:old-unsafe',?1)",
                [serde_json::to_string(&bad).unwrap()],
            )
            .unwrap();
            assert!(export_from(&db).is_err());
            db.execute("DELETE FROM favorites WHERE key='met:old-unsafe'", [])
                .unwrap();
        }
        let mut gallery = public_media("gallery");
        gallery.extra.insert("metadata".into(),serde_json::json!({"artwork_date":"c. 1900","additional_images":["https://images.metmuseum.org/public-a.jpg","https://images.metmuseum.org/public-b.jpg"]}));
        restore_into(&mut db, &backup_with(gallery)).unwrap();
        let exported = validate_backup(&export_from(&db).unwrap()).unwrap();
        let restored = exported
            .favorites
            .iter()
            .find(|m| m.id == "gallery")
            .unwrap();
        assert_eq!(
            restored.extra["metadata"]["additional_images"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(
            exported
                .favorites
                .iter()
                .any(|m| m.id == good.id && m.attribution == good.attribution)
        );
    }
    #[test]
    fn aggregate_collection_limit_rejects_an_individually_valid_extra_collection() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        for n in 0..500 {
            db.execute(
                "INSERT INTO collections(name) VALUES(?1)",
                [format!("Gallery {n}")],
            )
            .unwrap();
        }
        let before = export_from(&db).unwrap();
        let extra = serde_json::to_string(&Backup {
            format_version: 2,
            preferences: Preferences::default(),
            favorites: vec![],
            collections: vec![CollectionBackup {
                name: "Rejected extra".into(),
                items: vec![],
                cover_key: None,
            }],
        })
        .unwrap();
        validate_backup(&extra).unwrap();
        assert!(restore_into(&mut db, &extra).is_err());
        assert_eq!(export_from(&db).unwrap(), before);
    }
    fn public_media(id: &str) -> Media {
        Media {
            provider: "met".into(),
            id: id.into(),
            source_url: format!("https://www.metmuseum.org/art/collection/search/{id}"),
            attribution: Some(format!("Original attribution for {id}")),
            ..Default::default()
        }
    }
    #[test]
    fn collection_name_search_and_item_removal_keep_covers_valid() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        db.execute("INSERT INTO collections(name) VALUES('Élodie gallery')", [])
            .unwrap();
        let first = public_media("first");
        let second = public_media("second");
        insert_media(&db, Some("Élodie gallery"), &first).unwrap();
        insert_media(&db, Some("Élodie gallery"), &second).unwrap();
        set_cover_in(&db, "Élodie gallery", &first.key()).unwrap();
        assert!(
            collection_page_from(&db, 0, "missing")
                .unwrap()
                .0
                .is_empty()
        );
        let cards = collection_page_from(&db, 0, "élodie").unwrap().0;
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].cover.as_ref().unwrap().key(), first.key());
        remove_from_collection_in(&db, "Élodie gallery", &first.key()).unwrap();
        let cards = collection_page_from(&db, 0, "").unwrap().0;
        assert_eq!(cards[0].count, 1);
        assert_eq!(
            cards[0].cover.as_ref().unwrap().attribution,
            second.attribution
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM collection_covers", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(remove_from_collection_in(&db, "Élodie gallery", &first.key()).is_err());
        assert!(collection_page_from(&db, 0, &"x".repeat(513)).is_err());
    }
    #[test]
    fn provider_preferences_reject_unknown_and_duplicate_ids() {
        let mut p = Preferences {
            hidden: vec!["nasa".into()],
            ..Default::default()
        };
        p.validate().unwrap();
        p.hidden.push("nasa".into());
        assert!(p.validate().is_err());
        p.hidden = vec!["unknown-provider".into()];
        assert!(p.validate().is_err());
    }
    fn backup_with(media: Media) -> String {
        serde_json::to_string(&Backup {
            format_version: 2,
            preferences: Preferences::default(),
            favorites: vec![media],
            collections: vec![],
        })
        .unwrap()
    }
    #[test]
    fn repeated_valid_imports_cannot_exceed_aggregate_record_budget_or_break_cover_references() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        db.execute("INSERT INTO collections(name) VALUES('Existing')", [])
            .unwrap();
        insert_media(&db, Some("Existing"), &public_media("cover")).unwrap();
        set_cover_in(&db, "Existing", "met:cover").unwrap();
        for n in 0..4998 {
            insert_media(&db, None, &public_media(&format!("seed-{n}"))).unwrap();
        }
        let first = backup_with(public_media("accepted"));
        validate_backup(&first).unwrap();
        restore_into(&mut db, &first).unwrap();
        let before = export_from(&db).unwrap();
        let rejected = serde_json::to_string(&Backup {
            format_version: 2,
            preferences: Preferences::default(),
            favorites: vec![public_media("over-limit")],
            collections: vec![CollectionBackup {
                name: "Must roll back".into(),
                items: vec![public_media("new-cover")],
                cover_key: Some("met:new-cover".into()),
            }],
        })
        .unwrap();
        validate_backup(&rejected).unwrap();
        assert!(restore_into(&mut db, &rejected).is_err());
        assert_eq!(export_from(&db).unwrap(), before);
        assert_eq!(
            collection_page_from(&db, 0, "").unwrap().0[0]
                .cover
                .as_ref()
                .unwrap()
                .id,
            "cover"
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM collections WHERE name='Must roll back'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
    #[test]
    fn aggregate_byte_budget_and_conflicting_attribution_reject_atomically() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        let batch = |prefix: &str| {
            let favorites = (0..60)
                .map(|n| {
                    let mut media = public_media(&format!("{prefix}-{n}"));
                    media
                        .extra
                        .insert("description".into(), "x".repeat(55 * 1024).into());
                    media
                })
                .collect();
            serde_json::to_string(&Backup {
                format_version: 2,
                preferences: Preferences::default(),
                favorites,
                collections: vec![],
            })
            .unwrap()
        };
        let first = batch("first");
        validate_backup(&first).unwrap();
        restore_into(&mut db, &first).unwrap();
        let before = export_from(&db).unwrap();
        let second = batch("second");
        validate_backup(&second).unwrap();
        assert!(restore_into(&mut db, &second).is_err());
        assert_eq!(export_from(&db).unwrap(), before);
        let mut conflict = public_media("first-0");
        conflict.attribution = Some("Conflicting creator and rights statement".into());
        assert!(
            restore_into(&mut db, &backup_with(conflict))
                .unwrap_err()
                .contains("Conflicting")
        );
        assert_eq!(export_from(&db).unwrap(), before);
    }
    #[test]
    fn covers_follow_membership_rename_and_typed_backup_without_overwriting_existing_cover() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        db.execute("INSERT INTO collections(name) VALUES('Gallery')", [])
            .unwrap();
        for id in ["one", "two"] {
            let media = Media {
                provider: "met".into(),
                id: id.into(),
                source_url: format!("https://www.metmuseum.org/art/collection/search/{id}"),
                ..Default::default()
            };
            db.execute(
                "INSERT INTO collection_items(collection,key,media) VALUES('Gallery',?1,?2)",
                params![media.key(), serde_json::to_string(&media).unwrap()],
            )
            .unwrap();
        }
        assert!(set_cover_in(&db, "Gallery", "met:not-a-member").is_err());
        set_cover_in(&db, "Gallery", "met:two").unwrap();
        assert_eq!(
            collection_page_from(&db, 0, "").unwrap().0[0]
                .cover
                .as_ref()
                .unwrap()
                .id,
            "two"
        );
        db.execute(
            "UPDATE collections SET name='Renamed' WHERE name='Gallery'",
            [],
        )
        .unwrap();
        assert_eq!(
            db.query_row("SELECT collection FROM collection_covers", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "Renamed"
        );
        let backup = export_from(&db).unwrap();
        let parsed = validate_backup(&backup).unwrap();
        assert_eq!(parsed.format_version, 2);
        assert_eq!(parsed.collections[0].cover_key.as_deref(), Some("met:two"));
        let mut restored = Connection::open_in_memory().unwrap();
        migrate(&restored).unwrap();
        restore_into(&mut restored, &backup).unwrap();
        assert_eq!(
            collection_page_from(&restored, 0, "").unwrap().0[0]
                .cover
                .as_ref()
                .unwrap()
                .id,
            "two"
        );
        set_cover_in(&restored, "Renamed", "met:one").unwrap();
        restore_into(&mut restored, &backup).unwrap();
        assert_eq!(
            collection_page_from(&restored, 0, "").unwrap().0[0]
                .cover
                .as_ref()
                .unwrap()
                .id,
            "one"
        );
        let mut invalid: serde_json::Value = serde_json::from_str(&backup).unwrap();
        invalid["collections"][0]["cover_key"] = "met:missing".into();
        assert!(validate_backup(&invalid.to_string()).is_err());
        let mut legacy: serde_json::Value = serde_json::from_str(&backup).unwrap();
        legacy["format_version"] = 1.into();
        legacy["collections"][0]
            .as_object_mut()
            .unwrap()
            .remove("cover_key");
        assert!(validate_backup(&legacy.to_string()).is_ok());
    }
    #[test]
    fn schema_one_upgrade_preserves_items_and_cover_pages_are_bounded() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        db.execute_batch("DROP TABLE collection_covers; PRAGMA user_version=1; INSERT INTO favorites(key,media) VALUES('sentinel','{}');").unwrap();
        migrate(&db).unwrap();
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                .unwrap(),
            2
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM favorites", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
        for n in 0..14 {
            db.execute(
                "INSERT INTO collections(name) VALUES(?1)",
                [format!("Gallery {n:02}")],
            )
            .unwrap();
        }
        let (first, more) = collection_page_from(&db, 0, "").unwrap();
        assert_eq!(first.len(), 12);
        assert!(more);
        let (last, more) = collection_page_from(&db, 1, "").unwrap();
        assert_eq!(last.len(), 2);
        assert!(!more);
    }
    #[test]
    fn provider_combinations_are_bounded_validated_and_roundtrip_with_preferences() {
        let mut p = super::Preferences::default();
        p.provider_combinations
            .insert("Archives".into(), vec!["nasa".into(), "openverse".into()]);
        p.validate().unwrap();
        let restored: super::Preferences =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(restored.provider_combinations, p.provider_combinations);
        for (name, ids) in [
            ("", vec!["nasa".into()]),
            ("Bad", vec!["pinterest".into()]),
            ("Duplicate", vec!["nasa".into(), "nasa".into()]),
            ("Empty", vec![]),
        ] {
            assert!(super::validate_combination(name, &ids).is_err());
        }
        for n in 0..33 {
            p.provider_combinations
                .insert(format!("Set {n}"), vec!["nasa".into()]);
        }
        assert!(p.validate().is_err());
    }
    use super::*;
    #[test]
    fn concurrent_startup_connections_preserve_both_workers_without_schema_lock_races() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("yasomi-schema-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let database = directory.join("desktop.db");
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let workers = (0..2)
                .map(|worker| {
                    let path = &database;
                    let barrier = &barrier;
                    scope.spawn(move || {
                        barrier.wait();
                        let db = open_database(path).unwrap();
                        db.execute(
                            "INSERT INTO preferences(key,value) VALUES(?1,'{}')",
                            [format!("worker-{worker}")],
                        )
                        .unwrap();
                    })
                })
                .collect::<Vec<_>>();
            for worker in workers {
                worker.join().unwrap();
            }
        });
        let db = open_database(&database).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM preferences", [], |row| row
                .get::<_, u32>(0))
                .unwrap(),
            2
        );
        drop(db);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn backup_merge_preserves_data_and_never_restores_trust_or_credentials() {
        let mut db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        let p = Preferences {
            auth_service: "https://trusted.example.org".into(),
            ..Default::default()
        };
        db.execute(
            "INSERT INTO preferences(key,value) VALUES('client',?1)",
            [serde_json::to_string(&p).unwrap()],
        )
        .unwrap();
        db.execute(
            "INSERT INTO preferences(key,value) VALUES('account-profiles','private-label')",
            [],
        )
        .unwrap();
        let m = Media {
            provider: "artic".into(),
            id: "123".into(),
            source_url: "https://www.artic.edu/artworks/123".into(),
            title: "Art".into(),
            ..Default::default()
        };
        db.execute(
            "INSERT INTO favorites(key,media) VALUES(?1,?2)",
            params![m.key(), serde_json::to_string(&m).unwrap()],
        )
        .unwrap();
        db.execute("INSERT INTO collections(name) VALUES('Art')", [])
            .unwrap();
        db.execute(
            "INSERT INTO collection_items(collection,key,media) VALUES('Art',?1,?2)",
            params![m.key(), serde_json::to_string(&m).unwrap()],
        )
        .unwrap();
        let raw = export_from(&db).unwrap();
        assert!(!raw.contains("trusted.example.org"));
        assert!(!raw.contains("private-label"));
        let restored = restore_into(&mut db, &raw).unwrap();
        assert_eq!(restored.auth_service, p.auth_service);
        assert_eq!(
            db.query_row("SELECT count(*) FROM favorites", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM collection_items", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            1
        );
        let invalid = raw.replace("https://www.artic.edu/artworks/123", "file:///etc/passwd");
        assert!(restore_into(&mut db, &invalid).is_err());
        assert_eq!(
            db.query_row("SELECT count(*) FROM favorites", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn migration_is_idempotent_and_preserves_data() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        db.execute("INSERT INTO collections(name) VALUES('Art')", [])
            .unwrap();
        migrate(&db).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM collections", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn preference_export_is_typed_and_contains_no_credentials() {
        let p = Preferences {
            columns: 6,
            light: true,
            private: true,
            pinned: vec!["openverse".into()],
            update_channel: "Prerelease".into(),
            ..Default::default()
        };
        p.validate().unwrap();
        let json = serde_json::to_string(&p).unwrap();
        assert!(!json.contains("token"));
        let decoded: Preferences = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.columns, 6);
        assert_eq!(decoded.pinned, p.pinned);
        assert_eq!(decoded.update_channel, "Prerelease");
        assert!(decoded.light && decoded.private);
        assert!(serde_json::from_str::<Preferences>("{\"access_token\":\"secret\"}").is_err());
    }
    #[test]
    fn invalid_preferences_fail_validation() {
        let mut p = Preferences {
            accent: "red".into(),
            ..Default::default()
        };
        assert!(p.validate().is_err());
        p.accent = "#8B5CF6".into();
        p.download_concurrency = 0;
        assert!(p.validate().is_err());
    }
    #[test]
    fn collection_name_errors_are_readable() {
        let db = Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        assert!(
            insert_media(&db, Some("Missing"), &public_media("a"))
                .unwrap_err()
                .starts_with("Create this collection")
        );
        let insert = || db.execute("INSERT INTO collections(name) VALUES('Sky')", []);
        insert().unwrap();
        assert!(duplicate_collection(insert().unwrap_err()).contains("already exists"));
    }
    #[test]
    fn newer_database_is_never_downgraded() {
        let db = Connection::open_in_memory().unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        assert!(migrate(&db).is_err());
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                .unwrap(),
            99
        );
    }
}
