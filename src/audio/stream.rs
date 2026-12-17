//! Streams a remote audio file into memory in 1 MiB ranged chunks (YouTube throttles unranged
//! requests) and exposes it as a blocking `Read + Seek` source for the decoder.

use std::collections::HashMap;
use std::future::Future;
use std::io::{self, Read, Seek, SeekFrom};
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use symphonia::core::io::MediaSource;
use tokio::sync::Notify;

pub const CHUNK: u64 = 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const RETRIES: usize = 3;
/// A freshly issued YouTube stream link answers 403 for about 3 s (measured 2026-12-16); until it
/// is this old, 403 means "not yet" and the same link is retried instead of renewed.
pub const LINK_WARMUP: Duration = Duration::from_secs(10);
const WARMUP_STEP: Duration = Duration::from_millis(250);

/// How long 403 is treated as "not yet": for the link given to `open`, and for a renewed link.
#[derive(Debug, Clone, Copy)]
pub struct Warmup {
    pub first: Duration,
    pub after_refresh: Duration,
}

impl Warmup {
    #[cfg(test)]
    pub const NONE: Warmup = Warmup { first: Duration::ZERO, after_refresh: Duration::ZERO };
}

/// Gets a fresh stream URL after YouTube rejected the current one (403). `None` gives up.
pub type Refresh = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<String>> + Send>> + Send + Sync>;

#[derive(Default)]
struct State {
    chunks: HashMap<u64, Vec<u8>>,
    total: Option<u64>,
    want: u64,
    failed: Option<String>,
    closed: bool,
}

struct Shared {
    state: Mutex<State>,
    ready: Condvar,
    wake_downloader: Notify,
}

impl Shared {
    fn chunk_count(total: u64) -> u64 {
        total.div_ceil(CHUNK)
    }

    /// The next chunk to fetch: the first missing one from `want` onward, then any earlier one.
    fn next_missing(state: &State) -> Option<u64> {
        let total = state.total?;
        let count = Self::chunk_count(total);
        (state.want..count).chain(0..state.want.min(count)).find(|i| !state.chunks.contains_key(i))
    }
}

pub struct StreamBuffer {
    shared: Arc<Shared>,
}

impl StreamBuffer {
    pub fn open(
        runtime: &tokio::runtime::Handle,
        client: reqwest::Client,
        url: String,
        headers: Vec<(String, String)>,
        warmup: Warmup,
        refresh: Refresh,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            ready: Condvar::new(),
            wake_downloader: Notify::new(),
        });
        runtime.spawn(download(shared.clone(), client, url, headers, warmup, refresh));
        Self { shared }
    }

    pub fn reader(&self) -> StreamReader {
        StreamReader { shared: self.shared.clone(), pos: 0 }
    }

    /// The reason the download gave up, if it did.
    pub fn failed(&self) -> Option<String> {
        self.shared.state.lock().unwrap().failed.clone()
    }

    #[cfg(test)]
    /// Blocks until the total length is known (first chunk arrived) or the download failed.
    pub fn wait_ready(&self) -> Result<u64, String> {
        let state = self.shared.state.lock().unwrap();
        let (state, _) = self
            .shared
            .ready
            .wait_timeout_while(state, READ_TIMEOUT, |s| s.total.is_none() && s.failed.is_none())
            .unwrap();
        match (&state.failed, state.total) {
            (Some(error), _) => Err(error.clone()),
            (None, Some(total)) => Ok(total),
            (None, None) => Err(crate::i18n::t("аудіо не надійшло вчасно", "audio did not arrive in time").into()),
        }
    }
}

impl Drop for StreamBuffer {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap().closed = true;
        self.shared.wake_downloader.notify_one();
        self.shared.ready.notify_all();
    }
}

enum Fetch {
    Data { bytes: Vec<u8>, total: u64 },
    Forbidden,
    Error(String),
}

