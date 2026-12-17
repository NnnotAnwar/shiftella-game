//! Chairs and standing spots (0.2.3, chaos finds of the 0.2.1 QA run): nobody stands on,
//! walks across or sits down on a chair someone else is using, and no act sends anyone into
//! a piece. One test per cause.

use super::guests;
use super::*;
use crate::content::Content;
use crate::content::handson::Duty;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

/// A story night `n` running, cutscenes done, no random walk-ins.
fn night(c: &Content, n: u32) -> World {
    let mut w = World::new_story(c, Difficulty::Cozy);
    w.sys.tutorial_off = true;
    if n > 1 {
        w.night = n;
        w.begin_day(c);
    }
    bot::finish_cutscenes(&mut w, c);
    w.start_night(c);
    bot::finish_cutscenes(&mut w, c);
    w.skip_prep(c);
    w.mods.push(Modifier {
        kind: ModKind::GuestRate,
        mul: 0.0,
        until: None,
        event: None,
    });
    w.econ.money = 1_000_000;
    w.drain_events();
    w
}

/// A party of one that sits down at a table (a wish party always sits).
fn sitter(w: &mut World, c: &Content) -> u32 {
    let pid =
        guests::spawn_party(w, c, "students", 1, None, 1.0, 1.0, &[], None, true).expect("spawned");
    w.parties.iter().find(|p| p.id == pid).unwrap().members[0]
}

fn place(w: &mut World, c: &Content, def: &str, t: (i32, i32)) -> Result<(), CommandError> {
    w.apply(
        c,
        Command::PlaceFurniture {
            def: def.into(),
            x: t.0,
            y: t.1,
            rot: 0,
        },
    )
}

fn guest(w: &World, id: u32) -> &Guest {
    w.guests.iter().find(|g| g.id == id).unwrap()
}

fn karolina(w: &World) -> usize {
    player::karolina_idx(w).unwrap()
}

/// Cause 1: a guest sat down on whoever stood on their chair (a helper idling on it,
/// Karolina crossing it, the guest who had just got up). They wait on it until it's free.
#[test]
fn nobody_sits_down_on_someone_standing_on_the_chair() {
    let c = content();
    let mut w = night(&c, 3);
    let gid = sitter(&mut w, &c);
    let seat = staff::guest_seat_tile(&w, gid).expect("a seat");
    let k = karolina(&w);
    let hold = |w: &mut World| {
        w.staff[k].pos = grid::tile_center(seat);
        w.staff[k].path.clear();
    };
    let mut there = 0;
    for _ in 0..1500 {
        hold(&mut w);
        w.tick(&c);
        assert_ne!(guest(&w, gid).pose, Pose::Sit, "sat down on Karolina");
        if guest(&w, gid).tile() == seat {
            there += 1;
            if there > 30 {
                break;
            }
        }
    }
    assert!(there > 30, "the guest reached the chair and waited on it");
    // she steps off: they sit
    let off = staff::stand_next_to(&w, seat, seat).expect("a spot beside");
    w.staff[k].pos = grid::tile_center(off);
    for _ in 0..3 {
        w.tick(&c);
    }
    assert_eq!(guest(&w, gid).pose, Pose::Sit);
    assert!(w.grid.is_taken(seat.0, seat.1));
}

/// Cause 2: a way planned over a free chair still led over it once a guest sat there (and
/// the walk masks saw the guest a tick late). The walker now goes around at once.
#[test]
fn a_way_over_a_chair_goes_around_once_someone_sits_on_it() {
    let c = content();
    let mut w = night(&c, 3);
    let gid = sitter(&mut w, &c);
    let seat = staff::guest_seat_tile(&w, gid).expect("a seat");
    // a straight line across the chair (floor on both sides, a way around it), Karolina
    // two steps before it (she walks 0.75 tiles a tick)
    let (a0, a, b) = [(0, -1), (0, 1), (-1, 0), (1, 0)]
        .iter()
        .map(|d| {
            let at = |k: i32| (seat.0 + k * d.0, seat.1 + k * d.1);
            (at(2), at(1), at(-1))
        })
        .find(|(a0, a, b)| {
            [a0, a, b]
                .iter()
                .all(|t| w.grid.walkable(t.0, t.1) && !w.grid.is_seat(t.0, t.1))
        })
        .expect("floor on two sides of the chair");
    // the guest arrives on the chair this tick; Karolina is a step away, about to cross it
    let g = w.guests.iter_mut().find(|g| g.id == gid).unwrap();
    g.pos = grid::tile_center(seat);
    g.path.clear();
    g.goal = Some(seat);
    g.pose = Pose::Idle;
    let k = karolina(&w);
    w.staff[k].pos = grid::tile_center(a0);
    w.staff[k].path = vec![a, seat, b];
    w.tick(&c);
    assert_eq!(guest(&w, gid).pose, Pose::Sit);
    assert!(
        w.grid.is_taken(seat.0, seat.1),
        "the chair is taken at once"
    );
    assert!(
        !w.staff[k].path.contains(&seat),
        "her way still crosses the chair: {:?}",
        w.staff[k].path
    );
    assert_eq!(w.staff[k].path.last(), Some(&b));
    for _ in 0..60 {
        w.tick(&c);
        assert_ne!(
            w.staff[k].tile(),
            seat,
            "she walked across the seated guest"
        );
    }
}

/// Cause 3: a helper's idle (and break) spot could be a stool built on the staff floor —
/// a guest then sat down on her.
#[test]
fn helpers_never_idle_or_rest_on_a_stool_built_on_the_staff_floor() {
    let c = content();
    let mut w = night(&c, 3);
    let crew = w.staff.len();
    let spots_of = |w: &World| -> Vec<(i32, i32)> {
        (0..crew)
            .map(|i| staff::idle_tile(w, &c, i))
            .chain((0..8).map(|i| staff::break_tile(w, i)))
            .collect()
    };
    let mut spots = spots_of(&w);
    spots.extend([(27, 10), (28, 10)]);
    spots.sort_unstable();
    spots.dedup();
    let mut stools = 0;
    for t in spots {
        if w.grid.room(t.0, t.1).staff_only() && place(&mut w, &c, "stool", t).is_ok() {
            stools += 1;
        }
    }
    assert!(stools >= 2, "stools on the staff floor ({stools})");
    for t in spots_of(&w) {
        assert!(
            !w.grid.is_seat(t.0, t.1),
            "a helper's spot on the stool at {t:?}"
        );
    }
}

