//! The author's links (`anwar-os.com · GitHub`) take a mouse click in the main menu's corner and
//! in the credits (end to end: the real game binary in an invisible screenshot run, a click
//! synthesised by `SHIFTELLA_HOVER` + `SHIFTELLA_CLICK`). An automation run never starts a
//! browser: the click is only logged (`open url: …` in `shiftella.log`).
//!
//! macOS only, like `language_click.rs`: the run needs a GL window, which CI's Windows runner
//! can't create.
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Command;

/// Runs `scene` at 1280×720 in English with a click at `(x, y)` on UI frame 30; returns the
/// run's log.
fn click(name: &str, scene: &str, x: f32, y: f32, extra: &[(&str, &str)]) -> String {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("author_links_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let saves = dir.join("saves");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shiftella-game"));
    cmd.current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("SHIFTELLA_HIDDEN", "1")
        .env("SHIFTELLA_WINDOW", "1280x720")
        .env("SHIFTELLA_SCENE", scene)
        .env("SHIFTELLA_LANG", "en")
        .env("SHIFTELLA_SETTINGS", dir.join("settings.ron"))
        .env("SHIFTELLA_SAVES", &saves)
        .env("SHIFTELLA_HOVER", format!("{x},{y}"))
        .env("SHIFTELLA_CLICK", "30")
        .env("SHIFTELLA_FRAMES", "40")
        .env("SHIFTELLA_SHOT", dir.join("shot.png"));
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run the game");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(saves.join("shiftella.log")).unwrap_or_default()
}

// The menu row is right-aligned left of the version on the footer's baseline (720 − 26):
// `anwar-os.com` spans about x 1018–1101, `GitHub` 1118–1158 (`MainMenu::main_page`).

#[test]
fn the_menu_links_open_their_pages() {
    let log = click("menu_site", "menu", 1060.0, 690.0, &[]);
    assert!(log.contains("open url: https://anwar-os.com "), "{log}");
    let log = click("menu_github", "menu", 1138.0, 690.0, &[]);
    assert!(
        log.contains("open url: https://github.com/NnnotAnwar "),
        "{log}"
    );
    // the footer text left of them is not a link
    let log = click("menu_none", "menu", 300.0, 690.0, &[]);
    assert!(!log.contains("open url"), "{log}");
}

#[test]
fn the_credits_link_opens_without_leaving_the_credits() {
    // `SHIFTELLA_T=30`: by the click (frame 30) the row under «Made by» is at y ≈ 309, centred
    // (`GitHub` around x 690) — the scroll is deterministic in screenshot runs (1/60 s a frame)
    let log = click(
        "credits_github",
        "credits",
        690.0,
        309.0,
        &[("SHIFTELLA_T", "30")],
    );
    assert!(
        log.contains("open url: https://github.com/NnnotAnwar "),
        "{log}"
    );
    // a click on a link is not the «click anywhere to leave» of the credits …
    assert!(!log.contains("scene: menu"), "{log}");
    // … which a click beside it still is
    let log = click(
        "credits_beside",
        "credits",
        300.0,
        309.0,
        &[("SHIFTELLA_T", "30")],
    );
    assert!(!log.contains("open url"), "{log}");
    assert!(log.contains("scene: menu"), "{log}");
}