async fn fetch(client: &reqwest::Client, url: &str, headers: &[(String, String)], index: u64, total: Option<u64>) -> Fetch {
    let start = index * CHUNK;
    let mut end = start + CHUNK - 1;
    if let Some(total) = total {
        end = end.min(total - 1);
    }
    let mut request = client.get(url).header("Range", format!("bytes={start}-{end}"));
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let response = match request.send().await {
        Ok(r) => r,
        Err(e) => return Fetch::Error(e.without_url().to_string()),
    };
    let status = response.status().as_u16();
    if status == 403 {
        return Fetch::Forbidden;
    }
    if status != 206 && status != 200 {
        return Fetch::Error(format!("HTTP {status}"));
    }
    let total = response
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.parse().ok())
        .or(response.content_length());
    match (response.bytes().await, total) {
        (Ok(bytes), Some(total)) => Fetch::Data { bytes: bytes.to_vec(), total },
        (Ok(_), None) => Fetch::Error("no content length".into()),
        (Err(e), _) => Fetch::Error(e.without_url().to_string()),
    }
}

async fn download(
    shared: Arc<Shared>,
    client: reqwest::Client,
    mut url: String,
    headers: Vec<(String, String)>,
    warmup: Warmup,
    refresh: Refresh,
) {
    let mut warm_until = tokio::time::Instant::now() + warmup.first;
    let mut refreshed = false;
    let mut failures = 0;
    loop {
        let (index, total) = {
            let state = shared.state.lock().unwrap();
            if state.closed || state.failed.is_some() {
                return;
            }
            match state.total {
                None => (0, None),
                Some(total) => match Shared::next_missing(&state) {
                    Some(index) => (index, Some(total)),
                    None => return,
                },
            }
        };
        match fetch(&client, &url, &headers, index, total).await {
            Fetch::Data { bytes, total } => {
                failures = 0;
                let mut state = shared.state.lock().unwrap();
                state.total = Some(total);
                state.chunks.insert(index, bytes);
                shared.ready.notify_all();
            }
            Fetch::Forbidden if tokio::time::Instant::now() < warm_until => {
                tokio::time::sleep(WARMUP_STEP).await;
            }
            Fetch::Forbidden if !refreshed => {
                refreshed = true;
                match refresh().await {
                    Some(fresh) => {
                        url = fresh;
                        warm_until = tokio::time::Instant::now() + warmup.after_refresh;
                    }
                    None => return fail(&shared, "stream link expired and could not be renewed"),
                }
            }
            Fetch::Forbidden => return fail(&shared, crate::i18n::t("посилання на потік відхилено двічі", "the stream link was refused twice")),
            Fetch::Error(error) => {
                failures += 1;
                if failures >= RETRIES {
                    return fail(&shared, &error);
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
        }
    }
}

fn fail(shared: &Shared, error: &str) {
    shared.state.lock().unwrap().failed = Some(error.to_string());
    shared.ready.notify_all();
}

/// Blocking reader over a `StreamBuffer`; used by the decoder on the audio thread.
pub struct StreamReader {
    shared: Arc<Shared>,
    pos: u64,
}

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let index = self.pos / CHUNK;
        let mut state = self.shared.state.lock().unwrap();
        loop {
            if let Some(error) = &state.failed {
                return Err(io::Error::other(error.clone()));
            }
            if state.closed {
                return Err(io::Error::other("stream closed"));
            }
            if let Some(total) = state.total {
                if self.pos >= total {
                    return Ok(0);
                }
                if let Some(chunk) = state.chunks.get(&index) {
                    let offset = (self.pos - index * CHUNK) as usize;
                    let n = buf.len().min(chunk.len() - offset);
                    buf[..n].copy_from_slice(&chunk[offset..offset + n]);
                    self.pos += n as u64;
                    return Ok(n);
                }
            }
            if state.want != index {
                state.want = index;
                self.shared.wake_downloader.notify_one();
            }
            let waited = std::time::Instant::now();
            let (next, timeout) = self.shared.ready.wait_timeout(state, READ_TIMEOUT).unwrap();
            if waited.elapsed() > Duration::from_millis(50) {
                crate::trace::trace!("audio read waited {} ms for chunk {index}", waited.elapsed().as_millis());
            }
            if timeout.timed_out() {
                return Err(io::Error::new(io::ErrorKind::TimedOut, crate::i18n::t("завантаження аудіо зупинилось", "audio download stalled")));
            }
            state = next;
        }
    }
}

impl Seek for StreamReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let total = self.shared.state.lock().unwrap().total.unwrap_or(0) as i64;
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => total + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = target as u64;
        let index = self.pos / CHUNK;
        let mut state = self.shared.state.lock().unwrap();
        if state.want != index {
            state.want = index;
            self.shared.wake_downloader.notify_one();
        }
        Ok(self.pos)
    }
}

