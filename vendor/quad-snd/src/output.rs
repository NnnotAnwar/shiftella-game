//! [shiftella patch] Whether the audio backend found an output device (see vendor/README.md
//! in the game's repository).
//!
//! Upstream, a backend that can't open the default output device panics (`assert!` in the
//! WASAPI audio thread, in the CoreAudio `AudioContext::new` on the main thread, `panic!` in
//! the ALSA thread). Patched, it records why here and keeps a silent sink that drains the
//! mixer's messages, so the game runs on without sound.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// The state of the audio output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputStatus {
    /// The backend is still opening the device (or never reports: web, Android).
    Pending,
    /// Sound goes to the default output device.
    Ready,
    /// No usable output device: everything is accepted and nothing is heard. The text says
    /// which setup step failed (for a log).
    Unavailable(String),
}

static STATUS: Mutex<Option<OutputStatus>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();

/// The current [`OutputStatus`] (never blocks for long).
pub fn output_status() -> OutputStatus {
    lock().clone().unwrap_or(OutputStatus::Pending)
}

/// [`output_status`], waiting up to `timeout` while it is still `Pending`.
pub fn wait_output_status(timeout: Duration) -> OutputStatus {
    let end = Instant::now() + timeout;
    let mut g = lock();
    while g.is_none() {
        let now = Instant::now();
        if now >= end {
            break;
        }
        g = match CHANGED.wait_timeout(g, end - now) {
            Ok((g, _)) => g,
            Err(p) => p.into_inner().0,
        };
    }
    g.clone().unwrap_or(OutputStatus::Pending)
}

pub(crate) fn set_output_status(status: OutputStatus) {
    *lock() = Some(status);
    CHANGED.notify_all();
}

/// `SHIFTELLA_NO_AUDIO_DEVICE=1`: act as if there were no output device (to test the silent
/// path on a machine that has one).
pub(crate) fn simulate_no_device() -> bool {
    std::env::var("SHIFTELLA_NO_AUDIO_DEVICE").map_or(false, |v| !v.is_empty() && v != "0")
}

fn lock() -> std::sync::MutexGuard<'static, Option<OutputStatus>> {
    STATUS.lock().unwrap_or_else(|p| p.into_inner())
}
