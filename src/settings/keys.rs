//! Key rebinding for the main actions (Settings → Controls).
//!
//! The bindings are saved in the settings file as a small map of *changes* from the defaults
//! (`keys: {"crew": "V"}`), so new actions and new defaults reach old files untouched. The
//! game reads the live bindings through [`key`] / [`pressed`] / [`label`] (installed once a
//! frame by the app from the settings, see [`install`]); texts that name a key use tokens
//! (`{key.crew}`, `{Key.pause}` capitalised) that [`crate::i18n::I18n::apply_keys`] fills.
//!
//! ```ignore
//! if keys::pressed(ui, Action::Crew) { /* toggle the crew panel */ }
//! Button::new("Crew").shortcut(&keys::label(Action::Crew));
//! ```

use std::cell::RefCell;
use std::collections::BTreeMap;

use macroquad::prelude::KeyCode;
use serde::{Deserialize, Serialize};

/// A rebindable action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    /// Walking as Karolina at night (`sim::steer`, default WASD). By day, in build mode and
    /// with a panel open they move the camera instead (she can't walk then).
    MoveUp,
    MoveLeft,
    MoveDown,
    MoveRight,
    /// The camera alone (default the arrows): pans it, and lets her walk out of view until she
    /// is steered again (`screens::game::steer_ui`).
    PanUp,
    PanLeft,
    PanDown,
    PanRight,
    Crew,
    Duties,
    App,
    Build,
    Log,
    Book,
    Journal,
    Photo,
    Jukebox,
    Moment,
    /// E: the thing beside her (walking as Karolina, `sim::steer`), else the nearest chore.
    Chore,
    Greet,
    Queue,
    /// The camera follows Karolina's steps (WASD at night) / stays put.
    FollowCam,
    /// "Open the doors" in the preparation, "Close up" in the closing half hour.
    Doors,
    Pause,
    Speed1,
    Speed2,
    Speed3,
    Help,
    Mute,
    /// Fullscreen on / off — anywhere, menus included (`app::run`; Alt+Enter does it too).
    Fullscreen,
}

impl Action {
    /// In the order of the Controls list (the two direction groups share a row each).
    pub const ALL: [Action; 30] = [
        Action::MoveUp,
        Action::MoveLeft,
        Action::MoveDown,
        Action::MoveRight,
        Action::PanUp,
        Action::PanLeft,
        Action::PanDown,
        Action::PanRight,
        Action::Crew,
        Action::Duties,
        Action::App,
        Action::Build,
        Action::Log,
        Action::Book,
        Action::Journal,
        Action::Photo,
        Action::Jukebox,
        Action::Moment,
        Action::Chore,
        Action::Greet,
        Action::Queue,
        Action::FollowCam,
        Action::Doors,
        Action::Pause,
        Action::Speed1,
        Action::Speed2,
        Action::Speed3,
        Action::Help,
        Action::Mute,
        Action::Fullscreen,
    ];

