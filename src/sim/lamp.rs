//! Grandma Lida's lamp in the window — "the light" of the story (Story mode only).
//!
//! * It is fixed: build mode can't sell, move, turn or carry it off (`CommandError::Fixed`);
//!   it can only be switched on and off. An old save whose lamp was moved keeps it where it
//!   stands; one whose lamp was sold gets it back at grandma's spot (or the nearest free spot
//!   under a window) on load.
//! * It runs on its own battery under the sill (Lida wired it in in 1979): a power cut puts
//!   every other lamp out, never this one — `World::window_light_on` stays true. The first
//!   power cut with the lamp lit plays `lamp_battery`.
//! * After the sale: the night **after** the signature Šindelář comes for it
//!   (`franchise_moves_in`, `Effect::FranchiseMovesIn`) and the installers put up the
//!   franchise's sign — the façade changes only then (`World::sold_to_franchise`). Signed on
//!   the last morning, that happens after Karolina has left (the train-window epilogue).

use super::grid::{self, TileKind};
use super::types::*;
use super::world::*;
use crate::content::Content;

/// The story flag: the franchise moved in (the lamp gone, the NONSTOP 24 sign up).
pub const MOVED_IN: &str = "franchise_moved_in";
/// The scene the night after the signature (Šindelář takes the lamp, the installers).
pub const MOVE_IN_SCENE: &str = "franchise_moves_in";
/// The scene of the first power cut with the lamp lit (why it stays lit).
pub const BATTERY_SCENE: &str = "lamp_battery";
/// Where grandma's layout has her lamp (`grid::DEFAULT_LAYOUT`'s `l`).
pub const GRANDMA_TILE: (i32, i32) = (6, 1);
const LAMP_DEF: &str = "floor_lamp";

/// The uid grandma's lamp has in every story café (its place in `grid::DEFAULT_LAYOUT`; the
/// layout keeps every piece's uid since 0.2.2).
fn grandma_uid(content: &Content) -> Option<u32> {
    let mut next = 1;
    let (_, pieces) = grid::default_cafe(content, &mut next);
    pieces.iter().find(|p| p.def == LAMP_DEF).map(|p| p.uid)
}

/// Lida's lamp (its uid) while it stands in the café.
pub(crate) fn uid(w: &World) -> Option<u32> {
    if w.mode != Mode::Story {
        return None;
    }
    w.story
        .lida_lamp
        .filter(|u| w.furniture.iter().any(|p| p.uid == *u))
}

/// `uid` is Lida's lamp.
pub(crate) fn is_lida(w: &World, uid: u32) -> bool {
    self::uid(w) == Some(uid)
}

/// The franchise moved in (story): the lamp is gone, the sign is theirs.
pub(crate) fn moved_in(w: &World) -> bool {
    w.mode == Mode::Story && w.story.flags.contains(MOVED_IN)
}

fn accepted(w: &World) -> bool {
    w.story.vars.get("offer").is_some_and(|v| v == "accepted")
}

/// The night she signed. Saves from before 0.3.3 didn't keep it: signed on the last morning
/// (`signed_last_morning`) → 30; Šindelář's Classic second round played (it only comes while
/// the offer is still open) → 28; else the first round, night 22 (never later than tonight).
pub(crate) fn signed_night(w: &World) -> Option<u32> {
    if !accepted(w) {
        return None;
    }
    Some(w.story.signed_night.unwrap_or_else(|| {
        if w.story.flags.contains("signed_last_morning") {
            30
        } else if w.story.played.contains("franchise_again") {
            28
        } else {
            22.min(w.night)
        }
    }))
}

/// Locks the lamp (identifies it in an old save, puts a sold one back) and catches up with a
/// sale an old save made before the next-day rule: called on load (`rebuild_caches`), every
/// command and tick. Cheap when nothing is to do.
pub(crate) fn ensure(w: &mut World, content: &Content) {
    if w.mode != Mode::Story || w.closed {
        return;
    }
    // an old save after the sale: a night later than the move-in scene would have come
    if !moved_in(w)
        && let Some(signed) = signed_night(w)
        && (w.night > signed + 1
            || w.night == signed + 1
                && w.phase == Phase::Night
                && !w.story.played.contains(MOVE_IN_SCENE))
        && signed < 30
    {
        move_in(w, content);
        return;
    }
    if moved_in(w) || self::uid(w).is_some() {
        return;
    }
    // the lamp of grandma's layout, wherever the player left it
    if let Some(g) = grandma_uid(content)
        && w.furniture.iter().any(|p| p.uid == g && p.def == LAMP_DEF)
    {
        w.story.lida_lamp = Some(g);
        return;
    }
    restore(w, content);
}

