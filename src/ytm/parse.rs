//! Pure parsers over InnerTube JSON. They look for renderers anywhere in the tree instead of
//! following exact paths, so small layout changes on YouTube's side do not break them.

use serde_json::Value;

use super::models::{Page, Playlist, Shelf, Track, YtmError, parse_duration, parse_spoken_duration};

const SEPARATOR: &str = " • ";
const GREY_OUT: &str = "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT";
/// "New Episodes", the podcast auto playlist (`VLRDPN…`), and "Episodes for later".
const PODCAST_AUTO_PLAYLIST: &str = "VLRDPN";
const SAVED_EPISODES: &str = "VLSE";
/// Liked songs have their own tab.
const LIKED_SONGS_ID: &str = "VLLM";

fn is_podcast_list(id: &str) -> bool {
    id == SAVED_EPISODES || id.starts_with(PODCAST_AUTO_PLAYLIST)
}

/// Every value stored under `key`, depth first, in document order.
fn find_all<'a>(node: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match node {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key {
                    out.push(v);
                }
                find_all(v, key, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| find_all(v, key, out)),
        _ => {}
    }
}

fn all<'a>(node: &'a Value, key: &str) -> Vec<&'a Value> {
    let mut out = Vec::new();
    find_all(node, key, &mut out);
    out
}

#[cfg(test)]
pub fn runs_text_pub(text: &Value) -> String {
    runs_text(text)
}

fn runs_text(text: &Value) -> String {
    match text.get("runs").and_then(Value::as_array) {
        Some(runs) => runs.iter().filter_map(|r| r["text"].as_str()).collect(),
        None => text["simpleText"].as_str().unwrap_or_default().to_string(),
    }
}

fn first_thumbnail(node: &Value) -> Option<String> {
    all(node, "thumbnails")
        .first()
        .and_then(|t| t.as_array())
        .and_then(|t| t.first())
        .and_then(|t| t["url"].as_str())
        .map(str::to_string)
}

fn is_count(segment: &str) -> bool {
    ["plays", "views", "likes"].iter().any(|w| segment.ends_with(w))
}

/// Splits byline columns into (artists, album, duration), skipping play/view counts.
fn byline(segments: impl IntoIterator<Item = String>) -> (String, Option<String>, Option<std::time::Duration>) {
    let mut duration = None;
    let mut rest = Vec::new();
    for segment in segments {
        for part in segment.split(SEPARATOR).map(str::trim).filter(|p| !p.is_empty()) {
            if let Some(d) = parse_duration(part) {
                duration = Some(d);
            } else if !is_count(part) && part != "Song" && part != "Video" {
                rest.push(part.to_string());
            }
        }
    }
    let mut rest = rest.into_iter();
    (rest.next().unwrap_or_default(), rest.next(), duration)
}

/// `true` when YouTube says the request was not signed in.
pub fn signed_out(response: &Value) -> bool {
    all(&response["responseContext"], "params").iter().any(|params| {
        params.as_array().is_some_and(|ps| {
            ps.iter().any(|p| p["key"] == "logged_in" && p["value"] == "0")
        })
    })
}

/// A podcast episode row of "New Episodes": title, show and a spoken duration.
fn episode(item: &Value) -> Option<Track> {
    let video_id = item["onTap"]["watchEndpoint"]["videoId"].as_str()?.to_string();
    let duration = runs_text(&item["playbackProgress"]["musicPlaybackProgressRenderer"]["durationText"])
        .split(SEPARATOR)
        .find_map(|part| parse_spoken_duration(part.trim()));
    Some(Track {
        video_id,
        title: runs_text(&item["title"]),
        artists: runs_text(&item["secondTitle"]),
        album: None,
        duration,
        thumbnail: first_thumbnail(&item["thumbnail"]),
        available: true,
        liked: is_liked(item),
    })
}

/// The like button of a list item says `LIKE` when the song is liked on the account.
fn is_liked(item: &Value) -> bool {
    all(item, "likeButtonRenderer").iter().any(|b| b["likeStatus"] == "LIKE")
}

