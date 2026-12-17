//! 0.3.1 play-test fixes: the station cat walks after Karolina on its own (never glued to
//! her, never on her tile, never sliding without its walk), sleeps on spots that read well
//! (never on a chair's tile or behind a table), and a regular a story scene walks in — Lori
//! singing on the platform — is never already inside when the scene shows her coming.

use super::cat::{self, CatAct};
use super::grid::{self, TileKind};
use super::rng::Rng;
use super::steer;
use super::*;
use crate::content::{Content, CutsceneStep, CutsceneTrigger};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

/// Story world at the day of night `n` (scenes before it skipped).
fn day(c: &Content, n: u32, seed: u64) -> World {
    let mut w = World::new_story_seeded(c, Difficulty::Cozy, seed);
    w.sys.tutorial_off = true;
    if n > 1 {
        w.night = n;
        w.begin_day(c);
    }
    bot::finish_cutscenes(&mut w, c);
    w
}

fn kid(w: &World) -> usize {
    w.staff.iter().position(|s| s.owner).expect("Karolina")
}

// ---------------------------------------------------------------------------------------------
// The cat after Karolina
// ---------------------------------------------------------------------------------------------

/// Plays a night with the cat at friendship 8: the player-bot's clicks, with bursts of random
/// WASD steering in between, checking the cat every tick. (ticks it walked, groomed, steers)
fn follow_night(c: &Content, n: u32, seed: u64) -> (u32, u32, u32) {
    let mut w = day(c, n, seed);
    w.debug_set_cat_level(c, 8);
    w.start_night(c);
    bot::finish_cutscenes(&mut w, c);
    let mut b = bot::PlayerBot::new(bot::BotConfig {
        seed,
        ..Default::default()
    });
    let mut rng = Rng::new(seed ^ 0xCA7);
    let speed = 0.5 * c.handson.tuning.player_walk_mul;
    // its fastest hop aside, plus a little slack for rounding
    let max_step = speed * 0.9 * 2.0 * grid::TILE + 0.5;
    let (mut walked, mut groomed, mut steered) = (0u32, 0u32, 0u32);
    let mut hold = 0u32;
    let mut prev: Option<(f32, f32)> = None;
    let mut guard = 0;
    while w.phase() == Phase::Night && guard < 12_000 {
        guard += 1;
        // the keys: now and then a direction held for a few ticks, else the bot's clicks
        if hold == 0 && rng.chance(0.08) {
            let dirs = [-1i8, 0, 1];
            let d = (
                dirs[rng.range_u32(0, 2) as usize],
                dirs[rng.range_u32(0, 2) as usize],
            );
            if w.apply(c, Command::PlayerMove { dir: d }).is_ok() && d != (0, 0) {
                hold = rng.range_u32(2, 14);
                steered += 1;
            }
        } else if hold > 0 {
            hold -= 1;
            if hold == 0 {
                let _ = w.apply(c, Command::PlayerMove { dir: (0, 0) });
            }
        } else {
            b.step(&mut w, c);
        }
        w.tick(c);
        // (a minute that stopped the clock — a scene, an auto-pause — returns before anybody
        // moves: the cat too, mid-step)
        let froze = w.is_paused();
        bot::finish_cutscenes(&mut w, c);
        w.drain_events();
        let Some(cw) = w.sys.extras.follow.clone().filter(|_| cat::follows(&w)) else {
            prev = None;
            continue;
        };
        let k = &w.staff[kid(&w)];
        let ct = cw.tile();
        let at = w.clock_label();
        if k.present() {
            assert_ne!(ct, k.tile(), "{at}: the cat stands on Karolina's tile");
        }
        let floor = w.grid.walkable(ct.0, ct.1) && w.grid.is_indoor_floor(ct.0, ct.1);
        assert!(floor, "{at}: the cat off the floor at {ct:?}");
        if let Some(p) = prev {
            let d = ((cw.pos.0 - p.0).powi(2) + (cw.pos.1 - p.1).powi(2)).sqrt();
            assert!(d <= max_step, "{at}: the cat jumped {d} px");
            if d > 0.01 {
                assert_eq!(cw.act, CatAct::Walk, "{at}: moved {d} px without walking");
                walked += 1;
            } else if !froze {
                assert_ne!(cw.act, CatAct::Walk, "{at}: walking on the spot");
            }
        }
        if cw.act == CatAct::Groom {
            groomed += 1;
        }
        // the render's view is the cat's own spot, not hers
        let v = w.station_cat(c).expect("the cat is in");
        assert_eq!(v.perch, "follows");
        assert_eq!(v.pos, cw.pos, "{at}: the view isn't the cat's own position");
        prev = Some(cw.pos);
    }
    (walked, groomed, steered)
}

