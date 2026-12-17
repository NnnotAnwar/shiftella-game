//! 0.3.11 decor pieces (`sim::decor`, `furniture.ron` → `perks` / `unlock_when`): the
//! catalogue loads, unlocks are paced over the 30 nights, placement keeps the doorway free,
//! the perks are small, capped and conditional, the cat sleeps on the radiator, and saves
//! (new and old) load.

use super::*;
use crate::content::Content;
use crate::content::Weather;
use crate::content::build::{DecorPerk, PERK_COZY_MAX, PERK_PATIENCE_MAX};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

const NEW: [&str; 11] = [
    "umbrella_stand",
    "hanging_plants",
    "newspaper_stand",
    "waiting_bench",
    "station_clock",
    "radiator_bed",
    "board_games",
    "czech_poster",
    "fish_tank",
    "upright_piano",
    "tiny_tree",
];

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

/// The day of story night `n` (cutscenes done, money for building).
fn day(c: &Content, n: u32) -> World {
    let mut w = World::new_story(c, Difficulty::Cozy);
    w.sys.tutorial_off = true;
    if n > 1 {
        w.night = n;
        w.begin_day(c);
    }
    bot::finish_cutscenes(&mut w, c);
    w.econ.money = 100_000;
    w.drain_events();
    w
}

fn place(
    w: &mut World,
    c: &Content,
    def: &str,
    x: i32,
    y: i32,
    rot: u8,
) -> Result<(), CommandError> {
    w.apply(
        c,
        Command::PlaceFurniture {
            def: def.into(),
            x,
            y,
            rot,
        },
    )
    .map(|_| ())
}

fn unlocked(w: &World, c: &Content, id: &str) -> bool {
    commands::furniture_unlocked(w, c.furniture_def(id).unwrap())
}

/// A free spot for a 1×1 piece in the hall, away from the door (row 4 onwards).
fn free_spot(w: &World, c: &Content, def: &str) -> (i32, i32) {
    let d = c.furniture_def(def).unwrap();
    for y in 4..w.grid.height {
        for x in 1..w.grid.width {
            if w.grid.room(x, y) == grid::Room::Hall
                && grid::can_place(&w.grid, d, x, y, 0, None).is_ok()
            {
                return (x, y);
            }
        }
    }
    panic!("no room for {def}");
}