impl MediaSource for StreamReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.shared.state.lock().unwrap().total
    }
}

#[cfg(test)]
pub(crate) mod test_server {
    //! A tiny HTTP server with Range support, optionally answering 403 a few times first.

    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub struct Server {
        pub base: String,
    }

    pub fn serve(body: Vec<u8>, forbidden: usize) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let left = Arc::new(AtomicUsize::new(forbidden));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut range = None;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 2 {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        let (a, b) = v.trim().split_once('-').unwrap();
                        range = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()));
                    }
                    line.clear();
                }
                let mut stream = stream;
                if left.load(Ordering::SeqCst) > 0 {
                    left.fetch_sub(1, Ordering::SeqCst);
                    let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                    continue;
                }
                let (a, b) = range.unwrap_or((0, body.len() - 1));
                let b = b.min(body.len() - 1);
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\ncontent-range: bytes {a}-{b}/{}\r\nconnection: close\r\n\r\n",
                    b - a + 1,
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body[a..=b]);
            }
        });
        Server { base }
    }
}

#[cfg(test)]
mod tests {
    use super::test_server::serve;
    use super::*;

    fn body(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    fn no_refresh() -> Refresh {
        Arc::new(|| Box::pin(async { None }))
    }

    fn open(rt: &tokio::runtime::Runtime, url: String, refresh: Refresh) -> StreamBuffer {
        StreamBuffer::open(rt.handle(), reqwest::Client::new(), url, vec![], Warmup::NONE, refresh)
    }

    #[test]
    fn reads_sequentially_across_chunks() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let data = body((CHUNK as usize) * 2 + 1234);
        let server = serve(data.clone(), 0);
        let buffer = open(&rt, format!("{}/a", server.base), no_refresh());
        assert_eq!(buffer.wait_ready().unwrap(), data.len() as u64);
        let mut out = Vec::new();
        buffer.reader().read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
    }

    #[test]
    fn seeks_forward_past_downloaded_data_and_back() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let data = body((CHUNK as usize) * 4);
        let server = serve(data.clone(), 0);
        let buffer = open(&rt, format!("{}/a", server.base), no_refresh());
        buffer.wait_ready().unwrap();
        let mut reader = buffer.reader();
        let mut byte = [0u8; 16];
        let far = CHUNK * 3 + 77;
        reader.seek(SeekFrom::Start(far)).unwrap();
        reader.read_exact(&mut byte).unwrap();
        assert_eq!(&byte[..], &data[far as usize..far as usize + 16]);
        reader.seek(SeekFrom::Start(5)).unwrap();
        reader.read_exact(&mut byte).unwrap();
        assert_eq!(&byte[..], &data[5..21]);
    }

    #[test]
    fn forbidden_once_refreshes_link_and_continues() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let data = body(CHUNK as usize + 10);
        let server = serve(data.clone(), 1);
        let fresh = format!("{}/fresh", server.base);
        let refreshes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let r = refreshes.clone();
        let refresh: Refresh = Arc::new(move || {
            r.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let url = fresh.clone();
            Box::pin(async move { Some(url) })
        });
        let buffer = open(&rt, format!("{}/old", server.base), refresh);
        let mut out = Vec::new();
        buffer.reader().read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
        assert_eq!(refreshes.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn young_link_forbidden_is_retried_without_renewing() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let data = body(5000);
        let server = serve(data.clone(), 2);
        let refresh: Refresh = Arc::new(|| panic!("a young link must not be renewed"));
        let buffer = StreamBuffer::open(rt.handle(), reqwest::Client::new(), format!("{}/a", server.base), vec![], Warmup { first: Duration::from_secs(5), after_refresh: Duration::ZERO }, refresh);
        let mut out = Vec::new();
        buffer.reader().read_to_end(&mut out).unwrap();
        assert_eq!(out, data);
    }

    #[test]
    fn forbidden_twice_fails_the_reader() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let server = serve(body(1000), usize::MAX);
        let fresh = format!("{}/fresh", server.base);
        let refresh: Refresh = Arc::new(move || {
            let url = fresh.clone();
            Box::pin(async move { Some(url) })
        });
        let buffer = open(&rt, format!("{}/old", server.base), refresh);
        assert!(buffer.wait_ready().is_err());
        let mut out = Vec::new();
        assert!(buffer.reader().read_to_end(&mut out).is_err());
    }
}
