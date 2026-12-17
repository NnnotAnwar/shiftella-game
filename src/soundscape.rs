//! The café's soundscape: the decisions behind what is heard, kept apart from the sound
//! device so they can be tested (owner: integration; the mixer is [`crate::audio`]).
//!
//! * [`bed`] — the ambience bed for the weather: rain on the window from a light rain to a
//!   downpour, the awning drumming under heavy rain, the wind in a storm, and how much of the
//!   outside (the trains, the street) comes through: snow and fog muffle it, rain masks it.
//! * [`RoomTone`] — the room's small sounds (a cup set down, bottles, a step, a page), more
//!   often the fuller the café is, never on a schedule you can hear.
//! * [`spatial_gain`] — quieter the farther from the middle of the screen a sound is, and a
//!   little quieter zoomed out. quad-snd mixes every voice with one volume (no pan), so the
//!   mix is volume only.
//! * [`Limiter`] — keeps a busy night from getting noisy: a cap on the one-shots ringing at
//!   once, a cap on how many café sounds start in a short window, and headroom (each new
//!   one a little softer while many ring). Foreground sounds (the player's own actions, the
//!   UI, cutscenes) always play.
//! * [`order_ready_cue`] — the sound of a finished order follows the station it came from.
//!
//! The mixer itself (crossfades, ducking under dialogue and stings) is [`crate::audio::Mix`].

use crate::audio::Sfx;
use crate::content::Weather;

// ───────────────────────────── the weather ─────────────────────────────

/// The ambience bed for a kind of weather (levels 0..1 of each loop).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bed {
    /// Rain on the café window (`amb_rain_window_loop`).
    pub rain: f32,
    /// Rain drumming on the awning (`amb_rain_awning`): only when it pours.
    pub awning: f32,
    /// The wind round the café (`amb_storm`).
    pub wind: f32,
    /// How much of the outside comes through (multiplies the trains, the tram): snow and
    /// fog muffle it, heavy rain masks it.
    pub outside: f32,
}

/// The bed for `weather` inside the café.
pub fn bed(weather: Weather) -> Bed {
    let b = |rain, awning, wind, outside| Bed {
        rain,
        awning,
        wind,
        outside,
    };
    match weather {
        Weather::Clear => b(0.0, 0.0, 0.0, 1.0),
        Weather::Fog => b(0.0, 0.0, 0.0, 0.8),
        Weather::Rain => b(0.6, 0.0, 0.0, 0.9),
        Weather::Downpour => b(1.0, 0.45, 0.0, 0.8),
        Weather::Storm => b(1.0, 0.55, 0.55, 0.75),
        Weather::Snow => b(0.0, 0.0, 0.0, 0.55),
    }
}

// ───────────────────────────── the room ─────────────────────────────

/// Mean seconds between two small room sounds with `guests` inside (`None`: an empty café
/// is quiet). One guest: about every 40 s; a full house (25+): every 8 s.
pub fn room_mean_secs(guests: usize) -> Option<f32> {
    if guests == 0 {
        return None;
    }
    Some((40.0 / (guests as f32).sqrt()).max(8.0))
}

/// A tiny deterministic random source (xorshift32): the room tone must not touch the sim's
/// RNG, and tests want the same night twice.
#[derive(Debug, Clone)]
struct Xs(u32);

impl Xs {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// 0..1
    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// The small sounds of a café with people in it: a cup set on a saucer, bottles, a step, a
/// page turned. Their gaps are random around [`room_mean_secs`] (half to one and a half of
/// it), so there is no beat to hear; when the café fills up the next one comes sooner.
#[derive(Debug, Clone)]
pub struct RoomTone {
    rng: Xs,
    /// Seconds to the next sound; `None` while the café is empty.
    wait: Option<f32>,
}

/// The room sounds and their weights / volume range.
const ROOM: [(Sfx, u32, f32, f32); 4] = [
    (Sfx::CupSaucer, 5, 0.3, 0.45),
    (Sfx::BottleClink, 2, 0.35, 0.5),
    (Sfx::Footsteps, 2, 0.45, 0.6),
    (Sfx::PageFlip, 1, 0.3, 0.4),
];

impl RoomTone {
    pub fn new(seed: u64) -> RoomTone {
        let s = (seed ^ (seed >> 32)) as u32;
        RoomTone {
            rng: Xs(s.max(1)),
            wait: None,
        }
    }

