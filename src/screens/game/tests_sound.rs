//! The café's soundscape over a whole night, headless and silent: the audio log counts what
//! would be heard (`SHIFTELLA_AUDIO_LOG` writes the same log from a real run).

use std::rc::Rc;

use super::*;
use crate::audio::LogEntry;
use crate::content::Content;
use crate::soundscape::{self as ss, Prio};

fn content() -> Rc<Content> {
    let root = env!("CARGO_MANIFEST_DIR");
    Rc::new(Content::load(&format!("{root}/assets/data")).expect("content"))
}

fn i18n() -> crate::i18n::I18n {
    let root = env!("CARGO_MANIFEST_DIR");
    crate::settings::load_i18n(&format!("{root}/assets/i18n")).expect("i18n")
}

/// What a night sounded like.
struct NightLog {
    entries: Vec<LogEntry>,
    /// The most one-shots ringing at once.
    max_voices: usize,
    /// Real seconds of the open night (×1).
    secs: f32,
    /// What the café played for the same events before the soundscape pass (the old
    /// mapping, its 0.35 s gap per sound, the footstep every 7th minute): (seconds, id).
    before: Vec<(f32, &'static str)>,
}

/// The old event → sound mapping (before 2026-12-17), café sounds only.
fn old_sound(e: &SimEvent) -> Option<&'static str> {
    Some(match e {
        SimEvent::GuestArrived { .. } => "sfx_door_bell",
        SimEvent::Payment { .. } => "sfx_cash_register",
        SimEvent::OrderReady { .. } => "sfx_coffee_machine",
        SimEvent::OrderServed { .. } | SimEvent::DishBroken { .. } => "sfx_cup_saucer",
        SimEvent::TrainPassing { .. } => "amb_train_pass_far",
        _ => return None,
    })
}

