//! Prepares stream links in the background, one yt-dlp run at a time, so a click on a prepared
//! track starts within the spec's 2 seconds. User-initiated plays do not go through this queue.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::sync::Notify;

use super::{ExtractError, LinkCache, StreamLink};

pub type ExtractFuture = Pin<Box<dyn Future<Output = Result<StreamLink, ExtractError>> + Send>>;

pub trait Extractor: Send + Sync + 'static {
    fn extract(&self, video_id: String) -> ExtractFuture;
}

impl<F> Extractor for F
where
    F: Fn(String) -> ExtractFuture + Send + Sync + 'static,
{
    fn extract(&self, video_id: String) -> ExtractFuture {
        self(video_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    /// The next track in the queue.
    High,
    /// The first tracks of a list the user just opened.
    Low,
}

struct Inner {
    queue: Mutex<VecDeque<(Priority, String)>>,
    notify: Notify,
    cache: Arc<Mutex<LinkCache>>,
    extractor: Arc<dyn Extractor>,
}

#[derive(Clone)]
pub struct Prefetcher {
    inner: Arc<Inner>,
}

impl Prefetcher {
    pub fn new(cache: Arc<Mutex<LinkCache>>, extractor: Arc<dyn Extractor>) -> Self {
        Self {
            inner: Arc::new(Inner { queue: Mutex::default(), notify: Notify::new(), cache, extractor }),
        }
    }

    /// Starts the single worker. Separate from `new` so tests can queue work before it runs.
    pub fn start(&self, runtime: &tokio::runtime::Handle) {
        let inner = self.inner.clone();
        runtime.spawn(async move {
            loop {
                let next = inner.queue.lock().unwrap().pop_front();
                let Some((_, video_id)) = next else {
                    inner.notify.notified().await;
                    continue;
                };
                if inner.cache.lock().unwrap().contains(&video_id, SystemTime::now()) {
                    continue;
                }
                if let Ok(link) = inner.extractor.extract(video_id).await {
                    inner.cache.lock().unwrap().insert(link);
                }
            }
        });
    }

    /// Queues `video_id` unless it is already cached or queued. High priority goes to the front.
    pub fn enqueue(&self, video_id: &str, priority: Priority) {
        if self.inner.cache.lock().unwrap().contains(video_id, SystemTime::now()) {
            return;
        }
        let mut queue = self.inner.queue.lock().unwrap();
        if let Some(pos) = queue.iter().position(|(_, id)| id == video_id) {
            if priority == Priority::High {
                queue.remove(pos);
            } else {
                return;
            }
        }
        match priority {
            Priority::High => queue.push_front((priority, video_id.to_string())),
            Priority::Low => queue.push_back((priority, video_id.to_string())),
        }
        drop(queue);
        self.inner.notify.notify_one();
    }

    /// Forgets low-priority work, e.g. when the user opens another list.
    pub fn clear_low(&self) {
        self.inner.queue.lock().unwrap().retain(|(p, _)| *p == Priority::High);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, UNIX_EPOCH};

    struct Recorder {
        order: Mutex<Vec<String>>,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
    }

    fn fake(recorder: Arc<Recorder>) -> Arc<dyn Extractor> {
        Arc::new(move |id: String| -> ExtractFuture {
            let r = recorder.clone();
            Box::pin(async move {
                let now = r.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                r.max_in_flight.fetch_max(now, Ordering::SeqCst);
                r.order.lock().unwrap().push(id.clone());
                tokio::time::sleep(Duration::from_millis(20)).await;
                r.in_flight.fetch_sub(1, Ordering::SeqCst);
                Ok(StreamLink {
                    obtained_at: SystemTime::UNIX_EPOCH,
                    video_id: id,
                    url: "u".into(),
                    format_id: "774".into(),
                    duration: None,
                    expires_at: UNIX_EPOCH + Duration::from_secs(u32::MAX as u64),
                    headers: vec![],
                })
            })
        })
    }

    #[test]
    fn high_priority_first_one_at_a_time_and_cached() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let recorder = Arc::new(Recorder {
            order: Mutex::default(),
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
        });
        let cache = Arc::new(Mutex::new(LinkCache::default()));
        let prefetcher = Prefetcher::new(cache.clone(), fake(recorder.clone()));
        prefetcher.enqueue("a", Priority::Low);
        prefetcher.enqueue("b", Priority::Low);
        prefetcher.enqueue("a", Priority::Low);
        prefetcher.enqueue("next", Priority::High);
        prefetcher.start(rt.handle());
        std::thread::sleep(Duration::from_millis(300));

        assert_eq!(*recorder.order.lock().unwrap(), vec!["next", "a", "b"]);
        assert_eq!(recorder.max_in_flight.load(Ordering::SeqCst), 1);
        assert!(cache.lock().unwrap().contains("b", SystemTime::now()));

        prefetcher.enqueue("b", Priority::High);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(recorder.order.lock().unwrap().len(), 3, "cached links are not fetched again");
    }

    #[test]
    fn clear_low_keeps_high() {
        let cache = Arc::new(Mutex::new(LinkCache::default()));
        let recorder = Arc::new(Recorder {
            order: Mutex::default(),
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
        });
        let prefetcher = Prefetcher::new(cache, fake(recorder));
        prefetcher.enqueue("a", Priority::Low);
        prefetcher.enqueue("n", Priority::High);
        prefetcher.clear_low();
        let queue = prefetcher.inner.queue.lock().unwrap();
        assert_eq!(queue.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>(), vec!["n"]);
    }
}