/// Cause 4: a station's access tile could be a chair somebody sits on (a table with its
/// chairs all round: the helper clearing it stood on a seated guest).
#[test]
fn a_table_is_never_worked_from_a_taken_chair() {
    let c = content();
    let mut w = night(&c, 3);
    // a free hall spot with room for a table and four chairs round it
    let ok = |w: &World, t: (i32, i32)| {
        let mut w = w.clone();
        place(&mut w, &c, "table_round", t).is_ok()
            && [(0, -1), (0, 1), (-1, 0), (1, 0)]
                .iter()
                .all(|(dx, dy)| place(&mut w, &c, "chair", (t.0 + dx, t.1 + dy)).is_ok())
    };
    let t = (2..26)
        .flat_map(|x| (2..8).map(move |y| (x, y)))
        .find(|&t| ok(&w, t))
        .expect("room for a table");
    place(&mut w, &c, "table_round", t).unwrap();
    let chairs: Vec<(i32, i32)> = [(0, -1), (0, 1), (-1, 0), (1, 0)]
        .iter()
        .map(|(dx, dy)| (t.0 + dx, t.1 + dy))
        .collect();
    for &ch in &chairs {
        place(&mut w, &c, "chair", ch).unwrap();
    }
    let uid = w.grid.object_at(t.0, t.1).unwrap();
    for n in 1..=4 {
        w.grid.set_taken(chairs[..n].to_vec());
        let a = staff::station_access(&w, &c, uid).expect("a spot");
        assert!(
            !w.grid.is_taken(a.0, a.1),
            "{n} taken: works from a taken chair"
        );
        assert!(w.grid.walkable(a.0, a.1) && grid::chebyshev(a, t) == 1);
    }
    // all four taken: a corner beside it, never a chair
    let a = staff::station_access(&w, &c, uid).unwrap();
    assert!(!w.grid.is_seat(a.0, a.1));
}

/// Cause 4b: the masks know which floor is reached without crossing a chair (a nook behind
/// a chair isn't): standing spots, the line and the to-go spots prefer those.
#[test]
fn a_nook_behind_a_chair_is_not_clear() {
    let c = content();
    let mut next = 1;
    let (mut g, f) = grid::parse_layout(
        "######\n#..h.#\n#..###\n#....#\n#DD###\n======",
        &c,
        &mut next,
    );
    g.rebuild(&f, &c);
    assert!(g.is_seat(3, 1));
    assert!(g.reached(4, 1) && !g.clear(4, 1) && !g.guest_clear(4, 1));
    assert!(g.clear(1, 1) && g.guest_clear(1, 1));
    assert!(!g.clear(3, 1), "a chair is never clear floor");
}

/// Cause 5: a seat whose only guests' side was another chair (a stool by the counter's end,
/// staff floor round it) was handed out — its guest climbed over whoever sat on the other.
#[test]
fn a_seat_only_reached_over_another_chair_is_not_offered() {
    let c = content();
    let mut w = night(&c, 3);
    // the counter's open end: hall at x 15, staff floor from x 16 (rows 11–13)
    let (outer, inner) = ((15, 12), (16, 12));
    assert!(w.grid.room(inner.0, inner.1).staff_only());
    assert!(!w.grid.room(outer.0, outer.1).staff_only());
    place(&mut w, &c, "chair", outer).unwrap();
    place(&mut w, &c, "stool", inner).unwrap();
    let inner_uid = w.grid.object_at(inner.0, inner.1).unwrap();
    // every other seat full
    for s in guests::seats(&w, &c) {
        if s.uid != inner_uid
            && let Some(p) = w.furniture.iter_mut().find(|p| p.uid == s.uid)
        {
            p.seat_by[s.idx as usize] = Some(u32::MAX);
        }
    }
    let gid = sitter(&mut w, &c);
    assert_ne!(
        guest(&w, gid).seat.map(|s| s.0),
        Some(inner_uid),
        "got the stool behind the chair"
    );
}

/// Cause 5b: a chair right inside the door (everyone's only way in) was allowed: the checks
/// started past it. They start from the street now, so such a build is refused.
#[test]
fn a_chair_that_would_be_the_only_way_in_is_refused() {
    let c = content();
    let mut w = night(&c, 3);
    // grandma's door: (22,0) and (23,0) in the back wall; a table inside the first leaves
    // the second
    place(&mut w, &c, "table_round", (22, 1)).unwrap();
    assert_eq!(
        place(&mut w, &c, "chair", (23, 1)),
        Err(CommandError::BlocksPath)
    );
}

/// Cause 5c: a register walled in by chairs had its line and its to-go guests climb over
/// the seated guests: guests order there only when its front is clear.
#[test]
fn a_register_boxed_in_by_chairs_takes_no_bar_orders() {
    let c = content();
    let mut w = night(&c, 3);
    let (reg, front) = guests::registers(&w, &c)[0];
    assert_eq!(guests::guest_registers(&w, &c).len(), 1);
    for d in [(-1, 0), (1, 0), (0, -1)] {
        let t = (front.0 + d.0, front.1 + d.1);
        if w.grid.guest_ok(t.0, t.1) {
            place(&mut w, &c, "chair", t).unwrap();
        }
    }
    assert!(!w.grid.guest_clear(front.0, front.1));
    assert!(guests::guest_registers(&w, &c).is_empty());
    assert!(
        super::to_go::spots(&w, &c, reg)
            .iter()
            .all(|t| w.grid.guest_clear(t.0, t.1))
    );
    for _ in 0..12 {
        let pid = guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, false)
            .expect("spawned");
        let p = w.parties.iter().find(|p| p.id == pid).unwrap();
        assert_ne!(
            p.state,
            PartyState::Queue,
            "a party lined up behind the chairs"
        );
    }
}