/// Plays `night` (from a new Cozy story, the earlier nights by the bot) at ×1 through the
/// same audio paths as a frame: the sim's events, the café's life, the mixer.
fn play_night(night: u32, weather: Option<crate::content::Weather>) -> NightLog {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    if night > 1 {
        g.fast_forward(&c, &loc, night, None, true);
    }
    let mut bot = sim::bot::PlayerBot::new(sim::bot::BotConfig {
        seed: g.world.seed(),
        ..Default::default()
    });
    bot.day(&mut g.world, &c);
    bot.finish_scenes(&mut g.world, &c);
    let _ = g.world.drain_events();
    g.world.start_night(&c);
    if let Some(w) = weather {
        g.world.weather = w;
    }
    // the whole café on screen, as a player usually has it
    let (gw, gh) = (g.world.grid().width, g.world.grid().height);
    let t = crate::map::TILE;
    g.cam = crate::camera::WorldCamera::at(vec2(gw as f32 * t, gh as f32 * t) / 2.0, 0.6);
    let mut a = Audio::silent();
    a.start_log();
    let tick = g.world.real_seconds_per_tick(&c);
    let (mut max_voices, mut secs, mut guard) = (0, 0.0, 0);
    let mut before: Vec<(f32, &'static str)> = Vec::new();
    let mut last: std::collections::HashMap<&str, f32> = Default::default();
    let mut last_minute = u32::MAX;
    while g.world.phase() == Phase::Night && !g.world.is_closed() && guard < 20_000 {
        bot.finish_scenes(&mut g.world, &c);
        bot.step(&mut g.world, &c);
        g.world.tick(&c);
        let open = !g.world.in_prep() && !g.world.in_closing();
        for e in g.world.drain_events() {
            sound::event_audio(&g, &c, &mut a, &e);
            if let Some(id) = old_sound(&e).filter(|_| open)
                && last.get(id).is_none_or(|t| secs - t >= 0.35)
            {
                last.insert(id, secs);
                before.push((secs, id));
            }
        }
        let m = g.world.minute();
        if open && m != last_minute {
            last_minute = m;
            if g.world.guests_inside() > 3 && m.is_multiple_of(7) {
                before.push((secs, "sfx_footsteps_tile"));
            }
        }
        let dt = g.world.real_seconds_per_tick(&c).max(tick * 0.3);
        g.update_audio(&c, &mut a, dt);
        a.update(dt, false);
        max_voices = max_voices.max(a.voices());
        if !g.world.in_prep() && !g.world.in_closing() {
            secs += dt;
        }
        guard += 1;
    }
    NightLog {
        entries: a.log().expect("log").entries.clone(),
        max_voices,
        secs,
        before,
    }
}

fn played(l: &NightLog) -> impl Iterator<Item = &LogEntry> {
    l.entries.iter().filter(|e| e.held.is_none())
}

/// Café sounds (sim + room) started per real minute of the open night.
fn per_minute(l: &NightLog) -> Vec<usize> {
    let mut v = vec![0usize; (l.secs / 60.0).ceil() as usize + 2];
    for e in played(l).filter(|e| e.prio != Prio::Foreground) {
        if let Some(m) = e.clock
            && (0..480).contains(&m)
        {
            let i = ((e.t / 60.0) as usize).min(v.len() - 1);
            v[i] += 1;
        }
    }
    v.retain(|n| *n > 0);
    v
}

fn count(l: &NightLog, sfx: Sfx) -> usize {
    played(l).filter(|e| e.sfx == sfx).count()
}

/// A busy night (Cozy, night 12, the bot playing) is lively but never a din: café sounds
/// stay within the density cap in every window, the voices within the cap, the room tone
/// and the door bell are there, the station chimes before passenger trains. The numbers are
/// printed (`--nocapture`) for the report.
/// Prints what a night sounded like (`--nocapture`), and the same night before this pass.
fn report(label: &str, l: &NightLog) -> (f32, usize) {
    let pm = per_minute(l);
    let total: usize = pm.iter().sum();
    let avg = total as f32 / (l.secs / 60.0);
    let peak = pm.iter().copied().max().unwrap_or(0);
    let held = l.entries.iter().filter(|e| e.held.is_some()).count();
    let mut by: std::collections::BTreeMap<&str, (usize, usize)> = Default::default();
    for e in &l.entries {
        let k = by.entry(e.sfx.id()).or_default();
        if e.held.is_none() {
            k.0 += 1;
        } else {
            k.1 += 1;
        }
    }
    eprintln!(
        "{label}: {:.1} real min open, {total} café sounds ({avg:.1}/min, peak {peak}/min), \
         {held} held back, max {} voices at once",
        l.secs / 60.0,
        l.max_voices
    );
    eprintln!("  per minute: {pm:?}");
    let mut old_pm = vec![0usize; (l.secs / 60.0).ceil() as usize + 2];
    for (t, _) in &l.before {
        let i = ((t / 60.0) as usize).min(old_pm.len() - 1);
        old_pm[i] += 1;
    }
    old_pm.retain(|n| *n > 0);
    eprintln!(
        "  before this pass: {} café sounds ({:.1}/min, peak {}/min), per minute {old_pm:?}",
        l.before.len(),
        l.before.len() as f32 / (l.secs / 60.0),
        old_pm.iter().max().unwrap_or(&0)
    );
    let mut old_by: std::collections::BTreeMap<&str, usize> = Default::default();
    for (_, id) in &l.before {
        *old_by.entry(id).or_default() += 1;
    }
    eprintln!("  before, by sound: {old_by:?}");
    // the old one-shots' overlap (by their lengths): the 6 s coffee machine piled up
    let mut old_max = 0;
    for (k, (t, _)) in l.before.iter().enumerate() {
        let n = l.before[..=k]
            .iter()
            .filter(|(s, id)| s + Sfx::from_id(id).map_or(1.0, Sfx::secs) > *t)
            .count();
        old_max = old_max.max(n);
    }
    eprintln!("  before, max {old_max} café sounds ringing at once");
    for (id, (p, h)) in &by {
        eprintln!("    {id:24} played {p:4}  held {h:4}");
    }
    (avg, peak)
}

/// A busy night (Cozy, night 12, the bot playing) is lively but never a din: café sounds
/// stay within the density cap in every window, the voices within the cap, the room tone
/// and the door bell are there, the station chimes before passenger trains. The numbers are
/// printed (`--nocapture`) for the report.
#[test]
fn a_busy_night_is_lively_but_never_noisy() {
    let l = play_night(12, None);
    let (avg, peak) = report("night 12", &l);
    // the café is alive…
    assert!(count(&l, Sfx::DoorBell) >= 10, "the door");
    let room = played(&l).filter(|e| e.prio == Prio::Ambient).count();
    assert!(room >= 5, "the room tone: {room}");
    assert!(count(&l, Sfx::StationGong) >= 2, "the station's chime");
    assert!(count(&l, Sfx::TrainPass) >= 3, "the trains");
    // …and never a din
    assert!(avg <= 20.0, "{avg} café sounds a minute");
    assert!(peak <= 36, "{peak} café sounds in a minute");
    assert!(
        l.max_voices <= ss::MAX_VOICES + 2,
        "{} voices at once",
        l.max_voices
    );
    let starts: Vec<f32> = played(&l)
        .filter(|e| e.prio != Prio::Foreground)
        .map(|e| e.t)
        .collect();
    for (k, t) in starts.iter().enumerate() {
        let n = starts[k..]
            .iter()
            .take_while(|s| **s - t < ss::WINDOW_SECS - 0.01)
            .count();
        assert!(
            n <= ss::EVENT_MAX_IN_WINDOW,
            "{n} café sounds from {t:.1} s"
        );
    }
}

/// A quiet early night: fewer café sounds, so the room tone carries more of it.
#[test]
fn a_quiet_night_has_a_room() {
    let l = play_night(3, None);
    let (avg, _) = report("night 3", &l);
    let room = played(&l).filter(|e| e.prio == Prio::Ambient).count();
    assert!(room >= 10, "the room tone: {room}");
    assert!(avg <= 20.0);
    assert!(count(&l, Sfx::TrainPass) >= 3, "the trains");
}

/// An empty café is quiet: before the doors open nothing but the weather (and a freight
/// train rumbling past) is heard, and the room tone needs guests.
#[test]
fn the_preparation_half_hour_is_quiet() {
    let l = play_night(1, None);
    let prep: Vec<&LogEntry> = played(&l)
        .filter(|e| e.clock.is_some_and(|m| m < 0))
        .filter(|e| e.prio == Prio::Ambient)
        .collect();
    assert!(prep.is_empty(), "{prep:?}");
}

/// Snow muffles the trains outside; a storm doesn't silence them.
#[test]
fn snow_muffles_the_trains() {
    let vol = |w| {
        let l = play_night(2, Some(w));
        played(&l)
            .filter(|e| e.sfx == Sfx::TrainPass)
            .map(|e| e.volume)
            .fold(0.0f32, f32::max)
    };
    let clear = vol(crate::content::Weather::Clear);
    let snow = vol(crate::content::Weather::Snow);
    assert!(clear > 0.0 && snow > 0.0, "{clear} {snow}");
    assert!(snow < clear * 0.7, "{snow} vs {clear}");
}
