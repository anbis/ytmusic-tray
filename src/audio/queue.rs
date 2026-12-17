//! The play queue: pure state, no audio. Played tracks stay in it as history for Previous.

use std::time::Duration;

use crate::ytm::Track;

pub const RESTART_AFTER: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Previous {
    Restart,
    Play(usize),
}

#[derive(Debug, Default)]
pub struct Queue {
    tracks: Vec<Track>,
    current: Option<usize>,
}

impl Queue {
    /// The list from the clicked track onward, unavailable tracks left out. `None` when the
    /// clicked track itself cannot be played.
    pub fn set(&mut self, list: &[Track], start: usize) -> Option<&Track> {
        let clicked = list.get(start).filter(|t| t.available)?;
        let mut tracks = vec![clicked.clone()];
        tracks.extend(list[start + 1..].iter().filter(|t| t.available).cloned());
        self.tracks = tracks;
        self.current = Some(0);
        self.current()
    }

    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(self.current?)
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn get(&self, index: usize) -> Option<&Track> {
        self.tracks.get(index)
    }

    pub fn next_index(&self) -> Option<usize> {
        let next = self.current? + 1;
        (next < self.tracks.len()).then_some(next)
    }

    pub fn advance(&mut self) -> Option<&Track> {
        self.current = Some(self.next_index()?);
        self.current()
    }

    pub fn set_current(&mut self, index: usize) -> Option<&Track> {
        if index < self.tracks.len() {
            self.current = Some(index);
        }
        self.current()
    }

    /// Spec "Previous": restart when the track has played more than 3 s or there is nothing before it.
    pub fn previous(&mut self, elapsed: Duration) -> Previous {
        match self.current {
            Some(i) if i > 0 && elapsed <= RESTART_AFTER => {
                self.current = Some(i - 1);
                Previous::Play(i - 1)
            }
            _ => Previous::Restart,
        }
    }

    /// Upcoming tracks with their queue indices, for the Queue tab.
    pub fn upcoming(&self) -> Vec<(usize, Track)> {
        let from = self.current.map_or(0, |i| i + 1);
        self.tracks.iter().enumerate().skip(from).map(|(i, t)| (i, t.clone())).collect()
    }

    /// Drops an upcoming track that could not be prepared.
    pub fn remove(&mut self, index: usize) {
        if Some(index) == self.current || index >= self.tracks.len() {
            return;
        }
        self.tracks.remove(index);
        if let Some(current) = self.current.filter(|c| *c > index) {
            self.current = Some(current - 1);
        }
    }

    /// Appends radio tracks: the seed track and anything already queued are left out.
    pub fn extend_radio(&mut self, radio: Vec<Track>) -> usize {
        let before = self.tracks.len();
        for track in radio {
            if track.available && !self.tracks.iter().any(|t| t.video_id == track.video_id) {
                self.tracks.push(track);
            }
        }
        self.tracks.len() - before
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn track(id: &str) -> Track {
        Track {
            video_id: id.into(),
            title: format!("Title {id}"),
            artists: "Artist".into(),
            album: None,
            duration: Some(Duration::from_secs(180)),
            thumbnail: None,
            available: true,
            liked: false,
        }
    }

    fn ids(queue: &Queue) -> Vec<String> {
        queue.upcoming().into_iter().map(|(_, t)| t.video_id).collect()
    }

    #[test]
    fn set_starts_at_clicked_track_and_skips_unavailable() {
        let mut list: Vec<Track> = ["a", "b", "c", "d"].iter().map(|i| track(i)).collect();
        list[3].available = false;
        let mut queue = Queue::default();
        assert_eq!(queue.set(&list, 1).unwrap().video_id, "b");
        assert_eq!(ids(&queue), vec!["c"]);
    }

    #[test]
    fn clicking_an_unavailable_track_plays_nothing() {
        let mut list = vec![track("a")];
        list[0].available = false;
        assert!(Queue::default().set(&list, 0).is_none());
    }

    #[test]
    fn previous_restarts_after_three_seconds() {
        let list: Vec<Track> = ["a", "b"].iter().map(|i| track(i)).collect();
        let mut queue = Queue::default();
        queue.set(&list, 0);
        queue.advance();
        assert_eq!(queue.previous(Duration::from_millis(3_001)), Previous::Restart);
        assert_eq!(queue.current().unwrap().video_id, "b");
        assert_eq!(queue.previous(Duration::from_secs(3)), Previous::Play(0));
        assert_eq!(queue.current().unwrap().video_id, "a");
        assert_eq!(queue.previous(Duration::ZERO), Previous::Restart);
    }

    #[test]
    fn advance_stops_at_the_end() {
        let mut queue = Queue::default();
        queue.set(&[track("a")], 0);
        assert!(queue.advance().is_none());
        assert_eq!(queue.current().unwrap().video_id, "a");
    }

    #[test]
    fn remove_keeps_current_track() {
        let list: Vec<Track> = ["a", "b", "c"].iter().map(|i| track(i)).collect();
        let mut queue = Queue::default();
        queue.set(&list, 0);
        queue.advance();
        queue.remove(0);
        assert_eq!(queue.current().unwrap().video_id, "b");
        queue.remove(queue.current_index().unwrap());
        assert_eq!(queue.current().unwrap().video_id, "b");
    }

    #[test]
    fn radio_leaves_out_seed_and_duplicates() {
        let mut queue = Queue::default();
        queue.set(&[track("a"), track("b")], 0);
        let added = queue.extend_radio(vec![track("b"), track("c"), track("a"), track("d")]);
        assert_eq!(added, 2);
        assert_eq!(ids(&queue), vec!["b", "c", "d"]);
    }
}
