//! A rodio `Source` that decodes WebM/Opus (through libopus) or MP4/AAC with symphonia 0.6.

use std::num::NonZero;
use std::time::Duration;

use rodio::source::SeekError;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;
use symphonia_adapter_libopus::OpusDecoder;

fn codecs() -> &'static CodecRegistry {
    static REGISTRY: std::sync::OnceLock<CodecRegistry> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder::<OpusDecoder>();
        registry
    })
}

pub struct TrackSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    channels: NonZero<u16>,
    rate: NonZero<u32>,
    duration: Option<Duration>,
    buffer: Vec<f32>,
    pos: usize,
    ended: bool,
    /// For `YTMUSIC_TRACE`: samples handed out, and how many of the last ones were near silent.
    played: u64,
    quiet_run: u64,
}

/// Below this a sample counts as silence when measuring the quiet tail of a track.
const SILENT: f32 = 0.002;

impl TrackSource {
    /// Probes the container and prepares the decoder. Decodes the first packet so that the
    /// channel count and sample rate are known before playback starts.
    pub fn new(source: Box<dyn MediaSource>, duration: Option<Duration>) -> Result<Self, String> {
        let stream = MediaSourceStream::new(source, Default::default());
        let format = symphonia::default::get_probe()
            .probe(&Hint::new(), stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| format!("unsupported audio container: {e}"))?;
        let track = format.default_track(TrackType::Audio).ok_or("no audio track")?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or("track has no audio parameters")?
            .clone();
        let decoder = codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|e| format!("unsupported codec: {e}"))?;
        let mut source = Self {
            format,
            decoder,
            track_id,
            channels: NonZero::new(2).unwrap(),
            rate: NonZero::new(48_000).unwrap(),
            duration,
            buffer: Vec::new(),
            pos: 0,
            ended: false,
            played: 0,
            quiet_run: 0,
        };
        if !source.refill() {
            return Err("no audio could be decoded".into());
        }
        Ok(source)
    }

    /// Decodes packets until some samples are available. Returns false at the end of the stream.
    fn refill(&mut self) -> bool {
        self.buffer.clear();
        self.pos = 0;
        while !self.ended {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(_) => {
                    self.ended = true;
                    break;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    if audio.frames() == 0 {
                        continue;
                    }
                    let spec = audio.spec();
                    if let (Some(ch), Some(rate)) = (NonZero::new(spec.channels().count() as u16), NonZero::new(spec.rate())) {
                        self.channels = ch;
                        self.rate = rate;
                    }
                    self.buffer.resize(audio.samples_interleaved(), 0.0);
                    audio.copy_to_slice_interleaved(&mut self.buffer);
                    return true;
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => {
                    self.ended = true;
                }
            }
        }
        false
    }
}

impl Iterator for TrackSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buffer.len() && !self.refill() {
            if self.played > 0 {
                let per_second = f64::from(self.rate.get()) * f64::from(self.channels.get());
                crate::trace::trace!(
                    "source ended: played {:.2}s of {:?}, silent tail {:.2}s",
                    self.played as f64 / per_second,
                    self.duration,
                    self.quiet_run as f64 / per_second
                );
                self.played = 0;
            }
            return None;
        }
        let sample = self.buffer[self.pos];
        self.pos += 1;
        if self.played == 0 {
            crate::trace::trace!("source started");
        }
        self.played += 1;
        if sample.abs() < SILENT {
            self.quiet_run += 1;
        } else {
            self.quiet_run = 0;
        }
        Some(sample)
    }
}

impl rodio::Source for TrackSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> NonZero<u16> {
        self.channels
    }

    fn sample_rate(&self) -> NonZero<u32> {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let time = Time::try_new(pos.as_secs() as i64, pos.subsec_nanos())
            .ok_or_else(|| SeekError::Other(std::sync::Arc::new(std::io::Error::other("bad seek time"))))?;
        self.format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(|e| SeekError::Other(std::sync::Arc::new(std::io::Error::other(e.to_string()))))?;
        self.decoder.reset();
        self.ended = false;
        self.buffer.clear();
        self.pos = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::Source;

    fn open(path: &str) -> TrackSource {
        let file = std::fs::File::open(path).unwrap();
        TrackSource::new(Box::new(file), None).unwrap()
    }

    #[test]
    fn decodes_bundled_aac_sample() {
        let path = format!("{}/tests/fixtures/audio/sine_440.m4a", env!("CARGO_MANIFEST_DIR"));
        let source = open(&path);
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.sample_rate().get(), 44_100);
        let samples: Vec<f32> = source.collect();
        // About one second of stereo audio, with a real (non-silent) signal.
        assert!(samples.len() > 80_000, "{} samples", samples.len());
        assert!(samples.iter().any(|s| s.abs() > 0.2));
    }

    #[test]
    fn seeking_moves_forward_in_the_sample() {
        let path = format!("{}/tests/fixtures/audio/sine_440.m4a", env!("CARGO_MANIFEST_DIR"));
        let mut source = open(&path);
        source.try_seek(Duration::from_millis(500)).unwrap();
        let remaining = source.count();
        assert!(remaining < 60_000 && remaining > 20_000, "{remaining} samples after seeking to 0.5 s");
    }

    #[test]
    fn garbage_is_rejected() {
        let bytes = std::io::Cursor::new(vec![0u8; 4096]);
        assert!(TrackSource::new(Box::new(bytes), None).is_err());
    }

    /// Not bundled: a copyright-free WebM/Opus sample needs ffmpeg to make. This downloads a public
    /// track's Opus stream (format 251) with yt-dlp into a temp dir and decodes its start.
    #[test]
    #[ignore = "uses the network and yt-dlp"]
    fn decodes_live_webm_opus() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("a.webm");
        let status = std::process::Command::new("yt-dlp")
            .env("PATH", crate::shell::tools::subprocess_path())
            .args(["-q", "--no-warnings", "-f", "251", "-o"])
            .arg(&out)
            .arg("https://music.youtube.com/watch?v=dQw4w9WgXcQ")
            .status()
            .unwrap();
        assert!(status.success());
        let source = open(out.to_str().unwrap());
        assert_eq!(source.sample_rate().get(), 48_000);
        assert!(source.take(48_000).count() == 48_000);
    }
}
