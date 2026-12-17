//! Turns a track into a playable source: stream link (cache or yt-dlp), ranged download, decoder.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use super::decoder::TrackSource;
use super::player::Loaded;
use super::stream::{LINK_WARMUP, Refresh, StreamBuffer, Warmup};
use crate::extract::{LinkCache, StreamLink, YtDlp};
use crate::session::Session;
use crate::ytm::Track;

pub type LoadFuture = Pin<Box<dyn Future<Output = Result<Loaded, String>> + Send>>;

pub trait Loader: Send + Sync + 'static {
    fn load(&self, track: Track, session: Option<Session>) -> LoadFuture;
}

pub struct LiveLoader {
    cache: Arc<Mutex<LinkCache>>,
    http: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

impl LiveLoader {
    pub fn new(cache: Arc<Mutex<LinkCache>>, runtime: tokio::runtime::Handle) -> Self {
        Self { cache, http: reqwest::Client::new(), runtime }
    }
}

/// Spec "Failing track is skipped": yt-dlp gets a second try before the track counts as failed.
async fn extract_with_retry(video_id: &str, session: Option<&Session>) -> Result<StreamLink, String> {
    match YtDlp.stream_link(video_id, session).await {
        Ok(link) => Ok(link),
        Err(_) => YtDlp.stream_link(video_id, session).await.map_err(|e| e.to_string()),
    }
}

impl Loader for LiveLoader {
    fn load(&self, track: Track, session: Option<Session>) -> LoadFuture {
        let cache = self.cache.clone();
        let http = self.http.clone();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            let video_id = track.video_id.clone();
            let started = std::time::Instant::now();
            let cached = cache.lock().unwrap().get(&video_id, SystemTime::now());
            crate::trace::trace!("load: link {}", if cached.is_some() { "prepared" } else { "not prepared, extracting" });
            let link = match cached {
                Some(link) => link,
                None => {
                    let link = extract_with_retry(&video_id, session.as_ref()).await?;
                    cache.lock().unwrap().insert(link.clone());
                    link
                }
            };
            let refresh: Refresh = {
                let (cache, video_id, session) = (cache.clone(), video_id.clone(), session.clone());
                Arc::new(move || {
                    let (cache, video_id, session) = (cache.clone(), video_id.clone(), session.clone());
                    Box::pin(async move {
                        let link = YtDlp.stream_link(&video_id, session.as_ref()).await.ok()?;
                        let url = link.url.clone();
                        cache.lock().unwrap().insert(link);
                        Some(url)
                    })
                })
            };
            let age = SystemTime::now().duration_since(link.obtained_at).unwrap_or_default();
            crate::trace::trace!("load: link after {} ms, link age {:.1}s", started.elapsed().as_millis(), age.as_secs_f64());
            let warmup = Warmup { first: LINK_WARMUP.saturating_sub(age), after_refresh: LINK_WARMUP };
            let buffer = StreamBuffer::open(&runtime, http, link.url.clone(), link.headers.clone(), warmup, refresh);
            let reader = buffer.reader();
            let duration = link.duration.or(track.duration);
            let source = tokio::task::spawn_blocking(move || TrackSource::new(Box::new(reader), duration))
                .await
                .map_err(|e| e.to_string())?;
            crate::trace::trace!("load: decoder ready after {} ms, ok={}", started.elapsed().as_millis(), source.is_ok());
            match source {
                Ok(source) => Ok(Loaded { source: Box::new(source), keep: Some(buffer) }),
                Err(error) => {
                    // The link may be the problem: do not reuse it.
                    cache.lock().unwrap().remove(&video_id);
                    Err(buffer.failed().unwrap_or(error))
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    /// Full chain on a public track without cookies: yt-dlp, ranged download, decoder. Prints the
    /// time to the first decoded samples (spec "Fast start" counts from a prepared link).
    #[test]
    #[ignore = "uses the network and yt-dlp"]
    fn live_loader_streams_public_track() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let cache = Arc::new(Mutex::new(LinkCache::default()));
        let loader = LiveLoader::new(cache.clone(), rt.handle().clone());
        let track = crate::ytm::Track {
            video_id: "dQw4w9WgXcQ".into(),
            title: "public".into(),
            artists: String::new(),
            album: None,
            duration: None,
            thumbnail: None,
            available: true,
            liked: false,
        };
        let started = std::time::Instant::now();
        let loaded = rt.block_on(loader.load(track.clone(), None)).unwrap();
        println!("cold (yt-dlp + first chunk): {:?}", started.elapsed());
        println!("rate {} ch {} duration {:?}", loaded.source.sample_rate(), loaded.source.channels(), loaded.source.total_duration());
        let samples = loaded.source.take(48_000 * 2 * 5).count();
        assert_eq!(samples, 48_000 * 2 * 5);

        let started = std::time::Instant::now();
        let warm = rt.block_on(loader.load(track, None)).unwrap();
        println!("prepared link (first chunk only): {:?}", started.elapsed());
        assert!(warm.source.take(1000).count() == 1000);
    }

    /// Task 6.4, by ear: plays the last 8 s of one public track, then the next one through the real
    /// player and sound device. Listen for a silent gap at the switch.
    #[test]
    #[ignore = "plays sound through the speakers; uses the network and yt-dlp"]
    fn live_transition_by_ear() {
        use super::super::output::RodioOutput;
        use super::super::player::{Effect, Player, Role};
        use std::time::{Duration, Instant};

        let rt = tokio::runtime::Runtime::new().unwrap();
        let loader = LiveLoader::new(Arc::new(Mutex::new(LinkCache::default())), rt.handle().clone());
        let track = |id: &str| crate::ytm::Track {
            video_id: id.into(),
            title: id.into(),
            artists: String::new(),
            album: None,
            duration: None,
            thumbnail: None,
            available: true,
            liked: false,
        };
        let mut player = Player::new(Box::new(RodioOutput::open().unwrap()));
        let mut pending: Vec<Effect> = player.play_list(&[track("dQw4w9WgXcQ"), track("khnokW3Mw24")], 0);
        let started = Instant::now();
        let mut switched = None;
        while started.elapsed() < Duration::from_secs(90) {
            for effect in std::mem::take(&mut pending) {
                if let Effect::Load(request) = effect {
                    let role = request.role;
                    let result = rt.block_on(loader.load(request.track.clone(), None));
                    let duration = result.as_ref().ok().and_then(|l| l.source.total_duration());
                    pending.extend(player.on_loaded(request, result));
                    if role == Role::Current {
                        let end = duration.unwrap().saturating_sub(Duration::from_secs(8));
                        println!("playing the last 8 s of track 1");
                        player.seek(end);
                    }
                }
            }
            pending.extend(player.tick());
            let snapshot = player.snapshot();
            let current = snapshot.current.map(|t| t.video_id).unwrap_or_default();
            if current == "khnokW3Mw24" && switched.is_none() {
                println!("switched to track 2");
                switched = Some(Instant::now());
            }
            if switched.is_some_and(|at| at.elapsed() > Duration::from_secs(6)) {
                println!("track 2 position after 6 s: {:?}", snapshot.position);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(switched.is_some(), "never switched to the second track");
    }
}
