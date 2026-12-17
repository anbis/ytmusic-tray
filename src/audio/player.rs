//! Playback state machine. It owns the queue and the audio output and answers each input with
//! `Effect`s for the Core to carry out (load a track, fetch radio, tell the UI). Loading itself is
//! async and lives outside, so this logic is tested with a fake output and no network.

use std::collections::VecDeque;
use std::time::Duration;

use super::output::{BoxSource, Output};
use super::queue::{Previous, Queue};
use super::stream::StreamBuffer;
use crate::ytm::Track;

/// A track ready to play. `keep` holds its download alive while the source is queued.
pub struct Loaded {
    pub source: BoxSource,
    pub keep: Option<StreamBuffer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The track the user is waiting for.
    Current,
    /// The track after the last queued one, appended ahead of time.
    Next,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadRequest {
    pub generation: u64,
    pub index: usize,
    pub track: Track,
    pub role: Role,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Load(LoadRequest),
    /// The playing track, the queue or the pause state changed.
    Changed,
    /// A track could not be played: its title and the reason.
    Failed(String, String),
    /// The queue is about to run out: fetch radio for this track.
    NeedRadio(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub current: Option<Track>,
    pub upcoming: Vec<(usize, Track)>,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub playing: bool,
    pub loading: bool,
    pub volume: f32,
}

struct Slot {
    index: usize,
    keep: Option<StreamBuffer>,
}

pub struct Player {
    out: Box<dyn Output>,
    queue: Queue,
    /// Sources queued in the output, in order: the playing one first.
    slots: VecDeque<Slot>,
    /// Bumped whenever the output is cleared, so results of older loads are ignored.
    generation: u64,
    loading: Option<usize>,
    next_requested: Option<usize>,
    radio_requested: bool,
    volume: f32,
}

impl Player {
    pub fn new(out: Box<dyn Output>) -> Self {
        Self {
            out,
            queue: Queue::default(),
            slots: VecDeque::new(),
            generation: 0,
            loading: None,
            next_requested: None,
            radio_requested: false,
            volume: 0.8,
        }
    }

    pub fn play_list(&mut self, list: &[Track], start: usize) -> Vec<Effect> {
        if self.queue.set(list, start).is_none() {
            return vec![];
        }
        self.radio_requested = false;
        self.start_current()
    }

    fn start_current(&mut self) -> Vec<Effect> {
        self.generation += 1;
        self.out.clear();
        self.slots.clear();
        self.next_requested = None;
        self.loading = self.queue.current_index();
        let mut effects = vec![Effect::Changed];
        if let (Some(index), Some(track)) = (self.loading, self.queue.current()) {
            effects.push(Effect::Load(LoadRequest {
                generation: self.generation,
                index,
                track: track.clone(),
                role: Role::Current,
            }));
        }
        effects
    }

    fn request_next(&mut self) -> Vec<Effect> {
        let Some(last) = self.slots.back().map(|s| s.index) else {
            return vec![];
        };
        if self.slots.len() >= 2 {
            return vec![];
        }
        let next = last + 1;
        match self.queue.get(next) {
            Some(track) if self.next_requested != Some(next) => {
                self.next_requested = Some(next);
                vec![Effect::Load(LoadRequest {
                    generation: self.generation,
                    index: next,
                    track: track.clone(),
                    role: Role::Next,
                })]
            }
            Some(_) => vec![],
            None if !self.radio_requested => {
                self.radio_requested = true;
                let seed = self.queue.get(last).map(|t| t.video_id.clone()).unwrap_or_default();
                vec![Effect::NeedRadio(seed)]
            }
            None => vec![],
        }
    }

    pub fn on_loaded(&mut self, request: LoadRequest, result: Result<Loaded, String>) -> Vec<Effect> {
        if request.generation != self.generation {
            return vec![];
        }
        match (request.role, result) {
            (Role::Current, Ok(loaded)) if self.loading == Some(request.index) => {
                crate::trace::trace!("current track loaded");
                self.loading = None;
                self.out.set_volume(self.volume);
                self.out.append(loaded.source);
                self.out.play();
                self.slots.push_back(Slot { index: request.index, keep: loaded.keep });
                let mut effects = vec![Effect::Changed];
                effects.extend(self.request_next());
                effects
            }
            (Role::Current, Err(error)) if self.loading == Some(request.index) => {
                self.loading = None;
                let mut effects = vec![Effect::Failed(request.track.title.clone(), error)];
                if self.queue.advance().is_some() {
                    effects.extend(self.start_current());
                } else {
                    effects.push(Effect::Changed);
                }
                effects
            }
            (Role::Next, result) if self.next_requested == Some(request.index) => {
                self.next_requested = None;
                crate::trace::trace!("next track loaded: ok={}", result.is_ok());
                match result {
                    Ok(loaded) => {
                        self.out.append(loaded.source);
                        self.slots.push_back(Slot { index: request.index, keep: loaded.keep });
                        vec![]
                    }
                    Err(error) => {
                        self.queue.remove(request.index);
                        let mut effects = vec![Effect::Failed(request.track.title.clone(), error), Effect::Changed];
                        effects.extend(self.request_next());
                        effects
                    }
                }
            }
            _ => vec![],
        }
    }

    /// Called a few times a second: notices sources that finished and moves the queue along.
    pub fn tick(&mut self) -> Vec<Effect> {
        let mut effects = vec![];
        let queued = self.out.queued();
        let mut finished = false;
        while self.slots.len() > queued {
            finished = true;
            let done = self.slots.pop_front().expect("len checked");
            if let Some(error) = done.keep.as_ref().and_then(|k| k.failed()) {
                let title = self.queue.get(done.index).map(|t| t.title.clone()).unwrap_or_default();
                effects.push(Effect::Failed(title, error));
            }
            if let Some(front) = self.slots.front() {
                self.queue.set_current(front.index);
            }
        }
        if !finished {
            return effects;
        }
        effects.push(Effect::Changed);
        crate::trace::trace!("player saw a track end; next ready: {}, loading: {:?}", !self.slots.is_empty(), self.loading);
        if !self.slots.is_empty() {
            effects.extend(self.request_next());
        } else if self.loading.is_none() && self.queue.advance().is_some() {
            // The next track was not ready in time: load it now.
            effects.extend(self.start_current());
        }
        effects
    }

    pub fn extend_radio(&mut self, tracks: Vec<Track>) -> Vec<Effect> {
        let added = self.queue.extend_radio(tracks);
        if added == 0 {
            return vec![];
        }
        self.radio_requested = false;
        let mut effects = vec![Effect::Changed];
        if self.slots.is_empty() && self.loading.is_none() {
            if self.queue.advance().is_some() {
                effects.extend(self.start_current());
            }
        } else {
            effects.extend(self.request_next());
        }
        effects
    }

    pub fn toggle(&mut self) -> Vec<Effect> {
        if self.slots.is_empty() {
            if self.loading.is_none() && self.queue.current().is_some() {
                return self.start_current();
            }
            return vec![];
        }
        if self.out.is_paused() {
            self.out.play();
        } else {
            self.out.pause();
        }
        vec![Effect::Changed]
    }

    pub fn next(&mut self) -> Vec<Effect> {
        if self.queue.advance().is_some() {
            return self.start_current();
        }
        vec![]
    }

    pub fn previous(&mut self) -> Vec<Effect> {
        match self.queue.previous(self.out.position()) {
            Previous::Restart if !self.slots.is_empty() => {
                let _ = self.out.seek(Duration::ZERO);
                vec![Effect::Changed]
            }
            Previous::Restart => self.start_current(),
            Previous::Play(_) => self.start_current(),
        }
    }

    pub fn jump(&mut self, index: usize) -> Vec<Effect> {
        if self.queue.get(index).is_none() {
            return vec![];
        }
        self.queue.set_current(index);
        self.start_current()
    }

    pub fn seek(&mut self, position: Duration) -> Vec<Effect> {
        if self.slots.is_empty() {
            return vec![];
        }
        let _ = self.out.seek(position);
        vec![Effect::Changed]
    }

    pub fn set_volume(&mut self, volume: f32) -> Vec<Effect> {
        self.volume = volume.clamp(0.0, 1.0);
        self.out.set_volume(self.volume);
        vec![Effect::Changed]
    }

    pub fn is_playing(&self) -> bool {
        !self.slots.is_empty() && !self.out.is_paused()
    }

    /// Position in the playing track, as in [`Self::snapshot`], without copying the queue.
    pub fn position(&self) -> Duration {
        if self.slots.is_empty() { Duration::ZERO } else { self.out.position() }
    }

    pub fn snapshot(&self) -> Snapshot {
        let current = self.queue.current().cloned();
        let has_source = !self.slots.is_empty();
        Snapshot {
            duration: current.as_ref().and_then(|t| t.duration),
            current,
            upcoming: self.queue.upcoming(),
            position: if has_source { self.out.position() } else { Duration::ZERO },
            playing: self.is_playing(),
            loading: self.loading.is_some(),
            volume: self.volume,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::output::fake::FakeOutput;
    use super::super::queue::tests::track;
    use super::*;
    use std::num::NonZero;

    /// A silent source whose sample rate identifies it in the fake output: 8000 + queue index.
    fn loaded(index: usize) -> Result<Loaded, String> {
        let rate = NonZero::new(8000 + index as u32).unwrap();
        let source = rodio::buffer::SamplesBuffer::new(NonZero::new(1).unwrap(), rate, vec![0.0; 4]);
        Ok(Loaded { source: Box::new(source), keep: None })
    }

    fn loads(effects: &[Effect]) -> Vec<LoadRequest> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Load(r) => Some(r.clone()),
                _ => None,
            })
            .collect()
    }

    fn setup(n: usize) -> (Player, FakeOutput, Vec<Effect>) {
        let out = FakeOutput::default();
        let mut player = Player::new(Box::new(out.clone()));
        let list: Vec<Track> = (0..n).map(|i| track(&format!("t{i}"))).collect();
        let effects = player.play_list(&list, 0);
        (player, out, effects)
    }

    /// Plays the current track and returns the load request for the next one.
    fn start_playing(player: &mut Player, effects: &[Effect]) -> Vec<Effect> {
        let current = loads(effects).pop().unwrap();
        let index = current.index;
        player.on_loaded(current, loaded(index))
    }

    #[test]
    fn current_then_next_are_queued_in_the_output() {
        let (mut player, out, effects) = setup(3);
        let effects = start_playing(&mut player, &effects);
        let next = loads(&effects).pop().unwrap();
        assert_eq!((next.index, next.role), (1, Role::Next));
        player.on_loaded(next, loaded(1));
        assert_eq!(out.0.lock().unwrap().queued, vec![8000, 8001]);
        assert!(player.is_playing());
    }

    #[test]
    fn finished_track_moves_queue_and_prepares_the_following_one() {
        let (mut player, out, effects) = setup(3);
        let effects = start_playing(&mut player, &effects);
        player.on_loaded(loads(&effects).pop().unwrap(), loaded(1));
        out.finish_current();
        let effects = player.tick();
        assert_eq!(player.snapshot().current.unwrap().video_id, "t1");
        assert_eq!(loads(&effects).pop().unwrap().index, 2);
    }

    #[test]
    fn next_not_ready_when_current_ends_is_loaded_then() {
        let (mut player, out, effects) = setup(2);
        start_playing(&mut player, &effects);
        out.finish_current();
        let effects = player.tick();
        let request = loads(&effects).pop().unwrap();
        assert_eq!((request.index, request.role), (1, Role::Current));
        assert!(player.snapshot().loading);
    }

    #[test]
    fn stale_load_results_are_ignored() {
        let (mut player, out, effects) = setup(3);
        let first = loads(&effects).pop().unwrap();
        player.jump(2);
        assert!(player.on_loaded(first, loaded(0)).is_empty());
        assert!(out.0.lock().unwrap().queued.is_empty());
    }

    #[test]
    fn failed_current_track_is_reported_and_skipped() {
        let (mut player, _out, effects) = setup(2);
        let request = loads(&effects).pop().unwrap();
        let effects = player.on_loaded(request, Err("yt-dlp failed".into()));
        assert!(effects.contains(&Effect::Failed("Title t0".into(), "yt-dlp failed".into())));
        let next = loads(&effects).pop().unwrap();
        assert_eq!((next.index, next.track.video_id.as_str()), (1, "t1"));
    }

    #[test]
    fn failed_next_track_is_dropped_from_the_queue() {
        let (mut player, _out, effects) = setup(3);
        let effects = start_playing(&mut player, &effects);
        let effects = player.on_loaded(loads(&effects).pop().unwrap(), Err("gone".into()));
        assert!(matches!(effects[0], Effect::Failed(ref t, _) if t == "Title t1"));
        let retry = loads(&effects).pop().unwrap();
        assert_eq!(retry.track.video_id, "t2");
        let upcoming: Vec<String> = player.snapshot().upcoming.into_iter().map(|(_, t)| t.video_id).collect();
        assert_eq!(upcoming, vec!["t2"]);
    }

    #[test]
    fn stream_rejected_twice_reports_the_track_and_plays_the_next() {
        use super::super::stream::{Refresh, test_server::serve};
        let rt = tokio::runtime::Runtime::new().unwrap();
        let server = serve(vec![0u8; 1000], usize::MAX);
        let fresh = format!("{}/fresh", server.base);
        let refresh: Refresh = std::sync::Arc::new(move || {
            let url = fresh.clone();
            Box::pin(async move { Some(url) })
        });
        let buffer = StreamBuffer::open(rt.handle(), reqwest::Client::new(), format!("{}/old", server.base), vec![], super::super::stream::Warmup::NONE, refresh);
        assert!(buffer.wait_ready().is_err());

        let (mut player, out, effects) = setup(2);
        let current = loads(&effects).pop().unwrap();
        let mut first = loaded(0).unwrap();
        first.keep = Some(buffer);
        let effects = player.on_loaded(current, Ok(first));
        player.on_loaded(loads(&effects).pop().unwrap(), loaded(1));
        out.finish_current();
        let effects = player.tick();
        assert!(matches!(effects[0], Effect::Failed(ref t, ref why) if t == "Title t0" && why.contains("відхилено двічі")));
        assert_eq!(player.snapshot().current.unwrap().video_id, "t1");
    }

    #[test]
    fn previous_restarts_or_goes_back() {
        let (mut player, out, effects) = setup(2);
        start_playing(&mut player, &effects);
        player.next();
        let effects = player.start_current();
        start_playing(&mut player, &effects);
        out.0.lock().unwrap().position = Duration::from_secs(10);
        player.previous();
        assert_eq!(out.0.lock().unwrap().seeks, vec![Duration::ZERO]);
        assert_eq!(player.snapshot().current.unwrap().video_id, "t1");
        out.0.lock().unwrap().position = Duration::from_secs(2);
        let effects = player.previous();
        assert_eq!(loads(&effects).pop().unwrap().track.video_id, "t0");
    }

    #[test]
    fn toggle_pauses_and_resumes() {
        let (mut player, out, effects) = setup(1);
        start_playing(&mut player, &effects);
        player.toggle();
        assert!(out.0.lock().unwrap().paused);
        player.toggle();
        assert!(!out.0.lock().unwrap().paused);
    }

    #[test]
    fn last_track_asks_for_radio_and_radio_continues_playback() {
        let (mut player, out, effects) = setup(1);
        let effects = start_playing(&mut player, &effects);
        assert_eq!(effects.last(), Some(&Effect::NeedRadio("t0".into())));
        out.finish_current();
        player.tick();
        let effects = player.extend_radio(vec![track("t0"), track("r1"), track("r2")]);
        let request = loads(&effects).pop().unwrap();
        assert_eq!((request.track.video_id.as_str(), request.role), ("r1", Role::Current));
    }

    #[test]
    fn radio_arriving_while_playing_prepares_the_next_track() {
        let (mut player, _out, effects) = setup(1);
        start_playing(&mut player, &effects);
        let effects = player.extend_radio(vec![track("r1")]);
        let request = loads(&effects).pop().unwrap();
        assert_eq!((request.track.video_id.as_str(), request.role), ("r1", Role::Next));
    }
}