fn list_item(item: &Value) -> Option<Track> {
    let columns: Vec<String> = item["flexColumns"]
        .as_array()?
        .iter()
        .map(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
        .collect();
    let first_run_id = all(&item["flexColumns"], "watchEndpoint")
        .first()
        .and_then(|w| w["videoId"].as_str());
    let video_id = item["playlistItemData"]["videoId"].as_str().or(first_run_id)?.to_string();
    let fixed = item["fixedColumns"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| runs_text(&c["musicResponsiveListItemFixedColumnRenderer"]["text"]));
    let (artists, album, duration) = byline(columns.iter().skip(1).cloned().chain(fixed));
    Some(Track {
        video_id,
        title: columns.first().cloned().unwrap_or_default(),
        artists,
        album,
        duration,
        thumbnail: first_thumbnail(&item["thumbnail"]),
        available: item["musicItemRendererDisplayPolicy"] != GREY_OUT,
        liked: is_liked(item),
    })
}

fn continuation_token(response: &Value) -> Option<String> {
    all(response, "continuationCommand")
        .iter()
        .find_map(|c| c["token"].as_str())
        .map(str::to_string)
}

/// One page of the home feed (first page or continuation): its shelves that hold playlists, with
/// only the playlist items kept, and the token of the next page.
pub fn home_shelves(response: &Value) -> Result<Page<Shelf>, YtmError> {
    if response.get("contents").is_none() && response.get("continuationContents").is_none() {
        return Err(YtmError::Parse("home response has no contents".into()));
    }
    let items = all(response, "musicCarouselShelfRenderer")
        .into_iter()
        .filter_map(|shelf| {
            let playlists: Vec<Playlist> = shelf["contents"]
                .as_array()?
                .iter()
                .filter_map(|item| home_playlist(&item["musicTwoRowItemRenderer"]))
                .collect();
            (!playlists.is_empty()).then(|| Shelf {
                title: runs_text(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"]),
                playlists,
            })
        })
        .collect();
    let continuation = all(response, "nextContinuationData")
        .first()
        .and_then(|c| c["continuation"].as_str())
        .map(str::to_string);
    Ok(Page { items, continuation })
}

fn home_playlist(item: &Value) -> Option<Playlist> {
    let id = item["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
    if !id.starts_with("VL") || id == LIKED_SONGS_ID {
        return None;
    }
    Some(Playlist {
        id: id.to_string(),
        title: runs_text(&item["title"]),
        subtitle: runs_text(&item["subtitle"]),
        thumbnail: first_thumbnail(&item["thumbnailRenderer"]),
        podcast: is_podcast_list(id),
    })
}

/// A playlist page (first page or continuation) or the liked songs list.
pub fn tracks_page(response: &Value) -> Result<Page<Track>, YtmError> {
    if response.get("contents").is_none() && response.get("onResponseReceivedActions").is_none() {
        return Err(YtmError::Parse("playlist response has no contents".into()));
    }
    let mut items: Vec<Track> = all(response, "musicResponsiveListItemRenderer").into_iter().filter_map(list_item).collect();
    items.extend(all(response, "musicMultiRowListItemRenderer").into_iter().filter_map(episode));
    Ok(Page { items, continuation: continuation_token(response) })
}

pub fn search_songs(response: &Value) -> Result<Vec<Track>, YtmError> {
    if response.get("contents").is_none() {
        return Err(YtmError::Parse("search response has no contents".into()));
    }
    Ok(all(response, "musicShelfRenderer")
        .into_iter()
        .flat_map(|shelf| all(shelf, "musicResponsiveListItemRenderer"))
        .filter_map(list_item)
        .collect())
}

fn panel_item(item: &Value) -> Option<Track> {
    let video_id = item["videoId"].as_str()?.to_string();
    let (artists, album, _) = byline([runs_text(&item["longBylineText"])]);
    Some(Track {
        video_id,
        title: runs_text(&item["title"]),
        artists,
        album,
        duration: parse_duration(&runs_text(&item["lengthText"])),
        thumbnail: first_thumbnail(&item["thumbnail"]),
        available: item.get("unplayableText").is_none(),
        liked: is_liked(item),
    })
}

/// Radio continuation from the `next` endpoint. The seed track comes first.
pub fn radio(response: &Value) -> Result<Vec<Track>, YtmError> {
    let panels = all(response, "playlistPanelRenderer");
    let panel = panels.first().ok_or_else(|| YtmError::Parse("radio response has no queue".into()))?;
    Ok(all(panel, "playlistPanelVideoRenderer").into_iter().filter_map(panel_item).collect())
}

pub fn library_playlists(response: &Value) -> Result<Vec<Playlist>, YtmError> {
    if response.get("contents").is_none() {
        return Err(YtmError::Parse("library response has no contents".into()));
    }
    Ok(all(response, "musicTwoRowItemRenderer")
        .into_iter()
        .filter_map(|item| {
            let id = item["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
            if !id.starts_with("VL") || id == LIKED_SONGS_ID {
                return None;
            }
            Some(Playlist {
                id: id.to_string(),
                title: runs_text(&item["title"]),
                subtitle: runs_text(&item["subtitle"]),
                thumbnail: first_thumbnail(&item["thumbnailRenderer"]),
                podcast: is_podcast_list(id),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn search_lists_songs_with_artist_album_duration() {
        let tracks = search_songs(&fixture("search_songs.json")).unwrap();
        assert_eq!(tracks.len(), 20);
        let first = &tracks[0];
        assert_eq!(first.video_id, "khnokW3Mw24");
        assert_eq!(first.title, "Instant Crush (feat. Julian Casablancas)");
        assert_eq!(first.artists, "Daft Punk & Julian Casablancas");
        assert_eq!(first.album.as_deref(), Some("Random Access Memories"));
        assert_eq!(first.duration, Some(Duration::from_secs(5 * 60 + 38)));
        assert!(first.thumbnail.as_deref().unwrap().starts_with("https://"));
        assert!(first.available);
    }

    #[test]
    fn empty_search_is_empty_not_an_error() {
        assert!(search_songs(&fixture("search_empty.json")).unwrap().is_empty());
    }

    #[test]
    fn playlist_page_has_tracks_and_continuation() {
        let page = tracks_page(&fixture("playlist_page.json")).unwrap();
        assert_eq!(page.items.len(), 100);
        assert!(page.continuation.is_some());
        let first = &page.items[0];
        assert_eq!(first.video_id, "6xzN8Nt0Pok");
        assert_eq!(first.title, "I Wanna Dance with Somebody (Who Loves Me)");
        assert_eq!(first.artists, "Whitney Houston");
        assert_eq!(first.album.as_deref(), Some("Whitney"));
        assert_eq!(first.duration, Some(Duration::from_secs(4 * 60 + 52)));
    }

    #[test]
    fn greyed_out_tracks_are_unavailable() {
        let page = tracks_page(&fixture("playlist_page.json")).unwrap();
        let greyed: Vec<_> = page.items.iter().filter(|t| !t.available).collect();
        assert_eq!(greyed.len(), 1);
        assert_eq!(greyed[0].title, "Hotline Bling");
    }

    #[test]
    fn continuation_page_parses() {
        let page = tracks_page(&fixture("playlist_continuation.json")).unwrap();
        assert_eq!(page.items.len(), 100);
        assert!(page.continuation.is_some());
    }

    #[test]
    fn radio_starts_with_seed_and_has_durations() {
        let tracks = radio(&fixture("radio.json")).unwrap();
        assert_eq!(tracks.len(), 50);
        assert_eq!(tracks[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(tracks[1].title, "Together Forever (2022 Remaster)");
        assert_eq!(tracks[1].artists, "Rick Astley");
        assert_eq!(tracks[1].duration, Some(Duration::from_secs(3 * 60 + 24)));
    }

    #[test]
    fn signed_out_response_is_detected() {
        assert!(signed_out(&fixture("library_signed_out.json")));
        assert!(library_playlists(&fixture("library_signed_out.json")).unwrap().is_empty());
    }

    #[test]
    fn response_without_contents_is_a_parse_error() {
        let mut broken = fixture("playlist_page.json");
        broken.as_object_mut().unwrap().remove("contents");
        assert!(matches!(tracks_page(&broken), Err(YtmError::Parse(_))));
        assert!(matches!(search_songs(&Value::Null), Err(YtmError::Parse(_))));
        assert!(matches!(radio(&serde_json::json!({})), Err(YtmError::Parse(_))));
    }

    #[test]
    fn library_skips_liked_and_non_playlists() {
        let response = serde_json::json!({"contents": {"items": [
            {"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "New playlist"}]},
                "navigationEndpoint": {"createPlaylistEndpoint": {}}}},
            {"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Liked Music"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLLM"}}}},
            {"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Road trip"}]},
                "subtitle": {"runs": [{"text": "Playlist"}, {"text": " • "}, {"text": "42 tracks"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPLabc"}},
                "thumbnailRenderer": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://t/1"}]}}}}}
        ]}});
        let playlists = library_playlists(&response).unwrap();
        assert_eq!(playlists, vec![Playlist {
            id: "VLPLabc".into(),
            title: "Road trip".into(),
            subtitle: "Playlist • 42 tracks".into(),
            thumbnail: Some("https://t/1".into()),
            podcast: false,
        }]);
    }

    #[test]
    fn owner_liked_songs_parse_as_a_tracks_page() {
        let page = tracks_page(&fixture("liked_songs.json")).unwrap();
        assert!(page.items.len() >= 50, "got {}", page.items.len());
        assert!(page.items.iter().all(|t| !t.video_id.is_empty() && !t.title.is_empty()));
        assert!(page.items.iter().filter(|t| t.duration.is_some()).count() * 10 >= page.items.len() * 9);
    }

    #[test]
    fn podcast_lists_are_marked_and_liked_songs_left_out() {
        let item = |id: &str| serde_json::json!({"musicTwoRowItemRenderer": {"navigationEndpoint": {"browseEndpoint": {"browseId": id}}, "title": {"runs": [{"text": id}]}}});
        let response = serde_json::json!({"contents": [item("VLLM"), item("VLRDPNabc"), item("VLSE"), item("VLPLabc")]});
        let lists: Vec<(String, bool)> = library_playlists(&response).unwrap().into_iter().map(|p| (p.id, p.podcast)).collect();
        assert_eq!(lists, vec![("VLRDPNabc".into(), true), ("VLSE".into(), true), ("VLPLabc".into(), false)]);
    }

    #[test]
    fn owner_podcast_lists_are_found_in_the_library() {
        let lists = library_playlists(&fixture("library_playlists.json")).unwrap();
        let podcasts: Vec<&str> = lists.iter().filter(|p| p.podcast).map(|p| p.id.as_str()).collect();
        assert!(podcasts.iter().any(|id| id.starts_with("VLRDPN")), "{podcasts:?}");
        assert!(podcasts.contains(&"VLSE"), "{podcasts:?}");
        assert!(lists.iter().all(|p| p.id != "VLLM" && !p.title.is_empty()));
    }

    #[test]
    fn owner_new_episodes_parse_as_tracks() {
        let page = tracks_page(&fixture("podcast_new_episodes.json")).unwrap();
        assert_eq!(page.items.len(), 8);
        assert!(page.items.iter().all(|t| !t.video_id.is_empty() && !t.title.is_empty() && !t.artists.is_empty()));
        assert!(page.items.iter().all(|t| t.duration.is_some_and(|d| d.as_secs() > 0)));
    }

    #[test]
    fn owner_saved_episodes_parse_as_tracks() {
        let page = tracks_page(&fixture("podcast_saved_episodes.json")).unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].duration, Some(Duration::from_secs(5339)));
    }

    #[test]
    fn home_keeps_only_playlist_items_and_shelves_that_have_them() {
        let two = |nav: serde_json::Value| serde_json::json!({"musicTwoRowItemRenderer": {"navigationEndpoint": nav, "title": {"runs": [{"text": "x"}]}}});
        let response = serde_json::json!({"contents": [
            {"musicCarouselShelfRenderer": {
                "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": "Mixed for you"}]}}},
                "contents": [
                    two(serde_json::json!({"browseEndpoint": {"browseId": "VLRDTMAKmix"}})),
                    two(serde_json::json!({"browseEndpoint": {"browseId": "MPREalbum"}})),
                    two(serde_json::json!({"watchEndpoint": {"videoId": "v", "playlistId": "RDx"}})),
                    {"musicResponsiveListItemRenderer": {}}
                ]}},
            {"musicCarouselShelfRenderer": {
                "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": "Albums"}]}}},
                "contents": [two(serde_json::json!({"browseEndpoint": {"browseId": "MPREother"}}))]}}
        ], "continuations": [{"nextContinuationData": {"continuation": "next"}}]});
        let page = home_shelves(&response).unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].title, "Mixed for you");
        let ids: Vec<&str> = page.items[0].playlists.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["VLRDTMAKmix"]);
        assert_eq!(page.continuation.as_deref(), Some("next"));
    }

    #[test]
    fn owner_home_pages_give_playlist_shelves() {
        let pages: Vec<Page<Shelf>> = (0..4).map(|n| home_shelves(&fixture(&format!("home_{n}.json"))).unwrap()).collect();
        assert!(pages[..3].iter().all(|p| p.continuation.is_some()));
        let shelves: Vec<&Shelf> = pages.iter().flat_map(|p| &p.items).collect();
        assert!(shelves.len() >= 5, "got {}", shelves.len());
        let playlists: Vec<&Playlist> = shelves.iter().flat_map(|s| &s.playlists).collect();
        assert!(playlists.iter().all(|p| p.id.starts_with("VL") && !p.title.is_empty() && p.thumbnail.is_some()));
        assert!(playlists.iter().filter(|p| p.id.starts_with("VLRDTMAK")).count() >= 8);
        assert!(shelves.iter().all(|s| !s.title.is_empty()));
    }

    #[test]
    fn like_status_comes_from_the_like_button() {
        let item = |status: &str| serde_json::json!({"musicResponsiveListItemRenderer": {
            "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Song"}]}}}],
            "playlistItemData": {"videoId": status},
            "menu": {"menuRenderer": {"topLevelButtons": [{"likeButtonRenderer": {"likeStatus": status}}]}}
        }});
        let page = tracks_page(&serde_json::json!({"contents": [item("LIKE"), item("INDIFFERENT")]})).unwrap();
        let liked: Vec<bool> = page.items.iter().map(|t| t.liked).collect();
        assert_eq!(liked, vec![true, false]);
    }

    #[test]
    fn spoken_durations_parse() {
        assert_eq!(parse_spoken_duration("1 hr 29 min"), Some(Duration::from_secs(5340)));
        assert_eq!(parse_spoken_duration("45 min"), Some(Duration::from_secs(2700)));
        assert_eq!(parse_spoken_duration("2 hours 5 seconds"), Some(Duration::from_secs(7205)));
        assert_eq!(parse_spoken_duration("Text 5"), None);
        assert_eq!(parse_spoken_duration(""), None);
    }

    #[test]
    fn durations_parse() {
        assert_eq!(parse_duration("3:24"), Some(Duration::from_secs(204)));
        assert_eq!(parse_duration("1:02:03"), Some(Duration::from_secs(3723)));
        assert_eq!(parse_duration("1.2B plays"), None);
    }
}