/// Cause 6 (the QA's "walked into a piece at (26,9)"): the leak's bucket was put on any hall
/// tile but a guest's — also under Karolina or where she was walking to; she walked into it.
#[test]
fn a_bucket_never_lands_where_someone_stands_or_walks_to() {
    let c = content();
    let mut w = night(&c, 3);
    let mut probe = w.clone();
    staff::block_random_tile(&mut probe, &c);
    let t = probe.buckets.last().expect("a bucket").0;
    // the same draw, with Karolina heading there
    let k = karolina(&w);
    w.staff[k].path = vec![t];
    staff::block_random_tile(&mut w, &c);
    let b = w.buckets.last().expect("a bucket elsewhere").0;
    assert_ne!(b, t, "the bucket went on her goal");
    assert_eq!(
        w.rng.clone().next_u64(),
        probe.rng.clone().next_u64(),
        "one draw"
    );
    // …or right under her
    let mut w2 = night(&c, 3);
    let k = karolina(&w2);
    w2.staff[k].path.clear();
    w2.staff[k].pos = grid::tile_center(t);
    staff::block_random_tile(&mut w2, &c);
    assert_ne!(w2.buckets.last().map(|b| b.0), Some(t));
}

/// Cause 6c (found while chasing chaos screen seed 90155): a leak's bucket could go in a gap
/// of the bar's stool row. The check only asked whether every seat could still be reached at
/// all — over other chairs counted — so the stool behind the gap was left reachable only over
/// the stools either side (over their guests, once they sit). A bucket never walls a seat in
/// behind other chairs now.
#[test]
fn a_bucket_never_walls_a_stool_in_behind_the_other_stools() {
    let c = content();
    let mut w = night(&c, 6);
    // a gap in the stool row: the stool at (17, 9) goes to the hall; the stool at (18, 9) is
    // then reached off the chairs only over the gap's floor, (17, 9) from (17, 8)
    let i = w
        .furniture
        .iter()
        .position(|p| p.def == "stool" && (p.x, p.y) == (17, 9))
        .expect("a stool at (17, 9)");
    let d = c.furniture_def("stool").unwrap().clone();
    let old = w.furniture[i].clone();
    super::commands::occupy(&mut w, &d, &old, false);
    w.furniture[i].x = 8;
    w.furniture[i].y = 4;
    let moved = w.furniture[i].clone();
    super::commands::occupy(&mut w, &d, &moved, true);
    let k = w.grid.idx(18, 8).unwrap();
    w.grid.blocked[k] = true;
    w.grid.rebuild(&w.furniture, &c);
    let seat_tiles: Vec<(i32, i32)> = guests::seats(&w, &c).iter().map(|s| s.tile).collect();
    let open = |w: &World, s: (i32, i32)| {
        let free = grid::guest_reachable_off_seats(&w.grid, w.grid.entrance());
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dy)| w.grid.idx(s.0 + dx, s.1 + dy).is_some_and(|i| free[i]))
    };
    assert!(open(&w, (18, 9)), "the stool behind the gap is reached off the chairs");
    // a bucket on (17, 8) would wall it in: the leak lands all over the hall, many times
    let mut hit = 0;
    for _ in 0..600 {
        let mut probe = w.clone();
        let before: Vec<bool> = seat_tiles.iter().map(|s| open(&probe, *s)).collect();
        let n = probe.buckets.len();
        staff::block_random_tile(&mut probe, &c);
        w.rng = probe.rng.clone();
        if probe.buckets.len() == n {
            continue;
        }
        let b = probe.buckets[n].0;
        if grid::manhattan(b, (17, 8)) <= 1 {
            hit += 1;
        }
        for (s, was) in seat_tiles.iter().zip(&before) {
            assert!(
                !was || open(&probe, *s),
                "the bucket at {b:?} walled the seat at {s:?} in behind other chairs"
            );
        }
    }
    assert!(hit > 0, "the leak never came near the gap");
}

/// Cause 6b: an item's pick-up spot (and a walk's goal) fell back to the piece's own tile
/// when nothing beside it was free — she walked into it. No spot now: the act is dropped.
#[test]
fn a_pick_up_spot_is_never_inside_a_piece() {
    let c = content();
    let mut w = night(&c, 3);
    // grandma's plant in the corner (1,1): wall it in
    for t in [(2, 1), (1, 2), (2, 2)] {
        place(&mut w, &c, "table_round", t).unwrap();
    }
    assert!(!w.grid.walkable(1, 1));
    assert_eq!(staff::pickup_tile(&w, (1, 1), (5, 5)), None);
    assert_eq!(staff::pickup_tile(&w, (5, 5), (5, 5)), Some((5, 5)));
}

/// 0.2.4: grandma's register stands by the outer wall, and the to-go spots within four steps
/// of its front reached through the wall onto the sidewalk — guests waited for their cups out
/// on the street. Spots are indoor floor only.
#[test]
fn to_go_spots_are_always_inside_the_cafe() {
    let c = content();
    let mut w = night(&c, 3);
    // a second register in the empty south-west of the hall, by the outer wall
    for rot in 0..4u8 {
        let ok = w.apply(
            &c,
            Command::PlaceFurniture {
                def: "register".into(),
                x: 6,
                y: 13,
                rot,
            },
        );
        if ok.is_ok() {
            break;
        }
    }
    assert_eq!(
        guests::registers(&w, &c).len(),
        2,
        "the second register was placed"
    );
    for (reg, _) in guests::registers(&w, &c) {
        let spots = super::to_go::spots(&w, &c, reg);
        assert!(!spots.is_empty(), "register {reg} has no to-go spot");
        for t in spots {
            assert!(
                w.grid.is_indoor_floor(t.0, t.1),
                "to-go spot {t:?} of register {reg} is not inside"
            );
        }
    }
}

/// 0.2.4 (the two leftover chaos finds): a nook's way in is the chair in front of it…
#[test]
fn a_nook_knows_the_chair_that_is_its_way_in() {
    let c = content();
    let mut next = 1;
    let (mut g, f) = grid::parse_layout(
        "######\n#..h.#\n#..###\n#....#\n#DD###\n======",
        &c,
        &mut next,
    );
    g.rebuild(&f, &c);
    assert_eq!(g.nook_gates((4, 1)), vec![(3, 1)]);
    assert!(g.nook_gates((1, 1)).is_empty(), "clear floor has no gate");
    assert!(g.nook_gates((3, 1)).is_empty(), "a chair is no nook");
}