#[test]
fn the_cat_walks_after_karolina_on_its_own_never_on_her_tile() {
    let c = content();
    let mut total = (0, 0, 0);
    for (n, seed) in [(12u32, 3u64), (14, 11), (20, 29)] {
        let (walked, groomed, steered) = follow_night(&c, n, seed);
        total = (total.0 + walked, total.1 + groomed, total.2 + steered);
    }
    // it really follows (walks a lot), sits and grooms between, and the keys were used
    assert!(total.0 > 300, "walked {total:?}");
    assert!(total.1 > 50, "groomed {total:?}");
    assert!(total.2 > 50, "steered {total:?}");
}

/// 0.3.0: the cat was drawn at a fixed offset beside her feet whatever it did, so it slid
/// along with her. Now it keeps its own place: steering her away leaves it behind for a
/// moment, then it comes after her walking.
#[test]
fn the_cat_is_not_glued_to_her_it_follows_a_few_tiles_behind() {
    let c = content();
    let mut w = day(&c, 12, 5);
    w.debug_set_cat_level(&c, 8);
    w.start_night(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.skip_prep(&c);
    let k = kid(&w);
    // out in the hall with a long free run ahead (nobody walks in meanwhile)
    w.mods.push(Modifier {
        kind: ModKind::GuestRate,
        mul: 0.0,
        until: None,
        event: None,
    });
    let run = |w: &World, t: (i32, i32), d: (i8, i8)| {
        (1..=6).all(|i| {
            let n = (t.0 + d.0 as i32 * i, t.1 + d.1 as i32 * i);
            steer::passable(w, k, n) && w.grid.room(n.0, n.1) == grid::Room::Hall
        })
    };
    let (start, dir) = (0..w.grid.height)
        .flat_map(|y| (0..w.grid.width).map(move |x| (x, y)))
        .filter(|t| steer::passable(&w, k, *t) && w.grid.room(t.0, t.1) == grid::Room::Hall)
        .find_map(|t| {
            [(1i8, 0i8), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .find(|d| run(&w, t, *d))
                .map(|d| (t, d))
        })
        .expect("a long free run in the hall");
    w.staff[k].pos = grid::tile_center(start);
    w.staff[k].path.clear();
    w.hands.player.queue.clear();
    // the cat comes in from the doormat and settles near her
    for _ in 0..150 {
        w.tick(&c);
    }
    let cw = w.sys.extras.follow.clone().expect("following");
    let d = grid::chebyshev(cw.tile(), w.staff[k].tile());
    assert!((2..=3).contains(&d), "rests {d} tiles from her");
    assert_ne!(cw.act, CatAct::Walk);
    // she walks off: the cat doesn't slide along with her
    w.apply(&c, Command::PlayerMove { dir }).unwrap();
    let mut walked = false;
    for _ in 0..3 {
        let before = w.sys.extras.follow.clone().unwrap();
        let her = w.staff[k].pos;
        w.tick(&c);
        let after = w.sys.extras.follow.clone().unwrap();
        let her_now = w.staff[k].pos;
        let moved = (after.pos.0 - before.pos.0, after.pos.1 - before.pos.1);
        let hers = (her_now.0 - her.0, her_now.1 - her.1);
        assert!(hers.0.abs() + hers.1.abs() > 1.0, "she walks");
        // not the same displacement as hers (a fixed offset), and walking when it moves
        if moved.0.abs() + moved.1.abs() > 0.01 {
            assert_eq!(after.act, CatAct::Walk);
            walked = true;
        }
        assert!(
            (moved.0 - hers.0).abs() + (moved.1 - hers.1).abs() > 0.01,
            "the cat moved exactly as she did"
        );
    }
    for _ in 0..5 {
        w.tick(&c);
        walked |= w.sys.extras.follow.as_ref().unwrap().act == CatAct::Walk;
    }
    w.apply(&c, Command::PlayerMove { dir: (0, 0) }).unwrap();
    for _ in 0..60 {
        w.tick(&c);
        walked |= w.sys.extras.follow.as_ref().unwrap().act == CatAct::Walk;
    }
    assert!(walked, "it came after her on its own legs");
    let cw = w.sys.extras.follow.clone().unwrap();
    let d = grid::chebyshev(cw.tile(), w.staff[k].tile());
    assert!((2..=3).contains(&d), "back {d} tiles from her");
    assert_ne!(cw.act, CatAct::Walk, "sits down again");
}

#[test]
fn the_following_cat_is_deterministic() {
    let c = content();
    let run = || {
        let mut w = day(&c, 12, 9);
        w.debug_set_cat_level(&c, 8);
        w.start_night(&c);
        bot::finish_cutscenes(&mut w, &c);
        let mut b = bot::PlayerBot::new(bot::BotConfig {
            seed: 9,
            ..Default::default()
        });
        let mut trail = Vec::new();
        for i in 0..1500 {
            if i % 97 == 0 {
                let _ = w.apply(&c, Command::PlayerMove { dir: (1, 0) });
            } else if i % 97 == 6 {
                let _ = w.apply(&c, Command::PlayerMove { dir: (0, 0) });
            }
            b.step(&mut w, &c);
            w.tick(&c);
            bot::finish_cutscenes(&mut w, &c);
            trail.push(w.sys.extras.follow.clone());
        }
        trail
    };
    assert_eq!(run(), run());
}

// ---------------------------------------------------------------------------------------------
// Where the cat sleeps
// ---------------------------------------------------------------------------------------------

/// The spot reads well: plain floor (not a seat, no piece on it), nothing in front of it.
fn reads_well(w: &World, t: (i32, i32)) {
    assert!(
        cat::floor_ok(w, t),
        "the cat sleeps on {t:?}: not plain floor"
    );
    assert!(
        !w.grid.is_seat(t.0, t.1),
        "the cat sleeps on a chair's tile {t:?}"
    );
    assert!(
        w.grid.object_at(t.0, t.1 + 1).is_none(),
        "a piece in front of the sleeping cat at {t:?} (drawn over it)"
    );
}

fn place(w: &mut World, c: &Content, def: &str, x: i32, y: i32) -> bool {
    w.apply(
        c,
        Command::PlaceFurniture {
            def: def.into(),
            x,
            y,
            rot: 0,
        },
    )
    .is_ok()
}

/// 0.3.0: "next to the first window" took the first walkable tile there — a chair is
/// walkable — so the cat slept on a chair's tile, drawn through the seat and the table.
#[test]
fn the_cat_never_sleeps_on_a_chair_or_behind_a_table() {
    let c = content();
    for level in [4u32, 5, 6, 7] {
        // the café as it starts
        let mut w = day(&c, 12, 1);
        w.debug_set_cat_level(&c, level);
        let v = w.station_cat(&c).expect("the cat is in");
        assert_eq!(v.act, CatAct::Sleep);
        reads_well(&w, v.tile);
        // chairs and tables pushed right under every window
        w.debug_set_money(1_000_000);
        let windows: Vec<(i32, i32)> = (0..w.grid.width)
            .flat_map(|x| (0..w.grid.height).map(move |y| (x, y)))
            .filter(|&(x, y)| {
                w.grid
                    .tile(x, y)
                    .is_some_and(|t| t.kind == TileKind::Window)
            })
            .collect();
        let mut placed = 0;
        for &(x, y) in &windows {
            placed += place(&mut w, &c, "chair", x, y + 1) as u32;
            placed += place(&mut w, &c, "table_round", x, y + 2) as u32;
        }
        assert!(placed > 4, "placed {placed}");
        let v = w.station_cat(&c).expect("the cat is in");
        reads_well(&w, v.tile);
    }
}

#[test]
fn the_cat_sleeps_beside_the_window_seat_and_in_its_own_bed() {
    let c = content();
    let mut w = day(&c, 12, 2);
    w.debug_set_money(1_000_000);
    w.debug_set_cat_level(&c, 6);
    // a window seat somewhere in the hall
    let mut seat = None;
    'find: for y in 3..12 {
        for x in 2..14 {
            if place(&mut w, &c, "window_seat", x, y) {
                seat = Some((x, y));
                break 'find;
            }
        }
    }
    let (sx, sy) = seat.expect("room for a window seat");
    let v = w.station_cat(&c).unwrap();
    reads_well(&w, v.tile);
    assert!(
        (v.tile.0 - sx).abs() <= 2 && (v.tile.1 - sy).abs() <= 1,
        "beside the window seat at {:?}: {:?}",
        (sx, sy),
        v.tile
    );
    // the cat bed wins (unlocked by the tip jar in play)
    w.story.flags.insert("reward_decor".into());
    let mut bed = None;
    'bed: for y in 3..12 {
        for x in 16..27 {
            if place(&mut w, &c, "cat_bed", x, y) {
                bed = Some((x, y));
                break 'bed;
            }
        }
    }
    let bed = bed.expect("room for the cat bed");
    let v = w.station_cat(&c).unwrap();
    assert_eq!(v.tile, bed, "it sleeps in its own bed");
    assert!(cat::floor_ok(&w, v.tile));
}

