//! Player settings: language, volumes, UI scale, text speed, fullscreen, pausing.
//! Owner: cutscene agent.
//!
//! Stored as a small RON file in the user's config dir:
//! * macOS — `~/Library/Application Support/Shiftella/settings.ron`
//! * Windows — `%APPDATA%\Shiftella\settings.ron`
//! * Linux — `$XDG_CONFIG_HOME/shiftella/settings.ron` (or `~/.config/shiftella/…`)
//! * fallback — `./settings.ron`. `SHIFTELLA_SETTINGS=<path>` overrides everything (tests, demos).
//!
//! ```ignore
//! let mut settings = Settings::load();          // never fails: defaults on any problem
//! if settings.language.is_none() { /* first launch → language picker */ }
//! settings.music_volume = 0.5;
//! settings.save().ok();
//! ```
//! In-game the same screen is [`settings_panel`] (see `panel.rs`).

pub mod keys;
mod panel;

pub use panel::{PANEL_SIZE, SettingsResponse, panel_rect, set_tab, settings_panel};

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::{I18n, Lang};

/// The translations plus the current language — what every screen needs to show text.
#[derive(Clone, Copy)]
pub struct Locale<'a> {
    pub i18n: &'a I18n,
    pub lang: Lang,
}

impl<'a> Locale<'a> {
    pub fn new(i18n: &'a I18n, lang: Lang) -> Self {
        Locale { i18n, lang }
    }
    /// Text for `key` (falls back to English, then the key itself).
    pub fn tr(&self, key: &'a str) -> &'a str {
        self.i18n.tr(self.lang, key)
    }
    /// Like [`Locale::tr`] for keys built at runtime.
    pub fn tr_owned(&self, key: &str) -> String {
        self.i18n
            .get(self.lang, key)
            .or_else(|| self.i18n.get(Lang::En, key))
            .unwrap_or(key)
            .to_string()
    }
    pub fn trf(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.i18n.trf(self.lang, key, args)
    }
    /// The key exists in this language or in English.
    pub fn has(&self, key: &str) -> bool {
        self.i18n.has(self.lang, key) || self.i18n.has(Lang::En, key)
    }
    /// `key` if it exists, else `fallback` (e.g. a content key with a UI-side fallback).
    pub fn tr_or(&self, key: &'a str, fallback: &'a str) -> &'a str {
        if self.has(key) {
            self.tr(key)
        } else {
            self.tr(fallback)
        }
    }
}

/// Loads `assets/i18n/{cs,en,uk,ru}.ron`; if those are not generated yet, compiles the
/// side-by-side sources in `<dir>/src/*.tr` in memory.
pub fn load_i18n(dir: &str) -> Result<I18n, String> {
    match I18n::load(dir) {
        Ok(i) => Ok(i),
        Err(first) => {
            let tables = crate::i18n::source::compile_dir(&format!("{dir}/src"))
                .map_err(|e| format!("{first}; {e}"))?;
            Ok(I18n::from_tables(tables.map(|t| {
                t.into_iter().collect::<std::collections::HashMap<_, _>>()
            })))
        }
    }
}

/// Typewriter speed of dialogue text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
    /// Whole line at once.
    Instant,
}

impl TextSpeed {
    pub const ALL: [TextSpeed; 4] = [
        TextSpeed::Slow,
        TextSpeed::Normal,
        TextSpeed::Fast,
        TextSpeed::Instant,
    ];

    /// Characters per second for [`crate::ui::DialogueBox::chars_per_sec`] (0 = instant).
    pub fn chars_per_sec(self) -> f32 {
        match self {
            TextSpeed::Slow => 30.0,
            TextSpeed::Normal => 55.0,
            TextSpeed::Fast => 90.0,
            TextSpeed::Instant => 0.0,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(1)
    }

    /// i18n key of the label (`mainmenu.settings.text_speed.<id>`).
    pub fn label_key(self) -> &'static str {
        match self {
            TextSpeed::Slow => "mainmenu.settings.text_speed.slow",
            TextSpeed::Normal => "mainmenu.settings.text_speed.normal",
            TextSpeed::Fast => "mainmenu.settings.text_speed.fast",
            TextSpeed::Instant => "mainmenu.settings.text_speed.instant",
        }
    }
}

/// Settings → Text size: the theme's type scale only (the UI scale stays).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextSize {
    #[default]
    Normal,
    /// 115 %
    Large,
    /// 130 %
    Larger,
}

