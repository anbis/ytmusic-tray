//! Spike: decode a local WebM/Opus or MP4/AAC file with symphonia 0.6 (+ libopus adapter)
//! and play the first 10 seconds through rodio.
//! Usage: cargo run --example opus_spike -- <file>

use std::fs::File;
use std::num::NonZero;
use std::time::Duration;

use rodio::Source;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia_adapter_libopus::OpusDecoder;

fn main() {
    let path = std::env::args().nth(1).expect("file path");
    let mss = MediaSourceStream::new(Box::new(File::open(&path).unwrap()), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&Hint::new(), mss, FormatOptions::default(), MetadataOptions::default())
        .expect("probe");
    let track = format.default_track(TrackType::Audio).expect("audio track");
    let track_id = track.id;
    let params = track.codec_params.as_ref().unwrap().audio().unwrap().clone();

    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder::<OpusDecoder>();
    let mut decoder = registry
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .expect("decoder");

    let mut samples: Vec<f32> = Vec::new();
    let mut buf: Vec<f32> = Vec::new();
    let (mut rate, mut channels) = (0u32, 0u16);
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        let Ok(audio) = decoder.decode(&packet) else { continue };
        rate = audio.spec().rate();
        channels = audio.spec().channels().count() as u16;
        buf.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut buf);
        samples.extend_from_slice(&buf);
        if samples.len() as u32 >= rate * channels as u32 * 10 {
            break;
        }
    }
    println!("decoded {} samples, {rate} Hz, {channels} ch", samples.len());

    let sink = rodio::DeviceSinkBuilder::open_default_sink().expect("audio device");
    let source = rodio::buffer::SamplesBuffer::new(
        NonZero::new(channels).unwrap(),
        NonZero::new(rate).unwrap(),
        samples,
    );
    let dur = source.total_duration().unwrap_or(Duration::from_secs(10));
    sink.mixer().add(source);
    std::thread::sleep(dur);
}
