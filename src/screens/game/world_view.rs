//! The one place where the game screens meet the simulation.
//!
//! Every screen imports sim types from here (`world_view::sim::…`), so switching the backend
//! is a one-line change: Phase A used a copy of the sim agent's WIP (`crate::simwip`);
//! Phase B points this at the real `crate::sim`.
//!
//! Also: small, pure conversions from sim view types to render types, and the text helpers
//! that turn sim ids into player-visible strings (always through i18n).

use macroquad::prelude::*;

pub use crate::sim;

use crate::content::{Content, Job, Weather};
use crate::i18n::format_clock;
use crate::map::TILE;
use crate::render::{self, Emote, Facing, PersonLook, PersonPose, Pose};
use crate::settings::Locale;
use sim::{AgentView, LookRef, Staff, World};

/// The id a story scene knows this person by: the sim's owner is the scenes' `player`
/// (Karolina), everyone else their look source (a regular's id, a staff archetype …).
pub fn cast_id(look: &LookRef) -> &str {
    if look.preset.as_deref() == Some("player") {
        "player"
    } else {
        &look.source
    }
}

pub fn facing(f: sim::Facing) -> Facing {
    match f {
        sim::Facing::Down => Facing::Down,
        sim::Facing::Up => Facing::Up,
        sim::Facing::Left => Facing::Left,
        sim::Facing::Right => Facing::Right,
    }
}

pub fn pose(p: sim::Pose) -> Pose {
    match p {
        sim::Pose::Idle => Pose::Idle,
        sim::Pose::Walk => Pose::Walk,
        sim::Pose::Sit => Pose::Sit,
        sim::Pose::Carry => Pose::Carry,
        sim::Pose::Work => Pose::Work,
    }
}

pub fn emote(e: sim::SimEmote) -> Emote {
    match e {
        sim::SimEmote::Coffee => Emote::Coffee,
        sim::SimEmote::Heart => Emote::Heart,
        sim::SimEmote::Zzz => Emote::Zzz,
        sim::SimEmote::Angry => Emote::Angry,
        sim::SimEmote::Note => Emote::Note,
        sim::SimEmote::Music => Emote::Music,
        sim::SimEmote::Exclamation => Emote::Exclamation,
        sim::SimEmote::Money => Emote::Money,
        // hands-on (design §1.7): a perfect serve, an okay serve / a greeting
        sim::SimEmote::Sparkle => Emote::Sparkle,
        sim::SimEmote::Smile => Emote::Smile,
    }
}

/// The render look for a sim person.
pub fn look_of(l: &LookRef) -> PersonLook {
    match &l.preset {
        Some(p) => PersonLook::preset(p),
        // strangers are dressed to match their description (`sim::names`)
        None if !l.staff => super::guest_label::stranger_look(l.seed, &l.source),
        None => PersonLook::random(l.seed, l.staff),
    }
}

/// Rain strength for the renderer.
pub fn rain_of(w: Weather) -> render::Weather {
    let (intensity, wind) = match w {
        Weather::Clear | Weather::Fog | Weather::Snow => (0.0, 0.1),
        Weather::Rain => (1.0, 0.18),
        Weather::Downpour => (1.7, 0.26),
        Weather::Storm => (2.0, 0.42),
    };
    render::Weather { intensity, wind }
}

pub fn weather_key(w: Weather) -> &'static str {
    match w {
        Weather::Clear => "ui.weather.clear",
        Weather::Rain => "ui.weather.rain",
        Weather::Downpour => "ui.weather.downpour",
        Weather::Fog => "ui.weather.fog",
        Weather::Storm => "ui.weather.storm",
        Weather::Snow => "ui.weather.snow",
    }
}

/// Pose for drawing (sitting people sit on their chair).
pub fn person_pose(v: &AgentView, t: f32) -> PersonPose {
    let mut f = facing(v.facing);
    let mut feet = vec2(v.feet.0, v.feet.1);
    if let Some((x, y)) = v.seat_tile {
        feet = render::sit_anchor(vec2(x as f32, y as f32) * TILE, f);
    } else if v.pose == sim::Pose::Idle {
        // nobody standing still is a statue: a slow weight shift and, every few seconds, a
        // glance aside (each person on their own rhythm; a waiting guest a little calmer)
        let ph = (v.look.seed % 997) as f32 * 0.37;
        let sway = if v.look.staff { 1.1 } else { 0.8 };
        feet.x += crate::ui::motion::wave(t * 0.45 + ph) * sway;
        let period = if v.look.staff { 6.5 } else { 8.5 } + (v.look.seed % 5) as f32 * 0.6;
        let cyc = (t + ph * 3.0) / period;
        if cyc.fract() < 0.17 {
            let left = (cyc.floor() as i64 + v.look.seed as i64).rem_euclid(2) == 0;
            f = match f {
                Facing::Left | Facing::Right => Facing::Down,
                _ if left => Facing::Left,
                _ => Facing::Right,
            };
        }
    }
    PersonPose {
        feet,
        facing: f,
        pose: pose(v.pose),
        t,
    }
}

/// "03:33" for minutes since 22:00.
pub fn clock_of_minute(minute: u32) -> String {
    let total = 22 * 60 + minute;
    format_clock((total / 60) % 24, total % 60)
}

