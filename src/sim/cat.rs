//! The station cat's whereabouts inside the café (`moments::cat_view` is the render's view).
//!
//! * **Sleeping spots** (friendship 4–7): the cat bed when one is placed, else a free floor
//!   tile under a window (the radiator) — or beside the window seat once it has one. A spot
//!   is plain floor (a rug is fine) with nothing standing in front of it, so the cat reads as
//!   curled up on the floor, never half under a chair or behind a table (0.3.0: it slept
//!   "under a chair", drawn through the seat and the table's edge).
//! * **Following Karolina** (friendship 8, at night): the cat walks after her on its own —
//!   its own position, path and walk, a couple of tiles behind her, sitting and grooming
//!   when she stops. It never stands on her tile and steps aside from where she is about to
//!   walk (0.3.0: it was glued beside her feet and slid along with her, facing one way).
//!
//! Everything here is a pure function of the world (no RNG): the same nights give the same
//! cat.

use serde::{Deserialize, Serialize};

use super::grid::{self, TileKind};
use super::player::karolina_idx;
use super::staff::STAFF_SPEED;
use super::types::*;
use super::world::*;
use crate::content::Content;

/// From this friendship level on the cat follows Karolina at night.
pub(crate) const FOLLOW_LEVEL: u32 = 8;
/// Where it rests: this many tiles from her (Chebyshev), never right beside her feet.
const REST: (i32, i32) = (2, 3);
/// Its walk × hers; farther than [`TROT_FROM`] tiles it trots, in her way it hops aside.
const WALK_MUL: f32 = 0.9;
const TROT_FROM: i32 = 5;
const TROT_MUL: f32 = 1.4;
const HOP_MUL: f32 = 2.0;
/// Ticks sitting before it starts grooming; then it alternates (sit, groom, sit…).
const GROOM_AFTER: u32 = 40;
const GROOM_CYCLE: u32 = 70;

/// What the following cat does right now (the render's pose).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CatAct {
    #[default]
    Sit,
    Walk,
    Groom,
    Sleep,
}

/// The cat walking after Karolina: where it is (world px, a tile's centre at rest), the tiles
/// still ahead of it, what it does and which way it looks.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CatWalk {
    pub pos: (f32, f32),
    pub path: Vec<(i32, i32)>,
    pub act: CatAct,
    /// Faces left (the sprite's default is right).
    pub left: bool,
    /// Ticks it hasn't moved.
    pub still: u32,
}

impl CatWalk {
    pub(crate) fn at(t: (i32, i32)) -> CatWalk {
        CatWalk {
            pos: grid::tile_center(t),
            ..Default::default()
        }
    }
    pub fn tile(&self) -> (i32, i32) {
        grid::px_to_tile(self.pos)
    }
}

/// The cat follows Karolina tonight (friendship 8, the night phase).
pub(crate) fn follows(w: &World) -> bool {
    w.sys.extras.cat_level >= FOLLOW_LEVEL && w.phase == Phase::Night
}

// ---------------------------------------------------------------------------------------------
// Sleeping spots
// ---------------------------------------------------------------------------------------------

/// Plain floor the cat may lie on: walkable indoor floor reached from the door, guests' side,
/// no piece on it (a rug-layer piece — a rug, the cat bed — is fine), not a seat.
pub(crate) fn floor_ok(w: &World, t: (i32, i32)) -> bool {
    let g = &w.grid;
    g.walkable(t.0, t.1)
        && g.reached(t.0, t.1)
        && g.is_indoor_floor(t.0, t.1)
        && g.guest_ok(t.0, t.1)
        && !g.is_seat(t.0, t.1)
        && !g.is_taken(t.0, t.1)
        && g.object_at(t.0, t.1).is_none()
}

/// A spot that reads well with a sleeping cat on it: plain floor ([`floor_ok`]) with no piece
/// right in front of it (the tile below, whose table or chair would be drawn over the cat).
/// Beside a chair is fine.
pub(crate) fn sleep_ok(w: &World, t: (i32, i32)) -> bool {
    floor_ok(w, t) && w.grid.object_at(t.0, t.1 + 1).is_none()
}