/// …and while Karolina works in there, no guest sits down on it: she climbed out over the
/// guest who did.
#[test]
fn nobody_sits_down_in_the_way_out_of_a_nook_she_works_in() {
    let c = content();
    let build = |c: &Content| {
        let mut w = night(c, 3);
        // the north-east corner (28,1) walled in by two tables, its way in a chair
        place(&mut w, c, "table_round", (27, 1)).unwrap();
        place(&mut w, c, "table_round", (27, 2)).unwrap();
        place(&mut w, c, "chair", (28, 2)).unwrap();
        assert_eq!(w.grid.nook_gates((28, 1)), vec![(28, 2)]);
        w
    };
    let gate_taken = |w: &mut World, c: &Content| {
        for _ in 0..40 {
            let _ = guests::spawn_party(w, c, "students", 1, None, 1.0, 1.0, &[], None, true);
        }
        w.guests
            .iter()
            .filter_map(|g| g.seat)
            .any(|(u, k)| guests::seat_tile(w, u, k) == Some((28, 2)))
    };
    // without her in there the chair fills up like any other
    let mut w = build(&c);
    assert!(gate_taken(&mut w, &c), "the chair is a seat like any other");
    // with her in the nook nobody picks it
    let mut w = build(&c);
    let k = karolina(&w);
    w.staff[k].path.clear();
    w.staff[k].pos = grid::tile_center((28, 1));
    assert_eq!(staff::gates_in_use(&w), vec![(28, 2)]);
    assert!(!gate_taken(&mut w, &c), "a guest sat down in her way out");
    // …nor while she walks there
    let mut w = build(&c);
    let k = karolina(&w);
    w.staff[k].path = vec![(28, 1)];
    assert!(!gate_taken(&mut w, &c), "a guest sat down in her way in");
}

/// …and a walk into such a nook (a click on its floor) while a guest sits or is about to
/// sit in its way in ends beside it instead (0.2.4 chaos find: she walked in over the
/// chair a guest was sitting down on).
#[test]
fn a_walk_into_a_nook_whose_way_in_is_taken_stops_short() {
    let c = content();
    let mut w = night(&c, 3);
    place(&mut w, &c, "table_round", (27, 1)).unwrap();
    place(&mut w, &c, "table_round", (27, 2)).unwrap();
    place(&mut w, &c, "chair", (28, 2)).unwrap();
    let mut n = 0;
    while !w
        .guests
        .iter()
        .filter_map(|g| g.seat)
        .any(|(u, k)| guests::seat_tile(&w, u, k) == Some((28, 2)))
    {
        guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, true);
        n += 1;
        assert!(n < 40, "nobody took the chair");
    }
    assert!(!staff::nook_open(&w, (28, 1)));
    w.apply(
        &c,
        Command::PlayerQueue {
            act: PlayerAct::GoTo { tile: (28, 1) },
            front: true,
        },
    )
    .unwrap();
    for _ in 0..600 {
        w.tick(&c);
        let k = karolina(&w);
        assert_ne!(w.staff[k].tile(), (28, 1), "she walked into the nook");
        assert_ne!(
            w.staff[k].path.last(),
            Some(&(28, 1)),
            "she set off into the nook"
        );
    }
}

/// 0.2.4 chaos find: a chair moved under a helper idling there — and a guest sat down on
/// it with her still on it. A seat is never put where somebody stands.
#[test]
fn a_chair_is_never_put_under_somebody() {
    let c = content();
    let mut w = night(&c, 3);
    let k = karolina(&w);
    w.staff[k].path.clear();
    w.staff[k].pos = grid::tile_center((8, 3));
    assert_eq!(
        place(&mut w, &c, "chair", (8, 3)),
        Err(CommandError::Occupied)
    );
    assert!(place(&mut w, &c, "chair", (8, 6)).is_ok());
}

/// 0.3.5 chaos find: a table walled in by its own seated guests — its one free side a nook
/// whose way in is a chair somebody sits on — sent Karolina over that guest into the nook
/// (the last fallbacks of `station_access` took any side), and out again with the dishes
/// over another one. Nobody of the crew stands on a seated guest's chair; the table waits.
#[test]
fn a_table_walled_in_by_its_seated_guests_is_not_cleared_over_them() {
    let c = content();
    let mut w = night(&c, 3);
    // the north-east corner: the table at (27,1), a chair either side of it — (26,1) and
    // (28,2), the way into the nook (28,1) behind it — the rest pieces
    place(&mut w, &c, "table_round", (27, 1)).unwrap();
    place(&mut w, &c, "table_round", (27, 2)).unwrap();
    place(&mut w, &c, "table_round", (26, 2)).unwrap();
    place(&mut w, &c, "chair", (26, 1)).unwrap();
    place(&mut w, &c, "chair", (28, 2)).unwrap();
    assert_eq!(w.grid.nook_gates((28, 1)), vec![(28, 2)]);
    let chairs = [(26, 1), (28, 2)];
    // guests on both chairs
    let seat_of = |w: &World, t: (i32, i32)| {
        w.guests
            .iter()
            .find(|g| g.seat.and_then(|(u, k)| guests::seat_tile(w, u, k)) == Some(t))
            .map(|g| g.id)
    };
    let mut n = 0;
    while chairs.iter().any(|&t| seat_of(&w, t).is_none()) {
        guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, true);
        n += 1;
        assert!(n < 60, "nobody took the chairs");
    }
    for t in chairs {
        let gid = seat_of(&w, t).unwrap();
        let g = w.guests.iter_mut().find(|g| g.id == gid).unwrap();
        g.pos = grid::tile_center(t);
        g.path.clear();
        g.goal = Some(t);
        g.pose = Pose::Idle;
    }
    w.tick(&c);
    for t in chairs {
        assert!(w.grid.is_taken(t.0, t.1), "nobody sits on {t:?}");
    }
    assert!(!staff::nook_open(&w, (28, 1)));
    let table = w
        .furniture
        .iter()
        .find(|f| (f.x, f.y) == (27, 1))
        .unwrap()
        .uid;
    w.furniture
        .iter_mut()
        .find(|f| f.uid == table)
        .unwrap()
        .dishes = 2;
    assert_eq!(
        staff::station_access(&w, &c, table),
        None,
        "a side over a guest"
    );
    w.apply(
        &c,
        Command::PlayerQueue {
            act: PlayerAct::ClearTable { table },
            front: true,
        },
    )
    .unwrap();
    for _ in 0..600 {
        w.tick(&c);
        for g in w.guests.iter().filter(|g| !g.gone && g.pose == Pose::Sit) {
            for s in w.staff.iter().filter(|s| s.present()) {
                assert_ne!(
                    s.tile(),
                    g.tile(),
                    "staff {} stands on the chair guest {} sits on (tick {})",
                    s.id,
                    g.id,
                    w.tick
                );
            }
        }
    }
}

