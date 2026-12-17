//! The story scenes' spots over the player's own café. `cutscenes.ron` names its places by the
//! tiles of grandma's layout (`sim::grid::DEFAULT_LAYOUT`); a café the player rearranged has
//! its window lamp, register, window table … elsewhere. Each spot keeps its tile while it
//! still fits (the window table is still a table, the bar front still faces the counter) and
//! moves to the café's own piece when it doesn't (0.3.1: the endings' guests stood in empty
//! corners, Karolina switched "the lamp in the window" in the middle of the room).

use std::collections::HashMap;

use super::world_view::sim;
use crate::content::Content;
use sim::World;
use sim::grid::Room;

type Tile = (i32, i32);

const N4: [Tile; 4] = [(0, 1), (1, 0), (-1, 0), (0, -1)];

/// An old save's café has its door on the street below, away from the station: people from
/// the platform walk off along it to its end (where the singer went until 0.3.10) and come in
/// through that door.
const STREET_DOOR_FAR_SIDE: Tile = (9, -3);

/// The live café's spots (only the ones that differ from, or aren't in, `cutscenes.ron`).
pub fn live_spots(w: &World, content: &Content) -> Vec<(String, Tile)> {
    let defaults = &content.cutscenes.spots;
    let d = |name: &str, fallback: Tile| defaults.get(name).copied().unwrap_or(fallback);
    let g = w.grid();
    let def_of = |t: Tile| {
        g.object_at(t.0, t.1)
            .and_then(|uid| w.furniture_by_uid(uid))
            .and_then(|p| content.furniture_def(&p.def))
    };
    let has_tag = |t: Tile, tag: &str| def_of(t).is_some_and(|d| d.has_tag(tag));
    let floor =
        |t: Tile| g.walkable(t.0, t.1) && !g.is_seat(t.0, t.1) && g.is_indoor_floor(t.0, t.1);
    let hall_floor = |t: Tile| floor(t) && g.room(t.0, t.1) == Room::Hall;
    let staff_floor = |t: Tile| floor(t) && g.room(t.0, t.1).staff_only();
    let seats: Vec<Tile> = w.seat_spots(content).into_iter().map(|s| s.0).collect();
    let is_seat = |t: Tile| seats.contains(&t);
    let d2 = |a: Tile, b: Tile| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2);
    let tiles_of = |tag: &str| -> Vec<Tile> {
        w.furniture()
            .iter()
            .filter_map(|p| {
                let def = content.furniture_def(&p.def)?;
                def.has_tag(tag)
                    .then(|| sim::grid::footprint(def, p.x, p.y, p.rot))
            })
            .flatten()
            .collect()
    };
    let mut out: HashMap<String, Tile> = HashMap::new();

    // the door (the floor just inside it), a step further in, and the sidewalk outside it —
    // in the back wall facing the station (0.3.11), or in an old save's front wall
    let door_in = g.entrance();
    if let Some((door, out_dir)) = g
        .door_tiles()
        .into_iter()
        .filter(|d| N4.iter().any(|(dx, dy)| (d.0 + dx, d.1 + dy) == door_in))
        .find_map(|d| g.door_out_dir(d).map(|o| (d, o)))
    {
        out.insert("door".into(), door_in);
        let inward = (door_in.0 - door.0, door_in.1 - door.1);
        let step = (door_in.0 + inward.0 + 1, door_in.1 + inward.1);
        if let Some(t) = [step, (step.0 - 1, step.1), door_in]
            .into_iter()
            .find(|t| hall_floor(*t))
        {
            out.insert("entrance".into(), t);
        }
        // where people on the station side head for the door (an old save's door is on the
        // far side: they walk off along the platform as before)
        let street = if out_dir.1 < 0 {
            (door.0, door.1 + 2 * out_dir.1)
        } else {
            STREET_DOOR_FAR_SIDE
        };
        out.insert("street_door".into(), street);
    }

    // grandma's lamp in the window (or where it stood before Šindelář took it), the floor in
    // front of it, the window from the street
    if let Some(lamp) = w
        .window_light(content)
        .and_then(|uid| w.furniture_by_uid(uid))
        .map(|p| (p.x, p.y))
        .or_else(|| w.window_lamp_spot())
    {
        out.insert("window_lamp".into(), lamp);
        if let Some(t) = N4
            .iter()
            .map(|(dx, dy)| (lamp.0 + dx, lamp.1 + dy))
            .find(|t| floor(*t))
        {
            out.insert("window_spot".into(), t);
        }
        out.insert("outside_window".into(), (lamp.0 - 1, -1));
        out.insert("facade".into(), (lamp.0 - 1, -1));
        // the stranger's table: grandma's while it stands, else the table by the lamp
        let tables = tiles_of("table");
        let table = Some(d("window_table", (4, 2)))
            .filter(|t| tables.contains(t))
            .or_else(|| {
                tables
                    .iter()
                    .copied()
                    .filter(|t| d2(*t, lamp) <= 25)
                    .min_by_key(|t| (d2(*t, lamp), *t))
            });
        if let Some(table) = table {
            out.insert("window_table".into(), table);
            let at_table = |s: Tile| N4.iter().any(|(dx, dy)| (s.0 + dx, s.1 + dy) == table);
            let chair = Some(d("window_chair", (3, 2)))
                .filter(|c| is_seat(*c) && at_table(*c))
                .or_else(|| {
                    seats
                        .iter()
                        .copied()
                        .filter(|s| at_table(*s))
                        .min_by_key(|s| (s.1, d2(*s, lamp), *s))
                });
            if let Some(c) = chair {
                out.insert("window_chair".into(), c);
            }
        }
    }

    // the register; Karolina behind it, a guest in front of it, a stool at the bar
    let registers = tiles_of("register");
    let counters: Vec<Tile> = tiles_of("counter")
        .into_iter()
        .chain(registers.iter().copied())
        .collect();
    let by_counter = |t: Tile| {
        N4.iter()
            .any(|(dx, dy)| counters.contains(&(t.0 + dx, t.1 + dy)))
    };
    if let Some(&reg) = registers.first() {
        out.insert("register".into(), reg);
        let near_reg = |ok: &dyn Fn(Tile) -> bool, default: Tile| {
            Some(default)
                .filter(|t| ok(*t) && by_counter(*t))
                .or_else(|| {
                    (-4..=4)
                        .flat_map(|dy| (-6..=6).map(move |dx| (reg.0 + dx, reg.1 + dy)))
                        .filter(|t| ok(*t) && by_counter(*t))
                        .min_by_key(|t| (d2(*t, reg), *t))
                })
        };
        if let Some(t) = near_reg(&staff_floor, d("bar", (21, 11))) {
            out.insert("bar".into(), t);
        }
        if let Some(front) = near_reg(&hall_floor, d("bar_front", (21, 9))) {
            out.insert("bar_front".into(), front);
            let stool = Some(d("bar_stool", (19, 9)))
                .filter(|s| is_seat(*s) && by_counter(*s))
                .or_else(|| {
                    seats
                        .iter()
                        .copied()
                        .filter(|s| by_counter(*s) && d2(*s, front) <= 25)
                        .min_by_key(|s| (d2(*s, front), *s))
                });
            if let Some(s) = stool {
                out.insert("bar_stool".into(), s);
            }
        }
    }

    // Hana's armchair, Lori's corner by the jukebox, grandma's photo
    if let Some(s) = seats
        .iter()
        .copied()
        .filter(|s| has_tag(*s, "quiet_corner"))
        .min_by_key(|s| (d2(*s, d("quiet_corner", (26, 4))), *s))
    {
        out.insert("quiet_corner".into(), s);
    }
    let jukebox = w
        .furniture()
        .iter()
        .find(|p| p.def == "jukebox")
        .map(|p| (p.x, p.y));
    if let Some(j) = jukebox
        && let Some(t) = [(-1, 0), (0, 1), (1, 0), (0, -1), (-1, 1), (1, 1)]
            .iter()
            .map(|(dx, dy)| (j.0 + dx, j.1 + dy))
            .find(|t| hall_floor(*t))
    {
        out.insert("stage".into(), t);
    }
    if let Some(p) = w.furniture().iter().find(|p| p.def == "grandma_photo") {
        out.insert("photo".into(), (p.x, p.y));
    }
    // the corner table: grandma's while it stands, else the table nearest it
    let tables = tiles_of("table");
    let corner = d("corner_table", (12, 8));
    if !tables.contains(&corner)
        && let Some(t) = tables
            .iter()
            .copied()
            .filter(|t| d2(*t, corner) <= 16)
            .min_by_key(|t| (d2(*t, corner), *t))
    {
        out.insert("corner_table".into(), t);
    }
    let mut v: Vec<(String, Tile)> = out.into_iter().collect();
    v.sort();
    v
}

