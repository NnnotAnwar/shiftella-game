//! Guests: arrivals, seating, queueing, patience, eating, paying, reviews, leaving.

use serde::{Deserialize, Serialize};

use super::grid::{self, TILE, TileKind};
use super::rng::hash_str;
use super::types::*;
use super::world::*;
use crate::content::{Content, MenuCategory, MenuItem, Pays, TraitEffect};

/// Guest walking speed, tiles per tick.
pub const GUEST_SPEED: f32 = 0.35;
/// Parties per opening hour at reputation 25 in a normal town (before hour weights). 0.2.2:
/// 1.7 → 1.3 — with grandma's bar stools, to-go cups and big parties finding a free cluster
/// hardly anyone is turned away any more, so fewer walk in to keep the hall as calm (and
/// about as many served) as before.
pub const BASE_PARTIES_PER_HOUR: f32 = 1.3;
/// Waiting for food allows this many × the archetype patience (T9: 2.4 → 3.0, so a Classic
/// party waiting for a round Karolina makes by hand doesn't walk out mid-brew).
pub const FOOD_PATIENCE: f32 = 3.0;
/// Once the order is taken a guest waits at least this many game minutes for it (a quick
/// regular like Radek too: time for Karolina to walk back to the bar and make it).
pub const FAIR_FOOD_WAIT: f32 = 15.0;
/// Sandbox bills × this on top of the difficulty's `income_mul` (T9: endless mode has no debt to
/// pay off, so the café doesn't pile up money it can't spend; story money is the difficulty's).
pub const SANDBOX_INCOME_MUL: f32 = 0.85;
/// Cozy: the same food wait (× Cozy's `guest_patience_mul`); then forgiveness (handson.md §1.4).
pub const COZY_FOOD_PATIENCE: f32 = 3.0;
/// Chance (× spend_mult) that a guest orders a second thing.
pub const SECOND_ITEM_CHANCE: f32 = 0.85;
/// Chance (× spend_mult) of a third thing (usually dessert).
/// A dish ordered first comes with a drink this often (× the archetype's spend).
pub const DRINK_WITH_FOOD_CHANCE: f32 = 0.85;
/// Reputation per satisfaction point above/below 55 per guest review.
pub const REVIEW_WEIGHT: f32 = 0.003;
/// Regulars' trust per item served (within 8 min of the order / later) and lost when they
/// leave unserved.
pub const TRUST_FAST: f32 = 4.0;
pub const TRUST_SERVED: f32 = 2.0;
pub const TRUST_ANGRY: f32 = 2.0;
/// Last call (05:15): nobody new comes in from this minute — no walk-ins, no train
/// passengers, no event rushes, no regulars — so the café empties by 06:00.
pub const LAST_CALL: u32 = 435;
/// From 05:45 whoever is still eating is gently wrapped up: they pay and go (no review
/// penalty, nobody "left angry")…
pub const WRAP_UP: u32 = 465;
/// …and from 05:50 the last ones still waiting go too (unserved: they pay nothing, no
/// penalty, Cozy or Classic), so they are out of the door by 06:00. The storm night's
/// stranded strangers stay till 06:00.
pub const WRAP_UP_LAST: u32 = 470;
/// Hall dirt above this is worth a mop.
pub const MOP_DIRT: f32 = 0.12;
/// Key of the line a forgiving Cozy guest leaves with ("I'll come back tomorrow.").
pub const FORGIVEN_KEY: &str = "ui.guest.forgiven";

/// How a party leaves (`finish_party`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    /// Done (or closing time).
    Normal,
    /// Ran out of patience (Classic): a mild review.
    Angry,
    /// Cozy: waited too long, but they leave content — no review penalty.
    Forgiven,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingSpawn {
    pub minute: u32,
    pub archetype: String,
    pub size: u32,
    pub patience_mul: f32,
    pub spend_mul: f32,
    pub orders: Vec<String>,
    /// The leader comes with a wish (lull-director walk-ins).
    #[serde(default)]
    pub wish: bool,
    /// Part of a crowd (train passengers, an event rush): on Cozy it may linger outside
    /// while Karolina's hands are full ([`COZY_HOLD_PRESSURE`]).
    #[serde(default)]
    pub crowd: bool,
    /// Minutes it has lingered so far.
    #[serde(default)]
    pub held: u32,
    /// The train's passengers: they get off on the platform and walk in from there (across
    /// the road to the door that faces it), not along the street.
    #[serde(default)]
    pub platform: bool,
}

/// Cozy: while her pressure ([`cozy_pressure`]: pending things + parties walking in or still
/// to order) is at least this, a crowd's next party — train passengers, an event rush, a
/// random walk-in — lingers outside (on the platform, at the menu in the window) a minute
/// longer, and the ones who waited come in one party a minute. 0.2 polish: the Cozy rush
/// peak (sim_balance's worst average, nights 1–10) went from 8.6–10.2 to 6.3–6.8 at the same
/// income; Classic keeps its walls.
pub const COZY_HOLD_PRESSURE: u32 = 3;
/// A party lingers for her hands at most this many minutes …
pub const COZY_HOLD_MAX: u32 = 60;
/// … nobody starts lingering from this minute on (04:40) …
pub const COZY_HOLD_UNTIL: u32 = 400;
/// … and the last ones who waited are in by this minute (05:10, before last call).
pub const COZY_HOLD_LAST: u32 = 430;

// ---------------------------------------------------------------------------------------------
// Menu availability
// ---------------------------------------------------------------------------------------------

/// Sandbox unlock tier from reputation and nights played (stands in for `unlock_night`).
pub(crate) fn sandbox_tier(w: &World) -> u32 {
    2 + (w.econ.reputation / 7.0) as u32 + (w.night.saturating_sub(1)) / 4
}

pub(crate) fn item_unlocked(w: &World, m: &MenuItem) -> bool {
    if w.story.unlocked_menu.contains(&m.id) {
        return true;
    }
    match w.mode {
        Mode::Story => {
            m.unlock_night <= w.night
                && m.unlock_flag
                    .as_ref()
                    .is_none_or(|f| w.story.flags.contains(f))
        }
        Mode::Sandbox => m.unlock_night <= sandbox_tier(w),
    }
}

pub(crate) fn station_ok(w: &World, content: &Content, tag: &str) -> bool {
    if w.mods
        .iter()
        .any(|md| matches!(&md.kind, ModKind::StationDown(t) if t == tag))
    {
        return false;
    }
    w.furniture.iter().any(|p| {
        content
            .furniture_def(&p.def)
            .is_some_and(|d| d.has_tag(tag))
    })
}