// ---------------------------------------------------------------------------------------------
// The singer (Lori) and the others a scene walks in
// ---------------------------------------------------------------------------------------------

/// Every `At` scene that shows a regular outside and then walks them in, with its night.
fn arrival_scenes(c: &Content) -> Vec<(String, u32, String)> {
    let mut v = Vec::new();
    for cs in &c.cutscenes.cutscenes {
        let CutsceneTrigger::At { night, .. } = &cs.trigger else {
            continue;
        };
        for s in &cs.steps {
            if let CutsceneStep::ActorEnter { actor, .. } = s
                && c.regular(actor).is_some()
                && super::story::arrives_from_outside(c, &cs.steps, actor)
            {
                v.push((cs.id.clone(), *night, actor.clone()));
            }
        }
    }
    v
}

/// On the street / the sidewalk outside (or in the doorway), not inside the café.
fn outside(w: &World, t: (i32, i32)) -> bool {
    w.grid
        .tile(t.0, t.1)
        .is_none_or(|i| matches!(i.kind, TileKind::Street | TileKind::Door))
}

/// 0.3.0: Lori comes at 22:30 on a rainy night, the platform scene plays at 22:40 — she was
/// already sitting at the window table while the scene showed her singing on the platform.
/// (Mrs Vera's first scene isn't one of these: she may sit inside already and come over.)
#[test]
fn a_regular_a_scene_walks_in_is_never_inside_before_it() {
    let c = content();
    let scenes = arrival_scenes(&c);
    assert!(scenes.iter().any(|s| s.0 == "lori_platform"));
    assert!(!scenes.iter().any(|s| s.0 == "vera_first"));
    for (id, night, regular) in scenes {
        for seed in [1u64, 2, 3] {
            let mut w = day(&c, night, seed);
            w.start_night(&c);
            let mut b = bot::PlayerBot::new(bot::BotConfig {
                seed,
                ..Default::default()
            });
            let mut seen = false;
            let mut guard = 0;
            while w.phase() == Phase::Night && guard < 12_000 && !seen {
                guard += 1;
                if w.playing_cutscene() == Some(id.as_str()) {
                    seen = true;
                    for g in w.guests.iter().filter(|g| !g.gone && g.source == regular) {
                        assert!(
                            outside(&w, g.tile()),
                            "{id} (night {night}, seed {seed}): {regular} already inside at \
                             {:?} when the scene walks them in",
                            g.tile()
                        );
                    }
                }
                bot::finish_cutscenes(&mut w, &c);
                b.step(&mut w, &c);
                w.tick(&c);
                w.drain_events();
            }
            // a scene with conditions (Lori's storm night) may not play from a jump
            if id == "lori_platform" {
                assert!(seen, "{id} played on night {night}");
            }
        }
    }
}

