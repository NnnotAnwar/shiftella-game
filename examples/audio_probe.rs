//! Opens the audio output the way the game does, without a window, and checks it never
//! panics: with a device it reports `ready`, without one the log gets the game's single
//! `warn  audio: no output device, running without sound (…)` line and every sound call is
//! still accepted (patched quad-snd, vendor/README.md). The `windows` CI workflow runs it on a
//! GitHub runner, which has no audio device (and no OpenGL, so the game itself can't start
//! there). Plays nothing audible (volume 0).
//!
//! ```sh
//! SHIFTELLA_SAVES=/tmp/probe cargo run --release --example audio_probe
//! SHIFTELLA_NO_AUDIO_DEVICE=1 SHIFTELLA_SAVES=/tmp/probe cargo run --release --example audio_probe
//! ```
//!
//! Exits 1 if the log has a `PANIC` or the backend never reported its state.

use std::time::Duration;

use shiftella_game::{audio, crashlog};

fn main() {
    crashlog::init();
    crashlog::info("audio probe");
    let ctx = quad_snd::AudioContext::new();
    let silent = audio::check_output_device();
    let status = quad_snd::output_status();
    println!("output: {status:?}");

    // what the game does with a sound: load, play, change volume, stop, delete
    let dir = audio::CC0_DIR;
    let file = std::fs::read_dir(dir)
        .ok()
        .and_then(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "ogg"))
                .min()
        })
        .unwrap_or_else(|| panic!("no .ogg in {dir}"));
    let bytes = std::fs::read(&file).expect("read the sound");
    for _ in 0..3 {
        let sound = quad_snd::Sound::load(&ctx, &bytes);
        let muted = quad_snd::PlaySoundParams {
            looped: true,
            volume: 0.0,
        };
        let playback = sound.play(&ctx, muted);
        playback.set_volume(&ctx, 0.0);
        sound.set_volume(&ctx, 0.0);
        std::thread::sleep(Duration::from_millis(100));
        playback.stop(&ctx);
        sound.stop(&ctx);
        sound.delete(&ctx);
    }
    std::thread::sleep(Duration::from_millis(300));
    crashlog::info(&format!(
        "audio probe done: {} ({})",
        if silent { "silent" } else { "sound on" },
        file.display()
    ));

    let log = crashlog::active_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let run = log
        .rfind(crashlog::RUN_MARK)
        .map_or(log.as_str(), |i| &log[i..]);
    println!("---- shiftella.log (this run) ----\n{}", run.trim_end());
    let mut ok = true;
    if run.contains("PANIC") {
        eprintln!("error: the log has a PANIC");
        ok = false;
    }
    if status == quad_snd::OutputStatus::Pending {
        eprintln!("error: the audio backend never reported its state");
        ok = false;
    }
    std::process::exit(if ok { 0 } else { 1 });
}