impl TextSize {
    pub const ALL: [TextSize; 3] = [TextSize::Normal, TextSize::Large, TextSize::Larger];

    /// Multiplier for [`crate::ui::Ui::set_text_scale`].
    pub fn scale(self) -> f32 {
        match self {
            TextSize::Normal => 1.0,
            TextSize::Large => 1.15,
            TextSize::Larger => 1.3,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// "100 %", "115 %", "130 %".
    pub fn label(self) -> String {
        format!("{} %", (self.scale() * 100.0).round() as i32)
    }
}

/// Everything the player can change. Unknown / missing fields fall back to defaults,
/// so old files keep loading after new options appear.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` until the first-launch language picker has been answered.
    pub language: Option<Lang>,
    /// 0..1
    pub music_volume: f32,
    /// 0..1 (sound effects + ambience)
    pub sfx_volume: f32,
    /// UI scale, 0.9–1.3 (applied with `Ui::set_scale`).
    pub ui_scale: f32,
    pub text_speed: TextSpeed,
    /// Cutscene lines advance on their own after a reading pause.
    pub auto_advance: bool,
    pub fullscreen: bool,
    /// Pause the clock when an important event pops up (off by default — cozy flow).
    pub pause_on_events: bool,
    /// Coach marks on the first day and night of a new game (turned off once finished).
    pub show_tutorial: bool,
    /// Relaxed mini-games (design §2.0): wider sweet spots, a quality floor, a Done button.
    pub relaxed_minigames: bool,
    /// Settings → Text size (100 / 115 / 130 %), separate from the UI scale.
    pub text_size: TextSize,
    /// World markers that differ by colour also differ by shape (on by default: the extra
    /// glyphs are small and read as part of the art).
    pub colorblind_markers: bool,
    /// Calm motion (`crate::ui::motion`): camera cuts instead of glides, no bobbing,
    /// pulsing or flicker, no sparkles. Off by default.
    pub calm_motion: bool,
    /// Mini-games and ritual gestures: a tap of Space starts a hold and the next tap ends
    /// it (no holding a key down), and the milk froths to its line on one steady hold (no
    /// re-pressing). Off by default.
    pub tap_to_hold: bool,
    /// Settings → Controls (only the changed actions are stored).
    pub keys: keys::KeyBindings,
    /// Mini-game guide cards already read ("Got it"): game kinds and steps
    /// (`milk_froth`, `tea_steep.spices`, …). Shown once each; "?" reopens them.
    pub minigame_guides: std::collections::BTreeSet<String>,
    /// Ritual gestures whose one-line hint has been seen (`cord`, `needle`, …;
    /// `screens::game::rituals_ui`). Each hint shows once.
    pub ritual_hints: std::collections::BTreeSet<String>,
    /// Sandbox «Challenge»: the most seasons survived per seed (the seed number as text).
    pub challenge_records: std::collections::BTreeMap<String, u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            music_volume: 0.7,
            sfx_volume: 0.8,
            ui_scale: 1.0,
            text_speed: TextSpeed::Normal,
            auto_advance: false,
            fullscreen: false,
            pause_on_events: false,
            show_tutorial: true,
            relaxed_minigames: false,
            text_size: TextSize::Normal,
            colorblind_markers: true,
            calm_motion: false,
            tap_to_hold: false,
            keys: keys::KeyBindings::default(),
            minigame_guides: Default::default(),
            ritual_hints: Default::default(),
            challenge_records: Default::default(),
        }
    }
}

pub const UI_SCALE_MIN: f32 = 0.9;
pub const UI_SCALE_MAX: f32 = 1.3;
/// The UI scale a first launch on a handheld starts with ([`Settings::first_launch`]).
///
/// A Steam Deck's 7" 1280×800 screen has ~2.3× the pixel density of a 24" 1080p monitor
/// and is held ~2× closer, so the same pixels look ~⅔ as large. At 1.2 every type style
/// clears Valve's legibility guide for the Deck (no character under 9 px tall: the 11 pt
/// section headers' capitals are 9.6 px), the UI keeps 1067×667 units (more room than 1.3 on
/// a 720p screen, which every screen was checked at), and 1.25 / 1.3 and the text size stay
/// free for players who want it larger still.
pub const HANDHELD_UI_SCALE: f32 = 1.2;

