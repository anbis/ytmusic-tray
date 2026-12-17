//! Three playlists of songs the owner has not liked yet, grown from the radios of liked songs and
//! kept on the Mac in `~/Library/Application Support/ytmusic-tray/generated.json` (design, "Generated
//! playlists"). Only song data is stored.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use crate::ytm::Track;

pub const PLAYLISTS: usize = 3;
pub const SEEDS: usize = 4;
pub const SIZE: usize = 25;

#[derive(Debug, Clone, PartialEq)]
pub struct Generated {
    pub title: String,
    pub tracks: Vec<Track>,
}

pub fn default_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/ytmusic-tray/generated.json"))
}

/// Three groups of liked songs, newest first: one from the newest likes, one from a third of the
/// way down, one from two thirds, so the playlists follow recent and older taste.
pub fn seed_groups(liked: &[Track]) -> Vec<Vec<Track>> {
    let available: Vec<&Track> = liked.iter().filter(|t| t.available).collect();
    let n = available.len();
    (0..PLAYLISTS)
        .map(|g| available.iter().skip(n * g / PLAYLISTS).take(SEEDS).map(|t| (*t).clone()).collect::<Vec<Track>>())
        .filter(|group| !group.is_empty())
        .collect()
}

/// Takes songs from the radios in turn, skipping anything in `taken` (liked songs, songs of earlier
/// playlists) and unavailable songs, until `SIZE`. Adds what it takes to `taken`.
pub fn merge(radios: &[Vec<Track>], taken: &mut HashSet<String>) -> Vec<Track> {
    let mut out = Vec::new();
    let longest = radios.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..longest {
        for radio in radios {
            if out.len() == SIZE {
                return out;
            }
            let Some(track) = radio.get(i) else { continue };
            if track.available && taken.insert(track.video_id.clone()) {
                out.push(track.clone());
            }
        }
    }
    out
}

/// "Схоже на A, B" after the first two distinct artists of the seeds.
pub fn title(seeds: &[Track]) -> String {
    let mut artists: Vec<&str> = Vec::new();
    for seed in seeds {
        let artist = seed.artists.split(", ").next().unwrap_or_default().trim();
        if !artist.is_empty() && !artists.contains(&artist) {
            artists.push(artist);
        }
    }
    match artists.as_slice() {
        [] => crate::i18n::t("Нові пісні для вас", "New songs for you").into(),
        [one] => crate::i18n::trf!("Схоже на {one}", "Like {one}"),
        [one, two, ..] => crate::i18n::trf!("Схоже на {one}, {two}", "Like {one}, {two}"),
    }
}

fn track_json(track: &Track) -> Value {
    json!({
        "video_id": track.video_id,
        "title": track.title,
        "artists": track.artists,
        "album": track.album,
        "duration_secs": track.duration.map(|d| d.as_secs()),
        "thumbnail": track.thumbnail,
    })
}

fn track_from(value: &Value) -> Option<Track> {
    Some(Track {
        video_id: value["video_id"].as_str()?.to_string(),
        title: value["title"].as_str()?.to_string(),
        artists: value["artists"].as_str().unwrap_or_default().to_string(),
        album: value["album"].as_str().map(str::to_string),
        duration: value["duration_secs"].as_u64().map(Duration::from_secs),
        thumbnail: value["thumbnail"].as_str().map(str::to_string),
        available: true,
        liked: false,
    })
}

pub fn save(path: &Path, playlists: &[Generated]) -> std::io::Result<()> {
    let value: Vec<Value> = playlists
        .iter()
        .map(|p| json!({"title": p.title, "tracks": p.tracks.iter().map(track_json).collect::<Vec<_>>()}))
        .collect();
    crate::private_fs::write(path, &serde_json::to_vec_pretty(&value)?)
}

/// `None` when the file is missing or unreadable.
pub fn load(path: &Path) -> Option<Vec<Generated>> {
    let value: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    value
        .as_array()?
        .iter()
        .map(|p| {
            Some(Generated {
                title: p["title"].as_str()?.to_string(),
                tracks: p["tracks"].as_array()?.iter().filter_map(track_from).collect(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::queue::tests::track;

    fn ids(tracks: &[Track]) -> Vec<&str> {
        tracks.iter().map(|t| t.video_id.as_str()).collect()
    }

    fn by(id: &str, artist: &str) -> Track {
        Track { artists: artist.into(), ..track(id) }
    }

    #[test]
    fn seed_groups_come_from_recent_middle_and_older_likes() {
        let liked: Vec<Track> = (0..30).map(|i| track(&format!("l{i}"))).collect();
        let groups = seed_groups(&liked);
        assert_eq!(groups.len(), 3);
        assert_eq!(ids(&groups[0]), vec!["l0", "l1", "l2", "l3"]);
        assert_eq!(ids(&groups[1]), vec!["l10", "l11", "l12", "l13"]);
        assert_eq!(ids(&groups[2]), vec!["l20", "l21", "l22", "l23"]);
    }

    #[test]
    fn few_likes_still_give_groups_and_no_likes_none() {
        let liked: Vec<Track> = (0..2).map(|i| track(&format!("l{i}"))).collect();
        assert!(!seed_groups(&liked).is_empty());
        assert!(seed_groups(&[]).is_empty());
    }

    #[test]
    fn merge_takes_in_turn_and_skips_liked_taken_and_unavailable() {
        let mut gone = track("gone");
        gone.available = false;
        let radios = vec![
            vec![track("seed1"), track("a1"), track("shared"), track("a2")],
            vec![track("seed2"), gone, track("shared"), track("b1")],
        ];
        let mut taken: HashSet<String> = ["seed1", "seed2"].map(String::from).into();
        let merged = merge(&radios, &mut taken);
        assert_eq!(ids(&merged), vec!["a1", "shared", "a2", "b1"]);
        assert!(taken.contains("b1"));
        let again = merge(&radios, &mut taken);
        assert!(again.is_empty(), "a later playlist gets none of the same songs");
    }

    #[test]
    fn merge_stops_at_the_playlist_size() {
        let radio: Vec<Track> = (0..60).map(|i| track(&format!("r{i}"))).collect();
        assert_eq!(merge(&[radio], &mut HashSet::new()).len(), SIZE);
    }

    #[test]
    fn titles_name_the_first_two_seed_artists() {
        assert_eq!(title(&[by("a", "Adele, Drake"), by("b", "Adele"), by("c", "Muse")]), "Схоже на Adele, Muse");
        assert_eq!(title(&[by("a", "Muse")]), "Схоже на Muse");
        assert_eq!(title(&[by("a", "")]), "Нові пісні для вас");
    }

    #[test]
    fn playlists_survive_a_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/generated.json");
        let playlists = vec![Generated { title: "Схоже на Muse".into(), tracks: vec![track("a"), track("b")] }];
        save(&path, &playlists).unwrap();
        assert_eq!(load(&path).unwrap(), playlists);
        assert!(load(&dir.path().join("missing.json")).is_none());
    }
}