/// The visible name of a staff member in lists (the owner is "Karolina (you)").
pub fn staff_name(loc: &Locale, s: &Staff) -> String {
    if s.owner || s.name.is_empty() {
        loc.tr_owned("ui.staff.you_row")
    } else {
        s.name.clone()
    }
}

/// Role line: archetype role key or the generic job name.
pub fn staff_role(loc: &Locale, content: &Content, s: &Staff) -> String {
    if s.owner {
        return loc.tr_owned("ui.crew.owner");
    }
    let key = format!("staff.{}.role", s.archetype);
    if loc.has(&key) {
        return loc.tr_owned(&key);
    }
    let best = best_job(s);
    let _ = content;
    loc.tr_owned(best.name_key())
}

pub fn best_job(s: &Staff) -> Job {
    let mut best = Job::ALL[0];
    for (i, j) in Job::ALL.iter().enumerate() {
        if s.skills[i] > s.skills[best_index(best)] {
            best = *j;
        }
    }
    best
}

fn best_index(j: Job) -> usize {
    Job::ALL.iter().position(|x| *x == j).unwrap_or(0)
}

/// Translated status/task line for the crew list.
pub fn staff_doing(loc: &Locale, s: &Staff) -> String {
    use sim::StaffStatus as St;
    match s.status {
        St::OffDuty => loc.tr_owned("ui.crew.status_off"),
        St::Expected { minute } => loc.trf(
            "ui.crew.status_expected",
            &[("time", &clock_of_minute(minute))],
        ),
        St::Sick => loc.tr_owned("ui.crew.status_sick"),
        St::WalkedOut => loc.tr_owned("ui.crew.status_walked_out"),
        St::Leaving => loc.tr_owned("ui.crew.status_leaving"),
        St::OnDuty => match &s.task {
            Some(sim::Task::Idle { .. }) if !s.owner && s.life.is_some() => {
                let k = s.life.as_ref().map_or("chat", |l| l.kind.id());
                loc.tr_owned(&format!("life.do.{k}"))
            }
            Some(t) => loc.tr_owned(&format!("ui.task.{}", t.id())),
            None => loc.tr_owned("ui.task.idle"),
        },
    }
}

/// Text for a log / bot / toast key with string args. Arg values that are i18n keys
/// (`regular.mirek.name`, `recipe.r_chai.name` — the sim's own args) are translated too.
pub fn tr_args(loc: &Locale, key: &str, args: &[(String, String)]) -> String {
    let owned: Vec<(String, String)> = args
        .iter()
        .map(|(k, v)| {
            let menu_key = format!("menu.{v}.name");
            let v = if v.contains('.') && !v.contains(' ') && loc.has(v) {
                loc.tr_owned(v)
            } else if k == "item" && loc.has(&menu_key) {
                // a menu id the sim also acts on (the bot's "take it off the menu")
                loc.tr_owned(&menu_key)
            } else if matches!(
                k.as_str(),
                "revenue" | "amount" | "money" | "tips" | "price" | "total" | "goal"
            ) && let Ok(n) = v.parse::<i64>()
            {
                // the sim passes plain numbers: show them as money ("4 299 Kč")
                crate::i18n::format_money(loc.lang, n)
            } else {
                v.clone()
            };
            (k.clone(), v)
        })
        .collect();
    let a: Vec<(&str, &str)> = owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    loc.trf(key, &a)
}

/// Mode / difficulty ids for save meta.
pub fn mode_id(w: &World) -> &'static str {
    match w.mode() {
        sim::Mode::Story => "story",
        sim::Mode::Sandbox => "sandbox",
    }
}

/// The sim's difficulty from a content id.
pub fn difficulty_from_id(id: &str) -> sim::Difficulty {
    match id {
        "classic" => sim::Difficulty::Classic,
        "relaxed" => sim::Difficulty::Relaxed,
        _ => sim::Difficulty::Cozy,
    }
}

/// Menu sandbox form → sim setup.
pub fn sandbox_setup(s: &crate::screens::menu::SandboxSetup) -> sim::SandboxSetup {
    let mut options = std::collections::BTreeMap::new();
    options.insert("rain_every_night".to_string(), s.rain_every_night);
    options.insert("pause_on_events".to_string(), s.pause_on_events);
    options.insert("allow_debt".to_string(), s.allow_debt);
    if s.challenge {
        options.insert(sim::challenge::OPTION.to_string(), true);
    }
    sim::SandboxSetup {
        seed: s.seed,
        difficulty: difficulty_from_id(&s.difficulty),
        town_name: None,
        cafe_name: (!s.cafe_name.trim().is_empty()).then(|| s.cafe_name.trim().to_string()),
        character: Some(s.character.clone()),
        start_money: Some(s.start_money),
        institutions: None,
        options,
    }
}

/// One guest of an archetype ("Traveller", not "Travellers"): `guest.<archetype>.one`,
/// falling back to the archetype's plural name.
pub fn guest_one(loc: &Locale, archetype: &str) -> String {
    let one = format!("guest.{archetype}.one");
    if loc.has(&one) {
        loc.tr_owned(&one)
    } else {
        loc.tr_owned(&format!("guest.{archetype}.name"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_from_minutes() {
        assert_eq!(clock_of_minute(0), "22:00");
        assert_eq!(clock_of_minute(333 - 120), "01:33");
        assert_eq!(clock_of_minute(5 * 60 + 33), "03:33");
        assert_eq!(clock_of_minute(480), "06:00");
    }
}
