//! The app's own record of likes: one JSON line per like or unlike, appended to
//! `~/Library/Application Support/ytmusic-tray/likes.jsonl`. It holds song data only, never the session.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::ytm::Track;

pub fn default_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/ytmusic-tray/likes.jsonl"))
}

pub fn append(path: &Path, track: &Track, liked: bool) -> std::io::Result<()> {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let line = json!({
        "action": if liked { "liked" } else { "unliked" },
        "video_id": track.video_id,
        "title": track.title,
        "artists": track.artists,
        "at_unix": at,
    });
    let mut file = crate::private_fs::append(path)?;
    writeln!(file, "{line}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::queue::tests::track;

    #[test]
    fn likes_and_unlikes_are_appended_as_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/likes.jsonl");
        append(&path, &track("a"), true).unwrap();
        append(&path, &track("a"), false).unwrap();
        let lines: Vec<serde_json::Value> = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["action"], "liked");
        assert_eq!(lines[1]["action"], "unliked");
        assert_eq!(lines[0]["video_id"], "a");
        assert_eq!(lines[0]["title"], "Title a");
        assert!(lines[0]["at_unix"].as_u64().unwrap() > 0);
    }
}