/// …and once somebody is in such a corner after all, the way out crosses as few seated
/// guests as it must: one, not every chair on a straight line to the sink.
#[test]
fn a_way_over_a_taken_chair_crosses_no_more_of_them_than_it_must() {
    let c = content();
    let mut next = 1;
    // the nook (1,1) behind the chair (1,2); a row of chairs along the way east
    let (mut g, f) = grid::parse_layout(
        "########\n#.######\n#hhhhh.#\n#......#\n########",
        &c,
        &mut next,
    );
    g.rebuild(&f, &c);
    g.set_taken(vec![(1, 2), (2, 2), (3, 2), (4, 2), (5, 2)]);
    let p = grid::find_path(&g, (1, 1), (6, 2), false).expect("a way out");
    let over: Vec<_> = p.iter().filter(|t| g.is_taken(t.0, t.1)).collect();
    assert_eq!(over, vec![&(1, 2)], "{p:?}");
}

/// 0.3.5 chaos find: a piece put down at night beside Karolina, who stood by a seated
/// guest's chair, walled her in — that chair her only way out, she walked over the guest.
/// Such a build is refused; with the chair free it's fine (nobody picks the way out of a
/// nook one of the crew is in — `gates_in_use`).
#[test]
fn a_night_build_never_walls_the_crew_in_behind_a_seated_guest() {
    let c = content();
    let mut w = night(&c, 3);
    place(&mut w, &c, "table_round", (27, 2)).unwrap();
    place(&mut w, &c, "chair", (28, 2)).unwrap();
    let k = karolina(&w);
    w.staff[k].path.clear();
    w.staff[k].pos = grid::tile_center((28, 1));
    // the chair free: she may be walled in behind it
    let mut free = w.clone();
    assert_eq!(place(&mut free, &c, "table_round", (27, 1)), Ok(()));
    assert_eq!(free.grid.nook_gates((28, 1)), vec![(28, 2)]);
    // a guest on it: refused
    let mut n = 0;
    let gid = loop {
        if let Some(g) = w
            .guests
            .iter()
            .find(|g| g.seat.and_then(|(u, k)| guests::seat_tile(&w, u, k)) == Some((28, 2)))
        {
            break g.id;
        }
        guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, true);
        n += 1;
        assert!(n < 60, "nobody took the chair");
    };
    let g = w.guests.iter_mut().find(|g| g.id == gid).unwrap();
    g.pos = grid::tile_center((28, 2));
    g.path.clear();
    g.goal = Some((28, 2));
    g.pose = Pose::Idle;
    w.tick(&c);
    assert!(w.grid.is_taken(28, 2), "the guest sits");
    let k = karolina(&w);
    w.staff[k].path.clear();
    w.staff[k].pos = grid::tile_center((28, 1));
    assert_eq!(
        place(&mut w, &c, "table_round", (27, 1)),
        Err(CommandError::BlocksPath)
    );
}

