//! The café's door (0.3.11): in the back wall, facing the sidewalk, the road and the platform,
//! so people off a train walk straight across and in. Old saves keep their door in the front
//! wall with the street below — both must play the same way: people come and go only through
//! the door, never through a wall.

use std::collections::HashMap;

use super::grid::{self, Floor, TileKind};
use super::*;
use crate::content::Content;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

/// Where each guest of a night was first and last seen, and whether anyone ever stood in a
/// wall or a window.
#[derive(Default)]
struct Watch {
    first: HashMap<u32, (i32, i32)>,
    last: HashMap<u32, (i32, i32)>,
    in_wall: Vec<(u32, (i32, i32))>,
}

fn play_watched(w: &mut World, c: &Content, seed: u64) -> Watch {
    let mut bot = bot::PlayerBot::new(bot::BotConfig {
        seed,
        ..Default::default()
    });
    let mut seen = Watch::default();
    bot.run_night_watched(w, c, |w| {
        for g in w.guests() {
            let t = g.tile();
            seen.first.entry(g.id).or_insert(t);
            seen.last.insert(g.id, t);
            if w.grid
                .tile(t.0, t.1)
                .is_some_and(|i| matches!(i.kind, TileKind::Wall | TileKind::Window))
            {
                seen.in_wall.push((g.id, t));
            }
        }
    });
    seen
}

#[test]
fn the_new_cafe_has_its_door_in_the_back_wall_facing_the_platform() {
    let c = content();
    let w = World::new_story(&c, Difficulty::Cozy);
    let g = &w.grid;
    // the café frame keeps rows 0..16 (every cutscene spot, grandma's pieces); the outside is
    // above it
    assert!(g.y0 < 0);
    assert_eq!(g.cafe_rows(), 0..16);
    let doors = g.door_tiles();
    assert_eq!(doors, vec![(22, 0), (23, 0)]);
    for d in &doors {
        assert_eq!(
            g.door_out_dir(*d),
            Some((0, -1)),
            "{d:?} opens to the street above"
        );
    }
    let e = g.entrance();
    assert!(
        e.1 == 1 && (22..=23).contains(&e.0),
        "inside the door: {e:?}"
    );
    // outside it, in order: the sidewalk, the road, the platform
    let floor = |y: i32| g.tile(22, y).map(|t| (t.kind, t.floor));
    assert_eq!(
        floor(-1),
        Some((TileKind::Street, Floor::Pavement)),
        "the doorway"
    );
    assert_eq!(floor(-2), Some((TileKind::Street, Floor::Pavement)));
    assert!(g.street_row() < 0, "passers-by walk the sidewalk above");
    assert_eq!(floor(g.y0), Some((TileKind::Street, Floor::Platform)));
    assert!(!g.platform_tiles().is_empty());
    assert!((g.y0..0).any(|y| floor(y) == Some((TileKind::Street, Floor::Road))));
    // the back wall beside the doorway stays a wall (no way in but the door)
    for x in 0..g.width {
        if (22..=23).contains(&x) {
            continue;
        }
        assert!(!g.walkable(x, 0), "back wall at {x}");
        assert!(!g.walkable(x, -1), "back wall's thickness at {x}");
    }
    // the front wall is a wall now, all of it
    for x in 0..g.width {
        assert!(!g.walkable(x, 15), "front wall at {x}");
    }
    // from the platform to every seat, through the door
    let from = g.platform_tiles()[0];
    for s in guests::seats(&w, &c) {
        assert!(
            grid::find_path(g, from, s.tile, true).is_some(),
            "{:?}",
            s.tile
        );
    }
}

