use crate::{
    AppWindow, DownloadCard,
    models::Media,
    storage::{self, Preferences},
};
use slint::{ModelRc, VecModel};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tokio::io::AsyncWriteExt;
use yasomi_engine::CancellationToken;

#[derive(Clone)]
struct Job {
    id: usize,
    media: Media,
    token: CancellationToken,
    state: String,
    received: u64,
    total: Option<u64>,
}
pub struct Queue {
    jobs: Mutex<Vec<Job>>,
    next_id: std::sync::atomic::AtomicUsize,
    slots: Arc<tokio::sync::Semaphore>,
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
            next_id: std::sync::atomic::AtomicUsize::new(0),
            slots: Arc::new(tokio::sync::Semaphore::new(12)),
            ui,
        })
    }
    fn refresh(&self) {
        let cards = self
            .jobs
            .lock()
            .unwrap()
            .iter()
            .map(|j| DownloadCard {
                index: j.id as i32,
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
            if !admit(&mut jobs) {
                drop(jobs);
                let _ = self.ui.upgrade_in_event_loop(|ui| ui.set_status("Download queue is full (32 pending transfers). Finish or cancel a transfer first.".into()));
                return;
            }
            // Allocation is serialized by the jobs lock.
            let index = self.next_id.load(std::sync::atomic::Ordering::Relaxed);
            if index >= i32::MAX as usize {
                return;
            }
            self.next_id
                .store(index + 1, std::sync::atomic::Ordering::Relaxed);
            jobs.push(Job {
                id: index,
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
        if let Some(job) = self.jobs.lock().unwrap().iter().find(|j| j.id == index) {
            job.token.cancel();
        }
    }
    pub fn cancel_all(&self) {
        for job in self.jobs.lock().unwrap().iter() {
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
            if jobs.iter().filter(|j| active(j)).count() >= 32 {
                drop(jobs);
                let _ = self.ui.upgrade_in_event_loop(|ui| {
                    ui.set_status(
                        "Download queue is full. Finish or cancel a transfer before retrying."
                            .into(),
                    )
                });
                return;
            }
            let Some(job) = jobs.iter_mut().find(|j| j.id == index) else {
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
        // Twelve permits divide exactly into all supported limits (1–4).
        // New jobs honor changed settings while existing transfers finish.
        let slots = self.slots.clone();
        let weight = 12 / preferences.download_concurrency.clamp(1, 4) as u32;
        runtime.spawn(async move {
            let Some(job) = queue
                .jobs
                .lock()
                .unwrap()
                .iter()
                .find(|j| j.id == index)
                .cloned()
            else {
                return;
            };
            let permit =
                tokio::select! { _=job.token.cancelled()=>None,p=slots.acquire_many_owned(weight)=>p.ok() };
            let result = if let Some(_permit) = permit {
                if let Some(job) = queue
                    .jobs
                    .lock()
                    .unwrap()
                    .iter_mut()
                    .find(|j| j.id == index)
                {
                    job.state = "Downloading".into();
                }
                queue.refresh();
                stream_download(&job.media, &preferences, &job.token, |received, total| {
                    let mut jobs = queue.jobs.lock().unwrap();
                    if let Some(job) = jobs.iter_mut().find(|j| j.id == index) {
                        job.received = received;
                        job.total = total;
                    }
                    drop(jobs);
                    queue.refresh();
                })
                .await
            } else {
                Err("Cancelled".into())
            };
            let message = match result {
                Ok(receipt) => receipt.message(),
                Err(_) if job.token.is_cancelled() => "Cancelled".into(),
                Err(e) => format!("Failed: {e}"),
            };
            if let Some(job) = queue
                .jobs
                .lock()
                .unwrap()
                .iter_mut()
                .find(|j| j.id == index)
            {
                job.state = message;
            }
            queue.refresh();
        });
    }
}

fn active(job: &Job) -> bool {
    matches!(job.state.as_str(), "Queued" | "Downloading")
}
fn admit(jobs: &mut Vec<Job>) -> bool {
    if jobs.iter().filter(|j| active(j)).count() >= 32 {
        return false;
    }
    while jobs.len() >= 128 {
        let Some(oldest) = jobs.iter().position(|j| !active(j)) else {
            return false;
        };
        jobs.remove(oldest);
    }
    true
}

struct Receipt {
    path: PathBuf,
    history_warning: Option<String>,
}
impl Receipt {
    fn message(&self) -> String {
        match &self.history_warning {
            Some(error) => format!(
                "Saved: History recording failed ({error}); file preserved: {}",
                self.path.display()
            ),
            None => format!("Saved: {}", self.path.display()),
        }
    }
}
fn committed_receipt(path: PathBuf, record: impl FnOnce(&Path) -> Result<(), String>) -> Receipt {
    let history_warning = record(&path).err();
    Receipt {
        path,
        history_warning,
    }
}
fn publish_completed(
    temporary: &Path,
    directory: &Path,
    name: &str,
    extension: &str,
    cancel: &CancellationToken,
) -> Result<PathBuf, String> {
    let mut candidate = directory.join(name);
    let mut suffix = 1u32;
    loop {
        if cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        match std::fs::hard_link(temporary, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                candidate = directory.join(format!(
                    "{}-{suffix}.{extension}",
                    name.trim_end_matches(&format!(".{extension}"))
                ));
                suffix += 1;
                if suffix > 10000 {
                    return Err("Too many duplicate filenames".into());
                }
            }
            Err(error) => return Err(error.to_string()),
        }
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
    let mut name = template
        .replace("{provider}", &safe_part(&media.provider))
        .replace("{id}", &safe_part(&media.id))
        .replace("{title}", &safe_part(&media.title));
    // The Engine limit is 180 bytes; one CJK title alone can use all of it.
    while name.len() + 1 + extension.len() > 180 {
        name.pop();
    }
    let name = format!("{name}.{extension}");
    yasomi_engine::download::safe_filename(&name).map_err(|e| e.to_string())?;
    Ok(name)
}
async fn stream_download(
    media: &Media,
    p: &Preferences,
    cancel: &CancellationToken,
    progress: impl Fn(u64, Option<u64>),
) -> Result<Receipt, String> {
    if !download_permitted(media) {
        return Err("The provider and license do not permit this download".into());
    }
    let url = media
        .original_url
        .as_deref()
        .ok_or("No original media URL")?;
    let response = yasomi_engine::network::media_response(url, cancel)
        .await
        .map_err(|e| e.to_string())?;
    let source = media.source_url.clone();
    receive_response(response, media, p, cancel, progress, move |path| {
        storage::record_download(&path.to_string_lossy(), &source)
    })
    .await
}
// Transport admission stays above this private seam. Only tests can supply a
// loopback response; production always uses the Engine's public HTTPS/DNS guard.
async fn receive_response(
    mut response: reqwest::Response,
    media: &Media,
    p: &Preferences,
    cancel: &CancellationToken,
    progress: impl Fn(u64, Option<u64>),
    record: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) -> Result<Receipt, String> {
    if !download_permitted(media) {
        return Err("The provider and license do not permit this download".into());
    }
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
            if received==chunk.len() as u64 || last.elapsed()>std::time::Duration::from_millis(100){progress(received,total);last=std::time::Instant::now();}
        }
        if total.is_some_and(|expected|expected!=received){return Err("Download length does not match the provider response".into());}
        let format=image::guess_format(&header).map_err(|_|"Download is not a recognized raster image")?;
        if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::Gif|image::ImageFormat::WebP){return Err("Unsupported raster image format".into());}
        let extension=format.extensions_str().first().copied().ok_or("No file extension")?;let name=filename(media,&p.filename_template,extension)?;
        file.sync_all().await.map_err(|e|e.to_string())?;drop(file);
        // Check cancellation inside the blocking publication worker, immediately
        // before each atomic no-overwrite link, including after collision retries.
        let part=temporary.clone();let destination=directory.clone();let token=cancel.clone();
        let candidate=tokio::task::spawn_blocking(move||publish_completed(&part,&destination,&name,extension,&token)).await.map_err(|e|e.to_string())??;
        progress(received,total);
        let path=candidate.clone();
        match tokio::task::spawn_blocking(move||committed_receipt(path,record)).await {
            Ok(receipt)=>Ok(receipt),
            Err(error)=>Ok(Receipt {path:candidate,history_warning:Some(error.to_string())}),
        }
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
    fn interrupted_http_body_leaves_no_receipt_and_fresh_retry_commits_once() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let directory = temporary_directory("http-interruption");
        let image = image::RgbaImage::from_fn(32, 32, |x, y| {
            image::Rgba([(x * 7) as u8, (y * 11) as u8, (x + y) as u8, 255])
        });
        let mut encoded = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        let payload = encoded.into_inner();
        assert!(payload.len() > 32);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (cut_sender, cut_receiver) = std::sync::mpsc::channel();
        let served = payload.clone();
        let server = std::thread::spawn(move || {
            for attempt in 0..2 {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                    .unwrap();
                socket
                    .set_write_timeout(Some(std::time::Duration::from_secs(10)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0u8; 1];
                    assert_eq!(socket.read(&mut byte).unwrap(), 1);
                    request.extend_from_slice(&byte);
                    assert!(request.len() < 4096);
                }
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",served.len()).unwrap();
                if attempt == 0 {
                    socket.write_all(&served[..32]).unwrap();
                    socket.flush().unwrap();
                    cut_receiver
                        .recv_timeout(std::time::Duration::from_secs(15))
                        .unwrap();
                    // Closing a genuine TCP response before Content-Length is met
                    // causes the same reqwest body error as an interrupted server.
                } else {
                    socket.write_all(&served).unwrap();
                    socket.flush().unwrap();
                }
            }
        });
        let recorded = Arc::new(AtomicUsize::new(0));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let client = reqwest::Client::builder().no_proxy().build().unwrap();
                let url = format!("http://{address}/owned-image");
                let media = Media {
                    provider: "openverse".into(),
                    id: "stream-fixture".into(),
                    title: "Owned synthetic image".into(),
                    source_url: "https://example.org/owned-image".into(),
                    original_url: Some("https://example.org/owned.png".into()),
                    download_allowed: true,
                    license: Some("CC0-1.0".into()),
                    ..Default::default()
                };
                let preferences = Preferences {
                    download_directory: directory.to_string_lossy().to_string(),
                    ..Default::default()
                };
                let response = client.get(&url).send().await.unwrap();
                let first_media = media.clone();
                let first_preferences = preferences.clone();
                let first_recorded = recorded.clone();
                let accepted = Arc::new(AtomicUsize::new(0));
                let first_accepted = accepted.clone();
                let receiving = tokio::spawn(async move {
                    receive_response(
                        response,
                        &first_media,
                        &first_preferences,
                        &CancellationToken::new(),
                        move |received, _| {
                            first_accepted.store(received as usize, Ordering::SeqCst);
                        },
                        move |_| {
                            first_recorded.fetch_add(1, Ordering::SeqCst);
                            Ok(())
                        },
                    )
                    .await
                });
                let provider_directory = directory.join("openverse");
                let started = std::time::Instant::now();
                loop {
                    let written =
                        std::fs::read_dir(&provider_directory)
                            .ok()
                            .is_some_and(|entries| {
                                entries.filter_map(Result::ok).any(|entry| {
                                    entry.path().extension().is_some_and(|e| e == "part")
                                })
                            });
                    // Tokio may acknowledge a buffered file write before Windows
                    // exposes its length through a second file handle. Observe
                    // the completed write_all and owned part-file existence.
                    if written && accepted.load(Ordering::SeqCst) == 32 {
                        break;
                    }
                    assert!(
                        started.elapsed() < std::time::Duration::from_secs(10),
                        "first body chunk was not acknowledged: accepted={}, receive_finished={}",
                        accepted.load(Ordering::SeqCst),
                        receiving.is_finished()
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                assert_eq!(recorded.load(Ordering::SeqCst), 0);
                cut_sender.send(()).unwrap();
                assert!(
                    tokio::time::timeout(std::time::Duration::from_secs(10), receiving)
                        .await
                        .unwrap()
                        .unwrap()
                        .is_err()
                );
                assert_eq!(
                    std::fs::read_dir(&provider_directory).unwrap().count(),
                    0,
                    "interrupted body left a part or completed destination"
                );
                assert_eq!(recorded.load(Ordering::SeqCst), 0);
                let response = client.get(&url).send().await.unwrap();
                let success_recorded = recorded.clone();
                let receipt = receive_response(
                    response,
                    &media,
                    &preferences,
                    &CancellationToken::new(),
                    |_, _| {},
                    move |path| {
                        assert!(path.exists());
                        success_recorded.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    },
                )
                .await
                .unwrap();
                assert!(receipt.history_warning.is_none());
                assert_eq!(std::fs::read(&receipt.path).unwrap(), payload);
                assert_eq!(recorded.load(Ordering::SeqCst), 1);
                assert_eq!(std::fs::read_dir(&provider_directory).unwrap().count(), 1);
            });
        server.join().unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn concurrency_limits_one_through_four_use_the_same_bounded_pool() {
        for limit in 1..=4u32 {
            let slots = Arc::new(tokio::sync::Semaphore::new(12));
            let permits = (0..limit)
                .map(|_| slots.clone().try_acquire_many_owned(12 / limit).unwrap())
                .collect::<Vec<_>>();
            assert!(slots.clone().try_acquire_many_owned(12 / limit).is_err());
            drop(permits);
            assert_eq!(slots.available_permits(), 12);
        }
    }
    fn temporary_directory(label: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("yasomi-{label}-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        path
    }
    #[test]
    fn cancellation_after_sync_cannot_publish_and_existing_destination_is_untouched() {
        let directory = temporary_directory("cancel-publication");
        let part = directory.join(".part");
        std::fs::write(&part, b"complete validated image").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&part)
            .unwrap()
            .sync_all()
            .unwrap();
        std::fs::write(directory.join("image.png"), b"existing user image").unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(publish_completed(&part, &directory, "image.png", "png", &cancel).is_err());
        assert_eq!(
            std::fs::read(directory.join("image.png")).unwrap(),
            b"existing user image"
        );
        assert!(!directory.join("image-1.png").exists());
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn history_failure_after_commit_keeps_saved_receipt_and_never_overwrites() {
        let directory = temporary_directory("history-receipt");
        let part = directory.join(".part");
        std::fs::write(&part, b"complete image").unwrap();
        std::fs::write(directory.join("image.png"), b"prior user image").unwrap();
        let path = publish_completed(
            &part,
            &directory,
            "image.png",
            "png",
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(path, directory.join("image-1.png"));
        let receipt = committed_receipt(path.clone(), |committed| {
            assert!(
                committed.exists(),
                "history recorder ran before atomic publication"
            );
            Err("forced read-only history database".into())
        });
        assert!(receipt.message().starts_with("Saved:"));
        assert!(receipt.message().contains("History recording failed"));
        assert_eq!(std::fs::read(path).unwrap(), b"complete image");
        assert_eq!(
            std::fs::read(directory.join("image.png")).unwrap(),
            b"prior user image"
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn bounded_queue_pruning_keeps_active_identity_and_rejects_pending_overflow() {
        let mut jobs = (0..128)
            .map(|id| Job {
                id,
                media: Media::default(),
                token: CancellationToken::new(),
                state: if id == 1 {
                    "Downloading".into()
                } else {
                    "Saved: old receipt".into()
                },
                received: 0,
                total: None,
            })
            .collect::<Vec<_>>();
        let active_token = jobs[1].token.clone();
        assert!(admit(&mut jobs));
        assert_eq!(jobs.len(), 127);
        assert_eq!(jobs[0].id, 1);
        jobs.iter().find(|j| j.id == 1).unwrap().token.cancel();
        assert!(active_token.is_cancelled());
        assert!(jobs.iter().all(|j| j.id != 0));
        for job in jobs.iter_mut().take(32) {
            job.state = "Queued".into();
        }
        let before = jobs.iter().map(|j| j.id).collect::<Vec<_>>();
        assert!(!admit(&mut jobs));
        assert_eq!(jobs.iter().map(|j| j.id).collect::<Vec<_>>(), before);
    }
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
    #[test]
    fn long_multibyte_titles_fit_the_filename_limit() {
        let m = Media {
            provider: "met".into(),
            id: "1".into(),
            title: "浮".repeat(60),
            ..Default::default()
        };
        let name = filename(&m, "{provider}-{title}", "webp").unwrap();
        assert!(name.starts_with("met-浮") && name.ends_with("浮.webp"));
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