/// Rearranges grandma's café the way a player might (tests, `SHIFTELLA_REARRANGE=1`): her lamp
/// moves to the middle window (as an old save could have it — build mode keeps it in place
/// since 0.3.3), the window table and the corner table are sold. Call in the day (build mode
/// works then). Returns how many changes went through.
pub fn rearrange(w: &mut World, content: &Content) -> usize {
    let find = |w: &World, def: &str, at: Tile| {
        w.furniture()
            .iter()
            .find(|p| p.def == def && (p.x, p.y) == at)
            .map(|p| p.uid)
    };
    let mut done = 0;
    if let Some(uid) = w.window_light(content) {
        // beside the middle window (x 14–17)
        for x in [16, 15, 17, 14] {
            if w.debug_move_piece(content, uid, x, 1, 0).is_ok() {
                done += 1;
                break;
            }
        }
    }
    for at in [
        content
            .cutscenes
            .spots
            .get("window_table")
            .copied()
            .unwrap_or((4, 2)),
        content
            .cutscenes
            .spots
            .get("corner_table")
            .copied()
            .unwrap_or((12, 8)),
    ] {
        if let Some(uid) = find(w, "table_round", at)
            && w.apply(content, sim::Command::RemoveFurniture { uid })
                .is_ok()
        {
            done += 1;
        }
    }
    done
}