#[test]
fn catalogue_loads_and_validates() {
    let c = content();
    let i18n = crate::i18n::I18n::load(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/i18n"))
        .unwrap_or_else(|e| panic!("{e}"));
    c.validate(&i18n).unwrap_or_else(|e| panic!("{e:#?}"));
    for id in NEW {
        let d = c
            .furniture_def(id)
            .unwrap_or_else(|| panic!("{id} missing"));
        assert!(
            crate::content::defs::SPRITES.contains(&d.sprite.as_str()),
            "{id}: sprite"
        );
        assert!(
            crate::render::FURNITURE_IDS.contains(&d.sprite.as_str()),
            "{id}: drawn"
        );
        for lang in crate::i18n::Lang::ALL {
            for key in [d.name_key(), d.desc_key()] {
                assert!(i18n.has(lang, &key), "{key} in {lang:?}");
            }
            if !d.unlock_when.is_empty() {
                assert!(i18n.has(lang, &d.lock_key()), "{id} lock hint in {lang:?}");
            }
            for p in &d.perks {
                assert!(i18n.has(lang, &p.tip_key()), "{} in {lang:?}", p.tip_key());
            }
        }
        // small effects only
        for p in &d.perks {
            match p {
                DecorPerk::Cozy { add, .. } => assert!(*add <= 2.0, "{id}"),
                DecorPerk::Patience { mul, .. } => assert!(*mul <= 1.15, "{id}"),
                DecorPerk::Satisfaction { add, .. } => assert!(*add <= 3.0, "{id}"),
                _ => {}
            }
        }
    }
    // grandma's café never has them: a new game plays exactly as before
    let w = World::new_story(&c, Difficulty::Cozy);
    assert!(!w.furniture.iter().any(|p| NEW.contains(&p.def.as_str())));
}

#[test]
fn unlocks_are_paced_over_the_story() {
    let c = content();
    // night 1: the cheap little things only
    let w = day(&c, 1);
    let open: Vec<&str> = NEW
        .iter()
        .copied()
        .filter(|id| unlocked(&w, &c, id))
        .collect();
    assert_eq!(open, ["umbrella_stand", "hanging_plants"]);
    // by night: 3 newspapers, 5 the bench, 8 the clock, 10 the radiator
    for (n, id) in [
        (3, "newspaper_stand"),
        (5, "waiting_bench"),
        (8, "station_clock"),
        (10, "radiator_bed"),
    ] {
        assert!(!unlocked(&day(&c, n - 1), &c, id), "{id} before {n}");
        assert!(unlocked(&day(&c, n), &c, id), "{id} on {n}");
    }
    // the rest wait for reputation, a restoration, a late night or the season
    let w = day(&c, 12);
    for id in [
        "board_games",
        "czech_poster",
        "fish_tank",
        "upright_piano",
        "tiny_tree",
    ] {
        assert!(!unlocked(&w, &c, id), "{id} too early");
    }
}

#[test]
fn reputation_and_restoration_unlock_for_good_with_one_toast() {
    let c = content();
    let mut w = day(&c, 6);
    w.debug_set_reputation(45.0); // 2.25 ★: the board games (2 ★), not the fish tank (3 ★)
    w.debug_restore(&c, "photos", true, true);
    let mut ev = Vec::new();
    decor::check_unlocks(&mut w, &c);
    ev.extend(w.drain_events());
    let got: Vec<String> = ev
        .iter()
        .filter_map(|e| match e {
            SimEvent::FurnitureUnlocked(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert!(got.contains(&"board_games".to_string()), "{got:?}");
    assert!(got.contains(&"czech_poster".to_string()), "{got:?}");
    assert!(!got.contains(&"fish_tank".to_string()));
    assert!(unlocked(&w, &c, "board_games"));
    // a second check toasts nothing; losing reputation keeps the piece
    decor::check_unlocks(&mut w, &c);
    assert!(
        !w.drain_events()
            .iter()
            .any(|e| matches!(e, SimEvent::FurnitureUnlocked(_)))
    );
    w.debug_set_reputation(5.0);
    decor::check_unlocks(&mut w, &c);
    assert!(unlocked(&w, &c, "board_games"));
    // the piano: the jukebox restored
    w.debug_restore(&c, "jukebox", true, true);
    decor::check_unlocks(&mut w, &c);
    assert!(unlocked(&w, &c, "upright_piano"));
}

#[test]
fn the_tiny_tree_comes_with_advent() {
    let c = content();
    let w = day(&c, 20);
    assert!(!unlocked(&w, &c, "tiny_tree"));
    // the day start of night 21 (advent) unlocks it
    let w = day(&c, 21);
    assert!(unlocked(&w, &c, "tiny_tree"));
    assert!(unlocked(&w, &c, "czech_poster"), "night 16+");
}

#[test]
fn placement_keeps_the_doorway_free() {
    let c = content();
    let mut w = day(&c, 12);
    let doors = w.grid.door_tiles();
    assert!(!doors.is_empty());
    let inside: Vec<(i32, i32)> = (0..w.grid.width)
        .flat_map(|x| (0..w.grid.height).map(move |y| (x, y)))
        .filter(|t| w.grid.inside_door(*t))
        .collect();
    assert!(!inside.is_empty());
    for t in &inside {
        for def in ["umbrella_stand", "station_clock", "plant_small"] {
            if c.furniture_def(def).is_none() {
                continue;
            }
            assert_eq!(
                place(&mut w, &c, def, t.0, t.1, 0),
                Err(CommandError::BlocksPath),
                "{def} at {t:?}"
            );
        }
    }
    // beside the doorway is fine for the umbrella stand, and its perk counts there
    let (dx, dy) = inside[0];
    let spot = [
        (dx - 1, dy),
        (dx + 1, dy),
        (dx - 2, dy),
        (dx + 2, dy),
        (dx, dy + 1),
    ]
    .into_iter()
    .find(|&(x, y)| {
        !w.grid.inside_door((x, y)) && place(&mut w, &c, "umbrella_stand", x, y, 0).is_ok()
    });
    assert!(spot.is_some(), "the umbrella stand fits beside the door");
}

#[test]
fn hanging_plants_hang_over_the_tables() {
    let c = content();
    let mut w = day(&c, 2);
    let d = c.furniture_def("hanging_plants").unwrap();
    assert!(grid::is_rug_layer(d), "shares tiles like a pendant lamp");
    // over a table or a chair (with no lamp hanging there already): allowed
    let under: Vec<(i32, i32)> = w
        .furniture
        .iter()
        .filter(|p| {
            c.furniture_def(&p.def)
                .is_some_and(|d| d.tags.iter().any(|t| t == "table" || t == "seat"))
        })
        .map(|p| (p.x, p.y))
        .collect();
    let spot = under
        .iter()
        .find(|t| grid::can_place(&w.grid, d, t.0, t.1, 0, None).is_ok())
        .copied()
        .expect("a table or chair without a lamp over it");
    place(&mut w, &c, "hanging_plants", spot.0, spot.1, 0).unwrap();
    // but not under a lamp that already hangs there
    assert_eq!(
        place(&mut w, &c, "hanging_plants", spot.0, spot.1, 0),
        Err(CommandError::Occupied)
    );
}

#[test]
fn seats_and_paths_are_respected() {
    let c = content();
    let mut w = day(&c, 6);
    // not on a table
    let table = w
        .furniture
        .iter()
        .find(|p| {
            c.furniture_def(&p.def)
                .is_some_and(|d| d.tags.iter().any(|t| t == "table"))
        })
        .map(|p| (p.x, p.y))
        .unwrap();
    assert!(place(&mut w, &c, "newspaper_stand", table.0, table.1, 0).is_err());
    // the bench in all four facings somewhere free
    for rot in 0..4u8 {
        let mut w = day(&c, 6);
        let d = c.furniture_def("waiting_bench").unwrap();
        let mut ok = false;
        'find: for y in 4..w.grid.height {
            for x in 1..w.grid.width {
                if grid::can_place(&w.grid, d, x, y, rot, None).is_ok() {
                    place(&mut w, &c, "waiting_bench", x, y, rot).unwrap();
                    ok = true;
                    break 'find;
                }
            }
        }
        assert!(ok, "bench rot {rot}");
    }
}

#[test]
fn umbrella_stand_warms_only_wet_nights_by_the_door() {
    let c = content();
    let mut w = day(&c, 2);
    // far from the door: never
    let far = free_spot(&w, &c, "umbrella_stand");
    place(&mut w, &c, "umbrella_stand", far.0, far.1, 0).unwrap();
    w.weather = Weather::Rain;
    assert_eq!(decor::coziness_bonus(&w, &c), 0.0);
    // by the door: on a wet night, not on a clear one
    let (dx, dy) = w.grid.entrance();
    let near = [
        (dx - 1, dy),
        (dx + 1, dy),
        (dx - 1, dy + 1),
        (dx + 1, dy + 1),
    ]
    .into_iter()
    .find(|&(x, y)| place(&mut w, &c, "umbrella_stand", x, y, 0).is_ok())
    .expect("a tile beside the doorway");
    let _ = near;
    assert_eq!(decor::coziness_bonus(&w, &c), 1.5);
    w.weather = Weather::Clear;
    assert_eq!(decor::coziness_bonus(&w, &c), 0.0);
    w.weather = Weather::Snow;
    assert_eq!(decor::coziness_bonus(&w, &c), 1.5);
    // the render sees it dripping
    let views = w.furniture_views(&c);
    let stands: Vec<bool> = w
        .furniture
        .iter()
        .filter(|p| p.def == "umbrella_stand")
        .map(|p| views.iter().find(|v| v.uid == p.uid).unwrap().active)
        .collect();
    assert_eq!(stands.iter().filter(|a| **a).count(), 1, "{stands:?}");
}

#[test]
fn perks_count_once_per_kind_and_are_capped() {
    let c = content();
    let mut w = day(&c, 22); // advent, frost behind: the tree and the radiator both work
    for id in ["tiny_tree", "radiator_bed", "umbrella_stand"] {
        w.story.unlocked_furniture.insert(id.into());
    }
    for _ in 0..2 {
        for id in ["tiny_tree", "radiator_bed"] {
            let (x, y) = free_spot(&w, &c, id);
            place(&mut w, &c, id, x, y, 0).unwrap();
        }
    }
    assert_eq!(
        decor::coziness_bonus(&w, &c),
        4.0,
        "2 + 2, the copies add nothing"
    );
    assert!(decor::coziness_bonus(&w, &c) <= PERK_COZY_MAX);
    // patience: the newspaper stand for one guest, nobody else
    let (x, y) = free_spot(&w, &c, "newspaper_stand");
    place(&mut w, &c, "newspaper_stand", x, y, 0).unwrap();
    assert!((decor::patience_mul(&w, &c, "students", 1) - 1.15).abs() < 1e-4);
    assert_eq!(decor::patience_mul(&w, &c, "students", 2), 1.0);
    let (x, y) = free_spot(&w, &c, "waiting_bench");
    let _ = place(&mut w, &c, "waiting_bench", x, y, 0);
    assert!(decor::patience_mul(&w, &c, "travelers", 1) <= PERK_PATIENCE_MAX);
}

#[test]
fn the_cat_sleeps_on_the_radiator() {
    let c = content();
    let mut w = day(&c, 12);
    assert_eq!(decor::cat_bed(&w, &c), None);
    let (x, y) = free_spot(&w, &c, "radiator_bed");
    place(&mut w, &c, "radiator_bed", x, y, 0).unwrap();
    assert_eq!(decor::cat_bed(&w, &c), Some((x, y)));
    // the sleeping spot is the bed: a cat that's in tonight lies there
    w.start_night(&c);
    bot::finish_cutscenes(&mut w, &c);
    for _ in 0..600 {
        w.tick(&c);
        bot::finish_cutscenes(&mut w, &c);
        if let Some(v) = moments::cat_view(&w, &c)
            && v.perch == "radiator_bed"
        {
            assert_eq!(v.tile, (x, y));
            return;
        }
    }
    // (the cat may not visit every night; then its sleeping spot still points at the bed)
    assert_eq!(cat::sleep_spot(&w, &c, false), Some((x, y)));
}

#[test]
fn saves_round_trip_with_the_new_pieces() {
    let c = content();
    let mut w = day(&c, 12);
    w.debug_decorate(&c);
    let n = w
        .furniture
        .iter()
        .filter(|p| NEW.contains(&p.def.as_str()))
        .count();
    assert!(n >= 10, "{n} placed");
    let text = w.save_to_string().unwrap();
    let mut back = World::load_from_str(&text).unwrap();
    back.rebuild_caches(&c);
    assert_eq!(back.furniture.len(), w.furniture.len());
    assert_eq!(back.story.unlocked_furniture, w.story.unlocked_furniture);
    assert_eq!(
        decor::coziness_bonus(&back, &c),
        decor::coziness_bonus(&w, &c)
    );
    back.start_night(&c);
    for _ in 0..200 {
        back.tick(&c);
        bot::finish_cutscenes(&mut back, &c);
    }
}

#[test]
fn old_saves_load_and_play_without_decor() {
    let c = content();
    for text in [
        include_str!("testdata/save_v1_story_day3.ron"),
        include_str!("testdata/save_v1_sandbox_night.ron"),
    ] {
        let mut w = World::load_from_str(text).unwrap();
        w.rebuild_caches(&c);
        assert_eq!(decor::coziness_bonus(&w, &c), 0.0);
        assert_eq!(decor::cat_bed(&w, &c), None);
        for _ in 0..100 {
            w.tick(&c);
        }
        // the night-gated pieces still show by the old rule
        assert!(unlocked(&w, &c, "umbrella_stand"));
    }
}
