//! Audio output behind a trait, so the player logic is testable without a sound device.

use std::time::Duration;

pub type BoxSource = Box<dyn rodio::Source + Send>;

pub trait Output: Send + Sync {
    /// Queues a source after the ones already queued.
    fn append(&mut self, source: BoxSource);
    /// Drops every queued source.
    fn clear(&mut self);
    fn play(&mut self);
    fn pause(&mut self);
    fn is_paused(&self) -> bool;
    fn seek(&mut self, position: Duration) -> Result<(), String>;
    fn set_volume(&mut self, volume: f32);
    /// Position in the source playing now.
    fn position(&self) -> Duration;
    /// How many queued sources have not finished yet, the playing one included.
    fn queued(&self) -> usize;
}

/// rodio output. The device stream is not `Send`, so it lives on a thread of its own and only the
/// thread-safe `rodio::Player` handle is used from the Core.
pub struct RodioOutput {
    player: rodio::Player,
    _keep_device: std::sync::mpsc::Sender<()>,
}

impl RodioOutput {
    pub fn open() -> Result<Self, String> {
        let (player_tx, player_rx) = std::sync::mpsc::channel();
        let (keep_tx, keep_rx) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("audio-device".into())
            .spawn(move || match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(device) => {
                    let _ = player_tx.send(Ok(rodio::Player::connect_new(device.mixer())));
                    // Holds the device open until the RodioOutput (and its Sender) is dropped.
                    let _ = keep_rx.recv();
                    drop(device);
                }
                Err(e) => {
                    let _ = player_tx.send(Err(format!("no audio output device: {e}")));
                }
            })
            .map_err(|e| e.to_string())?;
        let player = player_rx.recv().map_err(|e| e.to_string())??;
        Ok(Self { player, _keep_device: keep_tx })
    }
}

impl Output for RodioOutput {
    fn append(&mut self, source: BoxSource) {
        self.player.append(source);
    }

    fn clear(&mut self) {
        self.player.clear();
    }

    fn play(&mut self) {
        self.player.play();
    }

    fn pause(&mut self) {
        self.player.pause();
    }

    fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    fn seek(&mut self, position: Duration) -> Result<(), String> {
        self.player.try_seek(position).map_err(|e| e.to_string())
    }

    fn set_volume(&mut self, volume: f32) {
        self.player.set_volume(volume.clamp(0.0, 1.0));
    }

    fn position(&self) -> Duration {
        self.player.get_pos()
    }

    fn queued(&self) -> usize {
        self.player.len()
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Default)]
    pub struct FakeState {
        /// Labels of queued sources: the sample rate each test source was made with.
        pub queued: Vec<u32>,
        pub paused: bool,
        pub position: Duration,
        pub volume: f32,
        pub seeks: Vec<Duration>,
    }

    /// Records calls; a test ends the playing source with `finish_current`.
    #[derive(Clone, Default)]
    pub struct FakeOutput(pub Arc<Mutex<FakeState>>);

    impl FakeOutput {
        pub fn finish_current(&self) {
            let mut state = self.0.lock().unwrap();
            if !state.queued.is_empty() {
                state.queued.remove(0);
            }
            state.position = Duration::ZERO;
        }
    }

    impl Output for FakeOutput {
        fn append(&mut self, source: BoxSource) {
            self.0.lock().unwrap().queued.push(source.sample_rate().get());
        }
        fn clear(&mut self) {
            let mut state = self.0.lock().unwrap();
            state.queued.clear();
            state.paused = true;
        }
        fn play(&mut self) {
            self.0.lock().unwrap().paused = false;
        }
        fn pause(&mut self) {
            self.0.lock().unwrap().paused = true;
        }
        fn is_paused(&self) -> bool {
            self.0.lock().unwrap().paused
        }
        fn seek(&mut self, position: Duration) -> Result<(), String> {
            let mut state = self.0.lock().unwrap();
            state.seeks.push(position);
            state.position = position;
            Ok(())
        }
        fn set_volume(&mut self, volume: f32) {
            self.0.lock().unwrap().volume = volume;
        }
        fn position(&self) -> Duration {
            self.0.lock().unwrap().position
        }
        fn queued(&self) -> usize {
            self.0.lock().unwrap().queued.len()
        }
    }
}