pub(crate) fn item_orderable(w: &World, content: &Content, m: &MenuItem) -> bool {
    if !item_unlocked(w, m) || w.econ.menu_off.contains(&m.id) {
        return false;
    }
    if w.mods
        .iter()
        .any(|md| matches!(&md.kind, ModKind::MenuUnavailable(i) if *i == m.id))
    {
        return false;
    }
    if m.needs_power && w.blackout_until.is_some() {
        return false;
    }
    if w.econ.supplies < m.cost as i64 {
        return false;
    }
    if !station_ok(w, content, &m.station) {
        return false;
    }
    // Somebody tonight must be able to make it (Karolina can make anything).
    if w.phase == Phase::Night {
        let able = w.staff.iter().any(|s| {
            matches!(s.status, StaffStatus::OnDuty | StaffStatus::Expected { .. })
                && (s.owner || s.skill(m.job, w.night) >= m.min_skill)
                && w.mods.iter().all(|md| {
                    !(md.kind == ModKind::WorkSpeed(Some(m.job.index() as u8)) && md.mul <= 0.0)
                })
        });
        if !able {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------
// Seats & queue spots
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(crate) struct SeatInfo {
    pub uid: u32,
    pub idx: u8,
    pub tile: (i32, i32),
    pub table: Option<u32>,
    pub free: bool,
    pub facing: Facing,
    pub comfort: f32,
    /// A bar seat: no table, beside a counter (grandma's stools on the front counter's
    /// ledge). It holds a guest when the tables are full but draws no extra walk-ins
    /// (`purchases::hall_seats`), and the bar's own lamps light it (`atmos`).
    pub bar: bool,
}

pub(crate) fn seat_tile(w: &World, uid: u32, idx: u8) -> Option<(i32, i32)> {
    let p = w.furniture_by_uid(uid)?;
    // footprint tiles in row-major order
    let (sw, sh) = if p.rot % 2 == 1 { (1, 2) } else { (2, 1) };
    let _ = (sw, sh);
    let mut tiles = Vec::new();
    // we don't have the def here; seats ≤ 2 and footprints ≤ 2 wide/tall
    for dy in 0..2 {
        for dx in 0..2 {
            if w.grid.object_at(p.x + dx, p.y + dy) == Some(uid) {
                tiles.push((p.x + dx, p.y + dy));
            }
        }
    }
    tiles.get(idx as usize).copied().or(Some((p.x, p.y)))
}

pub(crate) fn seats(w: &World, content: &Content) -> Vec<SeatInfo> {
    let tables: Vec<(u32, Vec<(i32, i32)>)> = w
        .furniture
        .iter()
        .filter_map(|p| {
            let d = content.furniture_def(&p.def)?;
            d.has_tag("table")
                .then(|| (p.uid, grid::footprint(d, p.x, p.y, p.rot)))
        })
        .collect();
    let mut out = Vec::new();
    for p in &w.furniture {
        let Some(d) = content.furniture_def(&p.def) else {
            continue;
        };
        if d.seats == 0 {
            continue;
        }
        let fp = grid::footprint(d, p.x, p.y, p.rot);
        for i in 0..d.seats as usize {
            let tile = fp.get(i).copied().unwrap_or((p.x, p.y));
            let table = tables
                .iter()
                .filter(|(_, t)| t.iter().any(|tt| grid::chebyshev(*tt, tile) <= 1))
                .min_by_key(|(_, t)| {
                    t.iter()
                        .map(|tt| grid::manhattan(*tt, tile))
                        .min()
                        .unwrap_or(9)
                })
                .map(|(u, _)| *u);
            // Face the table if there is one, else the furniture's facing. A sofa or an
            // armchair has a backrest: its sitters always face the way the piece does (0.2.7:
            // a guest at a table behind a sofa sat backwards and sank into it).
            let backed = matches!(d.sprite.as_str(), "sofa" | "armchair");
            let facing = match table.and_then(|t| tables.iter().find(|x| x.0 == t)) {
                Some((_, tt)) if !backed => {
                    let c = tt[0];
                    Facing::from_delta((c.0 - tile.0) as f32, (c.1 - tile.1) as f32)
                }
                _ => p.facing(),
            };
            let bar = table.is_none()
                && [(0, 1), (0, -1), (1, 0), (-1, 0)].iter().any(|(dx, dy)| {
                    w.grid
                        .object_at(tile.0 + dx, tile.1 + dy)
                        .and_then(|u| w.furniture_by_uid(u))
                        .and_then(|q| content.furniture_def(&q.def))
                        .is_some_and(|q| q.has_tag("counter") || q.has_tag("register"))
                });
            out.push(SeatInfo {
                uid: p.uid,
                idx: i as u8,
                tile,
                table,
                free: p.seat_by.get(i).copied().flatten().is_none(),
                facing,
                comfort: d.comfort,
                bar,
            });
        }
    }
    out
}

pub(crate) fn seat_has_tag(w: &World, content: &Content, s: &SeatInfo, tag: &str) -> bool {
    if tag == "window_spot" {
        for dy in -2..=2 {
            for dx in -2..=2 {
                if w.grid
                    .tile(s.tile.0 + dx, s.tile.1 + dy)
                    .is_some_and(|t| t.kind == TileKind::Window)
                {
                    return true;
                }
            }
        }
    }
    w.furniture.iter().any(|p| {
        content.furniture_def(&p.def).is_some_and(|d| {
            d.has_tag(tag)
                && grid::footprint(d, p.x, p.y, p.rot)
                    .iter()
                    .any(|t| grid::chebyshev(*t, s.tile) <= 1)
        })
    })
}

/// A cold night's seat preferences (`handson.ron` → `cold_night`): per seat (uid, index)
/// the score added — minus up to `door_penalty` by the door (fading over `draught_tiles`),
/// plus `warm_bonus` beside a piece tagged warm. Empty on other nights (no change at all).
pub(crate) fn cold_seat_bias(
    w: &World,
    content: &Content,
    seats: &[&SeatInfo],
) -> Vec<((u32, u8), f32)> {
    let c = &content.handson.tuning.cold_night;
    if !c.is_cold(w.weather) || seats.is_empty() {
        return Vec::new();
    }
    let doors = w.grid.door_tiles();
    let warm: Vec<(i32, i32)> = w
        .furniture
        .iter()
        .filter_map(|p| {
            let d = content.furniture_def(&p.def)?;
            c.warm_tags
                .iter()
                .any(|t| d.has_tag(t))
                .then(|| grid::footprint(d, p.x, p.y, p.rot))
        })
        .flatten()
        .collect();
    seats
        .iter()
        .map(|s| {
            let mut b = 0.0;
            let near_door = doors
                .iter()
                .map(|d| {
                    let (dx, dy) = ((d.0 - s.tile.0) as f32, (d.1 - s.tile.1) as f32);
                    (dx * dx + dy * dy).sqrt()
                })
                .fold(f32::INFINITY, f32::min);
            if near_door.is_finite() && c.draught_tiles > 0.0 {
                b -= c.door_penalty * (1.0 - near_door / c.draught_tiles).max(0.0);
            }
            if warm
                .iter()
                .any(|t| grid::chebyshev(*t, s.tile) <= c.warm_tiles)
            {
                b += c.warm_bonus;
            }
            ((s.uid, s.idx), b)
        })
        .filter(|x| x.1 != 0.0)
        .collect()
}

/// Picks `n` free seats close together (prefers one table, then `prefer` tag).
/// (furniture uid, seat index, seat tile).
type SeatPick = (u32, u8, (i32, i32));

fn choose_seats(
    w: &World,
    content: &Content,
    n: usize,
    prefer: Option<&str>,
    regular: Option<&str>,
) -> Option<Vec<SeatPick>> {
    let all = seats(w, content);
    // a seat reserved through the app (bot "Reserve the seat") waits for its regular
    let mine = regular.and_then(|r| w.sys.tool.reserved.get(r).copied());
    let held = |s: &SeatInfo| {
        w.sys
            .tool
            .reserved
            .iter()
            .any(|(r, uid)| *uid == s.uid && Some(r.as_str()) != regular)
    };
    // a seat with a guests' floor tile beside it that they get to without crossing a chair
    // (chaos find: a stool built by the counter's end, its other sides staff floor, was
    // only reached over the next stool — over the guest sitting there)
    let reachable = |t: (i32, i32)| -> bool {
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dy)| w.grid.guest_clear(t.0 + dx, t.1 + dy))
    };
    if n == 1
        && let Some(uid) = mine
        && let Some(s) = all
            .iter()
            .find(|s| s.uid == uid && s.free && reachable(s.tile))
    {
        return Some(vec![(s.uid, s.idx, s.tile)]);
    }
    // (and not the way out of a nook one of the crew is in: she'd climb over the guest)
    let gates = super::staff::gates_in_use(w);
    // nor the only way out of a guest seated in a nook beside it (chaos find, kind 4 seed
    // 1097: the next guest sat on the outer chair, the inner one left over her)
    let seated: Vec<(i32, i32)> = w
        .guests
        .iter()
        .filter(|g| !g.gone && g.pose == Pose::Sit)
        .map(|g| g.tile())
        .collect();
    let boxes_in = |t: (i32, i32)| {
        seated
            .iter()
            .any(|st| (st.0 - t.0).abs() + (st.1 - t.1).abs() == 1 && !reachable(*st))
    };
    let free: Vec<&SeatInfo> = all
        .iter()
        .filter(|s| {
            s.free && !held(s) && reachable(s.tile) && !gates.contains(&s.tile) && !boxes_in(s.tile)
        })
        .collect();
    if free.len() < n {
        return None;
    }
    // a cold night: away from the door's draught, near something warm
    let cold = cold_seat_bias(w, content, &free);
    let score = |s: &SeatInfo| -> f32 {
        let mut v = s.comfort;
        if let Some(b) = cold.iter().find(|b| b.0 == (s.uid, s.idx)) {
            v += b.1;
        }
        if s.table.is_some() {
            v += 3.0;
        }
        if let Some(tag) = prefer
            && seat_has_tag(w, content, s, tag)
        {
            v += 50.0;
        }
        // tables already holding dishes are less nice
        if let Some(t) = s.table.and_then(|t| w.furniture_by_uid(t)) {
            v -= t.dishes as f32;
        }
        v
    };
    // A table with enough free seats.
    let mut best: Option<(f32, Vec<&SeatInfo>)> = None;
    let mut tables: Vec<u32> = free.iter().filter_map(|s| s.table).collect();
    tables.sort();
    tables.dedup();
    for t in tables {
        let at: Vec<&SeatInfo> = free
            .iter()
            .filter(|s| s.table == Some(t))
            .copied()
            .collect();
        let total_at = all.iter().filter(|s| s.table == Some(t)).count();
        let busy = total_at - at.len();
        if at.len() >= n {
            // strangers don't share small tables
            if busy > 0 && n + busy > 2 && total_at <= 2 {
                continue;
            }
            if busy > 0 && total_at <= 2 {
                continue;
            }
            let sc: f32 = at.iter().take(n).map(|s| score(s)).sum::<f32>() / n as f32
                - if busy > 0 { 4.0 } else { 0.0 };
            if best.as_ref().is_none_or(|b| sc > b.0) {
                best = Some((sc, at.into_iter().take(n).collect()));
            }
        }
    }
    // A free sofa / window seat / armchair of its own (a piece without a table, every seat
    // free): competes with the tables by comfort — grandma's café has none, so it plays as
    // before (purchases).
    let mut pieces: Vec<u32> = free
        .iter()
        .filter(|s| s.table.is_none())
        .map(|s| s.uid)
        .collect();
    pieces.sort();
    pieces.dedup();
    for uid in pieces {
        let at: Vec<&SeatInfo> = free.iter().filter(|s| s.uid == uid).copied().collect();
        let total_at = all.iter().filter(|s| s.uid == uid).count();
        if at.len() < n || at.len() < total_at {
            continue;
        }
        let sc: f32 = at.iter().take(n).map(|s| score(s)).sum::<f32>() / n as f32;
        if best.as_ref().is_none_or(|b| sc > b.0) {
            best = Some((sc, at.into_iter().take(n).collect()));
        }
    }
    if best.is_none() {
        // Seats near each other (sofas, window seats, the bar stools, two tables). Every free
        // seat may start the group (0.2.2: only the best-scored one did, and when it had no
        // free neighbours left a party went on with a whole cluster free elsewhere); a tight
        // group wins over a spread one, and a seat beside a stranger at a small table counts
        // less (a pair takes two stools rather than two strangers' tables).
        let stranger = |s: &SeatInfo| {
            s.table
                .is_some_and(|t| all.iter().any(|o| o.table == Some(t) && !o.free))
        };
        let mut firsts: Vec<&SeatInfo> = free.clone();
        firsts.sort_by(|a, b| score(b).total_cmp(&score(a)));
        for first in firsts {
            let mut v = vec![first];
            // every seat but `first`, by seat (comparing the references compared the slots
            // holding them, so `first` came back and a pair shared a chair)
            let mut rest: Vec<&SeatInfo> = free
                .iter()
                .filter(|s| (s.uid, s.idx) != (first.uid, first.idx))
                .copied()
                .collect();
            rest.sort_by_key(|s| grid::manhattan(s.tile, first.tile));
            for s in rest {
                if v.len() >= n {
                    break;
                }
                if grid::manhattan(s.tile, first.tile) <= 4 {
                    v.push(s);
                }
            }
            if v.len() < n {
                continue;
            }
            let spread: i32 = v.iter().map(|s| grid::manhattan(s.tile, first.tile)).sum();
            let q = v
                .iter()
                .map(|s| score(s) - if stranger(s) { 3.0 } else { 0.0 })
                .sum::<f32>()
                / n as f32
                - 0.75 * spread as f32 / (n.max(2) - 1) as f32;
            if best.as_ref().is_none_or(|b| q > b.0) {
                best = Some((q, v));
            }
        }
    }
    best.map(|(_, v)| v.iter().map(|s| (s.uid, s.idx, s.tile)).collect())
}

/// Registers with their guest-side front tile.
pub(crate) fn registers(w: &World, content: &Content) -> Vec<(u32, (i32, i32))> {
    let mut v = Vec::new();
    for p in &w.furniture {
        let Some(d) = content.furniture_def(&p.def) else {
            continue;
        };
        if !d.has_tag("register") {
            continue;
        }
        // first a side the guests get to without crossing a chair (chaos find: the line
        // and the to-go guests climbed over seated guests to a front walled in by chairs)
        let tiles = grid::access_tiles(&w.grid, d, p);
        let guest = |t: &&(i32, i32)| w.grid.guest_ok(t.0, t.1) && !w.grid.is_seat(t.0, t.1);
        if let Some(t) = tiles
            .iter()
            .filter(guest)
            .find(|t| w.grid.guest_clear(t.0, t.1))
            .or(tiles.iter().find(guest))
        {
            v.push((p.uid, *t));
        }
    }
    v
}

/// The registers guests can order at: their front is reached without crossing a chair
/// (chaos find: a register boxed in by chairs had its line climb over seated guests —
/// its parties now sit down and order at the table, and nobody takes it to go there).
pub(crate) fn guest_registers(w: &World, content: &Content) -> Vec<(u32, (i32, i32))> {
    registers(w, content)
        .into_iter()
        .filter(|(_, t)| w.grid.guest_clear(t.0, t.1))
        .collect()
}

/// Queue tiles for a register, front first.
pub(crate) fn queue_slots(w: &World, content: &Content, register: u32) -> Vec<(i32, i32)> {
    let Some(front) = registers(w, content)
        .into_iter()
        .find(|r| r.0 == register)
        .map(|r| r.1)
    else {
        return Vec::new();
    };
    let seat_tiles: Vec<(i32, i32)> = seats(w, content).iter().map(|s| s.tile).collect();
    // (never a tile only reached over a chair: the line would climb over a seated guest)
    let ok = |t: (i32, i32)| w.grid.guest_clear(t.0, t.1) && !seat_tiles.contains(&t);
    let mut v = vec![front];
    let mut cur = front;
    while v.len() < 8 {
        let next = (cur.0 - 1, cur.1);
        if ok(next) {
            v.push(next);
            cur = next;
        } else {
            break;
        }
    }
    while v.len() < 12 {
        let next = (cur.0, cur.1 - 1);
        if ok(next) {
            v.push(next);
            cur = next;
        } else {
            break;
        }
    }
    v
}

// ---------------------------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(crate) fn schedule_rush(
    w: &mut World,
    content: &Content,
    archetype: &str,
    count: u32,
    within: u32,
    patience_mul: f32,
    spend_mul: f32,
    orders: &[String],
) {
    let Some(arch) = content.guest(archetype) else {
        return;
    };
    let m = w.minute();
    let mut left = count;
    while left > 0 {
        let size = w
            .rng
            .range_u32(arch.group.0.max(1), arch.group.1.max(1))
            .min(left);
        let at = m + if within > 0 {
            w.rng.range_u32(0, within)
        } else {
            0
        };
        w.spawns.push(PendingSpawn {
            minute: at,
            archetype: archetype.to_string(),
            size,
            patience_mul,
            spend_mul,
            orders: orders.to_vec(),
            wish: false,
            crowd: false,
            held: 0,
            platform: false,
        });
        left -= size;
    }
}

fn pick_wishes(
    w: &mut World,
    content: &Content,
    favourites: &[String],
    orders: &[String],
    size: u32,
    spend_mult: f32,
) -> Vec<String> {
    pick_orders(w, content, favourites, orders, size, spend_mult)
        .into_iter()
        .flatten()
        .collect()
}

/// A drink (or the café's special) rather than something to eat.
pub(crate) fn drink_item(m: &MenuItem) -> bool {
    matches!(m.category, MenuCategory::Drink | MenuCategory::Special)
}

/// Is the leader's wish answered with a drink? (A Food wish with a dish; any other wish is
/// taken as the leader's drink — mostly it is.)
pub(crate) fn wish_is_drink(content: &Content, kind: &super::hands::OrderKind) -> bool {
    !kind
        .wish()
        .and_then(|id| content.handson.wish(id))
        .is_some_and(|d| d.kind == crate::content::handson::WishKind::Food)
}