    /// Stable id (settings file, i18n tokens `{key.<id>}`, label `access.action.<id>`).
    pub fn id(self) -> &'static str {
        match self {
            Action::MoveUp => "move_up",
            Action::MoveLeft => "move_left",
            Action::MoveDown => "move_down",
            Action::MoveRight => "move_right",
            Action::PanUp => "pan_up",
            Action::PanLeft => "pan_left",
            Action::PanDown => "pan_down",
            Action::PanRight => "pan_right",
            Action::Crew => "crew",
            Action::Duties => "duties",
            Action::App => "app",
            Action::Build => "build",
            Action::Log => "log",
            Action::Book => "book",
            Action::Journal => "journal",
            Action::Photo => "photo",
            Action::Jukebox => "jukebox",
            Action::Moment => "moment",
            Action::Chore => "chore",
            Action::Greet => "greet",
            Action::Queue => "queue",
            Action::FollowCam => "follow_cam",
            Action::Doors => "doors",
            Action::Pause => "pause",
            Action::Speed1 => "speed1",
            Action::Speed2 => "speed2",
            Action::Speed3 => "speed3",
            Action::Help => "help",
            Action::Mute => "mute",
            Action::Fullscreen => "fullscreen",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| a.id() == id)
    }

    /// i18n key of the row label in Settings → Controls.
    pub fn label_key(self) -> String {
        format!("access.action.{}", self.id())
    }

    pub fn default_key(self) -> KeyCode {
        match self {
            Action::MoveUp => KeyCode::W,
            Action::MoveLeft => KeyCode::A,
            Action::MoveDown => KeyCode::S,
            Action::MoveRight => KeyCode::D,
            Action::PanUp => KeyCode::Up,
            Action::PanLeft => KeyCode::Left,
            Action::PanDown => KeyCode::Down,
            Action::PanRight => KeyCode::Right,
            Action::Crew => KeyCode::C,
            Action::Duties => KeyCode::H,
            Action::App => KeyCode::T,
            Action::Build => KeyCode::B,
            Action::Log => KeyCode::L,
            Action::Book => KeyCode::K,
            Action::Journal => KeyCode::J,
            Action::Photo => KeyCode::P,
            Action::Jukebox => KeyCode::V,
            Action::Moment => KeyCode::F,
            Action::Chore => KeyCode::E,
            Action::Greet => KeyCode::G,
            Action::Queue => KeyCode::Q,
            Action::FollowCam => KeyCode::Z,
            Action::Doors => KeyCode::O,
            Action::Pause => KeyCode::Space,
            Action::Speed1 => KeyCode::Key1,
            Action::Speed2 => KeyCode::Key2,
            Action::Speed3 => KeyCode::Key3,
            Action::Help => KeyCode::F1,
            Action::Mute => KeyCode::M,
            Action::Fullscreen => KeyCode::F11,
        }
    }

    /// One of the eight direction actions (walking / the camera): these may take WASD and the
    /// arrows, which stay reserved for every other action.
    pub fn is_direction(self) -> bool {
        MOVE.contains(&self) || PAN.contains(&self)
    }

    /// The step of a direction action on the screen (x right, y down); `(0, 0)` for the rest.
    pub fn step(self) -> (i8, i8) {
        match self {
            Action::MoveUp | Action::PanUp => (0, -1),
            Action::MoveDown | Action::PanDown => (0, 1),
            Action::MoveLeft | Action::PanLeft => (-1, 0),
            Action::MoveRight | Action::PanRight => (1, 0),
            _ => (0, 0),
        }
    }
}

/// Walking as Karolina, in the Controls row's order (up, left, down, right — W A S D).
pub const MOVE: [Action; 4] = [
    Action::MoveUp,
    Action::MoveLeft,
    Action::MoveDown,
    Action::MoveRight,
];

/// The camera alone, in the same order (default ↑ ← ↓ →).
pub const PAN: [Action; 4] = [
    Action::PanUp,
    Action::PanLeft,
    Action::PanDown,
    Action::PanRight,
];

/// The direction `group` ([`MOVE`] / [`PAN`]) holds when `down` says which keys are down:
/// each axis −1, 0 or 1 (opposite keys cancel). Pure — the game passes `is_key_down`.
pub fn held_dir(b: &KeyBindings, group: &[Action; 4], down: impl Fn(KeyCode) -> bool) -> (i8, i8) {
    let mut d = (0i8, 0i8);
    for a in group {
        if down(b.key(*a)) {
            let (x, y) = a.step();
            d.0 += x;
            d.1 += y;
        }
    }
    (d.0.clamp(-1, 1), d.1.clamp(-1, 1))
}

/// The live [`held_dir`] of `group` from the keyboard (needs the window).
pub fn held(group: &[Action; 4], down: impl Fn(KeyCode) -> bool) -> (i8, i8) {
    CURRENT.with(|c| held_dir(&c.borrow(), group, down))
}

/// The player's bindings: only the actions moved away from their default key.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KeyBindings {
    /// action id → key name ([`key_name`]); unknown ids / names are ignored on read.
    changed: BTreeMap<String, String>,
}

impl KeyBindings {
    /// The key bound to `a`.
    pub fn key(&self, a: Action) -> KeyCode {
        self.changed
            .get(a.id())
            .and_then(|n| key_from_name(n))
            .filter(|k| allowed(a, *k))
            .unwrap_or_else(|| a.default_key())
    }

    /// Binds `a` to `k` (back to the default drops the entry). Reserved keys are refused.
    pub fn set(&mut self, a: Action, k: KeyCode) -> bool {
        if !allowed(a, k) {
            return false;
        }
        if k == a.default_key() {
            self.changed.remove(a.id());
        } else if let Some(n) = key_name(k) {
            self.changed.insert(a.id().to_string(), n.to_string());
        } else {
            return false;
        }
        true
    }

    /// Everything back to the defaults.
    pub fn reset(&mut self) {
        self.changed.clear();
    }

    pub fn is_default(&self) -> bool {
        Action::ALL.iter().all(|a| self.key(*a) == a.default_key())
    }

