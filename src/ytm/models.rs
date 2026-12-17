use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artists: String,
    pub album: Option<String>,
    pub duration: Option<Duration>,
    pub thumbnail: Option<String>,
    pub available: bool,
    /// Liked on the account, as the list that gave the track said; `false` when it did not say.
    pub liked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    /// Browse id including the `VL` prefix, e.g. `VLPL...`.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail: Option<String>,
    /// A list of podcast episodes ("New Episodes", "Episodes for later") rather than songs.
    pub podcast: bool,
}

/// A shelf of the home page that holds playlists, such as "Mixed for you".
#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    pub title: String,
    pub playlists: Vec<Playlist>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum YtmError {
    #[error("{}", crate::i18n::t("вихід з акаунта", "signed out"))]
    SignedOut,
    #[error("{what}: {0}", what = crate::i18n::t("помилка мережі", "network error"))]
    Network(String),
    #[error("{what} HTTP {0}: {1}", what = crate::i18n::t("YouTube відповів", "YouTube answered"))]
    Http(u16, String),
    #[error("{what}: {0}", what = crate::i18n::t("не вдалося розібрати відповідь YouTube", "could not read YouTube's answer"))]
    Parse(String),
}

/// Parses "3:24" or "1:02:03".
/// Spoken durations such as "1 hr 29 min" or "45 min" (podcast episodes).
pub fn parse_spoken_duration(text: &str) -> Option<Duration> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() || words.len() % 2 != 0 {
        return None;
    }
    let mut seconds = 0;
    for pair in words.chunks(2) {
        let amount: u64 = pair[0].parse().ok()?;
        let unit = match pair[1] {
            "hr" | "hrs" | "hour" | "hours" => 3600,
            "min" | "mins" | "minute" | "minutes" => 60,
            "sec" | "secs" | "second" | "seconds" => 1,
            _ => return None,
        };
        seconds += amount * unit;
    }
    Some(Duration::from_secs(seconds))
}

pub fn parse_duration(text: &str) -> Option<Duration> {
    let parts: Vec<u64> = text.trim().split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    Some(Duration::from_secs(parts.iter().fold(0, |acc, p| acc * 60 + p)))
}
