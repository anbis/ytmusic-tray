//! Timing notes for diagnosing playback, printed to stderr only when `YTMUSIC_TRACE` is set.
//! They carry counts and times, never titles or session data.

use std::sync::OnceLock;
use std::time::Instant;

pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("YTMUSIC_TRACE").is_some())
}

pub fn since_start() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

macro_rules! trace {
    ($($arg:tt)*) => {
        if $crate::trace::enabled() {
            eprintln!("[{:9.3}] {}", $crate::trace::since_start(), format_args!($($arg)*));
        }
    };
}
pub(crate) use trace;