/// Lori still comes on her first night — with the scene, at 22:40, from the street.
#[test]
fn lori_arrives_with_her_platform_scene_from_the_street() {
    let c = content();
    let mut w = day(&c, 11, 4);
    w.start_night(&c);
    let mut b = bot::PlayerBot::new(bot::BotConfig {
        seed: 4,
        ..Default::default()
    });
    let mut first: Option<(String, (i32, i32))> = None;
    let mut guard = 0;
    while w.phase() == Phase::Night && guard < 12_000 && first.is_none() {
        guard += 1;
        if let Some(g) = w.guests.iter().find(|g| g.source == "lori") {
            first = Some((w.clock_label(), g.tile()));
        }
        bot::finish_cutscenes(&mut w, &c);
        b.step(&mut w, &c);
        w.tick(&c);
        w.drain_events();
    }
    let (at, t) = first.expect("Lori came on night 11");
    assert_eq!(at, "22:40", "she comes with the platform scene");
    assert!(outside(&w, t), "she starts outside, not at {t:?}");
    assert!(w.story().played.contains("lori_platform"));
}

/// Nobody — stranger, regular, the singer — appears inside: every guest's first position is
/// on the street, on story nights with scenes and in the sandbox.
#[test]
fn every_guest_first_appears_outside() {
    let c = content();
    let check = |mut w: World, label: &str| {
        let mut b = bot::PlayerBot::new(bot::BotConfig {
            seed: 7,
            ..Default::default()
        });
        let mut known = std::collections::HashSet::new();
        let mut guard = 0;
        while w.phase() == Phase::Night && guard < 12_000 {
            guard += 1;
            for g in &w.guests {
                if known.insert(g.id) {
                    assert!(
                        outside(&w, g.tile()),
                        "{label} {}: {} ({}) first appears inside at {:?}",
                        w.clock_label(),
                        g.id,
                        g.source,
                        g.tile()
                    );
                }
            }
            bot::finish_cutscenes(&mut w, &c);
            b.step(&mut w, &c);
            w.tick(&c);
            w.drain_events();
        }
        assert!(known.len() > 10, "{label}: {} guests", known.len());
    };
    for n in [5u32, 11, 12, 25] {
        let mut w = day(&c, n, 13);
        w.start_night(&c);
        check(w, &format!("story night {n}"));
    }
    let mut w = World::new_sandbox(&c, SandboxSetup::default());
    w.start_night(&c);
    check(w, "sandbox");
}
