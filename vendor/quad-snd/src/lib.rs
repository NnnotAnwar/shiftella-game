//! Loading and playing sounds.

#![allow(warnings)]

mod error;

pub use error::Error;

#[cfg(target_os = "android")]
#[path = "opensles_snd.rs"]
mod snd;

#[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd"))]
#[path = "alsa_snd.rs"]
mod snd;

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "coreaudio_snd.rs"]
mod snd;

#[cfg(target_os = "windows")]
#[path = "wasapi_snd.rs"]
mod snd;

#[cfg(target_arch = "wasm32")]
#[path = "web_snd.rs"]
mod snd;

#[cfg(not(target_arch = "wasm32"))]
mod mixer;

pub use snd::{AudioContext, Playback, Sound};

// [shiftella patch] The output device's state, so a game can tell "no sound device" apart
// from "sound works". Set by the desktop backends (WASAPI, CoreAudio, ALSA) once their device
// setup has finished; the other backends leave it `Pending`.
mod output;
pub use output::{output_status, wait_output_status, OutputStatus};

// [shiftella patch] A soft limiter on the mixed output. The mixer only adds the playing
// sounds up; when many ring at once (a busy café night, a train under the music) the sum
// can pass full scale and the device clips it hard (a crackle). Below `SOFT_KNEE` a sample is
// untouched; above it, it bends smoothly (same slope at the knee) towards full scale and
// never reaches it.
/// The level from which [`soft_clip`] bends the output.
pub const SOFT_KNEE: f32 = 0.8;

/// One output sample through the soft limiter: unchanged within ±[`SOFT_KNEE`], never past ±1.
pub fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= SOFT_KNEE {
        return x;
    }
    let room = 1.0 - SOFT_KNEE;
    (SOFT_KNEE + room * ((a - SOFT_KNEE) / room).tanh()).copysign(x)
}

pub struct PlaySoundParams {
    pub looped: bool,
    pub volume: f32,
}

impl Default for PlaySoundParams {
    fn default() -> PlaySoundParams {
        PlaySoundParams {
            looped: false,
            volume: 1.,
        }
    }
}
