//! The YouTube Music layer. Unofficial and fragile by nature: keep everything YouTube-specific here.

mod client;
mod models;
mod parse;

pub use client::{Client, LIKED_SONGS};
pub use models::{Page, Playlist, Shelf, Track, YtmError};