    /// Another action on the same key as `a` (the first one in [`Action::ALL`] order).
    pub fn conflict_of(&self, a: Action) -> Option<Action> {
        let k = self.key(a);
        Action::ALL
            .iter()
            .copied()
            .find(|b| *b != a && self.key(*b) == k)
    }

    /// Every pair of actions that share a key (each pair once).
    pub fn conflicts(&self) -> Vec<(Action, Action)> {
        let mut out = Vec::new();
        for (i, a) in Action::ALL.iter().enumerate() {
            for b in &Action::ALL[i + 1..] {
                if self.key(*a) == self.key(*b) {
                    out.push((*a, *b));
                }
            }
        }
        out
    }

    /// Action id → keycap badge, for every action (what
    /// [`crate::i18n::I18n::apply_keys`] fills the `{key.<id>}` tokens with).
    /// Also `move` / `pan`: the four keys of a direction group at once (`{key.move}` → "WASD",
    /// `{key.pan}` → "↑ ← ↓ →").
    pub fn badges(&self) -> BTreeMap<&'static str, String> {
        let mut m: BTreeMap<&'static str, String> = Action::ALL
            .iter()
            .map(|a| (a.id(), badge(self.key(*a))))
            .collect();
        m.insert("move", self.group_badge(&MOVE));
        m.insert("pan", self.group_badge(&PAN));
        m
    }

    /// The four keys of a direction group in one badge: letters run together ("WASD", "IJKL"),
    /// other single glyphs are spaced ("↑ ← ↓ →"), longer names get slashes ("Num 8/Num 4/…").
    pub fn group_badge(&self, group: &[Action; 4]) -> String {
        let b: Vec<String> = group.iter().map(|a| badge(self.key(*a))).collect();
        if b.iter().all(|s| s.chars().count() == 1) {
            if b.iter().all(|s| s.chars().all(|c| c.is_ascii_alphabetic())) {
                b.concat()
            } else {
                b.join(" ")
            }
        } else {
            b.join("/")
        }
    }
}

/// Keys that keep a fixed meaning and can't be bound: Esc / Enter, the camera and walking
/// as Karolina (WASD, arrows, Home — the direction actions may still take WASD and the
/// arrows, see [`allowed`]), the ticket rail ([ ]), Backspace (cancel), build mode (R, X, Tab)
/// and the modifiers. `None` = free to bind; otherwise the i18n key of the reason.
pub fn reserved_reason(k: KeyCode) -> Option<&'static str> {
    use KeyCode::*;
    Some(match k {
        Escape | Enter | KpEnter => "access.reserved.menu",
        W | A | S | D | Up | Down | Left | Right | Home => "access.reserved.camera",
        LeftBracket | RightBracket | Backspace => "access.reserved.rail",
        R | X | Tab => "access.reserved.build",
        LeftShift | RightShift | LeftControl | RightControl | LeftAlt | RightAlt | LeftSuper
        | RightSuper | CapsLock | F3 => "access.reserved.other",
        _ => return None,
    })
}

/// A key the player may bind an action to.
pub fn bindable(k: KeyCode) -> bool {
    reserved_reason(k).is_none() && key_name(k).is_some()
}

/// WASD and the arrows: free for the direction actions only.
fn direction_key(k: KeyCode) -> bool {
    use KeyCode::*;
    matches!(k, W | A | S | D | Up | Down | Left | Right)
}

/// A key `a` may be bound to: any [`bindable`] key, and WASD / the arrows for walking and the
/// camera (the other actions keep away from them: menus, lists, panels and the mini-games read
/// those keys directly).
pub fn allowed(a: Action, k: KeyCode) -> bool {
    bindable(k) || (a.is_direction() && direction_key(k))
}

/// Why `k` can't be bound to `a` (the i18n key of the reason), `None` = it can (or the key
/// simply isn't offered).
pub fn refusal(a: Action, k: KeyCode) -> Option<&'static str> {
    if allowed(a, k) {
        None
    } else {
        reserved_reason(k)
    }
}

/// Saved name of a key (`"C"`, `"F1"`, `"Space"`, `"1"`); `None` for keys we don't offer.
pub fn key_name(k: KeyCode) -> Option<&'static str> {
    KEY_NAMES.iter().find(|(c, _)| *c == k).map(|(_, n)| *n)
}

pub fn key_from_name(name: &str) -> Option<KeyCode> {
    KEY_NAMES
        .iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(name))
        .map(|(c, _)| *c)
}

