//! Decor pieces that do a little something (0.3.11, `furniture.ron` → `perks`,
//! `content::build::DecorPerk`): an umbrella stand by the door on wet nights, a newspaper
//! stand for those who came alone, a radiator the cat sleeps on, a piano somebody may play…
//!
//! * Each **kind** of piece counts once, however many of it stand in the hall (a second
//!   umbrella stand adds nothing); different pieces add up to the caps (`PERK_*_MAX`).
//! * `Cozy` adds to the coziness value (`atmos::compute`, outside the seven parts, like the
//!   corners); `Patience` multiplies a party's patience when it comes in
//!   (`guests::spawn_party_from`); `Satisfaction` adds at the serve (`guests`, next to the
//!   cat's window-seat bonus); `CatBed` is where the station cat sleeps (`cat::sleep_spot`);
//!   `Moment` only names the moment of `moments.ron` (its conditions do the rest).
//! * Extra unlocks (`FurnitureDef::unlock_when`) are checked at each day start
//!   ([`check_unlocks`]) and stay: `story.unlocked_furniture` + `FurnitureUnlocked`.
//!
//! Everything here reads the world (no RNG), so a café without these pieces plays exactly as
//! before.

use std::collections::BTreeMap;

use super::grid::{self, Placed, Room};
use super::types::*;
use super::world::*;
use crate::content::build::{DecorPerk, PERK_COZY_MAX, PERK_PATIENCE_MAX, PERK_SATISFACTION_MAX};
use crate::content::{BuildCategory, Content, FurnitureDef};

fn in_hall(w: &World, d: &FurnitureDef, p: &Placed) -> bool {
    grid::footprint(d, p.x, p.y, p.rot)
        .iter()
        .any(|t| w.grid.room(t.0, t.1) == Room::Hall)
}

/// The pieces with perks in the hall, by kind (furniture id, in id order — deterministic).
fn by_kind<'a>(
    w: &'a World,
    content: &'a Content,
) -> BTreeMap<&'a str, (&'a FurnitureDef, Vec<&'a Placed>)> {
    let mut m: BTreeMap<&str, (&FurnitureDef, Vec<&Placed>)> = BTreeMap::new();
    for p in &w.furniture {
        let Some(d) = content.furniture_def(&p.def) else {
            continue;
        };
        if d.perks.is_empty() || !in_hall(w, d, p) {
            continue;
        }
        m.entry(d.id.as_str()).or_insert((d, Vec::new())).1.push(p);
    }
    m
}

/// Chebyshev distance from a piece's footprint to a tile.
fn reach(d: &FurnitureDef, p: &Placed, t: (i32, i32)) -> i32 {
    grid::footprint(d, p.x, p.y, p.rot)
        .into_iter()
        .map(|f| grid::chebyshev(f, t))
        .min()
        .unwrap_or(i32::MAX)
}

/// The piece stands within `r` tiles of a door (an umbrella stand works where people come in).
pub(crate) fn near_door(w: &World, d: &FurnitureDef, p: &Placed, r: u32) -> bool {
    w.grid
        .door_tiles()
        .into_iter()
        .any(|t| reach(d, p, t) <= r as i32)
}

/// This piece's `Cozy` perk works right now (its conditions hold, by the door when it must).
fn cozy_on(w: &World, content: &Content, d: &FurnitureDef, p: &Placed, perk: &DecorPerk) -> bool {
    match perk {
        DecorPerk::Cozy {
            when, near_door: r, ..
        } => r.is_none_or(|r| near_door(w, d, p, r)) && super::xlogic::holds(w, content, when),
        _ => false,
    }
}

/// The decor perks' coziness right now (0–100 scale, ≤ [`PERK_COZY_MAX`]).
pub(crate) fn coziness_bonus(w: &World, content: &Content) -> f32 {
    let mut sum = 0.0;
    for (d, pieces) in by_kind(w, content).values() {
        for perk in &d.perks {
            if let DecorPerk::Cozy { add, .. } = perk
                && pieces.iter().any(|p| cozy_on(w, content, d, p, perk))
            {
                sum += add;
            }
        }
    }
    f32::min(sum, PERK_COZY_MAX)
}

/// A party coming in: the patience multiplier of the decor (≥ 1, ≤ [`PERK_PATIENCE_MAX`]).
pub(crate) fn patience_mul(w: &World, content: &Content, archetype: &str, size: u32) -> f32 {
    let mut mul = 1.0;
    for (d, _) in by_kind(w, content).values() {
        for perk in &d.perks {
            if let DecorPerk::Patience {
                mul: m,
                solo,
                archetypes,
                ..
            } = perk
                && (!solo || size == 1)
                && (archetypes.is_empty() || archetypes.iter().any(|a| a == archetype))
            {
                mul *= m;
            }
        }
    }
    f32::min(mul, PERK_PATIENCE_MAX)
}

