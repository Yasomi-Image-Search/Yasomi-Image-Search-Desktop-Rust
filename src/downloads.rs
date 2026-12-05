use crate::{
    AppWindow, DownloadCard,
    models::Media,
    storage::{self, Preferences},
};
use slint::{ModelRc, VecModel};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};
use tokio::io::AsyncWriteExt;
use yasomi_engine::CancellationToken;

#[derive(Clone)]
struct Job {
    media: Media,
    token: CancellationToken,
    state: String,
    received: u64,
    total: Option<u64>,
}
pub struct Queue {
    jobs: Mutex<Vec<Job>>,
    slots: OnceLock<Arc<tokio::sync::Semaphore>>,
    ui: slint::Weak<AppWindow>,
}
impl Queue {
    pub fn completed(&self) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .any(|j| j.state.starts_with("Saved:"))
    }
    pub fn failure(&self) -> Option<String> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.state.starts_with("Failed:"))
            .map(|j| j.state.clone())
    }
    pub fn new(ui: slint::Weak<AppWindow>) -> Arc<Self> {
        Arc::new(Self {
            jobs: Mutex::default(),
            slots: OnceLock::new(),
            ui,
        })
    }
    fn refresh(&self) {
        let cards = self
            .jobs
            .lock()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(index, j)| DownloadCard {
                index: index as i32,
                title: j.media.title.clone().into(),
                detail: format!("{} · {} KiB", j.state, j.received / 1024).into(),
                progress: if j.state.starts_with("Saved:") {
                    1.
                } else {
                    j.total
                        .filter(|&t| t > 0)
                        .map(|total| j.received as f32 / total as f32)
                        .unwrap_or(0.)
                },
                active: matches!(j.state.as_str(), "Queued" | "Downloading"),
                retryable: j.state == "Cancelled" || j.state.starts_with("Failed:"),
            })
            .collect::<Vec<_>>();
        let _ = self.ui.upgrade_in_event_loop(move |ui| {
            ui.set_download_jobs(ModelRc::new(VecModel::from(cards)))
        });
    }
    pub fn enqueue(
        self: &Arc<Self>,
        media: Media,
        preferences: Preferences,
        runtime: &tokio::runtime::Handle,
    ) {
        if !download_permitted(&media) {
            return;
        }
        let index = {
            let mut jobs = self.jobs.lock().unwrap();
            let index = jobs.len();
            jobs.push(Job {
                media,
                token: CancellationToken::new(),
                state: "Queued".into(),
                received: 0,
                total: None,
            });
            index
        };
        self.start(index, preferences, runtime);
    }
    pub fn cancel(&self, index: usize) {
        if let Some(job) = self.jobs.lock().unwrap().get(index) {
            job.token.cancel();
        }
    }
    pub fn retry(
        self: &Arc<Self>,
        index: usize,
        preferences: Preferences,
        runtime: &tokio::runtime::Handle,
    ) {
        {
            let mut jobs = self.jobs.lock().unwrap();
            let Some(job) = jobs.get_mut(index) else {
                return;
            };
            if matches!(job.state.as_str(), "Queued" | "Downloading")
                || job.state.starts_with("Saved:")
            {
                return;
            }
            job.token = CancellationToken::new();
            job.received = 0;
            job.total = None;
            job.state = "Queued".into();
        }
        self.start(index, preferences, runtime);
    }
    fn start(
        self: &Arc<Self>,
        index: usize,
        preferences: Preferences,
        runtime: &tokio::runtime::Handle,
    ) {
        self.refresh();
        let queue = self.clone();
        let slots = self
            .slots
            .get_or_init(|| {
                Arc::new(tokio::sync::Semaphore::new(
                    preferences.download_concurrency.clamp(1, 4),
                ))
            })
            .clone();
        runtime.spawn(async move {
            let job = queue.jobs.lock().unwrap()[index].clone();
            let permit =
                tokio::select! { _=job.token.cancelled()=>None,p=slots.acquire_owned()=>p.ok() };
            let result = if let Some(_permit) = permit {
                queue.jobs.lock().unwrap()[index].state = "Downloading".into();
                queue.refresh();
                stream_download(&job.media, &preferences, &job.token, |received, total| {
                    let mut jobs = queue.jobs.lock().unwrap();
                    jobs[index].received = received;
                    jobs[index].total = total;
                    drop(jobs);
                    queue.refresh();
                })
                .await
            } else {
                Err("Cancelled".into())
            };
            let message = match result {
                Ok(path) => format!("Saved: {}", path.display()),
                Err(_) if job.token.is_cancelled() => "Cancelled".into(),
                Err(e) => format!("Failed: {e}"),
            };
            queue.jobs.lock().unwrap()[index].state = message;
            queue.refresh();
        });
    }
}