/// How a key is written on a keycap badge (short, the same in every language: "Space").
pub fn badge(k: KeyCode) -> String {
    match key_name(k) {
        Some(n) if n.starts_with("Num") => format!("Num {}", &n[3..]),
        Some("Comma") => ",".into(),
        Some("Period") => ".".into(),
        Some("Minus") => "-".into(),
        Some("Equal") => "=".into(),
        Some("Slash") => "/".into(),
        Some("Semicolon") => ";".into(),
        Some("Apostrophe") => "'".into(),
        Some("Backslash") => "\\".into(),
        Some("Grave") => "`".into(),
        Some("PageUp") => "PgUp".into(),
        Some("PageDown") => "PgDn".into(),
        Some("Delete") => "Del".into(),
        Some("Insert") => "Ins".into(),
        Some("Up") => "↑".into(),
        Some("Down") => "↓".into(),
        Some("Left") => "←".into(),
        Some("Right") => "→".into(),
        Some(n) => n.to_string(),
        None => "?".into(),
    }
}

const KEY_NAMES: &[(KeyCode, &str)] = {
    use KeyCode::*;
    &[
        (A, "A"),
        (B, "B"),
        (C, "C"),
        (D, "D"),
        (E, "E"),
        (F, "F"),
        (G, "G"),
        (H, "H"),
        (I, "I"),
        (J, "J"),
        (K, "K"),
        (L, "L"),
        (M, "M"),
        (N, "N"),
        (O, "O"),
        (P, "P"),
        (Q, "Q"),
        (R, "R"),
        (S, "S"),
        (T, "T"),
        (U, "U"),
        (V, "V"),
        (W, "W"),
        (X, "X"),
        (Y, "Y"),
        (Z, "Z"),
        (Key0, "0"),
        (Key1, "1"),
        (Key2, "2"),
        (Key3, "3"),
        (Key4, "4"),
        (Key5, "5"),
        (Key6, "6"),
        (Key7, "7"),
        (Key8, "8"),
        (Key9, "9"),
        (F1, "F1"),
        (F2, "F2"),
        (F4, "F4"),
        (F5, "F5"),
        (F6, "F6"),
        (F7, "F7"),
        (F8, "F8"),
        (F9, "F9"),
        (F10, "F10"),
        (F11, "F11"),
        (F12, "F12"),
        (Space, "Space"),
        (Comma, "Comma"),
        (Period, "Period"),
        (Minus, "Minus"),
        (Equal, "Equal"),
        (Slash, "Slash"),
        (Semicolon, "Semicolon"),
        (Apostrophe, "Apostrophe"),
        (Backslash, "Backslash"),
        (GraveAccent, "Grave"),
        (Insert, "Insert"),
        (Delete, "Delete"),
        (PageUp, "PageUp"),
        (PageDown, "PageDown"),
        (End, "End"),
        (Kp0, "Num0"),
        (Kp1, "Num1"),
        (Kp2, "Num2"),
        (Kp3, "Num3"),
        (Kp4, "Num4"),
        (Kp5, "Num5"),
        (Kp6, "Num6"),
        (Kp7, "Num7"),
        (Kp8, "Num8"),
        (Kp9, "Num9"),
        // the arrows: the camera's by default (walking / the camera only)
        (Up, "Up"),
        (Down, "Down"),
        (Left, "Left"),
        (Right, "Right"),
        // reserved (named so a saved file can mention them; never bindable)
        (Escape, "Escape"),
        (Enter, "Enter"),
        (Tab, "Tab"),
        (Backspace, "Backspace"),
        (Home, "Home"),
        (LeftBracket, "LeftBracket"),
        (RightBracket, "RightBracket"),
    ]
};

thread_local! {
    static CURRENT: RefCell<KeyBindings> = RefCell::new(KeyBindings::default());
}

/// Makes `b` the live bindings (the app does this from the settings every frame).
pub fn install(b: &KeyBindings) {
    CURRENT.with(|c| {
        if *c.borrow() != *b {
            *c.borrow_mut() = b.clone();
        }
    });
}

/// The live key of `a`.
pub fn key(a: Action) -> KeyCode {
    CURRENT.with(|c| c.borrow().key(a))
}

/// The live key of `a` as a keycap badge ("C", "F1", "Space").
pub fn label(a: Action) -> String {
    badge(key(a))
}

/// `a`'s key was pressed this frame (and no widget took it).
pub fn pressed(ui: &crate::ui::Ui, a: Action) -> bool {
    ui.key(key(a))
}

