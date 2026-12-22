//! Special one-off nights inside a season phase (`seasons.ron` → `nights`): **Štědrý večer**,
//! the café's own Christmas Eve, the way Lida always kept it — a quiet, warm night for the
//! people with nowhere else to be; and **Silvestr** (Sandbox only), New Year's Eve — lively
//! but cozy, a surge before midnight, fireworks over the town, a toast, lentils for luck
//! (design/handson.md §11.1).
//!
//! * The season phase stays what it is (garlands, the wreath, the tree's perk, every
//!   `SeasonPhase(..)` condition), the special night only adds: a toast at day start, its look
//!   (candles on the tables, the fairy lights, distant bells — the render reads
//!   [`crate::content::handson::SpecialNightVisuals`]), its moments (`SpecialNight(id)`).
//! * Its numbers — the walk-ins (`guest_rate`, by the hour `hour_mul`), who comes (`mix`), the
//!   holiday timetable (`trains_off`, and a train that runs only that night: `trains.ron` →
//!   `only_on`), no rowdy random events (`events_off`), the midnight's confetti on the floor
//!   (`confetti`), the lonely town regulars (`regulars_more`) — apply in the story and in
//!   Endless. **The «Challenge» keeps its numbers** (look and flavour only), like town life;
//!   the town's planner leaves that night free.
//! * Story: on `story_night`. Sandbox: once a year, on `sandbox` = (season, night of season).
//!
//! No state and no draws from the world RNG: everything is a function of the night.

use super::systems::XTarget;
use super::types::*;
use super::world::*;
use crate::content::handson::SpecialNightDef;
use crate::content::{Content, Season, TrainDef};

fn season_enum(s: u8) -> Season {
    match s {
        0 => Season::Spring,
        1 => Season::Summer,
        2 => Season::Autumn,
        _ => Season::Winter,
    }
}

/// Tonight's special night, if any.
pub(crate) fn tonight<'a>(w: &World, content: &'a Content) -> Option<&'a SpecialNightDef> {
    let s = &content.handson.seasons;
    match w.mode {
        Mode::Story => s.story_special(w.night),
        Mode::Sandbox => {
            let n = (w.night.max(1) - 1) % 30 + 1;
            s.sandbox_special(season_enum(w.town.season), n)
        }
    }
}

/// Sandbox: is there a special night on night `night_of_season` of town season `season`
/// (0 spring … 3 winter)? (The town's planner keeps that night free.)
pub(crate) fn sandbox_on(content: &Content, season: u8, night_of_season: u32) -> bool {
    content
        .handson
        .seasons
        .sandbox_special(season_enum(season), night_of_season)
        .is_some()
}

/// Tonight's special night when its numbers apply (not in the «Challenge»).
fn with_numbers<'a>(w: &World, content: &'a Content) -> Option<&'a SpecialNightDef> {
    if super::challenge::enabled(w) {
        return None;
    }
    tonight(w, content)
}

/// Walk-in arrivals × tonight in hour `hour` (0 = 22:00–23:00) (exactly 1.0 on any other
/// night and in the «Challenge»).
pub(crate) fn rate_mul(w: &World, content: &Content, hour: usize) -> f32 {
    with_numbers(w, content).map_or(1.0, |n| n.guest_rate * n.hour_mul(hour))
}

/// Endless: added to a town regular's chance to be due tonight (0.0 otherwise).
pub(crate) fn regulars_more(w: &World, content: &Content) -> f32 {
    with_numbers(w, content).map_or(0.0, |n| n.regulars_more)
}

/// Guest archetype pick weight × tonight (exactly 1.0 otherwise).
pub(crate) fn mix_mul(w: &World, content: &Content, archetype: &str) -> f32 {
    with_numbers(w, content)
        .and_then(|n| n.mix.iter().find(|m| m.0 == archetype))
        .map_or(1.0, |m| m.1)
}

/// This train doesn't run tonight: cut from the holiday timetable (never in the «Challenge»),
/// or one that runs only on another special night ([`not_in_timetable`]).
pub(crate) fn train_off(w: &World, content: &Content, train: &str) -> bool {
    content
        .train(train)
        .is_some_and(|t| not_in_timetable(w, content, t))
        || with_numbers(w, content).is_some_and(|n| n.trains_off.iter().any(|t| t == train))
}