/// What each of `size` people orders, person by person (one drink, maybe one thing to eat —
/// or one dish and maybe a drink with it).
fn pick_orders(
    w: &mut World,
    content: &Content,
    favourites: &[String],
    orders: &[String],
    size: u32,
    spend_mult: f32,
) -> Vec<Vec<String>> {
    let orderable: Vec<&MenuItem> = content
        .menu
        .iter()
        .filter(|m| item_orderable(w, content, m))
        .collect();
    if orderable.is_empty() {
        return Vec::new();
    }
    let pool: Vec<&MenuItem> = if orders.is_empty() {
        favourites
            .iter()
            .filter_map(|f| orderable.iter().find(|m| &m.id == f).copied())
            .collect()
    } else {
        orders
            .iter()
            .filter_map(|f| orderable.iter().find(|m| &m.id == f).copied())
            .collect()
    };
    let pool = if pool.is_empty() {
        orderable.clone()
    } else {
        pool
    };
    let weights: Vec<f32> = (0..pool.len()).map(|i| 1.0 / (i as f32 + 1.0)).collect();
    let mut out = Vec::new();
    for _ in 0..size {
        // one person orders like a person: one drink, and maybe one thing to eat (or one dish
        // and maybe a drink with it) — never three drinks or two soups
        let i = w.rng.weighted(&weights).unwrap_or(0);
        let main = pool[i];
        let mut person = vec![main.id.clone()];
        let main_is_drink = drink_item(main);
        let chance = if main_is_drink {
            SECOND_ITEM_CHANCE * spend_mult
        } else {
            DRINK_WITH_FOOD_CHANCE * spend_mult
        };
        if !w.rng.chance(chance.min(0.95)) {
            out.push(person);
            continue;
        }
        let side: Vec<&MenuItem> = orderable
            .iter()
            .filter(|m| drink_item(m) != main_is_drink)
            .copied()
            .collect();
        let fav_side: Vec<&MenuItem> = side
            .iter()
            .filter(|m| favourites.contains(&m.id))
            .copied()
            .collect();
        let src = if fav_side.is_empty() {
            &side
        } else {
            &fav_side
        };
        if let Some(m) = w.rng.pick(src) {
            person.push(m.id.clone());
        }
        out.push(person);
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_party(
    w: &mut World,
    content: &Content,
    archetype: &str,
    size: u32,
    regular: Option<&str>,
    patience_mul: f32,
    spend_mul: f32,
    orders: &[String],
    leave_by: Option<u32>,
    force_wish: bool,
) -> Option<u32> {
    spawn_party_from(
        w,
        content,
        archetype,
        size,
        regular,
        patience_mul,
        spend_mul,
        orders,
        leave_by,
        force_wish,
        None,
    )
}

/// Where a train's passengers get off: a platform tile by the train's doors (the middle of
/// the café's frontage, a few tiles apart per party, no RNG: the world's stream stays as it
/// was). `None` when the café has no platform side (an old save's street).
pub(crate) fn platform_spot(w: &World, salt: u32) -> Option<(i32, i32)> {
    let tiles = w.grid.platform_tiles();
    if tiles.is_empty() {
        return None;
    }
    // the train stands with its doors around the middle of the café (x ≈ 12–17)
    let mid = w.grid.width / 2;
    let x = mid - 3 + (salt.wrapping_mul(2_654_435_761) >> 29) as i32;
    tiles.into_iter().min_by_key(|t| ((t.0 - x).abs(), t.0))
}

/// [`spawn_party`], starting at `from` (the platform) instead of a street edge.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_party_from(
    w: &mut World,
    content: &Content,
    archetype: &str,
    size: u32,
    regular: Option<&str>,
    patience_mul: f32,
    spend_mul: f32,
    orders: &[String],
    leave_by: Option<u32>,
    force_wish: bool,
    from: Option<(i32, i32)>,
) -> Option<u32> {
    // last call (05:15) and the closed doors: nobody new comes in
    if !w.doors_open() || w.minute() >= LAST_CALL {
        return None;
    }
    let arch = content.guest(archetype)?;
    let reg = regular.and_then(|r| content.regular(r));
    // the leader's order kind (regulars always wish; others by chance)
    let order_kind = super::orders::pick_order_kind(w, content, archetype, reg, size, force_wish);
    let wish_party = order_kind.is_wish();
    let favourites: Vec<String> = arch.favourites.clone();
    let mut order_list: Vec<String> = orders.to_vec();
    if let Some(r) = reg {
        order_list = r.orders.clone();
        // A story-unlocked dish they haven't tried yet.
        let tried = w
            .story
            .regulars
            .get(&r.id)
            .map(|s| s.served_items.clone())
            .unwrap_or_default();
        for u in w.story.unlocked_menu.clone() {
            if !tried.contains(&u) && w.rng.chance(0.6) {
                order_list.insert(0, u);
                break;
            }
        }
    }
    let wishes = if wish_party && reg.is_some() {
        // the regular's wish is Karolina's: no plain items
        Vec::new()
    } else if wish_party {
        // the wish takes the place of the leader's drink (of their dish for a Food wish); what
        // they eat (or drink) with it stays a plain item; the others order plain items.
        // (Before 0.2.6 the leader's first item was dropped whatever it was: when that was a
        // dish, their side coffee became a crew ticket, and the guest got the crew's cup and
        // then Karolina's for the same order.)
        let wish_drink = wish_is_drink(content, &order_kind);
        let mut people = pick_orders(
            w,
            content,
            &favourites,
            &order_list,
            size,
            arch.spend_mult * spend_mul,
        );
        if let Some(leader) = people.first_mut() {
            leader.retain(|id| {
                content
                    .menu_item(id)
                    .is_some_and(|m| drink_item(m) != wish_drink)
            });
        }
        people.into_iter().flatten().collect()
    } else if reg.is_some() {
        // regulars: their first orderable order (+ maybe the second)
        let ok: Vec<String> = order_list
            .iter()
            .filter(|o| {
                content
                    .menu_item(o)
                    .is_some_and(|m| item_orderable(w, content, m))
            })
            .cloned()
            .collect();
        let mut v: Vec<String> = ok.iter().take(1).cloned().collect();
        if ok.len() > 1 && w.rng.chance(0.5) {
            v.push(ok[1].clone());
        }
        if v.is_empty() {
            pick_wishes(w, content, &favourites, &[], 1, arch.spend_mult)
        } else {
            v
        }
    } else {
        pick_wishes(
            w,
            content,
            &favourites,
            &order_list,
            size,
            arch.spend_mult * spend_mul,
        )
    };
    let id = w.alloc_id();
    let edges = w.grid.street_edges();
    let side = (w.rng.next_u64() % 2) as usize;
    let start = from.unwrap_or(edges[side]);
    let diff = content.difficulty(w.difficulty.id());
    let pmul = diff.map(|d| d.guest_patience_mul).unwrap_or(1.0) * patience_mul * early_ramp(w).1;
    let mut patience = reg
        .map(|r| r.patience_minutes)
        .unwrap_or(arch.patience_minutes)
        * pmul;
    // a cosy hall makes waiting easier (handson.md §11.3)
    patience *= super::atmos::patience_mul(w, content);
    // decor: the newspapers for whoever came alone, a bench for passengers…
    patience *= super::decor::patience_mul(w, content, archetype, size);
    if reg.is_some() && w.difficulty.gentle() {
        patience = patience.max(content.handson.tuning.cozy_regular_patience_floor);
    }
    let mut party = Party {
        id,
        archetype: archetype.to_string(),
        regular: regular.map(|s| s.to_string()),
        members: Vec::new(),
        state: PartyState::Arriving,
        arrived: w.minute(),
        ordered_at: None,
        served_at: None,
        patience,
        patience_max: patience,
        wait_full: patience,
        wishes,
        items: Vec::new(),
        satisfaction: 60.0 + super::app::checklist_bonus(w),
        spend_mul,
        register: None,
        order_claim: None,
        stay_left: 0.0,
        bill: 0,
        served_by: None,
        leave_by,
        served: false,
        angry: false,
        wish_open: wish_party,
        order_kind,
        handed_off: false,
        wait_clock: 0.0,
        wait_at_order: 0.0,
        forgiven: 0,
        greeted: false,
        tip_factors: Vec::new(),
        record_minutes: 0,
        music_reacted: false,
        archetype_music_done: false,
        napkin: None,
        extra_seat: false,
        rounds: 0,
        to_go: false,
        platform: from.is_some(),
    };
    let prefer = reg.and_then(|r| r.seat.clone());
    let nothing_to_order = party.wishes.is_empty() && !wish_party;
    let seats_pick = if nothing_to_order {
        None
    } else {
        choose_seats(w, content, size as usize, prefer.as_deref(), regular)
    };
    // purchases: room only on a piece the player bought (grandma's seats were full)
    if let Some(list) = &seats_pick {
        party.extra_seat = list.iter().any(|s| super::purchases::bought(content, s.0))
            && !super::purchases::grandma_has_room(w, content, size as usize);
    }
    // record regular visit
    if let Some(r) = reg {
        let seat_free = prefer.as_ref().is_none_or(|tag| {
            seats(w, content)
                .iter()
                .any(|s| s.free && seat_has_tag(w, content, s, tag))
        });
        let clean = 1.0 - w.dirt;
        let night = w.night;
        let st = w.story.regulars.entry(r.id.clone()).or_default();
        st.visits.push(VisitRecord {
            night,
            served_minutes: None,
            seat_free,
            clean,
            best_match: None,
        });
        if st.visits.len() > 12 {
            st.visits.remove(0);
        }
        st.party = Some(id);
    }
    let preset = reg.map(|r| r.look_preset.clone().unwrap_or_else(|| r.id.clone()));
    let exit = edges[1 - side];
    for k in 0..size {
        let gid = w.alloc_id();
        let seed = w.rng.fork() ^ hash_str(archetype);
        let offset = (k as f32 * 9.0 - 9.0, 0.0);
        let c = grid::tile_center(start);
        let persona = reg
            .is_none()
            .then(|| super::names::new_persona(w, seed, archetype));
        party.members.push(gid);
        w.guests.push(Guest {
            id: gid,
            party: id,
            pos: (c.0 + offset.0, c.1 + offset.1),
            path: Vec::new(),
            facing: if from.is_some() {
                // off the train, towards the café
                Facing::Down
            } else if side == 0 {
                Facing::Right
            } else {
                Facing::Left
            },
            pose: Pose::Walk,
            seat: None,
            look_seed: seed,
            preset: preset.clone(),
            source: regular.unwrap_or(archetype).to_string(),
            leader: k == 0,
            holding: None,
            emote: None,
            goal: None,
            gone: false,
            stuck_ticks: 0,
            persona,
        });
    }
    w.tonight.guests_arrived += size;
    // no free seat: a plain party may take it to go (`sim::to_go`)
    let to_go = if seats_pick.is_none() && !nothing_to_order {
        super::to_go::plan(
            w,
            content,
            id,
            size,
            &party.wishes,
            wish_party,
            reg.is_some(),
        )
    } else {
        None
    };
    if let Some((reg_uid, items)) = to_go {
        party.to_go = true;
        party.wishes = items;
        party.register = Some(reg_uid);
        party.state = PartyState::Queue;
        w.queues.entry(reg_uid).or_default().push(id);
        let members = party.members.clone();
        w.parties.push(party);
        refresh_queue_goals(w, content);
        for &gid in members.iter().skip(1) {
            super::to_go::send_to_spot(w, content, gid);
        }
        w.emit(SimEvent::GuestArrived {
            party: id,
            archetype: archetype.to_string(),
            size,
            regular: None,
        });
        w.hands.tally.parties += 1;
        super::purchases::on_arrived(w, archetype);
        super::purchases::on_to_go(w, size);
        super::pacing::note_arrival(w, content);
        super::tool::note_arrival_hour(w);
        return Some(id);
    }
    match seats_pick {
        None => {
            // Looks in, walks on (the wish wasn't used).
            if let Some(wish) = party.order_kind.wish()
                && let Some(n) = w.hands.wish_uses.get_mut(wish)
            {
                *n = n.saturating_sub(1);
            }
            party.state = PartyState::Leaving;
            w.tonight.guests_turned_away += size;
            if !nothing_to_order {
                super::purchases::on_no_seat(w);
            }
            if !party.wishes.is_empty() {
                w.econ.reputation = (w.econ.reputation - 0.05 * size as f32).max(0.0);
            }
            for &gid in &party.members {
                set_goal(w, gid, exit);
            }
            w.parties.push(party);
            w.emit(SimEvent::GuestTurnedAway { party: id });
            return Some(id);
        }
        Some(seat_list) => {
            for (k, (uid, idx, _)) in seat_list.iter().enumerate() {
                let gid = party.members[k];
                if let Some(p) = w.furniture.iter_mut().find(|p| p.uid == *uid)
                    && let Some(s) = p.seat_by.get_mut(*idx as usize)
                {
                    *s = Some(gid);
                }
                if let Some(g) = w.guests.iter_mut().find(|g| g.id == gid) {
                    g.seat = Some((*uid, *idx));
                }
            }
            // order at the register, or at the table when the queue is long / no register
            let regs = guest_registers(w, content);
            let best = regs
                .iter()
                .map(|(u, _)| (*u, w.queues.get(u).map(|q| q.len()).unwrap_or(0)))
                .min_by_key(|(_, n)| *n);
            // most sit down and order at the table (wishes are always told to Karolina
            // there); a quick few order at the bar, unless its line is long
            let table_order = wish_party
                || match best {
                    None => true,
                    Some((_, n)) => {
                        n >= BAR_LINE_MAX || !orders_at_bar(w, content, id, archetype, size)
                    }
                };
            for (k, &gid) in party.members.clone().iter().enumerate() {
                let seat_t = seat_list[k].2;
                if k == 0 && !table_order {
                    continue;
                }
                set_goal(w, gid, seat_t);
            }
            if table_order {
                party.state = PartyState::WaitOrder;
                // sitting down is more comfortable than standing in line
                party.patience *= 1.5;
                party.patience_max *= 1.5;
                party.wait_full = party.patience;
            } else {
                let (reg_uid, _) = best.unwrap_or((0, 0));
                party.register = Some(reg_uid);
                party.state = PartyState::Queue;
                w.queues.entry(reg_uid).or_default().push(id);
            }
            let size_u = size;
            let reg_id = party.regular.clone();
            w.parties.push(party);
            if party_is_queue(w, id) {
                refresh_queue_goals(w, content);
            }
            w.emit(SimEvent::GuestArrived {
                party: id,
                archetype: archetype.to_string(),
                size: size_u,
                regular: reg_id.clone(),
            });
            w.hands.tally.parties += 1;
            super::purchases::on_arrived(w, archetype);
            super::pacing::note_arrival(w, content);
            super::tool::note_arrival_hour(w);
            if let Some(r) = reg_id {
                super::tool::on_regular_arrived(w, &r);
                super::atmos::on_regular_arrived(w, content, &r);
                use crate::content::handson::HighlightKind;
                let kind = match r.as_str() {
                    "guest_333" => Some(HighlightKind::Guest333),
                    _ => match content.regular(&r).and_then(|d| d.look_preset.as_deref()) {
                        Some("anwar") => Some(HighlightKind::AnwarCameo),
                        Some("kseniia") => Some(HighlightKind::KseniiaCameo),
                        _ => None,
                    },
                };
                if let Some(kind) = kind
                    && let Some(&leader) = w
                        .parties
                        .iter()
                        .find(|p| p.id == id)
                        .and_then(|p| p.members.first())
                {
                    // the photo is taken once they sit down (see `tick_guests`)
                    w.sys.journal.on_seat.push((leader, kind, None));
                }
                w.emit(SimEvent::RegularIncoming {
                    regular: r.clone(),
                    party: id,
                    minutes: content.handson.tuning.regular_announce_minutes,
                });
                w.emit(SimEvent::RegularArrived {
                    regular: r.clone(),
                    party: id,
                });
                super::story::regular_line(w, content, &r, id);
            }
        }
    }
    Some(id)
}

/// Is the party in and settled, ready to order? A table party once its leader sits; a bar
/// party once its leader stands in the register line (inside, at — or a step from — their
/// slot while the line moves up). Nobody takes an order from someone still walking in
/// (`PlayerTakeOrder` → `Invalid("not_in_yet")`, helpers wait too).
pub(crate) fn settled(w: &World, p: &Party) -> bool {
    let Some(g) = p.leader().and_then(|l| w.guests.iter().find(|g| g.id == l)) else {
        return false;
    };
    match p.state {
        PartyState::WaitOrder => g.pose == Pose::Sit,
        PartyState::Queue => {
            let t = g.tile();
            w.grid.room(t.0, t.1) == grid::Room::Hall
                && g.goal.is_some_and(|goal| {
                    goal == t || (grid::chebyshev(goal, t) <= 1 && !g.path.is_empty())
                })
        }
        _ => false,
    }
}

/// Tests: the party walks in at once — every member stands on their goal (sitting when it
/// is their seat), so its order can be taken now.
#[cfg(test)]
pub(crate) fn settle_now(w: &mut World, pid: u32) {
    let members: Vec<u32> = w
        .parties
        .iter()
        .find(|p| p.id == pid)
        .map(|p| p.members.clone())
        .unwrap_or_default();
    for gid in members {
        let seat = w
            .guests
            .iter()
            .find(|g| g.id == gid)
            .and_then(|g| g.seat)
            .and_then(|(u, i)| seat_tile(w, u, i));
        if let Some(g) = w.guests.iter_mut().find(|g| g.id == gid)
            && let Some(goal) = g.goal
        {
            g.pos = grid::tile_center(goal);
            g.path.clear();
            g.stuck_ticks = 0;
            g.pose = if seat == Some(goal) {
                Pose::Sit
            } else {
                Pose::Idle
            };
        }
    }
}

/// The share of plain parties who order at the bar (the register) instead of at their table:
/// a quick one — a lone passer-by, a taxi driver or a patrol in a hurry. Most sit down and
/// wait for their order to be taken at the table.
pub const BAR_ORDER_SHARE: f32 = 0.1;
/// … + this for someone alone …
pub const BAR_ORDER_SOLO: f32 = 0.1;
/// … + this for a quick stay (at most 20 minutes; at most 30: half).
pub const BAR_ORDER_QUICK: f32 = 0.25;
/// Nobody new joins a bar line this long: they sit down and order at the table.
pub const BAR_LINE_MAX: usize = 3;

/// Does a plain party of `size` order at the bar? (A derived roll: never `World::rng`.)
fn orders_at_bar(w: &World, content: &Content, pid: u32, archetype: &str, size: u32) -> bool {
    let quick = content.guest(archetype).map_or(0.0, |a| {
        if a.stay_minutes.1 <= 20 {
            BAR_ORDER_QUICK
        } else if a.stay_minutes.1 <= 30 {
            BAR_ORDER_QUICK / 2.0
        } else {
            0.0
        }
    });
    let p = BAR_ORDER_SHARE + if size == 1 { BAR_ORDER_SOLO } else { 0.0 } + quick;
    let mix = |x: u64, k: u64| x.wrapping_mul(k).rotate_left(29);
    let roll = super::rng::Rng::new(
        w.seed
            ^ mix(pid as u64 + 1, 0x9E37_79B9_7F4A_7C15)
            ^ mix(w.night as u64 + 5, 0x1656_67B1_9E37_79F9)
            ^ 0x6261_725f_6f72_6431,
    )
    .f32();
    roll < p
}

fn party_is_queue(w: &World, id: u32) -> bool {
    w.parties
        .iter()
        .any(|p| p.id == id && p.state == PartyState::Queue)
}

/// Story/sandbox regular arrives now.
pub(crate) fn spawn_regular(w: &mut World, content: &Content, id: &str, visit: Option<usize>) {
    let Some(r) = content.regular(id) else {
        return;
    };
    if w.story
        .regulars
        .get(id)
        .and_then(|s| s.party)
        .is_some_and(|p| w.parties.iter().any(|x| x.id == p))
    {
        return;
    }
    // a scripted visit (a beat / an effect) stands in for the night's next scheduled one, so
    // the regular doesn't walk in a second time ("so the light's on again?" twice a night)
    let visit = visit.or_else(|| {
        let m = w.minutes_since_open();
        let spawned = w.story.regulars.get(id).map(|s| s.spawned.clone())?;
        let vi = r
            .visits
            .iter()
            .enumerate()
            .find(|(i, v)| !spawned.contains(i) && v.to.minutes_since_open() >= m)
            .map(|(i, _)| i)?;
        if let Some(s) = w.story.regulars.get_mut(id) {
            s.spawned.push(vi);
        }
        Some(vi)
    });
    let leave_by = visit
        .and_then(|v| r.visits.get(v))
        .map(|v| v.to.minutes_since_open().clamp(0, 480) as u32);
    spawn_party(
        w,
        content,
        &r.base,
        1,
        Some(id),
        1.0,
        1.0,
        &[],
        leave_by,
        false,
    );
}

/// A scene played this regular as an actor and left them on `tile`: the real guest goes on
/// from there (walking to their seat / place in the queue), so nobody pops back to where they
/// stood before the scene.
pub(crate) fn scene_handoff(w: &mut World, regular: &str, tile: (i32, i32)) {
    let Some(pid) = w
        .parties
        .iter()
        .find(|p| p.regular.as_deref() == Some(regular) && p.state != PartyState::Leaving)
        .map(|p| p.id)
    else {
        return;
    };
    let Some(leader) = w
        .parties
        .iter()
        .find(|p| p.id == pid)
        .and_then(|p| p.leader())
    else {
        return;
    };
    let Some(i) = w.guests.iter().position(|g| g.id == leader) else {
        return;
    };
    if w.guests[i].tile() == tile {
        return;
    }
    // left on a seat (the scene sat them down) or beside the floor: a guest with somewhere to
    // go gets up and goes; one with nowhere to go stands on the floor beside it, never on a
    // chair (0.2.7: Mrs Vera stayed standing on a chair after her scene)
    // …and from where the guests' floor goes on: a spot walled in by the furniture (chaos
    // find, screen seed 120250: the scene ended on a tile boxed in by a table, the register
    // and the wall — Mirek stood there with no way to his seat until the stuck safety moved
    // him) is never kept
    let reach = grid::guest_reachable_off_seats(&w.grid, w.grid.entrance());
    let open = |t: (i32, i32)| {
        [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dy)| w.grid.idx(t.0 + dx, t.1 + dy).is_some_and(|k| reach[k]))
    };
    let floor = |t: (i32, i32)| {
        w.grid.walkable(t.0, t.1)
            && w.grid.guest_ok(t.0, t.1)
            && !w.grid.is_seat(t.0, t.1)
            && open(t)
    };
    let tile = if floor(tile)
        || w.guests[i].goal.is_some() && w.grid.walkable(tile.0, tile.1) && open(tile)
    {
        tile
    } else {
        let near = (1..=3).find_map(|r| {
            (-r..=r)
                .flat_map(|dy| (-r..=r).map(move |dx| (tile.0 + dx, tile.1 + dy)))
                .filter(|t| floor(*t))
                .min_by_key(|t| ((t.0 - tile.0).pow(2) + (t.1 - tile.1).pow(2), *t))
        });
        match near {
            Some(t) => t,
            None => return,
        }
    };
    w.guests[i].pos = grid::tile_center(tile);
    w.guests[i].stuck_ticks = 0;
    match w.guests[i].goal {
        Some(goal) => set_goal(w, leader, goal),
        None => w.guests[i].pose = Pose::Idle,
    }
}