/// The duties board's old key P (the former priorities panel) still works while P isn't
/// given to anything but the camera (photo mode at night).
pub fn legacy_duties_p() -> bool {
    CURRENT.with(|c| {
        let b = c.borrow();
        Action::ALL
            .iter()
            .all(|a| *a == Action::Photo || b.key(*a) != KeyCode::P)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_no_conflicts_and_are_bindable() {
        let b = KeyBindings::default();
        assert!(b.conflicts().is_empty(), "{:?}", b.conflicts());
        for a in Action::ALL {
            assert!(allowed(a, a.default_key()), "{a:?}");
            assert_eq!(b.key(a), a.default_key());
            assert_eq!(Action::from_id(a.id()), Some(a));
        }
        assert!(b.is_default());
    }

    #[test]
    fn rebinding_round_trips_through_ron() {
        let mut b = KeyBindings::default();
        assert!(b.set(Action::Crew, KeyCode::N));
        assert!(b.set(Action::Pause, KeyCode::F5));
        assert!(b.set(Action::Help, KeyCode::F1), "back to default");
        let text = ron::to_string(&b).unwrap();
        assert!(text.contains("crew") && !text.contains("help"), "{text}");
        let back: KeyBindings = ron::from_str(&text).unwrap();
        assert_eq!(back, b);
        assert_eq!(back.key(Action::Crew), KeyCode::N);
        assert_eq!(back.key(Action::Pause), KeyCode::F5);
        assert_eq!(back.key(Action::Build), KeyCode::B);
        // setting the default again removes the change
        let mut c = back.clone();
        c.set(Action::Crew, KeyCode::C);
        c.set(Action::Pause, KeyCode::Space);
        assert!(c.is_default());
        b.reset();
        assert!(b.is_default());
    }

    #[test]
    fn conflicts_are_reported_both_ways() {
        let mut b = KeyBindings::default();
        assert!(b.set(Action::Log, KeyCode::C));
        assert_eq!(b.conflicts(), vec![(Action::Crew, Action::Log)]);
        assert_eq!(b.conflict_of(Action::Crew), Some(Action::Log));
        assert_eq!(b.conflict_of(Action::Log), Some(Action::Crew));
        assert_eq!(b.conflict_of(Action::Build), None);
        b.set(Action::Crew, KeyCode::L);
        assert!(b.conflicts().is_empty(), "a swap clears it");
    }

    #[test]
    fn reserved_keys_are_refused_and_junk_is_ignored() {
        let mut b = KeyBindings::default();
        for k in [
            KeyCode::Escape,
            KeyCode::W,
            KeyCode::Left,
            KeyCode::R,
            KeyCode::Enter,
        ] {
            assert!(!b.set(Action::Crew, k), "{k:?}");
        }
        assert!(b.is_default());
        let junk: KeyBindings =
            ron::from_str(r#"{"crew": "W", "nonsense": "Q", "build": "NoSuchKey", "log": "q"}"#)
                .unwrap();
        assert_eq!(
            junk.key(Action::Crew),
            KeyCode::C,
            "a reserved key falls back"
        );
        assert_eq!(junk.key(Action::Build), KeyCode::B);
        assert_eq!(
            junk.key(Action::Log),
            KeyCode::Q,
            "names are case-insensitive"
        );
    }

    #[test]
    fn badges_and_names() {
        assert_eq!(badge(KeyCode::Space), "Space");
        assert_eq!(badge(KeyCode::Key2), "2");
        assert_eq!(badge(KeyCode::Kp4), "Num 4");
        assert_eq!(badge(KeyCode::Comma), ",");
        for (k, n) in KEY_NAMES {
            assert_eq!(key_from_name(n), Some(*k));
        }
    }

    #[test]
    fn the_old_p_key_steps_aside() {
        install(&KeyBindings::default());
        assert!(legacy_duties_p());
        let mut b = KeyBindings::default();
        b.set(Action::Book, KeyCode::P);
        install(&b);
        assert!(!legacy_duties_p());
        install(&KeyBindings::default());
    }

    #[test]
    fn walking_is_wasd_and_the_camera_is_the_arrows() {
        let b = KeyBindings::default();
        let keys = |g: &[Action; 4]| g.map(|a| b.key(a));
        use KeyCode::*;
        assert_eq!(keys(&MOVE), [W, A, S, D]);
        assert_eq!(keys(&PAN), [Up, Left, Down, Right]);
        let badges = b.badges();
        assert_eq!(badges["move"], "WASD");
        assert_eq!(badges["pan"], "↑ ← ↓ →");
        assert_eq!(badges["pan_left"], "←");
        // the held direction of each group (opposite keys cancel)
        let down = |ks: &'static [KeyCode]| move |k: KeyCode| ks.contains(&k);
        assert_eq!(held_dir(&b, &MOVE, down(&[W, D])), (1, -1));
        assert_eq!(
            held_dir(&b, &MOVE, down(&[Up, Left])),
            (0, 0),
            "arrows don't walk"
        );
        assert_eq!(held_dir(&b, &PAN, down(&[Up, Left])), (-1, -1));
        assert_eq!(
            held_dir(&b, &PAN, down(&[W, A])),
            (0, 0),
            "WASD isn't the pan"
        );
        assert_eq!(held_dir(&b, &PAN, down(&[Left, Right, Down])), (0, 1));
    }

    #[test]
    fn the_direction_groups_rebind_and_swap() {
        let mut b = KeyBindings::default();
        // the arrows for walking: a conflict with the camera until the camera moves away
        for (a, k) in MOVE
            .iter()
            .zip([KeyCode::Up, KeyCode::Left, KeyCode::Down, KeyCode::Right])
        {
            assert!(b.set(*a, k), "{a:?}");
        }
        assert_eq!(b.conflicts().len(), 4);
        assert_eq!(b.conflict_of(Action::MoveUp), Some(Action::PanUp));
        for (a, k) in PAN
            .iter()
            .zip([KeyCode::W, KeyCode::A, KeyCode::S, KeyCode::D])
        {
            assert!(b.set(*a, k), "{a:?}");
        }
        assert!(b.conflicts().is_empty(), "{:?}", b.conflicts());
        assert_eq!(b.badges()["move"], "↑ ← ↓ →");
        assert_eq!(b.badges()["pan"], "WASD");
        // through the settings file and back
        let back: KeyBindings = ron::from_str(&ron::to_string(&b).unwrap()).unwrap();
        assert_eq!(back, b);
        // the numpad for the camera
        for (a, k) in PAN
            .iter()
            .zip([KeyCode::Kp8, KeyCode::Kp4, KeyCode::Kp2, KeyCode::Kp6])
        {
            assert!(b.set(*a, k));
        }
        assert_eq!(b.badges()["pan"], "Num 8/Num 4/Num 2/Num 6");
        // the other actions still keep away from WASD and the arrows; Home / Esc stay fixed
        assert!(!b.set(Action::Crew, KeyCode::W));
        assert!(!b.set(Action::Crew, KeyCode::Up));
        assert_eq!(
            refusal(Action::Crew, KeyCode::Up),
            Some("access.reserved.camera")
        );
        assert_eq!(refusal(Action::PanUp, KeyCode::Up), None);
        assert!(!b.set(Action::PanUp, KeyCode::Home));
        assert!(!b.set(Action::MoveUp, KeyCode::Escape));
        assert_eq!(
            refusal(Action::MoveUp, KeyCode::Tab),
            Some("access.reserved.build")
        );
        b.reset();
        assert!(b.is_default());
    }

    #[test]
    fn old_bindings_files_get_wasd_walking_and_arrow_panning() {
        // up to 0.3.7 WASD and the arrows both walked her (not rebindable, never saved);
        // a file of then — with the changes it could hold and junk it couldn't — loads with
        // WASD walking, the arrows for the camera and the old changes kept
        let old: KeyBindings = ron::from_str(
            r#"{"crew": "N", "pause": "F5", "help": "Up", "log": "W", "follow_cam": "Left"}"#,
        )
        .unwrap();
        use KeyCode::*;
        assert_eq!(MOVE.map(|a| old.key(a)), [W, A, S, D]);
        assert_eq!(PAN.map(|a| old.key(a)), [Up, Left, Down, Right]);
        assert_eq!(old.key(Action::Crew), N);
        assert_eq!(old.key(Action::Pause), F5);
        assert_eq!(
            old.key(Action::Help),
            F1,
            "an arrow never goes to another action"
        );
        assert_eq!(old.key(Action::Log), L);
        assert_eq!(old.key(Action::FollowCam), Z);
        assert!(old.conflicts().is_empty(), "{:?}", old.conflicts());
        assert_eq!(
            held_dir(&old, &MOVE, |k| k == Up),
            (0, 0),
            "the arrows walk no more"
        );
        assert_eq!(held_dir(&old, &PAN, |k| k == Up), (0, -1));
    }
}
