//! The first-launch language picker takes a mouse click (end to end: the real game binary in
//! an invisible screenshot run, a click synthesised through the UI's input by
//! `SHIFTELLA_HOVER` + `SHIFTELLA_CLICK`). The highlighted card used to ignore clicks: its
//! lifted glass blocked its own hit test.
//!
//! macOS only: the run needs a GL window, which CI's Windows runner can't create (and
//! `SHIFTELLA_HIDDEN` keeps the window invisible only on macOS).
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Command;

/// Centre of language card `i` on the 1280×720 picker (one row of four 184×128 cards,
/// 14 pt apart, centred; `screens::menu::MainMenu::language_page`).
fn card_center(i: usize) -> (f32, f32) {
    let total_w = 4.0 * 184.0 + 3.0 * 14.0;
    let x0 = (1280.0 - total_w) / 2.0;
    let y0 = (720.0 - 128.0) / 2.0 + 40.0;
    (x0 + i as f32 * (184.0 + 14.0) + 92.0, y0 + 64.0)
}

fn pick_by_click(card: usize) -> String {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("language_click_{card}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = dir.join("settings.ron");
    let (x, y) = card_center(card);
    let out = Command::new(env!("CARGO_BIN_EXE_shiftella-game"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("SHIFTELLA_HIDDEN", "1")
        .env("SHIFTELLA_WINDOW", "1280x720")
        .env("SHIFTELLA_SCENE", "language")
        .env("SHIFTELLA_SETTINGS", &settings)
        .env("SHIFTELLA_SAVES", dir.join("saves"))
        .env("SHIFTELLA_HOVER", format!("{x},{y}"))
        .env("SHIFTELLA_CLICK", "30")
        .env("SHIFTELLA_FRAMES", "40")
        .env("SHIFTELLA_SHOT", dir.join("shot.png"))
        .env_remove("SHIFTELLA_LANG")
        .output()
        .expect("run the game");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(&settings).unwrap_or_default()
}

#[test]
fn clicking_a_language_card_picks_it() {
    // English (card 1) is highlighted when the picker opens — the card that ignored clicks
    let s = pick_by_click(1);
    assert!(s.contains("language: Some(En)"), "{s}");
    let s = pick_by_click(3);
    assert!(s.contains("language: Some(Ru)"), "{s}");
}