/// Cause 7 — the "staff stands on the seat" leftover in the bar-stool row (chaos seed 2015,
/// story Carefree, night 18): a counter piece moved one row back left a pocket of staff floor
/// in the counter at (17, 10), reached only over the bar stool in front of it. With a guest
/// on that stool, idle helpers still picked "wipe the counter" in the pocket and walked over
/// the guest to get there. Pastime spots (and the idle post) now skip a nook whose way in is
/// a chair somebody sits on or is headed to.
#[test]
fn an_idle_helper_never_climbs_over_a_bar_guest_into_a_pocket_of_the_counter() {
    let c = content();
    let mut w = World::new_story(&c, Difficulty::Cozy);
    w.sys.tutorial_off = true;
    w.night = 6;
    w.begin_day(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.econ.money = 1_000_000;
    let ids: Vec<u32> = w.candidates().iter().map(|x| x.id).take(3).collect();
    for id in ids {
        w.apply(&c, Command::Hire { candidate: id }).expect("hired");
    }
    let uid = w
        .furniture
        .iter()
        .find(|p| (p.x, p.y) == (17, 10))
        .expect("a counter at (17, 10)")
        .uid;
    w.apply(
        &c,
        Command::MoveFurniture {
            uid,
            x: 17,
            y: 11,
            rot: 0,
        },
    )
    .expect("the counter piece moves a row back");
    assert!(w.grid.walkable(17, 10) && !w.grid.clear(17, 10));
    assert!(w.grid.nook_gates((17, 10)).contains(&(17, 9)), "the stool is the way in");
    w.start_night(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.skip_prep(&c);
    w.mods.push(Modifier {
        kind: ModKind::GuestRate,
        mul: 0.0,
        until: None,
        event: None,
    });
    for _ in 0..30 * TICKS_PER_MINUTE {
        w.tick(&c);
    }
    let helpers = w.staff.iter().filter(|s| !s.owner && s.on_duty()).count();
    assert!(helpers >= 1, "a helper on the floor");
    // every table taken, then a party of four on the bar stools
    for _ in 0..8 {
        guests::spawn_party(&mut w, &c, "students", 2, None, 1.0, 1.0, &[], None, true)
            .expect("spawned");
    }
    guests::spawn_party(&mut w, &c, "students", 4, None, 1.0, 1.0, &[], None, true)
        .expect("spawned");
    let seated = |w: &World| -> Vec<(i32, i32)> {
        w.guests
            .iter()
            .filter(|g| g.pose == Pose::Sit)
            .map(|g| g.tile())
            .collect()
    };
    for _ in 0..15 * TICKS_PER_MINUTE {
        if seated(&w).contains(&(17, 9)) {
            break;
        }
        w.tick(&c);
    }
    assert!(seated(&w).contains(&(17, 9)), "a guest on the stool");
    // a helper at the bar with a free moment whose post is near the pocket (the post goes
    // by the helper's place in the crew), over and over, just outside the counter
    let first = w
        .staff
        .iter()
        .position(|s| !s.owner && s.on_duty())
        .expect("a helper on the floor");
    let mut idx = first;
    while grid::manhattan(staff::idle_tile(&w, &c, idx), (17, 10)) > 3 {
        assert!(w.staff.len() < 24, "no post near the pocket");
        let mut s = w.staff[first].clone();
        s.id = w.alloc_id();
        s.pos = grid::tile_center((3, 3));
        w.staff.push(s);
        idx = w.staff.len() - 1;
    }
    w.staff[idx].duties = vec![Duty::Bar];
    let sat = seated(&w);
    let (mut picks, mut pocket) = (0, 0);
    let mut bad = Vec::new();
    for k in 0..400 {
        w.tick += 23;
        let from = [(15, 8), (18, 8), (16, 7), (20, 9)][k % 4];
        let s = &mut w.staff[idx];
        s.pos = grid::tile_center(from);
        s.path.clear();
        s.task = None;
        s.life = None;
        super::life::start(&mut w, &c, idx);
        let s = &w.staff[idx];
        let Some(l) = &s.life else { continue };
        picks += 1;
        if l.spot == (17, 10) {
            pocket += 1;
        }
        if let Some(t) = s.path.iter().find(|t| sat.contains(t)) {
            bad.push(format!("{:?} from {from:?}: over the guest at {t:?}", l.kind));
        }
    }
    assert!(picks > 100, "pastimes picked ({picks})");
    assert!(bad.is_empty(), "{} of {picks} (pocket {pocket}): {bad:?}", bad.len());
}

/// Cause 8 (chaos find, screen seed 60126, story Classic night 6): two friends on the bar
/// stools in a pocket of the bar (the stool beside them moved away, a piece behind them), a
/// stranger on the stool at the pocket's other end. When the friends left, the first one up
/// planned the way out while the walk masks still held the friend's stool as taken — a
/// stranger's chair and a friend's weighed the same, and the shorter way went over the
/// stranger. The party now stands up together before anyone plans the way out.
#[test]
fn a_party_leaving_the_bar_never_walks_over_a_stranger_on_the_next_stool() {
    let c = content();
    let mut w = night(&c, 6);
    // the stool at (17, 9) goes to the hall; (17, 8) and (18, 8) are walled off: (17, 9) and
    // the stool at (18, 9) are a pocket between the stools at (16, 9) and (19, 9)
    let i = w
        .furniture
        .iter()
        .position(|p| p.def == "stool" && (p.x, p.y) == (17, 9))
        .expect("a stool at (17, 9)");
    let d = c.furniture_def("stool").unwrap().clone();
    let old = w.furniture[i].clone();
    super::commands::occupy(&mut w, &d, &old, false);
    w.furniture[i].x = 8;
    w.furniture[i].y = 4;
    let moved = w.furniture[i].clone();
    super::commands::occupy(&mut w, &d, &moved, true);
    for t in [(17, 8), (18, 8)] {
        let k = w.grid.idx(t.0, t.1).unwrap();
        w.grid.blocked[k] = true;
    }
    w.grid.rebuild(&w.furniture, &c);
    let stool = |w: &World, t: (i32, i32)| {
        let p = w.furniture.iter().find(|p| (p.x, p.y) == t).unwrap();
        (p.uid, 0u8)
    };
    // the stranger on (16, 9), the friends on (18, 9) and (19, 9)
    let seat_on = |w: &mut World, ids: &[u32], tiles: &[(i32, i32)]| {
        for (gid, t) in ids.iter().zip(tiles) {
            let seat = stool(w, *t);
            if let Some(p) = w.furniture.iter_mut().find(|p| p.uid == seat.0) {
                p.seat_by[0] = Some(*gid);
            }
            let g = w.guests.iter_mut().find(|g| g.id == *gid).unwrap();
            g.seat = Some(seat);
            g.pos = grid::tile_center(*t);
            g.path.clear();
            g.goal = Some(*t);
            g.pose = Pose::Sit;
        }
        w.refresh_taken();
    };
    let spawn = |w: &mut World, n: u32| -> (u32, Vec<u32>) {
        let pid = guests::spawn_party(w, &c, "students", n, None, 1.0, 1.0, &[], None, true)
            .expect("spawned");
        let p = w.parties.iter().find(|p| p.id == pid).unwrap();
        (pid, p.members.clone())
    };
    let (_, stranger) = spawn(&mut w, 1);
    // their own seats first (spawn picked some), then the stools
    for g in stranger.iter() {
        let gg = w.guests.iter().find(|x| x.id == *g).unwrap();
        if let Some((u, k)) = gg.seat
            && let Some(p) = w.furniture.iter_mut().find(|p| p.uid == u)
        {
            p.seat_by[k as usize] = None;
        }
    }
    seat_on(&mut w, &stranger, &[(16, 9)]);
    let (pid, friends) = spawn(&mut w, 2);
    for g in friends.iter() {
        let gg = w.guests.iter().find(|x| x.id == *g).unwrap();
        if let Some((u, k)) = gg.seat
            && let Some(p) = w.furniture.iter_mut().find(|p| p.uid == u)
        {
            p.seat_by[k as usize] = None;
        }
    }
    seat_on(&mut w, &friends, &[(18, 9), (19, 9)]);
    assert!(w.grid.is_taken(16, 9) && w.grid.is_taken(18, 9) && w.grid.is_taken(19, 9));
    guests::finish_party(&mut w, &c, pid, guests::Exit::Normal);
    for gid in &friends {
        let g = w.guests.iter().find(|g| g.id == *gid).unwrap();
        assert!(
            !g.path.contains(&(16, 9)),
            "guest {gid} from {:?} walks over the stranger: {:?}",
            g.tile(),
            g.path
        );
    }
    // and the walk out itself never puts anyone on the stranger's stool
    for _ in 0..60 * TICKS_PER_MINUTE {
        w.tick(&c);
        let bad = super::chaos::people(&w, &c);
        assert!(bad.is_empty(), "{bad:#?}");
        if friends
            .iter()
            .all(|f| w.guests.iter().all(|g| g.id != *f || g.gone))
        {
            break;
        }
    }
}

/// Cause 9 (chaos find, screen seed 90155, story Cozy night 6): in a layout where one seat
/// was already reached only over another (so the "every seat off the chairs" rule was off), a
/// piece moved at night in front of a guest on a bar stool left her way out only over the
/// guests on the stools either side — the staff floor behind her stool isn't a guest's way —
/// and she walked out over one of them. A night build never walls a guest in behind taken
/// chairs; one elsewhere still goes.
#[test]
fn a_night_build_never_walls_a_bar_guest_in_behind_the_others() {
    let c = content();
    for open_counter in [false, true] {
        let mut w = night(&c, 6);
        // an old layout: the stool at (16, 9) is reached only over the stool at (17, 9)
        for t in [(16, 8), (15, 9)] {
            let k = w.grid.idx(t.0, t.1).unwrap();
            w.grid.blocked[k] = true;
        }
        if open_counter {
            // the counter behind the middle stool gone: the staff floor behind it is open
            let i = w
                .furniture
                .iter()
                .position(|p| (p.x, p.y) == (18, 10))
                .expect("a counter at (18, 10)");
            let d = c.furniture_def(&w.furniture[i].def).unwrap().clone();
            let old = w.furniture.remove(i);
            super::commands::occupy(&mut w, &d, &old, false);
        }
        w.grid.rebuild(&w.furniture, &c);
        assert!(!super::commands::seat_access_ok(&w, &c), "the old layout");
        if open_counter {
            assert!(w.grid.walkable(18, 10) && !w.grid.guest_ok(18, 10));
        }
        // guests on the stools (17, 9), (18, 9) and (19, 9)
        let tiles = [(17, 9), (18, 9), (19, 9)];
        let pid =
            guests::spawn_party(&mut w, &c, "students", 3, None, 1.0, 1.0, &[], None, true)
                .expect("spawned");
        let members = w.parties.iter().find(|p| p.id == pid).unwrap().members.clone();
        for gid in &members {
            let g = w.guests.iter().find(|g| g.id == *gid).unwrap();
            if let Some((u, k)) = g.seat
                && let Some(p) = w.furniture.iter_mut().find(|p| p.uid == u)
            {
                p.seat_by[k as usize] = None;
            }
        }
        for (gid, t) in members.iter().zip(tiles) {
            let p = w
                .furniture
                .iter_mut()
                .find(|p| p.def == "stool" && (p.x, p.y) == t)
                .unwrap();
            p.seat_by[0] = Some(*gid);
            let seat = (p.uid, 0u8);
            let g = w.guests.iter_mut().find(|g| g.id == *gid).unwrap();
            g.seat = Some(seat);
            g.pos = grid::tile_center(t);
            g.path.clear();
            g.goal = Some(t);
            g.pose = Pose::Sit;
        }
        w.refresh_taken();
        // a table in front of the middle guest: her only way off the stool
        assert_eq!(
            place(&mut w, &c, "table_round", (18, 8)),
            Err(CommandError::BlocksPath),
            "open counter {open_counter}"
        );
        assert!(w.grid.walkable(18, 8), "nothing put there");
        // a table out of everyone's way still goes
        assert_eq!(place(&mut w, &c, "table_round", (5, 12)), Ok(()));
    }
}

/// Cause 10 (chaos find, screen seed 90403, story Cozy night 6): Karolina carried a tray to
/// a guest on a bar stool, to the gap in the counter behind the stool. On her way the gap's
/// way in from the staff side closed (a counter moved back); her blocked walk took the same
/// spot again — now only reached over the guest — and she climbed over the stool. The tray
/// picks its spot by the guest again instead.
#[test]
fn karolinas_tray_never_goes_over_a_bar_guest_when_the_way_behind_the_bar_closes() {
    let c = content();
    let mut w = night(&c, 6);
    // the counter behind the stool at (18, 9) is gone: a gap reached from the staff floor
    let i = w
        .furniture
        .iter()
        .position(|p| (p.x, p.y) == (18, 10))
        .expect("a counter at (18, 10)");
    let d = c.furniture_def(&w.furniture[i].def).unwrap().clone();
    let old = w.furniture.remove(i);
    super::commands::occupy(&mut w, &d, &old, false);
    w.grid.rebuild(&w.furniture, &c);
    // a guest on each stool (17, 9), (18, 9), (19, 9); the one in the middle orders
    let mut leader = 0;
    for t in [(17, 9), (18, 9), (19, 9)] {
        let pid = guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, false)
            .expect("spawned");
        let gid = w.parties.iter().find(|p| p.id == pid).unwrap().members[0];
        let p = w.parties.iter_mut().find(|p| p.id == pid).unwrap();
        p.order_kind = OrderKind::Plain;
        p.wish_open = false;
        p.wishes = vec!["black_coffee".into()];
        if let Some((u, k)) = w.guests.iter().find(|g| g.id == gid).unwrap().seat
            && let Some(p) = w.furniture.iter_mut().find(|p| p.uid == u)
        {
            p.seat_by[k as usize] = None;
        }
        let stool = w
            .furniture
            .iter_mut()
            .find(|p| p.def == "stool" && (p.x, p.y) == t)
            .unwrap();
        stool.seat_by[0] = Some(gid);
        let seat = (stool.uid, 0u8);
        let g = w.guests.iter_mut().find(|g| g.id == gid).unwrap();
        g.seat = Some(seat);
        g.goal = Some(t);
        g.pos = grid::tile_center(t);
        guests::settle_now(&mut w, pid);
        if t == (18, 9) {
            leader = gid;
        }
    }
    w.refresh_taken();
    w.apply(&c, Command::PlayerTakeOrder { guest: leader }).unwrap();
    let k = karolina(&w);
    for _ in 0..1500 {
        w.tick(&c);
        if w.items.iter().any(|i| i.guest == leader) {
            break;
        }
    }
    w.apply(
        &c,
        Command::PlayerBrew {
            guest: leader,
            recipe: "r_black".into(),
            quality: 0.0,
            mode: BrewMode::Quick,
        },
    )
    .unwrap();
    // she carries it to the gap behind the stool, over the staff floor
    let mut closed = false;
    for _ in 0..3000 {
        w.tick(&c);
        let s = &w.staff[k];
        if s.carrying.is_some()
            && s.path.last() == Some(&(18, 10))
            && s.path.len() > 2
            && !s.path.iter().any(|t| w.grid.is_seat(t.0, t.1))
        {
            // …and the way in from behind the bar closes
            let b = w.grid.idx(18, 11).unwrap();
            w.grid.blocked[b] = true;
            w.grid.rebuild(&w.furniture, &c);
            closed = true;
            break;
        }
    }
    assert!(closed, "she took the tray to the gap behind the stool");
    let mut served = false;
    for _ in 0..3000 {
        w.tick(&c);
        let bad = super::chaos::people(&w, &c);
        assert!(bad.is_empty(), "{bad:#?}");
        if w
            .drain_events()
            .iter()
            .any(|e| matches!(e, SimEvent::PlayerServed { guest, .. } if *guest == leader))
        {
            served = true;
            break;
        }
    }
    assert!(served, "the coffee reached her from the hall side");
}

/// Cause 11 (chaos find, screen seed 120000): a counter was moved onto the corner of the
/// diagonal step Karolina was taking (she was still in the tile before it, off its centre);
/// the step went on through the new piece. A step that would cut through a tile that is no
/// longer walkable stops (`blocked`), and the walker plans again from where she stands.
#[test]
fn a_diagonal_step_never_cuts_through_a_piece_put_on_its_corner() {
    let c = content();
    let mut w = night(&c, 6);
    let (a, b, corner) = ((5, 12), (6, 13), (6, 12));
    for t in [a, b, corner, (5, 13)] {
        assert!(w.grid.walkable(t.0, t.1), "{t:?} open floor");
    }
    // she is in `a`, near its upper right corner, heading for `b`'s centre
    let mut pos = (5.95 * TILE, 12.2 * TILE);
    assert_eq!(grid::px_to_tile(pos), a);
    let k = w.grid.idx(corner.0, corner.1).unwrap();
    w.grid.blocked[k] = true;
    w.grid.rebuild(&w.furniture, &c);
    let mut path = vec![b];
    let mut blocked = false;
    for _ in 0..200 {
        let (_, arrived, stop) = guests::step_along(&w.grid, &mut pos, &mut path, 0.05, false);
        assert_ne!(grid::px_to_tile(pos), corner, "walked into the piece");
        if stop {
            blocked = true;
            break;
        }
        if arrived {
            break;
        }
    }
    assert!(blocked, "the step stops at the corner");
    // planned again from her tile, the way round the corner is clean
    let way = grid::find_path(&w.grid, a, b, false).expect("a way");
    let mut path = way;
    for _ in 0..400 {
        let (_, arrived, stop) = guests::step_along(&w.grid, &mut pos, &mut path, 0.05, false);
        assert!(!stop, "the new way is clear");
        assert_ne!(grid::px_to_tile(pos), corner, "walked into the piece");
        if arrived {
            break;
        }
    }
    assert_eq!(grid::px_to_tile(pos), b);
}

/// Cause 12 (chaos find, screen seed 120250): a scene left Mirek on a tile walled in by a
/// table, the register and the wall; the hand-off kept him there (any walkable tile was
/// fine for a guest with a goal) and he stood there with no way to his seat until the stuck
/// safety moved him. The hand-off picks the nearest tile the guests' floor goes on from.
#[test]
fn a_scene_never_hands_a_regular_off_onto_a_walled_in_tile() {
    let c = content();
    let mut w = night(&c, 6);
    let pid = guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, false)
        .expect("spawned");
    w.parties.iter_mut().find(|p| p.id == pid).unwrap().regular = Some("mirek".into());
    let gid = w.parties.iter().find(|p| p.id == pid).unwrap().members[0];
    assert!(w.guests.iter().find(|g| g.id == gid).unwrap().goal.is_some());
    // a floor tile in the hall, walled in all round
    let spot = (5, 12);
    for t in [(4, 12), (6, 12), (5, 11), (5, 13)] {
        let k = w.grid.idx(t.0, t.1).unwrap();
        w.grid.blocked[k] = true;
    }
    w.grid.rebuild(&w.furniture, &c);
    assert!(w.grid.walkable(spot.0, spot.1));
    guests::scene_handoff(&mut w, "mirek", spot);
    let g = w.guests.iter().find(|g| g.id == gid).unwrap();
    assert_ne!(g.tile(), spot, "left in the walled-in spot");
    assert!(!g.path.is_empty(), "on his way to his seat");
    // and a free spot is kept as it is
    let open = (9, 12);
    guests::scene_handoff(&mut w, "mirek", open);
    let g = w.guests.iter().find(|g| g.id == gid).unwrap();
    assert_eq!(g.tile(), open);
}