/// Running on a Steam Deck–class handheld: Steam sets `SteamDeck=1` for the games it starts
/// there (Game Mode and Desktop Mode alike).
pub fn handheld() -> bool {
    std::env::var("SteamDeck").is_ok_and(|v| v.trim() == "1")
}

impl Settings {
    /// The chosen language, or English before the picker was answered.
    pub fn lang(&self) -> Lang {
        self.language.unwrap_or(Lang::En)
    }

    /// First launch: the language picker must be shown.
    pub fn needs_language(&self) -> bool {
        self.language.is_none()
    }

    /// Clamps every value into its valid range (after loading or editing).
    pub fn sanitize(&mut self) {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { d }
        };
        self.music_volume = fix(self.music_volume, 0.0, 1.0, 0.7);
        self.sfx_volume = fix(self.sfx_volume, 0.0, 1.0, 0.8);
        self.ui_scale = fix(self.ui_scale, UI_SCALE_MIN, UI_SCALE_MAX, 1.0);
    }

    /// Where settings live on this machine (see the module docs).
    pub fn path() -> PathBuf {
        if let Ok(p) = std::env::var("SHIFTELLA_SETTINGS")
            && !p.trim().is_empty()
        {
            return PathBuf::from(p);
        }
        config_dir()
            .map(|d| d.join("settings.ron"))
            .unwrap_or_else(|| PathBuf::from("settings.ron"))
    }

    /// Loads from [`Settings::path`], then `./settings.ron`; the first launch's defaults
    /// ([`Settings::first_launch`]) when both are missing or broken. Never fails.
    pub fn load() -> Settings {
        let primary = Self::path();
        if let Some(s) = Self::load_from(&primary) {
            return s;
        }
        Self::load_from(Path::new("settings.ron")).unwrap_or_else(|| Self::first_launch(handheld()))
    }

    /// The settings of a first launch: the defaults, with a larger UI on a handheld's small
    /// screen ([`HANDHELD_UI_SCALE`]). Only ever the starting point — a saved choice (any
    /// UI scale, also 100 %) is kept, and a desktop starts at 100 % as before.
    pub fn first_launch(handheld: bool) -> Settings {
        let mut s = Settings::default();
        if handheld {
            s.ui_scale = HANDHELD_UI_SCALE;
        }
        s
    }

    /// Reads one file. `None` if it is missing or unreadable.
    pub fn load_from(path: &Path) -> Option<Settings> {
        let text = std::fs::read_to_string(path).ok()?;
        match Self::from_ron(&text) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("warning: {}: {e} — using default settings", path.display());
                None
            }
        }
    }

    /// Records a finished Challenge run; returns the seed's best before it.
    pub fn record_challenge(&mut self, seed: u64, seasons: u32) -> Option<u32> {
        let e = self.challenge_records.entry(seed.to_string());
        let before = match &e {
            std::collections::btree_map::Entry::Occupied(o) => Some(*o.get()),
            std::collections::btree_map::Entry::Vacant(_) => None,
        };
        let v = e.or_insert(0);
        *v = (*v).max(seasons);
        before
    }

    pub fn from_ron(text: &str) -> Result<Settings, String> {
        let mut s: Settings = ron::from_str(text).map_err(|e| e.to_string())?;
        s.sanitize();
        Ok(s)
    }

    pub fn to_ron(&self) -> String {
        let cfg = ron::ser::PrettyConfig::new().depth_limit(2);
        ron::ser::to_string_pretty(self, cfg).unwrap_or_default()
    }

    /// Writes to [`Settings::path`] (creating the folder); falls back to `./settings.ron`.
    /// Returns the path that was written.
    pub fn save(&self) -> Result<PathBuf, String> {
        let primary = Self::path();
        match self.save_to(&primary) {
            Ok(()) => Ok(primary),
            Err(e) => {
                let local = PathBuf::from("settings.ron");
                self.save_to(&local).map(|_| local).map_err(|e2| {
                    let msg = format!("{e}; {e2}");
                    crate::crashlog::warn(&format!("can't save the settings: {msg}"));
                    msg
                })
            }
        }
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent()
            && !dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        // through a temporary file and a rename: a quit or crash mid-write never leaves a
        // half-written file, which would load as broken and bring back the first launch
        // (language picker, default volumes, lost Challenge records)
        let tmp = path.with_extension("ron.tmp");
        std::fs::write(&tmp, self.to_ron()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", path.display())
        })
    }

    /// Applies the display options that live outside the settings screen: UI scale, text
    /// size, colour-blind markers, calm motion and the key bindings (cheap: the app calls it every frame).
    pub fn apply_ui(&self, ui: &mut crate::ui::Ui) {
        if (ui.scale() - self.ui_scale).abs() > 0.001 {
            ui.set_scale(self.ui_scale);
        }
        ui.set_text_scale(self.text_size.scale());
        crate::render::set_marker_shapes(self.colorblind_markers);
        crate::ui::motion::set_calm(self.calm_motion);
        keys::install(&self.keys);
    }

    /// Applies the window-related options (fullscreen) to the macroquad window.
    pub fn apply_window(&self) {
        // an invisible automation run never goes fullscreen (crate::platform)
        if crate::platform::automation_hidden() {
            return;
        }
        macroquad::window::set_fullscreen(self.fullscreen);
    }
}