fn tagged_pieces<'a>(
    w: &'a World,
    content: &'a Content,
    pred: impl Fn(&crate::content::FurnitureDef) -> bool + 'a,
) -> impl Iterator<Item = &'a grid::Placed> + 'a {
    w.furniture
        .iter()
        .filter(move |p| content.furniture_def(&p.def).is_some_and(&pred))
}

/// Free floor under a window (the radiator), nearest the first window first.
fn under_window(w: &World) -> Option<(i32, i32)> {
    let mut best: Option<(i32, (i32, i32))> = None;
    let mut first: Option<(i32, i32)> = None;
    for y in 0..w.grid.height {
        for x in 0..w.grid.width {
            if w.grid.tile(x, y).is_none_or(|t| t.kind != TileKind::Window) {
                continue;
            }
            let win = (x, y);
            let f = *first.get_or_insert(win);
            for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                let n = (x + dx, y + dy);
                if sleep_ok(w, n) {
                    let d = grid::manhattan(n, f);
                    if best.is_none_or(|b| (d, n.1, n.0) < (b.0, b.1.1, b.1.0)) {
                        best = Some((d, n));
                    }
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// Beside a piece: the free floor around its footprint (left / right ends first, then the
/// front), in a fixed order.
fn beside_piece(w: &World, content: &Content, p: &grid::Placed) -> Option<(i32, i32)> {
    let d = content.furniture_def(&p.def)?;
    let (pw, ph) = grid::rotated_size(d, p.rot);
    let (pw, ph) = (pw as i32, ph as i32);
    let mut ring: Vec<(i32, i32)> = Vec::new();
    for y in p.y..p.y + ph {
        ring.push((p.x - 1, y));
        ring.push((p.x + pw, y));
    }
    for x in p.x..p.x + pw {
        ring.push((x, p.y + ph));
    }
    ring.into_iter().find(|t| sleep_ok(w, *t))
}

/// Where the cat sleeps inside (friendship 4–7). `window_seat` = beside the window seat
/// when the café has one. A radiator's cat bed wins (the piece's own tile: it lies on top,
/// `CatView::perch` `radiator_bed`), then the cat bed; then the window; then any rug; then
/// the floor nearest the door. `None` only in a café with no free floor at all.
pub(crate) fn sleep_spot(w: &World, content: &Content, window_seat: bool) -> Option<(i32, i32)> {
    // a radiator with a cat bed on it (a decor perk): on top of it, warm
    if let Some(t) = super::decor::cat_bed(w, content) {
        return Some(t);
    }
    // the cat bed: its own place (a rug-layer piece, so its tile is plain floor)
    if let Some(p) = tagged_pieces(w, content, |d| d.id == "cat_bed").min_by_key(|p| p.uid)
        && floor_ok(w, (p.x, p.y))
    {
        return Some((p.x, p.y));
    }
    if window_seat
        && let Some(t) = tagged_pieces(w, content, |d| d.has_tag("window_spot"))
            .min_by_key(|p| p.uid)
            .and_then(|p| beside_piece(w, content, p))
    {
        return Some(t);
    }
    if let Some(t) = under_window(w) {
        return Some(t);
    }
    // a rug
    let rugs: Vec<(i32, i32)> = tagged_pieces(w, content, |d| d.sprite == "rug")
        .flat_map(|p| {
            content
                .furniture_def(&p.def)
                .map(|d| grid::footprint(d, p.x, p.y, p.rot))
                .unwrap_or_default()
        })
        .collect();
    if let Some(t) = rugs.iter().copied().find(|t| sleep_ok(w, *t)) {
        return Some(t);
    }
    // the floor nearest the door
    let e = w.grid.entrance();
    let mut best: Option<(i32, (i32, i32))> = None;
    for y in 0..w.grid.height {
        for x in 0..w.grid.width {
            let t = (x, y);
            if sleep_ok(w, t) {
                let d = grid::manhattan(t, e);
                if best.is_none_or(|b| (d, y, x) < (b.0, b.1.1, b.1.0)) {
                    best = Some((d, t));
                }
            }
        }
    }
    best.map(|b| b.1)
}

// ---------------------------------------------------------------------------------------------
// Following Karolina
// ---------------------------------------------------------------------------------------------

/// The tiles Karolina is about to step on: her path's next two and, steered, the next one
/// her keys lead to.
fn her_way(w: &World, k: usize) -> Vec<(i32, i32)> {
    let s = &w.staff[k];
    let mut v: Vec<(i32, i32)> = s.path.iter().take(2).copied().collect();
    let dir = w.hands.player.steer;
    if dir != (0, 0)
        && let Some(n) = super::steer::next_tile(w, k, s.tile(), dir)
    {
        v.push(n);
    }
    v
}

/// The cat may walk over this tile (paths cross the floor; chairs only when there is no way
/// around, as for people).
fn walk_ok(w: &World, t: (i32, i32)) -> bool {
    let g = &w.grid;
    g.walkable(t.0, t.1)
        && g.reached(t.0, t.1)
        && g.is_indoor_floor(t.0, t.1)
        && g.guest_ok(t.0, t.1)
}

/// Somebody stands or sits there (the cat doesn't rest inside a person).
fn person_at(w: &World, t: (i32, i32)) -> bool {
    w.staff.iter().any(|s| s.present() && s.tile() == t)
        || w.guests.iter().any(|g| !g.gone && g.tile() == t)
}

/// A walk to a resting spot `REST` tiles from her, behind her if it can, not across her nor
/// her next steps. `hop` = it is in her way: the nearest such spot.
fn plan(w: &World, k: usize, here: (i32, i32), hop: bool) -> Option<Vec<(i32, i32)>> {
    let s = &w.staff[k];
    let kt = s.tile();
    let way = her_way(w, k);
    let back = match s.facing {
        Facing::Down => (0, -1),
        Facing::Up => (0, 1),
        Facing::Left => (1, 0),
        Facing::Right => (-1, 0),
    };
    let behind = (kt.0 + back.0 * REST.0, kt.1 + back.1 * REST.0);
    let mut spots: Vec<(i32, (i32, i32))> = Vec::new();
    for dy in -REST.1..=REST.1 {
        for dx in -REST.1..=REST.1 {
            let t = (kt.0 + dx, kt.1 + dy);
            let d = grid::chebyshev(t, kt);
            if d < REST.0 || d > REST.1 || way.contains(&t) || !floor_ok(w, t) || person_at(w, t) {
                continue;
            }
            let score = if hop {
                grid::manhattan(t, here) * 4 + grid::manhattan(t, behind)
            } else {
                grid::manhattan(t, behind) * 3 + grid::manhattan(t, here) + (d - REST.0) * 2
            };
            spots.push((score, t));
        }
    }
    // in her way with no resting spot to reach: any free floor out of her way will do
    if hop && spots.is_empty() {
        for dy in -REST.1..=REST.1 {
            for dx in -REST.1..=REST.1 {
                let t = (kt.0 + dx, kt.1 + dy);
                if t != kt && !way.contains(&t) && walk_ok(w, t) && !w.grid.is_seat(t.0, t.1) {
                    spots.push((grid::manhattan(t, here), t));
                }
            }
        }
    }
    spots.sort_by_key(|(sc, t)| (*sc, t.1, t.0));
    for (_, t) in spots.into_iter().take(6) {
        if t == here {
            return Some(Vec::new());
        }
        let Some(path) = grid::find_path(&w.grid, here, t, true) else {
            continue;
        };
        if path
            .iter()
            .any(|p| *p == kt || way.contains(p) || !walk_ok(w, *p))
        {
            continue;
        }
        return Some(path);
    }
    None
}

/// One tick of the cat after her (call after the people moved).
pub(crate) fn tick(w: &mut World, content: &Content) {
    if !follows(w) {
        w.sys.extras.follow = None;
        return;
    }
    let Some(k) = karolina_idx(w) else {
        return;
    };
    let mut c = match w.sys.extras.follow.take() {
        Some(c) => c,
        // it comes in from the doormat (where it waited before it moved in)
        None => CatWalk::at(w.grid.entrance()),
    };
    if !w.staff[k].present() {
        // she's away: the cat sits where it is
        c.path.clear();
        settle(&mut c, None);
        w.sys.extras.follow = Some(c);
        return;
    }
    let kt = w.staff[k].tile();
    let kp = w.staff[k].pos;
    let way = her_way(w, k);
    let here = c.tile();
    // a piece put on its path meanwhile, or on its tile: walk again
    if c.path.iter().any(|p| !walk_ok(w, *p)) {
        c.path.clear();
    }
    let in_way = here == kt || way.contains(&here);
    let blocked = c.path.iter().take(2).any(|p| *p == kt || way.contains(p));
    let d = grid::chebyshev(here, kt);
    let goal_far = c
        .path
        .last()
        .is_some_and(|g| grid::chebyshev(*g, kt) > REST.1 || grid::chebyshev(*g, kt) < REST.0);
    let resting_far = c.path.is_empty() && d > REST.1;
    let mut hop = false;
    // (sitting with nowhere to go — she's behind the counter — it looks again now and then)
    let may_plan = in_way || blocked || goal_far || (resting_far && c.still % 4 == 0);
    if may_plan {
        hop = in_way;
        match plan(w, k, here, hop) {
            Some(p) => c.path = p,
            // nowhere to go: back onto its own tile's centre and wait there
            None => c.path.clear(),
        }
    }
    let base = STAFF_SPEED * content.handson.tuning.player_walk_mul * WALK_MUL;
    let speed = if hop || in_way {
        base * HOP_MUL
    } else if d > TROT_FROM {
        base * TROT_MUL
    } else {
        base
    };
    let start = c.pos;
    let mut budget = speed * grid::TILE;
    // between two tiles with nowhere to go: onto the nearer centre first
    if c.path.is_empty() {
        let ct = grid::tile_center(here);
        if (ct.0 - c.pos.0).abs() + (ct.1 - c.pos.1).abs() > 0.01 && here != kt {
            c.path.push(here);
        }
    }
    while budget > 1e-3 && !c.path.is_empty() {
        let next = c.path[0];
        let t = grid::tile_center(next);
        let (dx, dy) = (t.0 - c.pos.0, t.1 - c.pos.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= budget {
            c.pos = t;
            budget -= len;
            c.path.remove(0);
        } else {
            c.pos.0 += dx / len * budget;
            c.pos.1 += dy / len * budget;
            budget = 0.0;
        }
    }
    let (mx, my) = (c.pos.0 - start.0, c.pos.1 - start.1);
    if mx.abs() + my.abs() > 0.01 {
        c.act = CatAct::Walk;
        c.still = 0;
        if mx.abs() > 0.01 {
            c.left = mx < 0.0;
        }
    } else {
        settle(&mut c, Some(kp));
    }
    w.sys.extras.follow = Some(c);
}

/// Standing still: sits, then grooms now and then, looking her way.
fn settle(c: &mut CatWalk, her: Option<(f32, f32)>) {
    c.still = c.still.saturating_add(1);
    c.act = if c.still > GROOM_AFTER && (c.still - GROOM_AFTER) % GROOM_CYCLE < GROOM_CYCLE / 2 {
        CatAct::Groom
    } else {
        CatAct::Sit
    };
    if let Some(p) = her
        && (p.0 - c.pos.0).abs() > 1.0
    {
        c.left = p.0 < c.pos.0;
    }
}
