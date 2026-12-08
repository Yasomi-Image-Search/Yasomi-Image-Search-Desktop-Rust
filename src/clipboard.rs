use std::sync::{Arc, Mutex, mpsc};

enum Payload {
    Text(String),
    Image {
        width: usize,
        height: usize,
        pixels: Vec<u8>,
    },
}
struct Command {
    payload: Payload,
    reply: tokio::sync::oneshot::Sender<Result<(), String>>,
}
pub struct Service {
    sender: Mutex<Option<mpsc::SyncSender<Command>>>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}
impl Service {
    pub fn new() -> Arc<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Command>(1);
        let worker = std::thread::spawn(move || {
            // Linux requires a live owner after set_* returns. Serialize all OS
            // operations on this worker and release the owner explicitly at exit.
            let mut clipboard = None;
            while let Ok(command) = receiver.recv() {
                let result = (|| {
                    validate(&command.payload)?;
                    if clipboard.is_none() {
                        clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
                    }
                    let clipboard = clipboard.as_mut().unwrap();
                    match command.payload {
                        Payload::Text(text) => clipboard.set_text(text),
                        Payload::Image {
                            width,
                            height,
                            pixels,
                        } => clipboard.set_image(arboard::ImageData {
                            width,
                            height,
                            bytes: std::borrow::Cow::Owned(pixels),
                        }),
                    }
                    .map_err(|e| e.to_string())
                })();
                let _ = command.reply.send(result);
            }
        });
        Arc::new(Self {
            sender: Mutex::new(Some(sender)),
            worker: Mutex::new(Some(worker)),
        })
    }
    async fn set(&self, payload: Payload) -> Result<(), String> {
        let (reply, receiver) = tokio::sync::oneshot::channel();
        {
            let sender = self.sender.lock().unwrap();
            sender
                .as_ref()
                .ok_or("Clipboard worker has stopped")?
                .try_send(Command { payload, reply })
                .map_err(|_| "Clipboard is busy or unavailable")?;
        }
        receiver
            .await
            .map_err(|_| "Clipboard worker stopped before completing the request".to_owned())?
    }
    pub async fn text(&self, text: String) -> Result<(), String> {
        self.set(Payload::Text(text)).await
    }
    pub async fn image(&self, width: usize, height: usize, pixels: Vec<u8>) -> Result<(), String> {
        self.set(Payload::Image {
            width,
            height,
            pixels,
        })
        .await
    }
    pub fn shutdown(&self) {
        self.sender.lock().unwrap().take();
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.shutdown();
    }
}
fn validate(payload: &Payload) -> Result<(), String> {
    match payload {
        Payload::Text(text) if text.len() <= 8192 => Ok(()),
        Payload::Image {
            width,
            height,
            pixels,
        } if *width > 0
            && *height > 0
            && *width <= 2400
            && *height <= 2400
            && width.checked_mul(*height).and_then(|n| n.checked_mul(4)) == Some(pixels.len()) =>
        {
            Ok(())
        }
        _ => Err("Clipboard payload exceeds supported dimensions or is malformed".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_or_oversized_pixels_are_rejected_before_touching_os_clipboard() {
        assert!(
            validate(&Payload::Image {
                width: 2,
                height: 2,
                pixels: vec![0; 16]
            })
            .is_ok()
        );
        assert!(
            validate(&Payload::Image {
                width: 2,
                height: 2,
                pixels: vec![0; 15]
            })
            .is_err()
        );
        assert!(
            validate(&Payload::Image {
                width: usize::MAX,
                height: 2,
                pixels: vec![]
            })
            .is_err()
        );
        assert!(validate(&Payload::Text("a".repeat(8193))).is_err());
    }
}
