//! 0.3.1 play-test fixes: the house-drink board stands by the door (grandma's café, other
//! layouts, old saves), the player-bot's house drink is a cup that makes sense, and Lida's
//! radio plays the café's records once the jukebox is sold (the picker, E beside it, the
//! walk there).

use super::grid::{self, TileKind};
use super::steer;
use super::*;
use crate::content::Content;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

fn door_tiles(g: &grid::Grid) -> Vec<(i32, i32)> {
    g.door_tiles()
}

/// The board's tile is free hall floor right beside the doorway — never the door, never the
/// floor straight inside it — and taking it out of the floor cuts nothing off.
fn assert_by_the_door(g: &grid::Grid, t: (i32, i32), why: &str) {
    let doors = door_tiles(g);
    assert!(g.is_indoor_floor(t.0, t.1), "{why}: {t:?} is floor");
    assert!(g.object_at(t.0, t.1).is_none(), "{why}: {t:?} is free");
    assert!(g.reached(t.0, t.1) && g.guest_ok(t.0, t.1), "{why}: {t:?}");
    assert!(!doors.contains(&t), "{why}: not on the door");
    let doorway: Vec<(i32, i32)> = doors
        .iter()
        .flat_map(|&(x, y)| [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)])
        .filter(|n| g.is_indoor_floor(n.0, n.1))
        .collect();
    assert!(!doorway.contains(&t), "{why}: {t:?} blocks the doorway");
    assert!(
        doors.iter().any(|d| grid::chebyshev(*d, t) <= 2),
        "{why}: {t:?} is by the door {doors:?}"
    );
    // walkable around it: every floor tile reached from the door stays reached without it
    let reach = |without: Option<(i32, i32)>| {
        let mut seen = vec![false; g.tiles.len()];
        let start = doorway[0];
        let mut stack = vec![start];
        seen[g.idx(start.0, start.1).unwrap()] = true;
        while let Some((x, y)) = stack.pop() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = (x + dx, y + dy);
                if Some(n) == without {
                    continue;
                }
                if let Some(i) = g.idx(n.0, n.1)
                    && !seen[i]
                    && g.walkable(n.0, n.1)
                {
                    seen[i] = true;
                    stack.push(n);
                }
            }
        }
        seen.iter().filter(|s| **s).count()
    };
    assert_eq!(reach(Some(t)), reach(None) - 1, "{why}: {t:?} is a choke");
}

fn layout(c: &Content, text: &str) -> grid::Grid {
    let mut next = 1;
    let (mut g, f) = grid::parse_layout(text, c, &mut next);
    g.rebuild(&f, c);
    g
}

// ---------------------------------------------------------------------------------------------
// The board by the door
// ---------------------------------------------------------------------------------------------

#[test]
fn grandmas_board_stands_beside_the_door_not_mid_floor() {
    let c = content();
    let w = World::new_story(&c, Difficulty::Cozy);
    let t = w.signature_board_tile(&c).expect("room by the door");
    assert_by_the_door(&w.grid, t, "grandma's café");
    // the door is the two tiles in the back wall (x 22–23): the board leans on the back wall
    // beside the doorway, off the register line
    assert_eq!(t.1, 1, "{t:?}");
    assert!(
        (20..=25).contains(&t.0) && !(22..=23).contains(&t.0),
        "{t:?}"
    );
    assert!(
        w.grid
            .tile(t.0, t.1 - 1)
            .is_some_and(|i| matches!(i.kind, TileKind::Wall | TileKind::Window)),
        "against the wall"
    );
    let line: Vec<(i32, i32)> = super::guests::registers(&w, &c)
        .into_iter()
        .flat_map(|(u, _)| super::guests::queue_slots(&w, &c, u))
        .collect();
    assert!(!line.contains(&t));
}

#[test]
fn other_layouts_get_a_free_tile_by_their_own_door() {
    let c = content();
    let cases = [
        // the door at the right of the front wall
        (
            "door right",
            "##########\n#........#\n#..hTh...#\n#........#\n#........#\n######DD##\n==========\n==========",
        ),
        // the door in the middle, a plant on one side of it
        (
            "door middle, a plant beside it",
            "##########\n#........#\n#..hTh...#\n#........#\n#..p.....#\n###DD#####\n==========\n==========",
        ),
        // the door in a corner pocket: the tile beside the doorway is the only way on
        (
            "a narrow way in",
            "##########\n#........#\n#........#\n#........#\n##.#######\n##D#######\n==========\n==========",
        ),
        // a one-tile door in the side wall, the street to the left
        (
            "side door",
            "=##########\n=#........#\n=D........#\n=#........#\n=#..hTh...#\n=##########",
        ),
    ];
    for (why, text) in cases {
        let g = layout(&c, text);
        let t = signature::board_tile(&g, &[]).unwrap_or_else(|| panic!("{why}: a tile"));
        assert_by_the_door(&g, t, why);
    }
    // a register line running past the door: the board keeps off it
    let g = layout(&c, cases[0].1);
    let first = signature::board_tile(&g, &[]).unwrap();
    let other = signature::board_tile(&g, &[first]).expect("another spot");
    assert_ne!(other, first);
    assert_by_the_door(&g, other, "off the line");
    // nothing free by the door: no tile (the game keeps it by the counter)
    let g = layout(&c, "#####\n#ppp#\n#p.p#\n##D##\n=====");
    assert_eq!(signature::board_tile(&g, &[]), None);
}

