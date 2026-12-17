use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use super::StreamLink;

/// Links are dropped this long before YouTube's own expiry, so playback never starts on a link
/// about to die.
const MARGIN: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub struct LinkCache {
    links: HashMap<String, StreamLink>,
}

impl LinkCache {
    pub fn get(&mut self, video_id: &str, now: SystemTime) -> Option<StreamLink> {
        let link = self.links.get(video_id)?;
        if now + MARGIN >= link.expires_at {
            self.links.remove(video_id);
            return None;
        }
        Some(link.clone())
    }

    pub fn insert(&mut self, link: StreamLink) {
        self.links.insert(link.video_id.clone(), link);
    }

    pub fn remove(&mut self, video_id: &str) {
        self.links.remove(video_id);
    }

    pub fn contains(&mut self, video_id: &str, now: SystemTime) -> bool {
        self.get(video_id, now).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn link(id: &str, expires: u64) -> StreamLink {
        StreamLink {
            obtained_at: SystemTime::UNIX_EPOCH,
            video_id: id.into(),
            url: "u".into(),
            format_id: "774".into(),
            duration: None,
            expires_at: UNIX_EPOCH + Duration::from_secs(expires),
            headers: vec![],
        }
    }

    #[test]
    fn hit_miss_and_expiry_margin() {
        let at = |s: u64| UNIX_EPOCH + Duration::from_secs(s);
        let mut cache = LinkCache::default();
        assert!(cache.get("a", at(0)).is_none());
        cache.insert(link("a", 10_000));
        assert_eq!(cache.get("a", at(9_000)).unwrap().video_id, "a");
        assert!(cache.get("a", at(9_700)).is_none(), "inside the 5-minute margin");
        assert!(cache.get("a", at(0)).is_none(), "expired entries are removed");
    }
}