    /// `dt` real seconds of a running café (not while paused) with `guests` inside: a sound
    /// to play now, with its volume (before [`spatial_gain`]-like distance: the volume range
    /// already says "somewhere in the room").
    pub fn step(&mut self, dt: f32, guests: usize) -> Option<(Sfx, f32)> {
        let Some(mean) = room_mean_secs(guests) else {
            self.wait = None;
            return None;
        };
        let max_wait = mean * 1.5;
        let w = match self.wait {
            // the first one comes after a random part of a gap (not at once)
            None => mean * self.rng.unit(),
            // the café filled up: the next one doesn't wait for the old, longer gap
            Some(w) => w.min(max_wait),
        };
        let w = w - dt;
        if w > 0.0 {
            self.wait = Some(w);
            return None;
        }
        self.wait = Some(mean * (0.5 + self.rng.unit()));
        let total: u32 = ROOM.iter().map(|r| r.1).sum();
        let mut pick = self.rng.next() % total;
        for (sfx, weight, lo, hi) in ROOM {
            if pick < weight {
                return Some((sfx, lo + (hi - lo) * self.rng.unit()));
            }
            pick -= weight;
        }
        None
    }
}

// ───────────────────────────── where a sound is ─────────────────────────────

/// Volume factor for a sound at `offset` world px from the camera's centre, seen at `zoom`
/// (screen px per world px) on a `screen` of (w, h) px. On screen near the middle: 1; at the
/// edge of the screen about 0.8; well off screen down to 0.45. Zoomed out (the whole café on
/// screen) everything is a little farther away (down to 0.8). Measured in screens, not
/// pixels, so a big window doesn't change the mix.
pub fn spatial_gain(offset: (f32, f32), zoom: f32, screen: (f32, f32)) -> f32 {
    let (hw, hh) = (screen.0.max(1.0) / 2.0, screen.1.max(1.0) / 2.0);
    let nx = offset.0 * zoom / hw;
    let ny = offset.1 * zoom / hh;
    let r = (nx * nx + ny * ny).sqrt();
    // 1 inside the middle 60 %, then down to 0.45 two screens out
    let near = if r <= 0.6 {
        1.0
    } else {
        1.0 - 0.55 * ((r - 0.6) / 1.4).min(1.0)
    };
    // how much of the world the screen shows: up to ~18 tiles across is close, the whole
    // café (40+ tiles) is the far view
    let across = screen.0.max(1.0) / zoom.max(0.01);
    let k = ((across - 1150.0) / (2800.0 - 1150.0)).clamp(0.0, 1.0);
    let zoom_gain = 1.0 - 0.2 * k * k * (3.0 - 2.0 * k);
    (near * zoom_gain).clamp(0.35, 1.0)
}

// ───────────────────────────── an order is ready ─────────────────────────────

/// The sound of an order finished at a station (`menu.ron`'s `station` tag) and what it is
/// (`item` id): the knock box after a coffee, the kettle for a tea, the pot lid on the
/// stove, the oven's chime, the fridge door; anything else is set down on a saucer.
pub fn order_ready_cue(station: Option<&str>, item: &str) -> (Sfx, f32) {
    let tea = ["tea", "chai", "linden", "herb"]
        .iter()
        .any(|t| item.contains(t));
    match station {
        Some("station:coffee") if tea => (Sfx::TeaPour, 0.8),
        Some("station:coffee") => (Sfx::KnockBox, 0.7),
        Some("station:stove") => (Sfx::PotLid, 0.9),
        Some("station:oven") => (Sfx::OvenDing, 0.8),
        Some("station:fridge") => (Sfx::FridgeDoor, 0.8),
        _ => (Sfx::CupSaucer, 0.5),
    }
}

// ───────────────────────────── a busy night ─────────────────────────────

/// How much a one-shot may be held back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Prio {
    /// The room's small sounds ([`RoomTone`]): first to go.
    Ambient,
    /// The café's life from the sim (the door, the till, cups, trains).
    Event,
    /// The player's own actions, the UI, cutscenes, mini-games: always play.
    Foreground,
}