pub(crate) fn config_dir() -> Option<PathBuf> {
    use crate::platform::{DATA_DIR, DATA_DIR_LOWER};
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library/Application Support").join(DATA_DIR));
    }
    if cfg!(target_os = "windows") {
        return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(DATA_DIR));
    }
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|x| !x.is_empty()) {
        return Some(PathBuf::from(x).join(DATA_DIR_LOWER));
    }
    home.map(|h| h.join(".config").join(DATA_DIR_LOWER))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handheld_first_launch_starts_with_a_larger_ui_and_a_desktop_as_before() {
        assert_eq!(Settings::first_launch(false), Settings::default());
        let deck = Settings::first_launch(true);
        assert_eq!(deck.ui_scale, HANDHELD_UI_SCALE);
        assert!((UI_SCALE_MIN..=UI_SCALE_MAX).contains(&HANDHELD_UI_SCALE));
        // nothing else changes, and it survives a save / load
        assert_eq!(
            Settings {
                ui_scale: 1.0,
                ..deck.clone()
            },
            Settings::default()
        );
        assert_eq!(Settings::from_ron(&deck.to_ron()).unwrap(), deck);
        // a player's own choice is never overridden: only a missing file gets the default
        let mine = Settings::from_ron("(language: Some(En), ui_scale: 1.0)").unwrap();
        assert_eq!(mine.ui_scale, 1.0);
    }

    #[test]
    fn round_trip_through_ron() {
        let s = Settings {
            language: Some(Lang::Uk),
            music_volume: 0.25,
            sfx_volume: 0.5,
            ui_scale: 1.2,
            text_speed: TextSpeed::Fast,
            auto_advance: true,
            fullscreen: true,
            pause_on_events: true,
            show_tutorial: false,
            relaxed_minigames: true,
            text_size: TextSize::Larger,
            colorblind_markers: false,
            calm_motion: true,
            tap_to_hold: true,
            keys: {
                let mut k = keys::KeyBindings::default();
                k.set(keys::Action::Crew, macroquad::prelude::KeyCode::N);
                k
            },
            minigame_guides: ["tea_steep".to_string(), "flourish".to_string()].into(),
            ritual_hints: ["cord".to_string()].into(),
            challenge_records: [("2039".to_string(), 4)].into(),
        };
        let back = Settings::from_ron(&s.to_ron()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn round_trip_through_a_file() {
        let dir = std::env::temp_dir().join(format!("shiftella-settings-{}", std::process::id()));
        let path = dir.join("nested/settings.ron");
        let s = Settings {
            language: Some(Lang::Ru),
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), Some(s.clone()));
        // a second save replaces the file and leaves no temporary file behind
        let louder = Settings {
            music_volume: 1.0,
            ..s
        };
        louder.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), Some(louder));
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("settings.ron")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_fields_and_bad_values_fall_back() {
        let s = Settings::from_ron("(language: Some(Cs), ui_scale: 7.0)").unwrap();
        assert_eq!(s.language, Some(Lang::Cs));
        assert_eq!(s.ui_scale, UI_SCALE_MAX);
        assert_eq!(s.music_volume, Settings::default().music_volume);
        assert!(!s.pause_on_events, "pause on events is off by default");
        assert!(Settings::from_ron("not ron").is_err());
    }

    #[test]
    fn a_saved_slovak_choice_becomes_czech() {
        // Slovak was dropped (2026-11-26); older settings files still say `Some(Sk)`.
        let s = Settings::from_ron("(language: Some(Sk), music_volume: 0.3)").unwrap();
        assert_eq!(s.language, Some(Lang::Cs));
        assert_eq!(s.music_volume, 0.3);
        assert!(!s.needs_language(), "no second trip through the picker");
        let ru = Settings::from_ron("(language: Some(Ru))").unwrap();
        assert_eq!(ru.language, Some(Lang::Ru));
    }

    #[test]
    fn old_files_get_the_access_defaults() {
        // a settings file from before the accessibility options
        let s = Settings::from_ron("(language: Some(Cs), ui_scale: 1.2, relaxed_minigames: true)")
            .unwrap();
        assert_eq!(s.text_size, TextSize::Normal);
        assert!(s.colorblind_markers);
        assert!(
            !s.calm_motion && !s.tap_to_hold,
            "motion and holds stay as they were"
        );
        assert!(s.keys.is_default());
        let t = Settings::from_ron(r#"(text_size: Larger, keys: {"pause": "P"})"#).unwrap();
        assert_eq!(t.text_size.scale(), 1.3);
        assert_eq!(
            t.keys.key(keys::Action::Pause),
            macroquad::prelude::KeyCode::P
        );
    }

    #[test]
    fn a_0_3_7_settings_file_walks_with_wasd_and_pans_with_the_arrows() {
        // a whole settings file of 0.3.7 (WASD and the arrows both walked her then)
        let s = Settings::from_ron(
            r#"(
    language: Some(Cs),
    music_volume: 0.4,
    sfx_volume: 0.8,
    ui_scale: 1.1,
    text_speed: Normal,
    auto_advance: false,
    fullscreen: false,
    pause_on_events: false,
    show_tutorial: false,
    relaxed_minigames: false,
    text_size: Large,
    colorblind_markers: true,
    keys: {"crew": "N", "follow_cam": "Y"},
    minigame_guides: ["tea_steep"],
    ritual_hints: [],
    challenge_records: {},
)"#,
        )
        .unwrap();
        use keys::{Action, MOVE, PAN};
        use macroquad::prelude::KeyCode::*;
        assert_eq!(MOVE.map(|a| s.keys.key(a)), [W, A, S, D]);
        assert_eq!(PAN.map(|a| s.keys.key(a)), [Up, Left, Down, Right]);
        assert_eq!(s.keys.key(Action::Crew), N);
        assert_eq!(s.keys.key(Action::FollowCam), Y);
        assert!(s.keys.conflicts().is_empty());
        // and it saves back without the defaults spelled out
        let again = s.to_ron();
        assert!(
            !again.contains("move_") && !again.contains("pan_"),
            "{again}"
        );
        assert_eq!(Settings::from_ron(&again).unwrap(), s);
    }

    #[test]
    fn calm_motion_and_tap_to_hold_save_and_load() {
        // a 0.3.10 file has neither: both off, and it loads unchanged otherwise
        let old = Settings::from_ron("(language: Some(Uk), text_size: Large)").unwrap();
        assert!(!old.calm_motion && !old.tap_to_hold);
        assert_eq!(old.text_size, TextSize::Large);
        let on = Settings {
            calm_motion: true,
            tap_to_hold: true,
            ..old.clone()
        };
        let text = on.to_ron();
        assert!(text.contains("calm_motion: true") && text.contains("tap_to_hold: true"));
        assert_eq!(Settings::from_ron(&text).unwrap(), on);
        // through a file as well
        let dir = std::env::temp_dir().join(format!("shiftella-access-{}", std::process::id()));
        let path = dir.join("settings.ron");
        on.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), Some(on));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn text_sizes() {
        let scales: Vec<f32> = TextSize::ALL.iter().map(|t| t.scale()).collect();
        assert_eq!(scales, vec![1.0, 1.15, 1.3]);
        assert_eq!(TextSize::Large.label(), "115 %");
        for t in TextSize::ALL {
            assert_eq!(TextSize::ALL[t.index()], t);
        }
    }

    #[test]
    fn first_launch_needs_the_language_picker() {
        let s = Settings::default();
        assert!(s.needs_language());
        assert_eq!(s.lang(), Lang::En);
    }

    #[test]
    fn text_speeds_map_to_typewriter_rates() {
        assert_eq!(TextSpeed::Instant.chars_per_sec(), 0.0);
        assert!(TextSpeed::Slow.chars_per_sec() < TextSpeed::Fast.chars_per_sec());
        for s in TextSpeed::ALL {
            assert_eq!(TextSpeed::ALL[s.index()], s);
        }
    }
}