/// A train that runs only on a special night (`only_on`: Silvestr's New Year's night
/// service) isn't in tonight's timetable: on every other night, and in the «Challenge».
/// Everything that lists tonight's trains skips it, so the other nights stay as they were.
pub(crate) fn not_in_timetable(w: &World, content: &Content, t: &TrainDef) -> bool {
    t.only_on
        .as_ref()
        .is_some_and(|id| with_numbers(w, content).is_none_or(|n| &n.id != id))
}

/// This random event doesn't come tonight (never in the «Challenge»).
pub(crate) fn event_off(w: &World, content: &Content, event: &str) -> bool {
    with_numbers(w, content).is_some_and(|n| n.events_off.iter().any(|e| e == event))
}

/// Each game minute (before the moment director): tonight's moments, at their times. They
/// queue like an event's moment, so a busy hall only delays them.
pub(crate) fn on_minute(w: &mut World, content: &Content) {
    let Some(n) = tonight(w, content) else {
        return;
    };
    let m = w.minute();
    // the clock moment: its toast, and (not in the «Challenge») the confetti on the floor
    if n.midnight
        .is_some_and(|at| at.minutes_since_open() == m as i32)
    {
        w.emit(SimEvent::Toast {
            key: n.midnight_key(),
        });
        if n.confetti > 0.0 && !super::challenge::enabled(w) {
            w.dirt = (w.dirt + n.confetti).min(1.0);
        }
    }
    for (at, id) in &n.moments {
        if at.minutes_since_open() == m as i32
            && !w.sys.moments.waiting.iter().any(|x| &x.0 == id)
            && !w.sys.moments.tonight_ids.contains(id)
        {
            w.sys
                .moments
                .waiting
                .push((id.clone(), XTarget::default(), m + WAIT_MINUTES));
        }
    }
}

/// How long a special night's moment waits for room before it lets go.
const WAIT_MINUTES: u32 = 45;

/// Day start: the special night's toast (once: the night only comes once a year).
pub(crate) fn on_day_start(w: &mut World, content: &Content) {
    if let Some(n) = tonight(w, content) {
        w.emit(SimEvent::Toast { key: n.toast_key() });
    }
}

impl World {
    /// Tonight's special night (`seasons.ron` → `nights`), e.g. Štědrý večer.
    pub fn special_night<'a>(&self, content: &'a Content) -> Option<&'a SpecialNightDef> {
        tonight(self, content)
    }

    /// The train runs tonight (not cut from the holiday timetable, nor one that runs only on
    /// another special night).
    pub fn train_runs(&self, content: &Content, train: &str) -> bool {
        !train_off(self, content, train)
    }

    /// The train is in tonight's timetable at all (one that runs only on a special night is,
    /// on that night). A holiday timetable's cuts are [`World::train_runs`].
    pub fn train_scheduled(&self, content: &Content, t: &TrainDef) -> bool {
        !not_in_timetable(self, content, t)
    }

    /// The floor's dirt blots are the midnight's confetti (Silvestr): from the clock moment
    /// on, and the morning and day after it, until the next night opens.
    pub fn confetti_on_floor(&self, content: &Content) -> bool {
        let confetti = |n: &SpecialNightDef| n.confetti > 0.0;
        match self.phase {
            Phase::Night => tonight(self, content).is_some_and(|n| {
                confetti(n)
                    && n.midnight
                        .is_some_and(|at| self.minutes_since_open() >= at.minutes_since_open())
            }),
            Phase::Day => last_night(self, content).is_some_and(confetti),
        }
    }
}

/// The special night before tonight (the day after it: the morning and the planner).
fn last_night<'a>(w: &World, content: &'a Content) -> Option<&'a SpecialNightDef> {
    let s = &content.handson.seasons;
    let night = w.night.checked_sub(1).filter(|n| *n >= 1)?;
    match w.mode {
        Mode::Story => s.story_special(night),
        Mode::Sandbox => {
            // (the season turns on the first night of the next 30: step back across it)
            let back = ((w.night - 1) / 30 - (night - 1) / 30) as u8;
            let season = (w.town.season + 4 - back % 4) % 4;
            s.sandbox_special(season_enum(season), (night - 1) % 30 + 1)
        }
    }
}
