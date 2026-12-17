//! Media keys and macOS Now Playing (design D8). macOS sends the keyboard's media keys to the app
//! that last published Now Playing information; without it they open Apple Music.
//!
//! Commands from the keys go straight into the Core. Now Playing is fed by its own thread from the
//! shared playback snapshot, because a hidden panel runs no frames.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
use tokio::sync::mpsc::UnboundedSender;

use crate::audio::player::Snapshot;
use crate::core::Command;
use crate::ui::thumbs::sized;
use crate::ytm::Track;

const POLL: Duration = Duration::from_millis(400);
/// Position is republished this often even when nothing changed, so the Control Center bar stays true.
const REFRESH: Duration = Duration::from_secs(5);
/// A position this far from where steady playback would be means a seek.
const JUMP: Duration = Duration::from_secs(2);
const COVER_PX: u32 = 600;

/// Registers the media key handlers and starts the Now Playing thread. Call on the main thread
/// once the event loop runs.
pub fn start(commands: UnboundedSender<Command>, playback: Arc<Mutex<Snapshot>>) {
    let mut controls = match MediaControls::new(PlatformConfig { display_name: crate::APP_NAME, dbus_name: "ytmusic_tray", hwnd: None }) {
        Ok(controls) => controls,
        Err(error) => {
            eprintln!("media keys unavailable: {error:?}");
            return;
        }
    };
    let state = playback.clone();
    let attached = controls.attach(move |event| {
        let playing = state.lock().map(|s| s.playing).unwrap_or(false);
        if let Some(command) = command_for(event, playing) {
            let _ = commands.send(command);
        }
    });
    if let Err(error) = attached {
        eprintln!("media keys unavailable: {error:?}");
        return;
    }
    std::thread::Builder::new()
        .name("now-playing".into())
        .spawn(move || {
            let mut published = Published::default();
            loop {
                // Compared under the lock, without copying the queue; macOS is told after it.
                let updates = playback.lock().map(|snapshot| published.updates(&snapshot, Instant::now()));
                for update in updates.unwrap_or_default() {
                    apply(&mut controls, update);
                }
                std::thread::sleep(POLL);
            }
        })
        .expect("spawn the Now Playing thread");
}

/// What a key or Control Center button asks of the player. Play and Pause only act when they
/// change something, since the Core knows a toggle only.
fn command_for(event: MediaControlEvent, playing: bool) -> Option<Command> {
    match event {
        MediaControlEvent::Toggle => Some(Command::TogglePlayPause),
        MediaControlEvent::Play if !playing => Some(Command::TogglePlayPause),
        MediaControlEvent::Pause | MediaControlEvent::Stop if playing => Some(Command::TogglePlayPause),
        MediaControlEvent::Next => Some(Command::Next),
        MediaControlEvent::Previous => Some(Command::Previous),
        MediaControlEvent::SetPosition(MediaPosition(position)) => Some(Command::Seek(position)),
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
enum Update {
    Metadata(Track, Option<Duration>),
    Playback { playing: bool, position: Duration },
    Stopped,
}

fn apply(controls: &mut MediaControls, update: Update) {
    let result = match update {
        Update::Metadata(track, duration) => {
            let cover = track.thumbnail.as_deref().map(|url| sized(url, COVER_PX));
            controls.set_metadata(MediaMetadata {
                title: Some(&track.title),
                artist: Some(&track.artists),
                album: track.album.as_deref(),
                duration: duration.or(track.duration),
                cover_url: cover.as_deref(),
            })
        }
        Update::Playback { playing, position } => {
            let progress = Some(MediaPosition(position));
            controls.set_playback(if playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } })
        }
        Update::Stopped => controls.set_playback(MediaPlayback::Stopped),
    };
    if let Err(error) = result {
        eprintln!("could not update Now Playing: {error:?}");
    }
}

/// What Now Playing was last told, to send only changes.
#[derive(Default)]
struct Published {
    track: Option<String>,
    duration: Option<Duration>,
    playing: bool,
    /// Position sent last and when.
    position: Option<(Duration, Instant)>,
}