/// Puts a sold lamp back: grandma's spot, else the free spot under a window nearest to it.
fn restore(w: &mut World, content: &Content) {
    let mut spots: Vec<(i32, i32)> = Vec::new();
    for y in 1..w.grid.height {
        for x in 0..w.grid.width {
            let by_window = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    w.grid
                        .tile(x + dx, y + dy)
                        .is_some_and(|t| t.kind == TileKind::Window)
                })
            });
            if by_window && w.grid.is_indoor_floor(x, y) && w.grid.object_at(x, y).is_none() {
                spots.push((x, y));
            }
        }
    }
    let (gx, gy) = GRANDMA_TILE;
    spots.sort_by_key(|&(x, y)| ((x - gx).pow(2) + (y - gy).pow(2), x, y));
    if !spots.contains(&GRANDMA_TILE) {
        spots.insert(0, GRANDMA_TILE);
    }
    for (x, y) in spots {
        let before = w.next_id;
        if super::commands::place_free(w, content, LAMP_DEF, x, y, 0) {
            let uid = before;
            if let Some(p) = w.furniture.iter_mut().find(|p| p.uid == uid) {
                // lit, as grandma kept it, while the café is open
                p.on = w.phase == Phase::Night;
                // it was always hers: never sold back for money
                p.paid = 0;
            }
            w.story.lida_lamp = Some(uid);
            return;
        }
    }
}

/// Where the lamp stands (top-left tile), or where it stood before Šindelář took it.
pub(crate) fn spot(w: &World) -> Option<(i32, i32)> {
    if let Some(u) = self::uid(w)
        && let Some(p) = w.furniture.iter().find(|p| p.uid == u)
    {
        return Some((p.x, p.y));
    }
    w.story.lamp_taken_at
}

/// `Effect::FranchiseMovesIn`: Šindelář takes the lamp to his office, the franchise's sign
/// goes up. Nothing to give back: it leaves no money and no undo step.
pub(crate) fn move_in(w: &mut World, content: &Content) {
    if w.mode != Mode::Story || moved_in(w) {
        return;
    }
    if let Some(u) = self::uid(w)
        .or_else(|| grandma_uid(content).filter(|g| w.furniture.iter().any(|p| p.uid == *g)))
        && let Some(i) = w.furniture.iter().position(|p| p.uid == u)
    {
        let p = w.furniture.remove(i);
        w.story.lamp_taken_at = Some((p.x, p.y));
        if let Some(d) = content.furniture_def(&p.def) {
            super::commands::occupy(w, d, &p, false);
        }
        for q in w.furniture.clone() {
            if let Some(d) = content.furniture_def(&q.def) {
                super::commands::occupy(w, d, &q, true);
            }
        }
        w.grid.rebuild(&w.furniture, content);
        super::player::prune_queue(w);
        super::player::prune_gone(w, content);
        w.emit(SimEvent::FurnitureRemoved { uid: u });
    }
    w.story.lida_lamp = None;
    if w.story.flags.insert(MOVED_IN.to_string()) {
        w.emit(SimEvent::FlagSet(MOVED_IN.to_string()));
    }
}

/// Night start: the night after the signature opens with Šindelář coming for the lamp.
pub(crate) fn on_night_start(w: &mut World, content: &Content) {
    if w.mode != Mode::Story || moved_in(w) {
        return;
    }
    if let Some(signed) = signed_night(w)
        && w.night == signed + 1
    {
        super::story::queue_cutscene(w, content, MOVE_IN_SCENE);
    }
}

/// The offer was just accepted (a choice's `SetVar`): remember the night.
pub(crate) fn on_signed(w: &mut World) {
    if w.story.signed_night.is_none() {
        w.story.signed_night = Some(w.night);
    }
}

/// A power cut began: the first one with the lamp lit tells why it stays lit.
pub(crate) fn on_power_cut(w: &mut World, content: &Content) {
    if w.mode == Mode::Story && w.window_light_on(content) {
        super::story::queue_cutscene(w, content, BATTERY_SCENE);
    }
}

/// The lamp keeps burning in a power cut (its battery): `uid` is Lida's lamp.
pub(crate) fn on_battery(w: &World, uid: u32) -> bool {
    is_lida(w, uid)
}

/// The build command would sell, move or turn Lida's lamp.
pub(crate) fn locked_by(w: &World, cmd: &Command) -> bool {
    let Some(lamp) = self::uid(w) else {
        return false;
    };
    match cmd {
        Command::MoveFurniture { uid, .. }
        | Command::RotateFurniture { uid }
        | Command::RemoveFurniture { uid } => *uid == lamp,
        Command::MoveGroup { moves } => moves.iter().any(|m| m.uid == lamp),
        _ => false,
    }
}