/// A party seated and served: the decor's satisfaction bonus (≤ [`PERK_SATISFACTION_MAX`]).
pub(crate) fn serve_bonus(w: &World, content: &Content, pi: usize) -> f32 {
    let Some(party) = w.parties.get(pi) else {
        return 0.0;
    };
    let tiles: Vec<(i32, i32)> = party
        .members
        .iter()
        .filter_map(|g| w.guests.iter().find(|x| x.id == *g))
        .map(|g| g.tile())
        .collect();
    let mut add = 0.0;
    for (d, pieces) in by_kind(w, content).values() {
        for perk in &d.perks {
            if let DecorPerk::Satisfaction {
                add: a,
                min_party,
                archetypes,
                near,
                ..
            } = perk
                && party.members.len() as u32 >= *min_party
                && (archetypes.is_empty() || archetypes.contains(&party.archetype))
                && near.is_none_or(|r| {
                    pieces
                        .iter()
                        .any(|p| tiles.iter().any(|t| reach(d, p, *t) <= r as i32))
                })
            {
                add += a;
            }
        }
    }
    f32::min(add, PERK_SATISFACTION_MAX)
}

/// Where the cat sleeps on a piece of its own (a radiator with a cat bed): that piece's tile.
pub(crate) fn cat_bed(w: &World, content: &Content) -> Option<(i32, i32)> {
    w.furniture
        .iter()
        .filter(|p| {
            content.furniture_def(&p.def).is_some_and(|d| {
                in_hall(w, d, p)
                    && d.perks
                        .iter()
                        .any(|k| matches!(k, DecorPerk::CatBed { .. }))
            })
        })
        .min_by_key(|p| p.uid)
        .map(|p| (p.x, p.y))
}

/// The render's `active` for a piece with a `Cozy` perk: it works right now (the umbrellas
/// drip by the door on a wet night, the radiator steams in the cold, the little tree lights
/// up in Advent). `None` for every other piece.
pub(crate) fn perk_active(
    w: &World,
    content: &Content,
    d: &FurnitureDef,
    p: &Placed,
) -> Option<bool> {
    let cozy: Vec<&DecorPerk> = d
        .perks
        .iter()
        .filter(|k| matches!(k, DecorPerk::Cozy { .. }))
        .collect();
    if cozy.is_empty() {
        return None;
    }
    Some(in_hall(w, d, p) && cozy.iter().any(|k| cozy_on(w, content, d, p, k)))
}

/// A piece's catalogue state before its extra conditions: the night (story) / the café's
/// growth (sandbox) and its flag.
pub(crate) fn base_unlocked(w: &World, f: &FurnitureDef) -> bool {
    let flag_ok = f
        .unlock_flag
        .as_ref()
        .is_none_or(|fl| w.story.flags.contains(fl));
    let night_ok = match w.mode {
        Mode::Story => f.unlock_night <= w.night,
        Mode::Sandbox => f.unlock_night <= super::guests::sandbox_tier(w) + 2,
    };
    flag_ok && night_ok && f.category != BuildCategory::Structure
}

/// Day start: pieces whose `unlock_when` now holds join the catalogue for good
/// (`FurnitureUnlocked` → the toast and the ticker).
pub(crate) fn check_unlocks(w: &mut World, content: &Content) {
    let fresh: Vec<String> = content
        .furniture
        .iter()
        .filter(|f| !f.unlock_when.is_empty())
        .filter(|f| !w.story.unlocked_furniture.contains(&f.id))
        .filter(|f| base_unlocked(w, f) && super::xlogic::holds(w, content, &f.unlock_when))
        .map(|f| f.id.clone())
        .collect();
    for id in fresh {
        w.story.unlocked_furniture.insert(id.clone());
        w.emit(SimEvent::FurnitureUnlocked(id));
    }
}

/// Where `debug_decorate` puts the decor pieces in grandma's café (def, x, y, rot): along the
/// back wall by the door, under the middle window, by the right wall.
pub const SHOWCASE: &[(&str, i32, i32, u8)] = &[
    ("czech_poster", 3, 1, 0),
    ("upright_piano", 8, 1, 0),
    ("hanging_plants", 13, 3, 0),
    ("radiator_bed", 15, 1, 0),
    ("station_clock", 17, 1, 0),
    ("umbrella_stand", 24, 1, 0),
    ("waiting_bench", 25, 1, 0),
    ("newspaper_stand", 27, 1, 0),
    ("fish_tank", 28, 2, 3),
    ("board_games", 28, 3, 3),
    ("tiny_tree", 1, 4, 0),
];

impl World {
    /// Screenshots / tests: every decor piece of [`SHOWCASE`] unlocked and placed for free
    /// (by day; a tile that is taken is skipped). Returns the ids that didn't fit.
    pub fn debug_decorate(&mut self, content: &Content) -> Vec<String> {
        let mut missed = Vec::new();
        for (def, x, y, rot) in SHOWCASE {
            self.story.unlocked_furniture.insert(def.to_string());
            if !super::commands::place_free(self, content, def, *x, *y, *rot) {
                missed.push(def.to_string());
            }
        }
        super::atmos::recompute(self, content);
        missed
    }

    /// Screenshots: the Sandbox town's season for its first 30 nights (0 spring … 3 winter),
    /// set right after the town is made (`SHIFTELLA_SEASON`).
    pub fn debug_set_season(&mut self, season: u8) {
        self.town.season = season % 4;
    }

    /// Screenshots: tonight's weather (after the night started — it rolls its own then).
    pub fn debug_weather(&mut self, content: &Content, weather: crate::content::Weather) {
        self.weather = weather;
        super::atmos::recompute(self, content);
    }
}