impl Published {
    fn updates(&mut self, snapshot: &Snapshot, now: Instant) -> Vec<Update> {
        let Some(track) = &snapshot.current else {
            if self.track.take().is_some() {
                self.position = None;
                return vec![Update::Stopped];
            }
            return vec![];
        };
        let mut updates = Vec::new();
        let new_track = self.track.as_deref() != Some(track.video_id.as_str());
        if new_track || self.duration != snapshot.duration {
            self.track = Some(track.video_id.clone());
            self.duration = snapshot.duration;
            updates.push(Update::Metadata(track.clone(), snapshot.duration));
        }
        let playing = snapshot.playing && !snapshot.loading;
        let expected = self.position.map(|(sent, at)| if self.playing { sent + now.duration_since(at) } else { sent });
        let jumped = expected.is_none_or(|e| e.abs_diff(snapshot.position) > JUMP);
        let stale = self.position.is_none_or(|(_, at)| now.duration_since(at) >= REFRESH);
        if !updates.is_empty() || playing != self.playing || jumped || stale {
            self.playing = playing;
            self.position = Some((snapshot.position, now));
            updates.push(Update::Playback { playing, position: snapshot.position });
        }
        updates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::queue::tests::track;

    fn snapshot(id: Option<&str>, playing: bool, position: u64) -> Snapshot {
        Snapshot {
            current: id.map(track),
            position: Duration::from_secs(position),
            duration: Some(Duration::from_secs(180)),
            playing,
            ..Default::default()
        }
    }

    #[test]
    fn keys_map_to_player_commands() {
        assert!(matches!(command_for(MediaControlEvent::Toggle, true), Some(Command::TogglePlayPause)));
        assert!(matches!(command_for(MediaControlEvent::Play, false), Some(Command::TogglePlayPause)));
        assert!(command_for(MediaControlEvent::Play, true).is_none());
        assert!(matches!(command_for(MediaControlEvent::Pause, true), Some(Command::TogglePlayPause)));
        assert!(command_for(MediaControlEvent::Pause, false).is_none());
        assert!(matches!(command_for(MediaControlEvent::Next, true), Some(Command::Next)));
        assert!(matches!(command_for(MediaControlEvent::Previous, true), Some(Command::Previous)));
        let seek = command_for(MediaControlEvent::SetPosition(MediaPosition(Duration::from_secs(90))), true);
        assert!(matches!(seek, Some(Command::Seek(p)) if p == Duration::from_secs(90)));
    }

    #[test]
    fn a_new_track_sends_metadata_and_state_then_nothing_until_something_changes() {
        let mut published = Published::default();
        let start = Instant::now();
        let first = published.updates(&snapshot(Some("a"), true, 0), start);
        assert!(matches!(&first[..], [Update::Metadata(t, _), Update::Playback { playing: true, .. }] if t.video_id == "a"));
        assert!(published.updates(&snapshot(Some("a"), true, 1), start + Duration::from_secs(1)).is_empty());
        let paused = published.updates(&snapshot(Some("a"), false, 1), start + Duration::from_secs(1));
        assert_eq!(paused, vec![Update::Playback { playing: false, position: Duration::from_secs(1) }]);
    }

    #[test]
    fn a_seek_or_a_long_quiet_spell_republishes_the_position() {
        let mut published = Published::default();
        let start = Instant::now();
        published.updates(&snapshot(Some("a"), true, 0), start);
        let seek = published.updates(&snapshot(Some("a"), true, 90), start + Duration::from_secs(1));
        assert_eq!(seek, vec![Update::Playback { playing: true, position: Duration::from_secs(90) }]);
        let refresh = published.updates(&snapshot(Some("a"), true, 96), start + Duration::from_secs(7));
        assert_eq!(refresh.len(), 1);
    }

    #[test]
    fn nothing_playing_stops_now_playing_once() {
        let mut published = Published::default();
        let start = Instant::now();
        assert!(published.updates(&snapshot(None, false, 0), start).is_empty());
        published.updates(&snapshot(Some("a"), true, 0), start);
        assert_eq!(published.updates(&snapshot(None, false, 0), start), vec![Update::Stopped]);
        assert!(published.updates(&snapshot(None, false, 0), start).is_empty());
    }
}