/// After a scene in which a regular walked out of the door (`ActorExit`): their party has
/// left — it goes now, paying for what was served, and is not drawn walking back out (0.2.6:
/// the stranger left in the scene, then popped back to his chair).
pub(crate) fn scene_exit(w: &mut World, content: &Content, regular: &str) {
    let Some((pid, members)) = w
        .parties
        .iter()
        .find(|p| p.regular.as_deref() == Some(regular) && p.state != PartyState::Leaving)
        .map(|p| (p.id, p.members.clone()))
    else {
        return;
    };
    finish_party(w, content, pid, Exit::Normal);
    for g in w.guests.iter_mut().filter(|g| members.contains(&g.id)) {
        g.gone = true;
        g.path.clear();
    }
}

pub(crate) fn set_goal(w: &mut World, gid: u32, goal: (i32, i32)) {
    let Some(i) = w.guests.iter().position(|g| g.id == gid) else {
        return;
    };
    // (a member of a big party can spawn just past the street's last tile)
    let t = w.guests[i].tile();
    let from = (
        t.0.clamp(0, w.grid.width - 1),
        t.1.clamp(w.grid.y0, w.grid.y_end() - 1),
    );
    let path = w.paths.get(&w.grid, from, goal, true).or_else(|| {
        // fall back to staff mask (e.g. standing on a seat tile next to the bar)
        w.paths.get(&w.grid, from, goal, false)
    });
    let g = &mut w.guests[i];
    g.goal = Some(goal);
    match path {
        Some(mut p) => {
            if from != t {
                p.insert(0, from);
            }
            g.path = p;
            g.pose = Pose::Walk;
        }
        None => {
            // no way there right now (a piece was just put in the way, a bucket under a
            // leak): wait and try again (`tick_guests`) — never walk straight through the
            // furniture (the old fallback `vec![goal]` did)
            g.path.clear();
            if g.pose != Pose::Sit {
                g.pose = Pose::Idle;
            }
        }
    }
}