impl Prio {
    pub fn id(self) -> &'static str {
        match self {
            Prio::Ambient => "ambient",
            Prio::Event => "event",
            Prio::Foreground => "fg",
        }
    }
}

/// One-shots ringing at once, at most (a new café sound waits beyond this).
pub const MAX_VOICES: usize = 8;
/// …and the room's small sounds only while fewer than this ring.
pub const AMBIENT_MAX_VOICES: usize = 4;
/// The window (seconds) over which café sounds are counted…
pub const WINDOW_SECS: f32 = 2.5;
/// …at most this many sim / room sounds start in it…
pub const EVENT_MAX_IN_WINDOW: usize = 4;
/// …and a room sound only when nothing else did: the room tone fills the quiet, it never
/// adds to a busy moment.
pub const AMBIENT_MAX_IN_WINDOW: usize = 1;
/// The longer window (seconds) that keeps a busy stretch from becoming a din…
pub const LONG_WINDOW_SECS: f32 = 10.0;
/// …at most this many café sounds in it (36 a minute at the very most).
pub const EVENT_MAX_IN_LONG: usize = 6;

/// Why a one-shot was not played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// The same sound a moment ago.
    Cooldown,
    /// Too many ringing.
    Voices,
    /// Too many started just now.
    Density,
}

impl Held {
    pub fn id(self) -> &'static str {
        match self {
            Held::Cooldown => "cooldown",
            Held::Voices => "voices",
            Held::Density => "density",
        }
    }
}

/// Counts the one-shots ringing (by their length) and the café sounds started lately.
#[derive(Debug, Clone, Default)]
pub struct Limiter {
    now: f32,
    /// When each ringing one-shot ends.
    ends: Vec<f32>,
    /// When each recent sim / room sound started.
    starts: Vec<f32>,
}

impl Limiter {
    pub fn advance(&mut self, dt: f32) {
        self.now += dt.max(0.0);
        let now = self.now;
        self.ends.retain(|e| *e > now);
        self.starts.retain(|s| now - *s < LONG_WINDOW_SECS);
    }

    /// One-shots ringing now.
    pub fn voices(&self) -> usize {
        self.ends.len()
    }

    /// May a one-shot `secs` long start now? `Ok(volume factor)` (the headroom) — it is
    /// then counted — or why not.
    pub fn admit(&mut self, secs: f32, prio: Prio) -> Result<f32, Held> {
        let ringing = self.ends.len();
        let now = self.now;
        let recent = self
            .starts
            .iter()
            .filter(|s| now - **s < WINDOW_SECS)
            .count();
        let long = self.starts.len();
        let (voices, short, long_max) = match prio {
            Prio::Foreground => (usize::MAX, usize::MAX, usize::MAX),
            Prio::Event => (MAX_VOICES, EVENT_MAX_IN_WINDOW, EVENT_MAX_IN_LONG),
            Prio::Ambient => (
                AMBIENT_MAX_VOICES,
                AMBIENT_MAX_IN_WINDOW,
                EVENT_MAX_IN_LONG / 2,
            ),
        };
        if ringing >= voices {
            return Err(Held::Voices);
        }
        if recent >= short || long >= long_max {
            return Err(Held::Density);
        }
        self.ends.push(self.now + secs.max(0.05));
        if prio != Prio::Foreground {
            self.starts.push(self.now);
        }
        Ok(match prio {
            Prio::Foreground => 1.0,
            _ => headroom(ringing),
        })
    }
}