fn safe_part(value: &str) -> String {
    let s: String = value
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    if s.is_empty() { "image".into() } else { s }
}
fn filename(media: &Media, template: &str, extension: &str) -> Result<String, String> {
    let name = template
        .replace("{provider}", &safe_part(&media.provider))
        .replace("{id}", &safe_part(&media.id))
        .replace("{title}", &safe_part(&media.title));
    let name = format!("{name}.{extension}");
    yasomi_engine::download::safe_filename(&name).map_err(|e| e.to_string())?;
    Ok(name)
}
async fn stream_download(
    media: &Media,
    p: &Preferences,
    cancel: &CancellationToken,
    progress: impl Fn(u64, Option<u64>),
) -> Result<PathBuf, String> {
    if !download_permitted(media) {
        return Err("The provider and license do not permit this download".into());
    }
    let url = media
        .original_url
        .as_deref()
        .ok_or("No original media URL")?;
    let mut response = yasomi_engine::network::media_response(url, cancel)
        .await
        .map_err(|e| e.to_string())?;
    let total = response.content_length();
    if total.is_some_and(|n| n > 100 * 1024 * 1024) {
        return Err("Image exceeds 100 MiB limit".into());
    }
    let user_dirs = directories::UserDirs::new();
    let base = destination_base(
        &p.download_directory,
        user_dirs.as_ref().and_then(|dirs| dirs.download_dir()),
        user_dirs.as_ref().map(|dirs| dirs.home_dir()),
    )?;
    let directory = base.join(safe_part(&media.provider));
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|e| e.to_string())?;
    let directory = tokio::fs::canonicalize(directory)
        .await
        .map_err(|e| e.to_string())?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temporary = directory.join(format!(".yasomi-{}-{nonce}.part", std::process::id()));
    let mut file = tokio::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .await
        .map_err(|e| e.to_string())?;
    let result=async {
        let mut received=0u64;let mut header=Vec::new();let mut last=std::time::Instant::now();
        loop{
            let chunk=tokio::select!{_=cancel.cancelled()=>return Err("Cancelled".into()),r=response.chunk()=>r.map_err(|e|e.to_string())?};let Some(chunk)=chunk else{break;};
            received+=chunk.len() as u64;if received>100*1024*1024{return Err("Image exceeds 100 MiB limit".into());}
            if header.len()<64{header.extend_from_slice(&chunk[..chunk.len().min(64-header.len())]);}
            file.write_all(&chunk).await.map_err(|e|e.to_string())?;
            if last.elapsed()>std::time::Duration::from_millis(100){progress(received,total);last=std::time::Instant::now();}
        }
        if total.is_some_and(|expected|expected!=received){return Err("Download length does not match the provider response".into());}
        let format=image::guess_format(&header).map_err(|_|"Download is not a recognized raster image")?;
        if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::Gif|image::ImageFormat::WebP){return Err("Unsupported raster image format".into());}
        let extension=format.extensions_str().first().ok_or("No file extension")?;let name=filename(media,&p.filename_template,extension)?;
        file.sync_all().await.map_err(|e|e.to_string())?;drop(file);
        // Hard links atomically publish a complete file and fail if a destination exists.
        let mut candidate=directory.join(&name);let mut suffix=1u32;
        loop{match tokio::fs::hard_link(&temporary,&candidate).await{Ok(())=>break,Err(e)if e.kind()==std::io::ErrorKind::AlreadyExists=>{candidate=directory.join(format!("{}-{suffix}.{extension}",name.trim_end_matches(&format!(".{extension}"))));suffix+=1;if suffix>10000{return Err("Too many duplicate filenames".into());}},Err(e)=>return Err(e.to_string())}}
        progress(received,total);
        let path=candidate.clone();let source=media.source_url.clone();tokio::task::spawn_blocking(move||storage::record_download(&path.to_string_lossy(),&source)).await.map_err(|e|e.to_string())??;
        Ok(candidate)
    }.await;
    let _ = tokio::fs::remove_file(temporary).await;
    result
}

pub fn download_permitted(media: &Media) -> bool {
    media.download_allowed
        && matches!(
            media.provider.as_str(),
            "openverse" | "wikimedia" | "artic" | "met"
        )
        && media
            .license
            .as_deref()
            .is_some_and(yasomi_engine::providers::reusable_license)
}
fn destination_base(
    configured: &str,
    downloads: Option<&Path>,
    home: Option<&Path>,
) -> Result<PathBuf, String> {
    if !configured.trim().is_empty() {
        return Ok(PathBuf::from(configured));
    }
    downloads
        .map(Path::to_path_buf)
        .or_else(|| home.map(|path| path.join("Downloads")))
        .map(|path| path.join("Yasomi"))
        .ok_or_else(|| "No download location is available. Choose a directory in Settings.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_download_locations_do_not_require_xdg_and_fallback_stays_in_user_home() {
        assert_eq!(
            destination_base("custom", None, None).unwrap(),
            PathBuf::from("custom")
        );
        assert_eq!(
            destination_base("", None, Some(Path::new("home"))).unwrap(),
            Path::new("home").join("Downloads").join("Yasomi")
        );
        assert_eq!(
            destination_base("", Some(Path::new("reported")), Some(Path::new("home"))).unwrap(),
            Path::new("reported").join("Yasomi")
        );
        assert!(destination_base("", None, None).is_err());
    }
    #[test]
    fn imported_metadata_cannot_override_provider_or_license_policy() {
        let mut media = Media {
            provider: "giphy".into(),
            license: Some("CC0-1.0".into()),
            download_allowed: true,
            ..Default::default()
        };
        assert!(!download_permitted(&media));
        media.provider = "openverse".into();
        assert!(download_permitted(&media));
        media.license = Some("all rights reserved".into());
        assert!(!download_permitted(&media));
    }
    #[test]
    fn filenames_never_use_provider_paths() {
        let m = Media {
            provider: "../x".into(),
            id: "../../a".into(),
            title: "a/b:c".into(),
            ..Default::default()
        };
        let name = filename(&m, "{provider}-{id}-{title}", "png").unwrap();
        assert!(!name.contains('/'));
        assert!(!name.contains('\\'));
        assert!(filename(&m, "../../escape", "png").is_err());
    }
    #[tokio::test]
    async fn cancellation_never_creates_a_destination() {
        let media = Media {
            original_url: Some("https://example.org/image.png".into()),
            download_allowed: true,
            ..Default::default()
        };
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(
            stream_download(&media, &Preferences::default(), &cancel, |_, _| {})
                .await
                .is_err()
        );
    }
}