/// Ticks between two tries of a guest who found no way to their goal.
const REPATH_EVERY: u32 = 20;

pub(crate) fn refresh_queue_goals(w: &mut World, content: &Content) {
    let regs: Vec<u32> = w.queues.keys().copied().collect();
    for r in regs {
        let slots = queue_slots(w, content, r);
        let q = w.queues.get(&r).cloned().unwrap_or_default();
        for (pos, pid) in q.iter().enumerate() {
            let Some(leader) = w
                .parties
                .iter()
                .find(|p| p.id == *pid)
                .and_then(|p| p.members.first().copied())
            else {
                continue;
            };
            let slot = slots
                .get(pos)
                .copied()
                .or_else(|| slots.last().copied())
                .unwrap_or_else(|| w.grid.entrance());
            if w.guests
                .iter()
                .any(|g| g.id == leader && g.goal != Some(slot))
            {
                set_goal(w, leader, slot);
            }
        }
    }
    super::to_go::refresh(w, content);
}

/// Gentle start: (arrival multiplier, patience multiplier) for the first nights.
///
/// Story night 1 is a solo shift (the player only), so it is a quiet, forgiving tutorial; the
/// crowd and the impatience ramp up over nights 1–5 (Cozy: over act 1, nights 1–8, while the
/// crew is one or two new helpers — T9 balance). Cozy is softer than Classic. Sandbox starts
/// with two people and gets a shorter ramp.
pub(crate) fn early_ramp(w: &World) -> (f32, f32) {
    let cozy = w.difficulty.gentle();
    let n = w.night as usize;
    let (rate, patience): (&[f32], &[f32]) = match (w.mode, cozy) {
        (Mode::Story, true) => (
            &[0.28, 0.5, 0.6, 0.68, 0.76, 0.84, 0.9, 0.95],
            &[2.8, 2.0, 1.6, 1.35, 1.2, 1.1, 1.05],
        ),
        (Mode::Story, false) => (
            &[0.28, 0.58, 0.72, 0.84, 0.94],
            &[2.4, 1.5, 1.25, 1.1, 1.05],
        ),
        (Mode::Sandbox, true) => (&[0.6, 0.75, 0.9], &[1.5, 1.3, 1.15]),
        (Mode::Sandbox, false) => (&[0.75, 0.9], &[1.2, 1.1]),
    };
    let at = |v: &[f32]| v.get(n.wrapping_sub(1)).copied().unwrap_or(1.0);
    (at(rate), at(patience))
}

/// Arrival multiplier of the gentle start (see [`early_ramp`]).
pub(crate) fn story_ramp(w: &World) -> f32 {
    early_ramp(w).0
}

fn arrival_rate(w: &World, content: &Content, hour: usize) -> f32 {
    let allowed = |inst: &Option<String>| {
        inst.as_ref()
            .is_none_or(|i| w.town.institutions.iter().any(|x| x == i))
    };
    let wd = w.weekday as usize;
    let weight_at = |h: usize| -> f32 {
        content
            .guests
            .iter()
            .filter(|g| allowed(&g.institution))
            .map(|g| g.weight_at(h) * g.weekday_mult.get(wd).copied().unwrap_or(1.0))
            .sum()
    };
    let avg: f32 = (0..8).map(weight_at).sum::<f32>() / 8.0;
    if avg <= 0.0 {
        return 0.0;
    }
    let shape = weight_at(hour) / avg;
    let rep = 0.8 + w.econ.reputation / 125.0;
    let weather = match w.weather {
        crate::content::Weather::Rain => 1.1,
        crate::content::Weather::Downpour => 1.0,
        crate::content::Weather::Storm => 0.85,
        crate::content::Weather::Fog => 0.9,
        _ => 1.0,
    };
    let story_ramp = story_ramp(w);
    let quiet = if super::pacing::quiet_hour(w, content) {
        content.handson.tuning.quiet_hour.guest_rate_mul
    } else {
        1.0
    };
    let mods: f32 = w
        .mods
        .iter()
        .filter(|m| m.kind == ModKind::GuestRate)
        .map(|m| m.mul)
        .product();
    // Challenge: rival cafés take a share of the walk-ins (exactly 1.0 in Endless)
    let rivals = super::challenge::demand_mul(w);
    // Endless: a happening night on the town's calendar (exactly 1.0 otherwise)
    let town = super::town_life::rate_mul(w);
    // a special night: fewer walk-ins on Štědrý večer, Silvestr's surge before midnight
    // (exactly 1.0 otherwise and in the Challenge)
    let special = super::special_night::rate_mul(w, content, hour);
    BASE_PARTIES_PER_HOUR / 60.0
        * shape
        * rep
        * weather
        * story_ramp
        * mods
        * quiet
        * w.town.size
        * rivals
        * town
        * special
}

pub(crate) fn pick_archetype(w: &mut World, content: &Content, hour: usize) -> Option<String> {
    let wd = w.weekday as usize;
    // corners draw their guests a little more often
    let attract = super::corners::attraction(w, content);
    let list: Vec<(&str, f32)> = content
        .guests
        .iter()
        .filter(|g| {
            g.institution
                .as_ref()
                .is_none_or(|i| w.town.institutions.iter().any(|x| x == i))
        })
        .map(|g| {
            (
                g.id.as_str(),
                g.weight_at(hour)
                    * g.weekday_mult.get(wd).copied().unwrap_or(1.0)
                    * attract
                        .iter()
                        .find(|a| a.0 == g.id)
                        .map(|a| a.1)
                        .unwrap_or(1.0)
                    // Endless: tonight's happening brings its people (1.0 otherwise)
                    * super::town_life::mix_mul(w, &g.id)
                    // a special night: who comes tonight (1.0 otherwise)
                    * super::special_night::mix_mul(w, content, &g.id)
                    // a hall that feels like home draws rarer night guests (purchases)
                    + super::purchases::rare_weight(w, &g.id),
            )
        })
        .collect();
    let weights: Vec<f32> = list.iter().map(|x| x.1).collect();
    w.rng.weighted(&weights).map(|i| list[i].0.to_string())
}

// ---------------------------------------------------------------------------------------------
// Per-minute logic
// ---------------------------------------------------------------------------------------------

/// Cozy: Karolina's pending things plus what is about to land on her — parties walking in and
/// parties still to order (an order soon becomes a round or two).
pub(crate) fn cozy_pressure(w: &World, content: &Content) -> u32 {
    let coming = w
        .parties
        .iter()
        .filter(|p| {
            matches!(
                p.state,
                PartyState::Arriving | PartyState::Queue | PartyState::WaitOrder
            )
        })
        .count() as u32;
    super::pacing::todo(w, content) + coming
}

pub(crate) fn on_minute(w: &mut World, content: &Content) {
    let m = w.minute();
    // Cozy: her hands are full (crowds and walk-ins linger outside a little)
    let full_hands = w.difficulty.gentle() && cozy_pressure(w, content) >= COZY_HOLD_PRESSURE;
    // Random walk-ins (none while the snowstorm closes the line, `sim::storm`).
    if m < LAST_CALL
        && !super::storm::line_closed(w)
        && let Some(hour) = crate::content::ClockTime::from_minutes_since_open(m).open_hour_index()
    {
        // more seats, more passers-by step in (purchases; 1.0 in grandma's café) — on Cozy
        // only while Karolina's hands aren't full (a bigger café never floods her)
        let draw = if full_hands {
            1.0
        } else {
            super::purchases::seat_draw(w, content)
        };
        let rate = arrival_rate(w, content, hour) * draw;
        super::purchases::note_draw(w, rate, draw);
        if w.rng.chance(rate)
            && let Some(a) = pick_archetype(w, content, hour)
            && let Some(arch) = content.guest(&a)
        {
            let size = w.rng.range_u32(arch.group.0.max(1), arch.group.1.max(1));
            // the first nights' lull walk-ins came in early: as many fewer come now
            let size = super::pacing::repay_borrowed(w, size);
            // (0: all of them already came in, one by one, when the café was empty)
            if size > 0 && full_hands && m < COZY_HOLD_UNTIL {
                // Cozy: they look at the menu in the window a while (see the crowds below)
                w.spawns.push(PendingSpawn {
                    minute: m,
                    archetype: a,
                    size,
                    patience_mul: 1.0,
                    spend_mul: 1.0,
                    orders: Vec::new(),
                    wish: false,
                    crowd: true,
                    held: 0,
                    platform: false,
                });
            } else if size > 0 {
                spawn_party(w, content, &a, size, None, 1.0, 1.0, &[], None, false);
            }
        }
    }
    // Scheduled (rushes, trains). Cozy: a crowd lingers while her hands are full, then
    // comes in one party a minute (never a wall of people at once).
    let hold =
        full_hands && m < COZY_HOLD_UNTIL && w.spawns.iter().any(|s| s.crowd && s.minute <= m);
    let due: Vec<PendingSpawn> = {
        let mut due = Vec::new();
        let mut released_held = false;
        w.spawns.retain_mut(|s| {
            if s.minute > m {
                return true;
            }
            // her hands are full: wait (up to `COZY_HOLD_MAX`); the ones who waited come in
            // one party a minute (till 05:20: in before the closing checklist)
            let lingers = s.crowd
                && m < COZY_HOLD_LAST
                && ((hold && s.held < COZY_HOLD_MAX) || (s.held > 0 && released_held));
            if lingers {
                s.held += 1;
                s.minute = m + 1;
                return true;
            }
            released_held |= s.held > 0;
            due.push(s.clone());
            false
        });
        due
    };
    for s in due {
        if m < LAST_CALL {
            // the train's passengers get off on the platform
            let from = if s.platform {
                platform_spot(w, w.next_id)
            } else {
                None
            };
            spawn_party_from(
                w,
                content,
                &s.archetype,
                s.size,
                None,
                s.patience_mul,
                s.spend_mul,
                &s.orders,
                None,
                s.wish,
                from,
            );
        }
    }
    // Patience & eating. The wait clock runs only once they're actually inside and waiting
    // (not while walking in), at the claimed / rush rates (handson.md §1.4).
    let cozy = w.difficulty.gentle();
    let forgive = content.handson.tuning.cozy_forgiveness;
    let mut leave: Vec<(u32, Exit)> = Vec::new();
    let waiting: Vec<u32> = w
        .parties
        .iter()
        .filter(|p| wait_running(w, p))
        .map(|p| p.id)
        .collect();
    let rates: Vec<f32> = (0..w.parties.len())
        .map(|pi| super::pacing::wait_rate(w, content, pi))
        .collect();
    let mut refilled: Vec<u32> = Vec::new();
    for (pi, p) in w.parties.iter_mut().enumerate() {
        match p.state {
            PartyState::Queue | PartyState::WaitOrder | PartyState::WaitFood
                if !waiting.contains(&p.id) => {}
            PartyState::Queue | PartyState::WaitOrder | PartyState::WaitFood => {
                let rate = rates[pi];
                p.wait_clock += rate;
                p.patience -= rate;
                if p.patience <= 0.0 {
                    if !cozy {
                        leave.push((p.id, Exit::Angry));
                    } else if p.forgiven + 1 < forgive.runs
                        || (p.regular.is_some() && p.leave_by.is_none_or(|lb| m < lb))
                    {
                        // a glass of water; regulars never leave before their window ends
                        // (after it their bar runs out like anyone's)
                        p.forgiven += 1;
                        p.patience = p.patience_max * forgive.refill;
                        refilled.push(p.id);
                    } else {
                        p.forgiven += 1;
                        leave.push((p.id, Exit::Forgiven));
                    }
                } else if !cozy && p.patience < p.patience_max * 0.3 {
                    p.satisfaction = (p.satisfaction - 0.5).max(0.0);
                }
            }
            PartyState::Eating => {
                p.stay_left -= 1.0;
                if p.stay_left <= 0.0 {
                    leave.push((p.id, Exit::Normal));
                }
            }
            _ => {}
        }
        // A regular's visit window ends: once served they finish up and go. A waiting one
        // stays on their ticket's timer — the window used to walk them out with the bar still
        // full (Radek ordered at 01:20 and left at 01:25), a second timer nobody could see.
        if let Some(lb) = p.leave_by
            && m >= lb
            && p.state == PartyState::Eating
            && !leave.iter().any(|l| l.0 == p.id)
        {
            leave.push((p.id, Exit::Normal));
        }
    }
    let tick = w.tick;
    for pid in refilled {
        if let Some(p) = w.parties.iter().find(|p| p.id == pid)
            && let Some(l) = p.leader()
            && let Some(g) = w.guests.iter_mut().find(|g| g.id == l)
        {
            g.emote = Some((SimEmote::Coffee, tick + 30));
        }
        w.emit(SimEvent::GuestPatienceRefilled { party: pid });
    }
    // closing time: from 05:45 whoever is eating pays and goes, from 05:50 everybody (the
    // storm night's stranded strangers stay till 06:00)
    if m >= WRAP_UP {
        let stranded = super::storm::line_closed(w);
        for p in &w.parties {
            if p.state == PartyState::Leaving
                || leave.iter().any(|l| l.0 == p.id)
                || (stranded && p.regular.is_none())
            {
                continue;
            }
            if p.state == PartyState::Eating || m >= WRAP_UP_LAST {
                leave.push((p.id, Exit::Normal));
            }
        }
    }
    for (pid, exit) in leave {
        // a comfy seat: maybe one more round before they go (purchases)
        if exit == Exit::Normal
            && w.parties
                .iter()
                .find(|p| p.id == pid)
                .is_some_and(|p| p.stay_left <= 0.0)
            && super::purchases::second_round(w, content, pid)
        {
            continue;
        }
        finish_party(w, content, pid, exit);
    }
    // Emotes for impatient guests.
    let tick = w.tick;
    // (never on Cozy: nothing there turns red)
    let impatient: Vec<u32> = w
        .parties
        .iter()
        .filter(|p| {
            !cozy
                && matches!(
                    p.state,
                    PartyState::Queue | PartyState::WaitOrder | PartyState::WaitFood
                )
                && p.patience < p.patience_max * 0.25
        })
        .map(|p| p.id)
        .collect();
    for g in w.guests.iter_mut() {
        if impatient.contains(&g.party) && g.emote.is_none() {
            g.emote = Some((SimEmote::Angry, tick + 30));
        }
    }
    // Drop guests who left the map.
    w.guests.retain(|g| !g.gone);
    let alive: Vec<u32> = w.guests.iter().map(|g| g.party).collect();
    let before = w.parties.len();
    w.parties
        .retain(|p| p.state != PartyState::Leaving || alive.contains(&p.id));
    if w.parties.len() != before {
        // Karolina's acts for a party that is gone now (staff tick before guests)
        super::player::prune_gone(w, content);
    }
    if w.tick.is_multiple_of(50) {
        refresh_queue_goals(w, content);
    }
}

