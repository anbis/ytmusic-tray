//! Artwork for egui: an `https://` bytes loader with a disk cache in
//! `~/Library/Caches/ytmusic-tray/thumbs/`. egui_extras' image loader decodes the bytes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError};
use sha1::{Digest, Sha1};

enum Entry {
    Pending,
    Ready(Arc<[u8]>),
    Failed(String),
}

pub struct ThumbLoader {
    dir: Option<PathBuf>,
    entries: Arc<Mutex<HashMap<String, Entry>>>,
    http: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

/// Asks YouTube's image server for a square of `px` pixels when the URL allows it
/// (`…googleusercontent.com/…=w60-h60-l90-rj`). Video stills (`i.ytimg.com`) come as they are.
pub fn sized(url: &str, px: u32) -> String {
    match url.rsplit_once('=') {
        Some((base, suffix)) if url.contains("googleusercontent.com") && suffix.starts_with('w') => {
            format!("{base}=w{px}-h{px}-l90-rj")
        }
        _ => url.to_string(),
    }
}

fn cache_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join("Library/Caches/ytmusic-tray/thumbs");
    crate::private_fs::create_dir(&dir).ok()?;
    Some(dir)
}

/// Covers not shown for this long are deleted at start, so the cache does not grow forever.
const KEEP_FOR: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 3600);

fn evict_old(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > KEEP_FOR);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

impl ThumbLoader {
    pub fn new(runtime: tokio::runtime::Handle) -> Self {
        let dir = cache_dir();
        if let Some(dir) = dir.clone() {
            runtime.spawn_blocking(move || evict_old(&dir));
        }
        Self { dir, entries: Arc::default(), http: reqwest::Client::new(), runtime }
    }

    fn file_for(&self, uri: &str) -> Option<PathBuf> {
        let name = hex(&Sha1::digest(uri.as_bytes()));
        self.dir.as_ref().map(|d| d.join(name))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn ready(bytes: &Arc<[u8]>) -> BytesLoadResult {
    Ok(BytesPoll::Ready { size: None, bytes: Bytes::Shared(bytes.clone()), mime: None })
}

impl BytesLoader for ThumbLoader {
    fn id(&self) -> &str {
        egui::generate_loader_id!(ThumbLoader)
    }

    fn load(&self, ctx: &egui::Context, uri: &str) -> BytesLoadResult {
        if !uri.starts_with("https://") {
            return Err(LoadError::NotSupported);
        }
        let mut entries = self.entries.lock().unwrap();
        match entries.get(uri) {
            Some(Entry::Ready(bytes)) => return ready(bytes),
            Some(Entry::Pending) => return Ok(BytesPoll::Pending { size: None }),
            Some(Entry::Failed(error)) => return Err(LoadError::Loading(error.clone())),
            None => {}
        }
        let file = self.file_for(uri);
        if let Some(bytes) = file.as_ref().and_then(|f| std::fs::read(f).ok()) {
            let bytes: Arc<[u8]> = bytes.into();
            entries.insert(uri.to_string(), Entry::Ready(bytes.clone()));
            return ready(&bytes);
        }
        entries.insert(uri.to_string(), Entry::Pending);
        drop(entries);

        let (entries, http, ctx, uri) = (self.entries.clone(), self.http.clone(), ctx.clone(), uri.to_string());
        self.runtime.spawn(async move {
            let fetched = async {
                let response = http.get(&uri).send().await.map_err(|e| e.without_url().to_string())?;
                if !response.status().is_success() {
                    return Err(format!("HTTP {}", response.status().as_u16()));
                }
                response.bytes().await.map_err(|e| e.without_url().to_string())
            }
            .await;
            let entry = match fetched {
                Ok(bytes) => {
                    if let Some(file) = &file {
                        let _ = crate::private_fs::write(file, &bytes);
                    }
                    Entry::Ready(bytes.to_vec().into())
                }
                Err(error) => Entry::Failed(error),
            };
            entries.lock().unwrap().insert(uri, entry);
            ctx.request_repaint();
        });
        Ok(BytesPoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        self.entries.lock().unwrap().remove(uri);
    }

    fn forget_all(&self) {
        self.entries.lock().unwrap().clear();
    }

    fn byte_size(&self) -> usize {
        self.entries
            .lock()
            .unwrap()
            .values()
            .map(|e| match e {
                Entry::Ready(bytes) => bytes.len(),
                _ => 0,
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizes_googleusercontent_squares_only() {
        assert_eq!(
            sized("https://yt3.googleusercontent.com/abc=w60-h60-l90-rj", 544),
            "https://yt3.googleusercontent.com/abc=w544-h544-l90-rj"
        );
        let still = "https://i.ytimg.com/vi/x/hqdefault.jpg?sqp=a=b";
        assert_eq!(sized(still, 544), still);
    }
}