/// A café sound starting while `ringing` others still play comes in a little softer, so a
/// pile-up never sums much louder than one sound: 1 alone, ~0.8 under four, 0.7 at most.
pub fn headroom(ringing: usize) -> f32 {
    (1.0 / (1.0 + 0.15 * ringing as f32).sqrt()).max(0.7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weather_sets_the_bed() {
        let clear = bed(Weather::Clear);
        assert_eq!((clear.rain, clear.awning, clear.wind), (0.0, 0.0, 0.0));
        // rain → downpour → storm: never lighter
        let r = bed(Weather::Rain);
        let d = bed(Weather::Downpour);
        let s = bed(Weather::Storm);
        assert!(r.rain > 0.0 && r.rain < d.rain && d.rain <= s.rain);
        assert!(r.awning == 0.0 && d.awning > 0.0 && s.awning >= d.awning);
        assert!(s.wind > 0.0 && d.wind == 0.0);
        // snow is quiet and muffles the outside most
        let snow = bed(Weather::Snow);
        assert_eq!(snow.rain, 0.0);
        for w in Weather::ALL {
            assert!(snow.outside <= bed(w).outside, "{w:?}");
            let b = bed(w);
            for v in [b.rain, b.awning, b.wind, b.outside] {
                assert!((0.0..=1.0).contains(&v), "{w:?}");
            }
        }
    }

    /// Simulated seconds → sounds of a room with `guests`.
    fn count(guests: usize, secs: f32) -> usize {
        let mut r = RoomTone::new(7);
        let dt = 1.0 / 30.0;
        (0..(secs / dt) as usize)
            .filter(|_| r.step(dt, guests).is_some())
            .count()
    }

    #[test]
    fn room_tone_grows_with_the_guests_and_stays_sparse() {
        assert_eq!(count(0, 600.0), 0, "an empty café is quiet");
        let one = count(1, 600.0);
        let few = count(6, 600.0);
        let full = count(30, 600.0);
        assert!(one < few && few < full, "{one} {few} {full}");
        // sparse: a full house is still under ten a minute on average
        assert!(full as f32 / 10.0 <= 9.0, "{full} in 10 min");
        assert!(
            one >= 8,
            "{one}: a lone guest still makes a sound now and then"
        );
        // the mean gap matches the plan (±25 %)
        for g in [1, 4, 9, 30] {
            let n = count(g, 3600.0) as f32;
            let want = 3600.0 / room_mean_secs(g).unwrap();
            assert!((n - want).abs() / want < 0.25, "{g}: {n} vs {want}");
        }
    }

    #[test]
    fn room_tone_has_no_beat() {
        let mut r = RoomTone::new(99);
        let (mut t, mut last, mut gaps) = (0.0f32, None::<f32>, Vec::new());
        while gaps.len() < 40 {
            t += 0.05;
            if r.step(0.05, 9).is_some() {
                if let Some(l) = last {
                    gaps.push(t - l);
                }
                last = Some(t);
            }
        }
        let min = gaps.iter().cloned().fold(f32::MAX, f32::min);
        let max = gaps.iter().cloned().fold(0.0, f32::max);
        assert!(max > min * 1.8, "gaps vary: {min}..{max}");
        assert!(
            min >= room_mean_secs(9).unwrap() * 0.45,
            "never two at once"
        );
    }

    #[test]
    fn room_tone_catches_up_when_the_cafe_fills() {
        let mut r = RoomTone::new(3);
        // one guest: a long gap is scheduled
        for _ in 0..10 {
            r.step(0.1, 1);
        }
        // a train's passengers come in: the next sound comes within the full room's gap
        let mut t = 0.0;
        while r.step(0.1, 25).is_none() {
            t += 0.1;
            assert!(t < room_mean_secs(25).unwrap() * 1.5 + 0.2);
        }
    }

    #[test]
    fn spatial_gain_follows_the_screen() {
        let scr = (1280.0, 720.0);
        let z = 1.5; // close: ~850 world px across
        assert_eq!(spatial_gain((0.0, 0.0), z, scr), 1.0);
        let edge = spatial_gain((640.0 / z, 0.0), z, scr);
        let off = spatial_gain((3.0 * 640.0 / z, 0.0), z, scr);
        assert!(edge < 1.0 && edge > 0.75, "{edge}");
        assert!(off < edge && off >= 0.35, "{off}");
        // the same place on screen sounds the same in a bigger window
        let big = (1920.0, 1080.0);
        let a = spatial_gain((300.0 / z, 100.0 / z), z, scr);
        let b = spatial_gain((450.0 / z, 150.0 / z), z, big);
        assert!((a - b).abs() < 0.03, "{a} {b}");
        // zoomed out to the whole café: a bit farther, not silent
        let far = spatial_gain((0.0, 0.0), 0.4, scr);
        assert!((0.78..0.9).contains(&far), "{far}");
        // monotonic with distance
        let mut last = 1.0;
        for i in 0..40 {
            let g = spatial_gain((i as f32 * 40.0, i as f32 * 10.0), 1.0, scr);
            assert!(g <= last + 1e-6);
            last = g;
        }
    }

    #[test]
    fn order_ready_sound_follows_the_station() {
        let s = |st, it| order_ready_cue(Some(st), it).0;
        assert_eq!(s("station:coffee", "cappuccino"), Sfx::KnockBox);
        assert_eq!(s("station:coffee", "lemon_tea"), Sfx::TeaPour);
        assert_eq!(s("station:coffee", "chai"), Sfx::TeaPour);
        assert_eq!(s("station:stove", "svarak"), Sfx::PotLid);
        assert_eq!(s("station:oven", "medovnik"), Sfx::OvenDing);
        assert_eq!(s("station:fridge", "lemonade"), Sfx::FridgeDoor);
        assert_eq!(order_ready_cue(None, "x").0, Sfx::CupSaucer);
    }

    #[test]
    fn limiter_caps_voices_and_density_but_never_the_foreground() {
        let mut l = Limiter::default();
        // a burst of café sounds: only EVENT_MAX_IN_WINDOW start
        let ok = (0..12)
            .filter(|_| l.admit(3.0, Prio::Event).is_ok())
            .count();
        assert_eq!(ok, EVENT_MAX_IN_WINDOW);
        assert_eq!(l.admit(3.0, Prio::Ambient), Err(Held::Voices));
        // the player's own sound always plays, at full volume
        assert_eq!(l.admit(1.0, Prio::Foreground), Ok(1.0));
        // the window passes: café sounds may start again (still under the voice cap)…
        l.advance(WINDOW_SECS + 0.01);
        assert!(l.admit(3.0, Prio::Event).is_ok());
        assert!(l.admit(3.0, Prio::Event).is_ok());
        // …but a long busy stretch stays under its own budget
        assert_eq!(l.admit(3.0, Prio::Event), Err(Held::Density));
        l.advance(LONG_WINDOW_SECS);
        // long sounds pile up to the voice cap, then wait
        let mut l = Limiter::default();
        let mut started = 0;
        for _ in 0..20 {
            if l.admit(100.0, Prio::Event).is_ok() {
                started += 1;
            }
            l.advance(2.0);
        }
        assert_eq!(l.voices(), MAX_VOICES);
        assert_eq!(started, MAX_VOICES);
        // they end: room again
        l.advance(101.0);
        assert_eq!(l.voices(), 0);
        assert!(l.admit(1.0, Prio::Ambient).is_ok());
    }

    #[test]
    fn room_sounds_go_first() {
        let mut l = Limiter::default();
        assert!(l.admit(0.5, Prio::Ambient).is_ok(), "a quiet room: yes");
        l.advance(WINDOW_SECS);
        for _ in 0..AMBIENT_MAX_IN_WINDOW {
            l.admit(0.5, Prio::Event).unwrap();
        }
        assert_eq!(l.admit(0.5, Prio::Ambient), Err(Held::Density));
        assert!(l.admit(0.5, Prio::Event).is_ok(), "a café sound still may");
    }

    #[test]
    fn headroom_keeps_a_pile_up_from_summing_loud() {
        assert_eq!(headroom(0), 1.0);
        assert!(headroom(4) < 0.85 && headroom(4) > 0.75);
        assert_eq!(headroom(50), 0.7);
        // the sum of a full pile of equal sounds grows far slower than their count
        let sum: f32 = (0..MAX_VOICES).map(headroom).sum();
        assert!(sum < MAX_VOICES as f32 * 0.85, "{sum}");
    }
}