#[test]
fn guests_come_and_go_only_through_the_door_and_trains_bring_them_off_the_platform() {
    let c = content();
    let mut w = World::new_story_seeded(&c, Difficulty::Cozy, 77);
    let mut seen = Watch::default();
    for n in 0..3 {
        let s = play_watched(&mut w, &c, 77 + n);
        seen.first.extend(s.first);
        seen.last.extend(s.last);
        seen.in_wall.extend(s.in_wall);
    }
    assert!(
        seen.in_wall.is_empty(),
        "guests in a wall: {:?}",
        seen.in_wall
    );
    assert!(
        seen.first.len() > 20,
        "a few nights' guests: {}",
        seen.first.len()
    );
    // everybody arrives from outside (above the back wall) …
    for (id, t) in &seen.first {
        assert!(t.1 < 0, "guest {id} appeared inside at {t:?}");
    }
    // … some of them straight off a train, on the platform
    let platform = w.grid.y0;
    assert!(
        seen.first.values().any(|t| t.1 == platform),
        "nobody came off a train"
    );
    // and whoever left walked back out of the door (still in sight: up the sidewalk)
    let gone: Vec<_> = seen
        .last
        .iter()
        .filter(|(id, _)| !w.guests().iter().any(|g| g.id == **id))
        .collect();
    assert!(!gone.is_empty());
    for (id, t) in gone {
        assert!(t.1 < 0, "guest {id} vanished inside at {t:?}");
    }
}

#[test]
fn an_old_save_keeps_its_front_door_and_its_street_below() {
    let c = content();
    for (f, story) in [
        ("save_v1_story_day3.ron", true),
        ("save_v1_sandbox_night.ron", false),
    ] {
        let path = format!("{}/src/sim/testdata/{f}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!text.contains("y0"), "{f}: a save from before the field");
        let mut w = World::load_from_str(&text).unwrap();
        w.rebuild_caches(&c);
        assert_eq!(w.grid.y0, 0, "{f}");
        let doors = w.grid.door_tiles();
        assert!(!doors.is_empty(), "{f}");
        for d in &doors {
            assert_eq!(d.1, 15, "{f}: the door stays in the front wall");
            assert_eq!(w.grid.door_out_dir(*d), Some((0, 1)), "{f}");
        }
        assert!(w.grid.street_row() > 15, "{f}");
        assert_eq!(w.grid.cafe_rows(), 0..16, "{f}");
        // a night (or the rest of it) plays the old way round
        let seen = play_watched(&mut w, &c, 5);
        assert!(
            seen.in_wall.is_empty(),
            "{f}: guests in a wall: {:?}",
            seen.in_wall
        );
        for (id, t) in &seen.first {
            // (a sandbox save mid-night: its guests were inside already)
            if story {
                assert!(t.1 > 15, "{f}: guest {id} appeared inside at {t:?}");
            }
        }
        for (id, t) in seen
            .last
            .iter()
            .filter(|(id, _)| !w.guests().iter().any(|g| g.id == **id))
        {
            assert!(t.1 > 14, "{f}: guest {id} vanished inside at {t:?}");
        }
        // and it saves and loads with its door where it was
        let back = World::load_from_str(&w.save_to_string().unwrap()).unwrap();
        assert_eq!(back.grid.door_tiles(), doors, "{f}");
        assert_eq!(back.grid.y0, 0, "{f}");
    }
}

#[test]
fn a_new_save_round_trips_its_station_side_street() {
    let c = content();
    let mut w = World::new_story(&c, Difficulty::Cozy);
    w.rebuild_caches(&c);
    let text = w.save_to_string().unwrap();
    let mut back = World::load_from_str(&text).unwrap();
    back.rebuild_caches(&c);
    assert_eq!(back.grid.y0, w.grid.y0);
    assert_eq!(back.grid.door_tiles(), w.grid.door_tiles());
    for y in w.grid.rows() {
        for x in 0..w.grid.width {
            assert_eq!(back.grid.tile(x, y), w.grid.tile(x, y), "{x},{y}");
        }
    }
    assert_eq!(back.grid.entrance(), w.grid.entrance());
}

#[test]
fn the_back_room_continues_the_street_on_either_side() {
    let c = content();
    // a new café: the street above
    let mut w = World::new_story(&c, Difficulty::Cozy);
    w.sys.tutorial_off = true;
    w.night = 15;
    w.begin_day(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.econ.money = 100_000;
    w.apply(&c, Command::OpenBackRoom).unwrap();
    let g = &w.grid;
    let right = g.width - 1;
    assert_eq!(
        g.tile(right, g.street_row()).map(|t| t.kind),
        Some(TileKind::Street)
    );
    assert_eq!(g.tile(right, g.y0).map(|t| t.floor), Some(Floor::Platform));
    assert!(!g.walkable(right, 0), "the back wall goes on");
    assert_eq!(g.door_tiles(), vec![(22, 0), (23, 0)]);
}