#[test]
fn the_helper_never_mops_her_way_over_a_seated_guest() {
    let c = content();
    let mut w = night(&c, 3);
    place(&mut w, &c, "table_round", (27, 1)).unwrap();
    place(&mut w, &c, "table_round", (27, 2)).unwrap();
    place(&mut w, &c, "chair", (28, 2)).unwrap();
    let k = karolina(&w);
    let me = w.staff[k].id;
    let open_floor = w.grid.entrance();
    // the nook is fine to mop while its chair is free
    assert_eq!(
        staff::pick_blot(&w, &[open_floor, (28, 1)], (20, 8), me),
        Some((28, 1))
    );
    let mut n = 0;
    while !w
        .guests
        .iter()
        .filter_map(|g| g.seat)
        .any(|(u, k)| guests::seat_tile(&w, u, k) == Some((28, 2)))
    {
        guests::spawn_party(&mut w, &c, "students", 1, None, 1.0, 1.0, &[], None, true);
        n += 1;
        assert!(n < 40, "nobody took the chair");
    }
    assert_eq!(
        staff::pick_blot(&w, &[open_floor, (28, 1)], (20, 8), me),
        Some(open_floor),
        "she went for the blot behind the guest's chair"
    );
    assert_eq!(staff::pick_blot(&w, &[(28, 1)], (20, 8), me), None);
}