/// Is the party's patience running now? (In the queue: the leader stands at their spot; at a
/// table: the leader has sat down — the clock starts when the order can be taken, `settled`;
/// before 0.2.x anyone sitting started it while the leader walked on; waiting for food.)
/// `on_minute` drains patience by `pacing::wait_rate` once a minute for exactly these.
pub(crate) fn wait_running(w: &World, p: &Party) -> bool {
    match p.state {
        PartyState::Queue => p
            .members
            .first()
            .and_then(|l| w.guests.iter().find(|g| g.id == *l))
            .is_some_and(|g| g.path.is_empty()),
        PartyState::WaitOrder => settled(w, p),
        PartyState::WaitFood => true,
        _ => false,
    }
}

/// Called when an order is taken.
pub(crate) fn order_taken(w: &mut World, content: &Content, pid: u32, staff: u32) {
    let m = w.minute();
    let Some(pi) = w.parties.iter().position(|p| p.id == pid) else {
        return;
    };
    let wait = (m - w.parties[pi].arrived) as f32;
    let pmax = w.parties[pi].patience_max;
    let mut items = Vec::new();
    let wishes = w.parties[pi].wishes.clone();
    let members = w.parties[pi].members.clone();
    let wish_party = w.parties[pi].order_kind.is_wish() && w.parties[pi].wish_open;
    let mut names = Vec::new();
    // who gets what: each person one drink and at most one thing to eat; the leader's wish
    // counts as their drink (their dish for a Food wish)
    let wish_drink = wish_is_drink(content, &w.parties[pi].order_kind);
    let mut held: Vec<(u32, bool, bool)> = members
        .iter()
        .enumerate()
        .map(|(k, &g)| {
            let wish = wish_party && k == 0;
            (g, wish && wish_drink, wish && !wish_drink)
        })
        .collect();
    for wish in wishes.iter() {
        let Some(mi) = content.menu_item(wish) else {
            continue;
        };
        if !item_orderable(w, content, mi) {
            continue;
        }
        let guest = eater_for(&mut held, drink_item(mi));
        let iid = w.alloc_id();
        w.econ.supplies -= mi.cost as i64;
        let prep = mi.prep_minutes
            * TICKS_PER_MINUTE as f32
            * prep_mul(w, mi.job, wish)
            * super::equipment::item_prep_mul(w, content, wish, true);
        w.items.push(OrderItem {
            id: iid,
            party: pid,
            guest,
            menu: wish.clone(),
            state: ItemState::Pending,
            prep_left: prep,
            by: None,
            ready_tile: None,
            quality: 0.0,
            created: m,
            origin: Default::default(),
            price_add: 0,
            hand_off_match: None,
            wish: false,
        });
        items.push(iid);
        names.push(wish.clone());
    }
    let reg = w.parties[pi].register;
    let food_mul = food_patience(w);
    {
        let p = &mut w.parties[pi];
        p.items = items;
        p.ordered_at = Some(m);
        p.wait_at_order = p.wait_clock;
        p.order_claim = None;
        p.satisfaction += 10.0 * (1.0 - (wait / pmax.max(1.0)).min(1.5));
        p.patience = (pmax * food_mul).max(FAIR_FOOD_WAIT);
        p.wait_full = p.patience;
        p.state = if p.items.is_empty() && !p.wish_open {
            PartyState::Eating
        } else {
            PartyState::WaitFood
        };
        p.stay_left = 5.0;
    }
    // a wish handed off to the helpers becomes a plain ticket now
    let by_karolina = w.staff_by_id(staff).is_some_and(|s| s.owner);
    if wish_party && w.parties[pi].handed_off {
        super::player::hand_off_item(w, content, pi);
    }
    // Chatty / kind staff taking the order.
    let bonus = service_bonus(w, content, staff, pid);
    w.parties[pi].satisfaction = (w.parties[pi].satisfaction + bonus).clamp(0.0, 100.0);
    if let Some(r) = reg {
        if let Some(q) = w.queues.get_mut(&r) {
            q.retain(|x| *x != pid);
        }
        w.parties[pi].register = None;
        if let Some(&leader) = members.first()
            && let Some(seat) = w
                .guests
                .iter()
                .find(|g| g.id == leader)
                .and_then(|g| g.seat)
            && let Some(t) = seat_tile(w, seat.0, seat.1)
        {
            set_goal(w, leader, t);
        } else if w.parties[pi].to_go
            && let Some(&leader) = members.first()
        {
            // to go: step aside and wait for the cup by the register
            super::to_go::send_to_spot(w, content, leader);
        }
        refresh_queue_goals(w, content);
    }
    w.emit(SimEvent::OrderTaken {
        party: pid,
        staff,
        items: names,
    });
    if by_karolina {
        let p = &w.parties[pi];
        let ev = SimEvent::PlayerOrderTaken {
            guest: p.leader().unwrap_or(0),
            party: pid,
            wish: p.order_kind.wish().map(str::to_string),
            kind: p.order_kind.clone(),
        };
        w.emit(ev);
    }
}

/// The eater a new plain item of the round goes to: the first who has nothing of its kind
/// (drink / food) yet, the fewest items first; when everyone has one, the fewest items.
/// (Before 0.2.6 the k-th item went to the k-th eater, so a person's side slid onto the next
/// one and the last eater collected the rest — two coffees for one guest.) `held` keeps
/// (guest, has a drink, has something to eat) per eater as items are handed out.
fn eater_for(held: &mut [(u32, bool, bool)], drink: bool) -> u32 {
    let count = |h: &(u32, bool, bool)| h.1 as u8 + h.2 as u8;
    let lacks = |h: &(u32, bool, bool)| if drink { !h.1 } else { !h.2 };
    let pick = held
        .iter()
        .enumerate()
        .filter(|(_, h)| lacks(h))
        .min_by_key(|(i, h)| (count(h), *i))
        .or_else(|| held.iter().enumerate().min_by_key(|(i, h)| (count(h), *i)))
        .map(|(i, _)| i);
    let Some(i) = pick else {
        return 0;
    };
    if drink {
        held[i].1 = true;
    } else {
        held[i].2 = true;
    }
    held[i].0
}

/// Tonight's prep × for a new plain item: "the machine is cold" for the first few, the
/// announced spotlight item a little faster.
pub(crate) fn prep_mul(w: &mut World, job: crate::content::Job, item: &str) -> f32 {
    let mut mul = 1.0;
    if let Some(s) = w
        .sys
        .fx
        .slow_first
        .iter_mut()
        .find(|s| s.0 == job && s.1 > 0)
    {
        s.1 -= 1;
        mul *= s.2;
    }
    if let Some((it, m)) = &w.sys.fx.spotlight
        && it == item
    {
        mul *= m;
    }
    mul
}

/// Patience multiplier while waiting for food.
pub(crate) fn food_patience(w: &World) -> f32 {
    if w.difficulty.gentle() {
        COZY_FOOD_PATIENCE
    } else {
        FOOD_PATIENCE
    }
}

fn trait_effects<'a>(content: &'a Content, s: &Staff) -> Vec<&'a TraitEffect> {
    s.traits
        .iter()
        .filter_map(|t| content.trait_def(t))
        .flat_map(|d| d.effects.iter())
        .collect()
}

fn service_bonus(w: &World, content: &Content, staff: u32, pid: u32) -> f32 {
    let Some(s) = w.staff_by_id(staff) else {
        return 0.0;
    };
    let Some(p) = w.parties.iter().find(|p| p.id == pid) else {
        return 0.0;
    };
    let mut b = 0.0;
    for e in trait_effects(content, s) {
        match e {
            TraitEffect::GuestSatisfaction { add, .. } => b += add * 0.5,
            TraitEffect::ComfortGuest(x) if p.satisfaction < 55.0 => b += x,
            TraitEffect::PatientGuestSatisfaction(x) if p.patience_max >= 15.0 => b += x,
            _ => {}
        }
    }
    b
}