#[test]
fn a_piece_built_where_the_board_stood_moves_it_along() {
    let c = content();
    let mut w = World::new_sandbox(&c, SandboxSetup::default());
    let t = w.signature_board_tile(&c).expect("a tile");
    assert_by_the_door(&w.grid, t, "sandbox");
    w.econ.money = 1_000_000;
    w.apply(
        &c,
        Command::PlaceFurniture {
            def: "plant_tall".into(),
            x: t.0,
            y: t.1,
            rot: 0,
        },
    )
    .expect("a plant where the board stood");
    let moved = w.signature_board_tile(&c).expect("another tile");
    assert_ne!(moved, t);
    assert_by_the_door(&w.grid, moved, "after the plant");
}

#[test]
fn an_old_save_shows_the_board_by_the_door() {
    let c = content();
    // a save from before the board moved (it never kept a place of its own)
    let mut w = World::load_from_str(include_str!("testdata/save_v1_story_day3.ron"))
        .expect("old save loads");
    w.rebuild_caches(&c);
    let t = w.signature_board_tile(&c).expect("a tile");
    assert_by_the_door(&w.grid, t, "old save");
    // and a drink chalked, saved and loaded again keeps it there
    let mut w = World::new_story(&c, Difficulty::Cozy);
    w.night = 7;
    w.begin_day(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.sig.drink = None;
    for seed in 0..12 {
        bot::signature_day(&mut w, &c, seed);
    }
    assert!(w.signature().is_some());
    let mut back = World::load_from_str(&w.save_to_string().unwrap()).unwrap();
    back.rebuild_caches(&c);
    assert_eq!(back.signature_board_tile(&c), w.signature_board_tile(&c));
}

// ---------------------------------------------------------------------------------------------
// The player-bot's house drink (dev jumps, fast-forwards)
// ---------------------------------------------------------------------------------------------

#[test]
fn the_bots_house_drink_is_a_cup_that_makes_sense() {
    let c = content();
    let others: Vec<&str> = signature::data()
        .bases
        .iter()
        .map(|b| b.ingredient.as_str())
        .collect();
    let mut made = 0;
    for seed in 0..12u64 {
        let mut w = World::new_story(&c, Difficulty::Cozy);
        w.night = 8;
        w.begin_day(&c);
        bot::finish_cutscenes(&mut w, &c);
        w.sig.drink = None;
        bot::signature_day(&mut w, &c, seed);
        let Some(d) = w.signature() else { continue };
        made += 1;
        // no other base's jar in the cup (the play-test's "linden tea — espresso, milk")
        for j in &d.jars {
            assert!(
                !others.contains(&j.as_str()),
                "seed {seed}: {} with {j}",
                d.base
            );
        }
        // a name idea the game can show in any language
        assert_eq!(d.name, "Holešovická noc");
    }
    assert!(made >= 4, "the bot made a drink on {made} of 12 seeds");
}

/// QA 2026-12-20: a Sandbox café's bot-made house drink (dev jumps, `SHIFTELLA_SCENE=sandbox`
/// shots) was «Holešovice Night» on the board of a café that isn't at Holešovice; it takes the
/// Sandbox's own name idea, like the compose card offers there.
#[test]
fn the_bots_sandbox_house_drink_is_not_named_after_holesovice() {
    let c = content();
    let mut made = 0;
    for seed in 0..12u64 {
        let mut w = World::new_sandbox(
            &c,
            SandboxSetup {
                seed,
                ..Default::default()
            },
        );
        w.night = 8;
        w.begin_day(&c);
        bot::finish_cutscenes(&mut w, &c);
        w.sig.drink = None;
        bot::signature_day(&mut w, &c, seed);
        let Some(d) = w.signature() else { continue };
        made += 1;
        assert_eq!(d.name, "Noc na peróně", "seed {seed}");
    }
    assert!(made >= 4, "the bot made a drink on {made} of 12 seeds");
}

// ---------------------------------------------------------------------------------------------
// Lida's radio plays the records
// ---------------------------------------------------------------------------------------------

/// Night 9 of a story café where the jukebox was sold for Lida's radio (Mirek's wish).
fn radio_night(c: &Content) -> (World, u32) {
    let mut w = World::new_story(c, Difficulty::Cozy);
    w.sys.tutorial_off = true;
    w.night = 9;
    w.begin_day(c);
    bot::finish_cutscenes(&mut w, c);
    w.econ.money = 1_000_000;
    let juke = super::music::jukebox(&w).expect("grandma's jukebox");
    w.apply(c, Command::RemoveFurniture { uid: juke })
        .expect("sold");
    assert!(super::music::jukebox(&w).is_none());
    let spot = (1..w.grid.height - 3)
        .flat_map(|y| (1..w.grid.width - 1).map(move |x| (x, y)))
        .find(|&(x, y)| {
            let mut probe = w.clone();
            probe
                .apply(
                    c,
                    Command::PlaceFurniture {
                        def: "radio".into(),
                        x,
                        y,
                        rot: 0,
                    },
                )
                .is_ok()
        })
        .expect("room for the radio");
    w.apply(
        c,
        Command::PlaceFurniture {
            def: "radio".into(),
            x: spot.0,
            y: spot.1,
            rot: 0,
        },
    )
    .expect("the radio bought");
    let radio = w
        .furniture
        .iter()
        .find(|p| p.def == "radio")
        .map(|p| p.uid)
        .unwrap();
    (w, radio)
}

#[test]
fn with_only_the_radio_the_records_still_play() {
    let c = content();
    let (mut w, radio) = radio_night(&c);
    assert_eq!(
        w.record_player(),
        Some(radio),
        "the radio plays the records"
    );
    // by day: tonight's opening record
    w.apply(
        &c,
        Command::PlayRecord {
            id: Some("rec_prague_swing".into()),
            repeat: true,
        },
    )
    .expect("the radio takes a record");
    w.start_night(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.skip_prep(&c);
    assert_eq!(
        w.music_track(&c).map(|t| t.0),
        Some("jukebox_prague_swing".into())
    );
    assert!(w.furniture_by_uid(radio).unwrap().on, "the radio is on");
    // at night Karolina walks to the radio and puts another on
    w.drain_events();
    w.apply(
        &c,
        Command::PlayRecord {
            id: Some("rec_piano_trio".into()),
            repeat: false,
        },
    )
    .expect("queued at the radio");
    let mut changed = false;
    for _ in 0..900 {
        w.tick(&c);
        bot::finish_cutscenes(&mut w, &c);
        if w.drain_events().iter().any(|e| {
            matches!(e, SimEvent::RecordChanged { record: Some(r), .. } if r == "rec_piano_trio")
        }) {
            changed = true;
            break;
        }
    }
    assert!(changed, "the record changed at the radio");
    let k = w.karolina().unwrap().tile();
    let p = w.furniture_by_uid(radio).unwrap();
    assert!(
        grid::chebyshev(k, (p.x, p.y)) <= 1,
        "she stands by the radio: {k:?} vs {:?}",
        (p.x, p.y)
    );
}

#[test]
fn e_beside_the_radio_offers_the_records() {
    let c = content();
    let (mut w, radio) = radio_night(&c);
    w.start_night(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.skip_prep(&c);
    w.mods.push(Modifier {
        kind: ModKind::GuestRate,
        mul: 0.0,
        until: None,
        event: None,
    });
    let p = w.furniture_by_uid(radio).unwrap().clone();
    let i = w.staff.iter().position(|s| s.owner).unwrap();
    let (spot, dir) = [(0i8, 1i8), (0, -1), (1, 0), (-1, 0)]
        .into_iter()
        .map(|d| ((p.x - d.0 as i32, p.y - d.1 as i32), d))
        .find(|(t, _)| steer::passable(&w, i, *t))
        .expect("room beside the radio");
    w.staff[i].pos = grid::tile_center(spot);
    w.staff[i].path.clear();
    w.staff[i].facing = Facing::from_delta(dir.0 as f32, dir.1 as f32);
    let n = w
        .nearby_all(&c)
        .into_iter()
        .find(|n| matches!(n.kind, NearKind::Records { .. }))
        .expect("E offers the records");
    assert_eq!(n.kind, NearKind::Records { jukebox: radio });
    assert_eq!(n.label, "walk.do.records");
    // and the record picked there plays (no "no jukebox" refusal)
    w.apply(
        &c,
        Command::PlayRecord {
            id: None,
            repeat: true,
        },
    )
    .expect("the house playlist from the radio");
}

#[test]
fn with_no_record_player_at_all_the_refusal_says_so() {
    let c = content();
    let (mut w, radio) = radio_night(&c);
    w.apply(&c, Command::RemoveFurniture { uid: radio })
        .expect("sold too");
    assert_eq!(w.record_player(), None);
    assert_eq!(
        w.apply(
            &c,
            Command::PlayRecord {
                id: None,
                repeat: true,
            },
        ),
        Err(CommandError::NoJukebox)
    );
}