/// An item reached its guest.
pub(crate) fn item_served(w: &mut World, content: &Content, iid: u32, staff: u32) {
    let m = w.minute();
    let Some(ii) = w.items.iter().position(|i| i.id == iid) else {
        return;
    };
    w.items[ii].state = ItemState::Served;
    let pid = w.items[ii].party;
    let menu = w.items[ii].menu.clone();
    let quality = w.items[ii].quality;
    let gid = w.items[ii].guest;
    if let Some(g) = w.guests.iter_mut().find(|g| g.id == gid) {
        g.holding = Some(menu.clone());
        g.emote = Some((SimEmote::Heart, w.tick + 25));
    }
    *w.econ.sold.entry(menu.clone()).or_insert(0) += 1;
    w.tonight.orders_served += 1;
    super::purchases::on_item_served(w, content, &menu);
    let bonus = service_bonus(w, content, staff, pid);
    let mood_bonus = content
        .menu_item(&menu)
        .map(|m| m.mood_bonus)
        .unwrap_or(0.0);
    let Some(pi) = w.parties.iter().position(|p| p.id == pid) else {
        return;
    };
    let reg = w.parties[pi].regular.clone();
    let by_karolina = w.staff_by_id(staff).is_some_and(|s| s.owner);
    let karolina_made = w.items[ii].origin.by_player();
    let food_mul = food_patience(w);
    super::orders::on_served(w, content, ii, pi, by_karolina);
    {
        let p = &mut w.parties[pi];
        let wait = (m - p.ordered_at.unwrap_or(m)) as f32;
        let pm = p.patience_max.max(1.0);
        p.satisfaction +=
            8.0 * (1.0 - (wait / pm).min(1.5)) + mood_bonus + quality / 5.0 + bonus * 0.5;
        p.satisfaction = p.satisfaction.clamp(0.0, 100.0);
        p.served = true;
        p.served_by = Some(staff);
        // a little breathing room for the rest of the round (never past the full bar)
        let full = if p.wait_full > 0.0 {
            p.wait_full
        } else {
            p.patience_max * food_mul
        };
        p.patience = (p.patience + 4.0).min(full);
    }
    if let Some(r) = &reg {
        let st = w.story.regulars.entry(r.clone()).or_default();
        st.served_items.insert(menu.clone());
        // "Served fast" counts the wait clock from the order (walking in from the street and
        // a queue the player can't see from the counter would make the streaks unreachable).
        let p = &w.parties[pi];
        let since = (p.wait_clock - p.wait_at_order).max(0.0).round() as u32;
        if let Some(v) = st.visits.last_mut()
            && v.served_minutes.is_none()
        {
            v.served_minutes = Some(since);
        }
        // Karolina's items earn trust by match & quality (orders::on_served); helpers' the
        // old flat amount
        if !karolina_made {
            let fast = since <= 8;
            let t = w.story.trust.entry(r.clone()).or_insert(0.0);
            *t = (*t + if fast { TRUST_FAST } else { TRUST_SERVED }).min(100.0);
        }
    }
    w.emit(SimEvent::OrderServed {
        party: pid,
        staff,
        item: menu,
    });
    let all_done = w.parties[pi].items.iter().all(|i| {
        w.items
            .iter()
            .find(|x| x.id == *i)
            .is_none_or(|x| matches!(x.state, ItemState::Served | ItemState::Cancelled))
    });
    if all_done
        && !w.parties[pi].wish_open
        && w.parties[pi].state == PartyState::WaitFood
        && w.parties[pi].to_go
    {
        // the cups are in their hands: out of the door (no seat, no stay)
        let p = &mut w.parties[pi];
        p.state = PartyState::Eating;
        p.served_at = Some(m);
        p.stay_left = 1.0;
    } else if all_done && !w.parties[pi].wish_open && w.parties[pi].state == PartyState::WaitFood {
        let arch = content.guest(&w.parties[pi].archetype);
        let second = w.parties[pi].rounds > 0;
        let (lo, hi) = if second {
            super::purchases::data().round_stay
        } else {
            arch.map(|a| a.stay_minutes).unwrap_or((15, 30))
        };
        let stay_mul = super::music::mood_effect(w, content)
            .map(|m| m.stay_mul)
            .unwrap_or(1.0)
            * super::atmos::stay_mul(w, content);
        let base = w.rng.range_u32(lo, hi) as f32 * stay_mul;
        // the seat's comfort and the coziness tier (purchases; 1.0 on grandma's chairs)
        let seat_mul = super::purchases::stay_mul(w, content, pi, base);
        let stay = (base * seat_mul).round() as i32 + w.guest_stay_add;
        let p = &mut w.parties[pi];
        p.state = PartyState::Eating;
        p.served_at = Some(m);
        p.stay_left = stay.max(3) as f32;
        // the hall's atmosphere once seated & served (coziness replaces the old
        // comfort / beauty / dirt / music terms, handson.md §11.3)
        let amb = if second {
            0.0
        } else {
            ambience(w, content, pid)
                + super::atmos::archetype_bonus(w, content, &w.parties[pi].archetype)
                + super::moments::window_seat_bonus(w, content, pi)
                + super::decor::serve_bonus(w, content, pi)
        };
        w.parties[pi].satisfaction = (w.parties[pi].satisfaction + amb).clamp(0.0, 100.0);
    }
}

/// The hall's coziness term, plus the seat itself (a sofa is nicer than a stool).
fn ambience(w: &World, content: &Content, pid: u32) -> f32 {
    let Some(p) = w.parties.iter().find(|p| p.id == pid) else {
        return 0.0;
    };
    let coz = super::atmos::satisfaction_term(w, content);
    let mut comfort = 0.0;
    let mut beauty = 0.0f32;
    let mut n = 0.0;
    for gid in &p.members {
        let Some(g) = w.guests.iter().find(|g| g.id == *gid) else {
            continue;
        };
        let Some((uid, idx)) = g.seat else { continue };
        let Some(t) = seat_tile(w, uid, idx) else {
            continue;
        };
        n += 1.0;
        if let Some(d) = w
            .furniture_by_uid(uid)
            .and_then(|f| content.furniture_def(&f.def))
        {
            comfort += d.comfort;
        }
        for f in &w.furniture {
            if let Some(d) = content.furniture_def(&f.def)
                && d.beauty != 0.0
                && grid::chebyshev((f.x, f.y), t) <= 3
            {
                beauty += d.beauty;
            }
        }
    }
    if n == 0.0 {
        return coz;
    }
    // the chair itself still counts a little (the hall's mean comfort is in coziness)
    let _ = beauty;
    let local = ((comfort / n) * 0.6).min(4.0);
    // a sofa feels better than a stool (purchases: 0 on chairs)
    coz + local + super::purchases::comfort_satisfaction(comfort / n)
}

/// Party pays (if served) and leaves.
pub(crate) fn finish_party(w: &mut World, content: &Content, pid: u32, exit: Exit) {
    let Some(pi) = w.parties.iter().position(|p| p.id == pid) else {
        return;
    };
    // Cozy: nobody leaves angry — they forgive
    let exit = if exit == Exit::Angry && w.difficulty.gentle() {
        Exit::Forgiven
    } else {
        exit
    };
    let angry = exit == Exit::Angry;
    let forgiven = exit == Exit::Forgiven;
    if w.parties[pi].state == PartyState::Leaving {
        return;
    }
    let diff = content.difficulty(w.difficulty.id());
    let income_mul = diff.map(|d| d.income_mul).unwrap_or(1.0)
        * if w.mode == Mode::Sandbox {
            SANDBOX_INCOME_MUL
        } else {
            1.0
        };
    let bad_mul = diff.map(|d| d.bad_review_mul).unwrap_or(1.0);
    let arch = content.guest(&w.parties[pi].archetype);
    let reg = w.parties[pi]
        .regular
        .as_ref()
        .and_then(|r| content.regular(r));
    // cancel unserved items
    let items = w.parties[pi].items.clone();
    let mut served_value = 0i64;
    let mut served_n = 0u32;
    for iid in &items {
        if let Some(it) = w.items.iter_mut().find(|x| x.id == *iid) {
            if it.state == ItemState::Served {
                served_n += 1;
                served_value += 0; // computed below with prices
            } else {
                it.state = ItemState::Cancelled;
            }
        }
    }
    for iid in &items {
        if let Some(it) = w
            .items
            .iter()
            .find(|x| x.id == *iid && x.state == ItemState::Served)
        {
            served_value += w.price_of(content, &it.menu) as i64 + it.price_add as i64;
        }
    }
    let size = w.parties[pi].members.len() as u32;
    let mut sat = w.parties[pi].satisfaction;
    if angry {
        sat = (sat - 35.0).max(0.0);
        w.tonight.guests_left_unhappy += size;
        let r = &mut w.parties[pi];
        r.angry = true;
    }
    if forgiven {
        sat = sat.max(content.handson.tuning.cozy_forgiveness.leave_satisfaction);
        w.tonight.guests_forgiven += size;
        w.hands.tally.forgiven_parties += 1;
    }
    // payment
    let spend = arch.map(|a| a.spend_mult).unwrap_or(1.0) * w.parties[pi].spend_mul;
    let mut bill = (served_value as f32 * spend * income_mul).round() as i64;
    let pays = reg.map(|r| r.pays).unwrap_or(Pays::Normal);
    let mut tip = 0i64;
    match pays {
        Pays::OldCoins if served_n > 0 => {
            bill = 0;
            let mut ctx = EffectCtx::default();
            let fx = [
                crate::content::Effect::GiveItem("old_coin".into()),
                crate::content::Effect::AddCounter("coins_collected".into(), 1),
            ];
            super::logic::run(w, content, &EffectSrc::None, &fx, &mut ctx);
        }
        Pays::Song if served_n > 0 => {
            bill = 0;
            for p in w.parties.iter_mut() {
                p.satisfaction = (p.satisfaction + 5.0).min(100.0);
            }
            if !w.music_on {
                w.music_on = true;
                w.emit(SimEvent::MusicChanged { on: true });
            }
        }
        _ => {}
    }
    if bill > 0 {
        w.econ.money += bill;
        w.tonight.revenue += bill;
        w.emit(SimEvent::Payment { amount: bill });
        let tip_chance = arch.map(|a| a.tip_chance).unwrap_or(0.2);
        if pays == Pays::Normal && sat >= 55.0 && w.rng.chance(tip_chance * (sat / 100.0) * 1.6) {
            let tips_mul: f32 = w
                .mods
                .iter()
                .filter(|m| m.kind == ModKind::Tips)
                .map(|m| m.mul)
                .product();
            // Karolina's match & quality and her rhythm (handson.md §1.7), the hall mood
            let f = &w.parties[pi].tip_factors;
            let party_mul = if f.is_empty() {
                1.0
            } else {
                f.iter().sum::<f32>() / f.len() as f32
            };
            let mood_mul = super::music::mood_effect(w, content)
                .map(|m| m.tips_mul)
                .unwrap_or(1.0)
                * super::atmos::tips_mul(w, content)
                * super::purchases::tips_mul(w, content, pi)
                * super::to_go::tips_mul(w, pi);
            tip = ((bill as f32 * (0.05 + 0.15 * ((sat - 55.0) / 45.0)))
                * tips_mul
                * party_mul
                * mood_mul)
                .round()
                .max(5.0) as i64;
            super::purchases::note_tip(w, content, pi, tip);
            // a coin on the table: Karolina (or a dishes helper) puts it in the jar
            let by = w.parties[pi].served_by;
            let table = party_table(w, content, pi);
            let id = w.alloc_id();
            let coin = super::hands::TipCoin {
                id,
                table: table.unwrap_or(0),
                amount: tip,
                staff: by,
                minute: w.minute(),
                napkin: w.parties[pi].napkin.take(),
            };
            match table {
                Some(t) if w.phase == Phase::Night && w.tick < NIGHT_TICKS => {
                    w.hands.tips.push(coin);
                    w.emit(SimEvent::TipLeft {
                        table: t,
                        amount: tip,
                    });
                }
                _ => super::player::collect_coins(w, content, vec![coin], by),
            }
        }
    }
    // a napkin without a coin still lies on the table
    if let Some(n) = w.parties[pi].napkin.take() {
        let table = party_table(w, content, pi);
        let id = w.alloc_id();
        let coin = super::hands::TipCoin {
            id,
            table: table.unwrap_or(0),
            amount: 0,
            staff: w.parties[pi].served_by,
            minute: w.minute(),
            napkin: Some(n),
        };
        match table {
            Some(t) if w.phase == Phase::Night && w.tick < NIGHT_TICKS => {
                w.hands.tips.push(coin);
                w.emit(SimEvent::TipLeft {
                    table: t,
                    amount: 0,
                });
            }
            _ => super::player::collect_coins(w, content, vec![coin], None),
        }
    }
    w.parties[pi].bill = bill + tip;
    super::purchases::on_party_paid(w, pi, served_n > 0, bill + tip);
    if served_n > 0 && !angry {
        w.tonight.guests_served += size;
    }
    if served_n > 0 || angry || forgiven {
        w.satisfaction_sum += sat * size as f32;
        w.satisfaction_n += size;
    }
    // forgiven guests write no review (handson.md §1.4)
    if (served_n > 0 || angry) && !forgiven {
        // review → reputation
        let mut weight = arch.map(|a| a.review_mult).unwrap_or(1.0);
        let at = w.parties[pi].archetype.clone();
        if let Some(rw) = w
            .narrator
            .review_weights
            .iter_mut()
            .find(|r| r.2 > 0 && r.0.as_ref().is_none_or(|g| *g == at))
        {
            weight *= rw.1;
            rw.2 -= 1;
        }
        w.narrator.review_weights.retain(|r| r.2 > 0);
        let rep = w.econ.reputation;
        let mut delta = (sat - 55.0) * REVIEW_WEIGHT * weight;
        if delta > 0.0 {
            delta *= (1.0 - rep / 120.0) * super::purchases::review_mul(w);
        } else {
            delta *= bad_mul * (0.4 + rep / 100.0);
        }
        w.econ.reputation = (rep + delta).clamp(0.0, 100.0);
    }
    if let Some(r) = reg {
        let t = w.story.trust.entry(r.id.clone()).or_insert(0.0);
        if angry {
            *t = (*t - TRUST_ANGRY).max(0.0);
        }
    }
    if forgiven {
        w.emit(SimEvent::GuestForgiven {
            party: pid,
            key: FORGIVEN_KEY.into(),
        });
    }
    // free seats, dirty tables
    let members = w.parties[pi].members.clone();
    let wet = if w.weather.is_wet() { 1.5 } else { 1.0 };
    let dirt_mul: f32 = w
        .mods
        .iter()
        .filter(|m| m.kind == ModKind::DirtRate)
        .map(|m| m.mul)
        .product();
    w.dirt = (w.dirt + 0.005 * size as f32 * wet * dirt_mul).min(1.0);
    let mut table_dishes: Vec<(u32, u32)> = Vec::new();
    // to go: they walk out with their paper cups (no dishes left behind)
    let cups = w.parties[pi].to_go && served_n > 0;
    for gid in &members {
        if let Some(g) = w.guests.iter_mut().find(|g| g.id == *gid) {
            if !cups {
                g.holding = None;
            }
            if let Some((uid, idx)) = g.seat.take() {
                if let Some(p) = w.furniture.iter_mut().find(|p| p.uid == uid)
                    && let Some(s) = p.seat_by.get_mut(idx as usize)
                {
                    *s = None;
                }
                if served_n > 0 {
                    table_dishes.push((uid, 1));
                }
            }
        }
    }
    let seat_list = seats(w, content);
    for (seat_uid, n) in table_dishes {
        let table = seat_list
            .iter()
            .find(|s| s.uid == seat_uid)
            .and_then(|s| s.table);
        if let Some(t) = table
            && let Some(p) = w.furniture.iter_mut().find(|p| p.uid == t)
        {
            p.dishes += n;
            p.dirt = (p.dirt + 0.2 * dirt_mul).min(1.0);
        } else {
            w.sink_dishes += n; // no table: guest brings it to the counter
        }
    }
    // leave the queue
    if let Some(r) = w.parties[pi].register.take()
        && let Some(q) = w.queues.get_mut(&r)
    {
        q.retain(|x| *x != pid);
    }
    let regular = w.parties[pi].regular.clone();
    w.parties[pi].state = PartyState::Leaving;
    w.parties[pi].satisfaction = sat;
    // the whole party stands up before anyone plans the way out: the walk masks still held
    // their chairs as taken, so the first one up weighed a party mate's chair like a
    // stranger's and could take the way over a stranger sitting at the bar instead (chaos
    // find, screen seed 60126: two friends on bar stools, the first went over the guest on
    // the next stool while the free way led over the friend's stool, vacated that tick)
    w.refresh_taken();
    let edges = w.grid.street_edges();
    for (k, gid) in members.iter().enumerate() {
        set_goal(w, *gid, edges[(pid as usize + k) % 2]);
        if angry && let Some(g) = w.guests.iter_mut().find(|g| g.id == *gid) {
            g.emote = Some((SimEmote::Angry, w.tick + 40));
        }
    }
    if let Some(r) = regular
        && let Some(st) = w.story.regulars.get_mut(&r)
    {
        st.party = None;
    }
    w.emit(SimEvent::GuestLeft {
        party: pid,
        satisfaction: sat,
        served: served_n > 0,
    });
    refresh_queue_goals(w, content);
}

/// The table at the leader's seat (where the tip coin goes).
fn party_table(w: &World, content: &Content, pi: usize) -> Option<u32> {
    let leader = w.parties[pi].leader()?;
    let (uid, _) = w.guests.iter().find(|g| g.id == leader)?.seat?;
    seats(w, content)
        .iter()
        .find(|s| s.uid == uid)
        .and_then(|s| s.table)
}

/// 06:00 (the doors close) and the night's end: everyone still inside finishes up.
pub(crate) fn close_up(w: &mut World, content: &Content) {
    let ids: Vec<(u32, PartyState)> = w.parties.iter().map(|p| (p.id, p.state)).collect();
    for (id, st) in ids {
        match st {
            PartyState::Leaving => {}
            PartyState::Eating => finish_party(w, content, id, Exit::Normal),
            _ => {
                // not their fault: closing time, they just go
                finish_party(w, content, id, Exit::Normal);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Movement
// ---------------------------------------------------------------------------------------------

/// Moves `pos` along `path`. Returns (velocity, arrived, blocked_next).
pub(crate) fn step_along(
    grid: &grid::Grid,
    pos: &mut (f32, f32),
    path: &mut Vec<(i32, i32)>,
    speed_tiles: f32,
    guest: bool,
) -> ((f32, f32), bool, bool) {
    let mut budget = speed_tiles * TILE;
    let start = *pos;
    while budget > 0.0 {
        let Some(&next) = path.first() else {
            break;
        };
        let is_last = path.len() == 1;
        let pass_at = |t: (i32, i32)| {
            if guest {
                grid.guest_ok(t.0, t.1) || grid.walkable(t.0, t.1)
            } else {
                grid.walkable(t.0, t.1)
            }
        };
        if !pass_at(next) && !is_last {
            return ((pos.0 - start.0, pos.1 - start.1), false, true);
        }
        let c = grid::tile_center(next);
        let dx = c.0 - pos.0;
        let dy = c.1 - pos.1;
        let d = (dx * dx + dy * dy).sqrt();
        // a step that would cut through a tile that is neither here nor the next one — a
        // diagonal's corner where a piece was just put down (chaos find, screen seed 120000:
        // a counter moved onto the corner of Karolina's diagonal step, she walked through
        // it) — stops: the walker plans again from where she stands
        let to = if d <= budget {
            c
        } else {
            (pos.0 + dx / d * budget, pos.1 + dy / d * budget)
        };
        let via = grid::px_to_tile(to);
        if via != next && via != grid::px_to_tile(*pos) && !pass_at(via) {
            return ((pos.0 - start.0, pos.1 - start.1), false, true);
        }
        if d <= budget {
            *pos = c;
            budget -= d;
            path.remove(0);
        } else {
            pos.0 += dx / d * budget;
            pos.1 += dy / d * budget;
            budget = 0.0;
        }
    }
    ((pos.0 - start.0, pos.1 - start.1), path.is_empty(), false)
}

/// A guest just sat down on each of `sat` (guest, seat tile): everyone else whose path
/// still leads over one of those chairs walks a new way (around it when there is one —
/// `grid::find_path`); a helper or Karolina headed for that very chair stands beside it.
/// Chaos find: paths planned while a chair was free walked people across a seated guest.
pub(crate) fn reroute_off_taken(w: &mut World, sat: &[(u32, (i32, i32))]) {
    let on_way = |path: &[(i32, i32)], me: Option<u32>| {
        sat.iter().any(|(g, t)| Some(*g) != me && path.contains(t))
    };
    let guests: Vec<(u32, (i32, i32))> = w
        .guests
        .iter()
        .filter(|g| !g.gone && on_way(&g.path, Some(g.id)))
        .filter_map(|g| g.goal.map(|goal| (g.id, goal)))
        .collect();
    for (id, goal) in guests {
        set_goal(w, id, goal);
    }
    for idx in 0..w.staff.len() {
        let s = &w.staff[idx];
        if !s.present() || !on_way(&s.path, None) {
            continue;
        }
        let Some(&last) = s.path.last() else {
            continue;
        };
        let goal = if sat.iter().any(|(_, t)| *t == last) {
            super::staff::stand_next_to(w, last, s.tile()).unwrap_or(last)
        } else {
            last
        };
        // (no other way: the old one stands — `find_path` crosses a taken chair only when
        // nothing else leads there)
        let _ = super::staff::go(w, idx, goal);
    }
}

pub(crate) fn tick_guests(w: &mut World, content: &Content) {
    let _ = content;
    let n = w.guests.len();
    let mut repath: Vec<u32> = Vec::new();
    let mut gone: Vec<u32> = Vec::new();
    let mut sat_down: Vec<(u32, (i32, i32))> = Vec::new();
    let mut maybe_sit: Vec<(usize, (i32, i32))> = Vec::new();
    let edges = w.grid.street_edges();
    for i in 0..n {
        let g = &mut w.guests[i];
        if g.gone {
            continue;
        }
        if g.path.is_empty() {
            // not there yet and no way (see `set_goal`): try again now and then; the
            // safety below still moves them after a long wait
            if g.goal.is_some_and(|t| t != g.tile()) {
                g.stuck_ticks += 1;
                if g.stuck_ticks.is_multiple_of(REPATH_EVERY) {
                    repath.push(g.id);
                }
            } else {
                g.stuck_ticks = 0;
                // at their chair, waiting for whoever stands on it to step off
                if g.seat.is_some() && g.pose == Pose::Idle {
                    maybe_sit.push((i, g.tile()));
                }
            }
            continue;
        }
        let (vel, arrived, blocked) =
            step_along(&w.grid, &mut g.pos, &mut g.path, GUEST_SPEED, true);
        if blocked {
            repath.push(g.id);
            g.stuck_ticks += 1;
            continue;
        }
        if vel.0.abs() + vel.1.abs() > 0.01 {
            g.facing = Facing::from_delta(vel.0, vel.1);
            g.stuck_ticks = 0;
        } else {
            g.stuck_ticks += 1;
        }
        if arrived {
            let tile = g.tile();
            if g.seat.is_some() && g.goal == Some(tile) {
                // sits only on the seat itself (decided below): a seated party's leader
                // walking to the register keeps the seat but stands in the line
                maybe_sit.push((i, tile));
            } else if edges.contains(&tile) && g.goal == Some(tile) {
                gone.push(g.id);
            } else {
                g.pose = Pose::Idle;
            }
        }
    }
    if !maybe_sit.is_empty() {
        let seat_info = seats(w, content);
        for (i, tile) in maybe_sit {
            // nobody sits down on someone standing on the chair or crossing it (chaos find:
            // a guest sat down on a helper idling on a stool, on Karolina walking over a
            // chair, on the guest who had just got up from it): they wait on it till it's free
            let id = w.guests[i].id;
            let someone_there = w
                .guests
                .iter()
                .any(|o| o.id != id && !o.gone && o.tile() == tile)
                || w.staff.iter().any(|s| s.present() && s.tile() == tile);
            let g = &mut w.guests[i];
            let on_seat = g.seat.is_some_and(|(uid, idx)| {
                seat_info
                    .iter()
                    .any(|s| s.uid == uid && s.idx == idx && s.tile == tile)
            });
            if on_seat && !someone_there {
                if g.pose != Pose::Sit {
                    sat_down.push((g.id, tile));
                }
                g.pose = Pose::Sit;
            } else {
                g.pose = Pose::Idle;
            }
        }
    }
    if !sat_down.is_empty() {
        // the chairs just taken leave the walk masks now (not a tick later), and whoever's
        // way led over one goes around it
        w.refresh_taken();
        reroute_off_taken(w, &sat_down);
    }
    // arrivals waiting for their photo until they sit (the 3:33 guest at the window…)
    if !w.sys.journal.on_seat.is_empty() {
        for (gid, tile) in sat_down {
            while let Some(i) = w.sys.journal.on_seat.iter().position(|(g, ..)| *g == gid) {
                let (_, kind, sub) = w.sys.journal.on_seat.remove(i);
                super::journal::capture(w, content, kind, sub.as_deref(), Vec::new(), Some(tile));
            }
        }
    }
    // seated facing
    if !w.guests.iter().all(|g| g.pose != Pose::Sit) {
        let seat_info = seats(w, content);
        for g in w.guests.iter_mut() {
            if g.pose == Pose::Sit
                && let Some((uid, idx)) = g.seat
                && let Some(s) = seat_info.iter().find(|s| s.uid == uid && s.idx == idx)
            {
                g.facing = s.facing;
            }
        }
    }
    for id in repath {
        if let Some(goal) = w.guests.iter().find(|g| g.id == id).and_then(|g| g.goal) {
            set_goal(w, id, goal);
        }
    }
    let leaving: Vec<u32> = w
        .parties
        .iter()
        .filter(|p| p.state == PartyState::Leaving)
        .map(|p| p.id)
        .collect();
    for g in w.guests.iter_mut() {
        if gone.contains(&g.id) && leaving.contains(&g.party) {
            g.gone = true;
        }
        // safety: stuck way too long → teleport along
        if g.stuck_ticks > 600 {
            if let Some(goal) = g.goal {
                g.pos = grid::tile_center(goal);
                g.path.clear();
            }
            g.stuck_ticks = 0;
            w.tonight.stuck_resets += 1;
            if leaving.contains(&g.party) {
                g.gone = true;
            }
        }
    }
}
