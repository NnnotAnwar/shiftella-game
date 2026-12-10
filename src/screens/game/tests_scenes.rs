//! 0.2.7 scene fixes over the live café: every scene's actors stand on the floor or sit on a
//! seat of the player's own layout (Mrs Vera stood on the corner table), and a regular's
//! hello on walking in is a bubble, not a card to click away.

use std::rc::Rc;

use super::*;
use crate::content::Content;
use crate::settings::load_i18n;

fn content() -> Rc<Content> {
    let root = env!("CARGO_MANIFEST_DIR");
    Rc::new(Content::load(&format!("{root}/assets/data")).expect("content"))
}

#[test]
fn scenes_over_the_live_cafe_never_leave_anybody_on_furniture() {
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 8, Some(150), true);
    let seated_before = g
        .world
        .guest_views()
        .iter()
        .filter(|v| v.seat_tile.is_some())
        .count();
    assert!(seated_before > 0, "guests sit in the café");
    let mut checked = 0;
    for def in &c.cutscenes.cutscenes {
        if def.id == "opening" {
            continue;
        }
        g.stage_cutscene_at(&c, &loc, &def.id, 0.0);
        let mut guard = 0;
        while g.player.is_playing() && guard < 4000 {
            g.player.fast_forward_with(&loc, 0.25, &[0]);
            let grid = g.world.grid();
            for a in g.player.actors.iter().filter(|a| !a.walking() && !a.gone) {
                let t = crate::map::TILE;
                let (tile, sitting) = match a.sit.filter(|_| a.seated()) {
                    Some((s, _)) => (s, true),
                    None => (
                        ((a.pos.x / t).floor() as i32, (a.pos.y / t).floor() as i32),
                        false,
                    ),
                };
                let inside = grid.tile(tile.0, tile.1).is_some();
                let ok = if sitting {
                    grid.is_seat(tile.0, tile.1) && a.id != "player"
                } else {
                    !inside || grid.walkable(tile.0, tile.1) && !grid.is_seat(tile.0, tile.1)
                };
                assert!(ok, "{}: {} at {tile:?} (sitting {sitting})", def.id, a.id);
                checked += 1;
            }
            guard += 1;
        }
    }
    assert!(checked > 100, "actors were checked ({checked})");
}

#[test]
fn a_regulars_hello_is_a_bubble_and_story_lines_are_held() {
    for key in [
        "regular.vera.line.0a",
        "regular.mirek.line.1a",
        "regular.vera.hello.1",
    ] {
        assert!(!speech_held_to_read(key), "{key} doesn't stop the night");
    }
    assert!(speech_held_to_read("story.line.n3_grandma"));
}

/// Dev tool: prints where every actor of a scene is at each line, over the live café of a
/// bot-played night (`DUMP_SCENE=<id>`, `DUMP_NIGHT=30`, `DUMP_MINUTE=500`,
/// `DUMP_VARS=letter=delivered`, `DUMP_FLAGS=arc.vera.good`, `DUMP_PICKS=0,1`).
#[test]
#[ignore]
fn dump_scene_staging() {
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let env = |k: &str| std::env::var(k).ok();
    let id = env("DUMP_SCENE").unwrap_or_else(|| "ending_light".into());
    let night = env("DUMP_NIGHT").and_then(|n| n.parse().ok()).unwrap_or(30);
    let minute = env("DUMP_MINUTE")
        .and_then(|n| n.parse().ok())
        .unwrap_or(500);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    if night > 1 {
        g.fast_forward(&c, &loc, night, Some(minute), true);
    }
    for kv in env("DUMP_VARS").unwrap_or_default().split(',') {
        if let Some((k, v)) = kv.split_once('=') {
            g.world.debug_set_var(k, v);
        }
    }
    for f in env("DUMP_FLAGS").unwrap_or_default().split(',') {
        if !f.is_empty() {
            g.world.debug_set_flag(f);
        }
    }
    g.world.debug_set_reputation(70.0);
    let picks: Vec<usize> = env("DUMP_PICKS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|p| p.parse().ok())
        .collect();
    g.stage_cutscene_at(&c, &loc, &id, 0.0);
    let grid = g.world.grid().clone();
    let t = crate::map::TILE;
    let kind = |x: i32, y: i32| match grid.tile(x, y) {
        None => "out".to_string(),
        Some(_) if grid.is_seat(x, y) => "seat".into(),
        Some(tt) if !grid.walkable(x, y) => format!("{:?}", tt.kind),
        Some(_) => "floor".into(),
    };
    let mut last: Option<String> = None;
    let mut guard = 0;
    let mut answered = 0;
    while g.player.is_playing() && guard < 20_000 {
        let before = g.player.outcome().choices.len();
        g.player
            .fast_forward_with(&loc, 1.0 / 30.0, picks.get(answered..).unwrap_or(&[]));
        answered += g.player.outcome().choices.len() - before;
        guard += 1;
        let cur = g.player.current_text().map(str::to_string);
        if cur.is_some() && cur != last {
            let (cc, cz) = g.player.camera_view();
            println!(
                "{:<28} cam ({:.1},{:.1}) z{:.1}",
                cur.as_deref().unwrap_or(""),
                cc.x / t,
                cc.y / t,
                cz
            );
            for a in &g.player.actors {
                let (tile, sit) = match a.sit.filter(|_| a.seated()) {
                    Some((s, _)) => (s, true),
                    None => (
                        ((a.pos.x / t).floor() as i32, (a.pos.y / t).floor() as i32),
                        false,
                    ),
                };
                println!(
                    "    {:<10} {:?} {} {:?} [{}]{}",
                    a.id,
                    tile,
                    if sit { "sits" } else { "stands" },
                    a.facing,
                    kind(tile.0, tile.1),
                    if a.walking() { " walking" } else { "" }
                );
            }
        }
        last = cur;
    }
    if let Some(p) = g
        .world
        .staff_views()
        .iter()
        .find(|v| v.look.source == "player")
    {
        println!("live Karolina at {:?}", (p.feet.0 / t, p.feet.1 / t));
    }
}

/// The cafés the endings are checked over: grandma's layout (a new story), the café the
/// player-bot made by the morning of night 30, and that café rearranged (her lamp at the
/// middle window, the window and corner tables sold).
fn ending_cafes(c: &Rc<Content>, loc: &Locale) -> Vec<(&'static str, GameScreen)> {
    let grandma = GameScreen::new_story(c, "cozy", true);
    let mut bot = GameScreen::new_story(c, "cozy", true);
    bot.fast_forward(c, loc, 30, Some(500), true);
    let mut moved = GameScreen::new_story(c, "cozy", true);
    moved.fast_forward(c, loc, 30, None, true);
    assert!(
        super::scene_spots::rearrange(&mut moved.world, c) >= 2,
        "the café was rearranged"
    );
    moved.fast_forward(c, loc, 30, Some(500), true);
    vec![
        ("grandma", grandma),
        ("night 30", bot),
        ("rearranged", moved),
    ]
}

/// Plays scene `id` over `g`'s café to its end, answering choices with `picks`, and checks
/// every actor at every 0.25 s: on walkable floor (or the street / platform), sitting only on
/// a seat, never on furniture, never jumping, and leaving the café only through its door.
/// Returns the number of actor samples checked.
/// Also returns the outside shots the scene cut to on the way (the epilogues).
fn play_checked_shots(
    g: &mut GameScreen,
    c: &Rc<Content>,
    loc: &Locale,
    id: &str,
    picks: &[usize],
) -> (usize, Vec<crate::cutscene::staging::ExteriorKind>) {
    let mut shots = Vec::new();
    let t = crate::map::TILE;
    g.stage_cutscene_at(c, loc, id, 0.0);
    let grid = g.world.grid().clone();
    let seats: Vec<(i32, i32)> = g.world.seat_spots(c).into_iter().map(|s| s.0).collect();
    let door = c.cutscenes.spots["door"];
    let door_px = vec2(door.0 as f32 + 0.5, door.1 as f32 + 0.62) * t;
    let indoor_h = (grid.height - 2) as f32 * t;
    let mut prev: std::collections::HashMap<String, (Vec2, bool)> = Default::default();
    let mut train: Option<f32> = None;
    let (mut checked, mut guard, mut answered) = (0, 0, 0);
    let ctx = |what: &str| format!("{id} ({what}, picks {picks:?})");
    while g.player.is_playing() && guard < 6000 {
        let before = g.player.outcome().choices.len();
        g.player
            .fast_forward_with(loc, 0.25, picks.get(answered..).unwrap_or(&[]));
        answered += g.player.outcome().choices.len() - before;
        guard += 1;
        // a train never jumps back (a standing train arriving a second time)
        let tr = g.player.train_progress();
        if let (Some(a), Some(b)) = (train, tr) {
            assert!(b >= a - 0.01, "{}: the train jumped back", ctx("train"));
        }
        train = tr;
        if let Some(e) = g.player.exterior()
            && !shots.contains(&e.kind)
        {
            shots.push(e.kind);
        }
        let mut now: std::collections::HashMap<String, (Vec2, bool)> = Default::default();
        for a in g.player.actors.iter().filter(|a| !a.gone && a.alpha > 0.05) {
            let feet = a.pose(0.0).feet;
            let tile = ((feet.x / t).floor() as i32, (feet.y / t).floor() as i32);
            let what = format!("{} at {tile:?}", a.id);
            if let Some((s, _)) = a.sit.filter(|_| a.seated()) {
                assert!(seats.contains(&s), "{}: sits on no seat", ctx(&what));
                assert_ne!(a.id, "player", "{}: Karolina never sits", ctx(&what));
            } else if feet.y >= 0.0 {
                let inside = grid.tile(tile.0, tile.1).is_some();
                assert!(inside, "{}: outside the walls", ctx(&what));
                let onto_seat = a.sit.is_some_and(|(s, _)| s == tile);
                assert!(
                    grid.walkable(tile.0, tile.1) || onto_seat,
                    "{}: on furniture or a wall",
                    ctx(&what)
                );
                assert!(
                    a.walking() || !grid.is_seat(tile.0, tile.1),
                    "{}: standing on a chair",
                    ctx(&what)
                );
            } else {
                // the street and the platform
                assert!(
                    feet.y > -8.5 * t && feet.x > -8.0 * t && feet.x < (grid.width + 8) as f32 * t,
                    "{}: off the street",
                    ctx(&what)
                );
            }
            // (one who went out of a door may come back in through another: the platform's
            // end, then the café door)
            if let Some((p, false)) = prev.get(&a.id) {
                assert!(
                    p.distance(feet) < 3.0 * t,
                    "{}: jumped from {:?}",
                    ctx(&what),
                    *p / t
                );
            }
            now.insert(a.id.clone(), (feet, a.exit_on_arrive));
            checked += 1;
        }
        // whoever left the stage from inside the café went through the door
        for (id_, (p, _)) in &prev {
            if !now.contains_key(id_) && p.y >= 0.0 && p.y < indoor_h {
                assert!(
                    p.distance(door_px) < 1.6 * t,
                    "{}: {id_} vanished at {:?}, not at the door",
                    ctx("exit"),
                    *p / t
                );
            }
        }
        prev = now;
    }
    assert!(!g.player.is_playing(), "{} finishes", ctx("end"));
    (checked, shots)
}

/// 0.3.1 (the owner: "characters stand somewhere unclear"): both endings in every variant, the
/// last 3:33 both ways and after the sale, the last morning's offer both ways, the letter's
/// every fate — over grandma's café, the bot's night-30 café and a rearranged one.
#[test]
fn the_endings_keep_everybody_on_the_floor_and_leave_by_the_door() {
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let arcs: &[&str] = &[
        "arc.mirek.good",
        "arc.hana.good",
        "arc.vera.good",
        "arc.filip.good",
        "arc.radek.good",
        "arc.lori.good",
    ];
    // (scene, vars, flags, picks)
    type Case = (
        &'static str,
        &'static [(&'static str, &'static str)],
        bool,
        &'static [usize],
    );
    let cases: &[Case] = &[
        ("ending_light", &[("letter", "delivered")], true, &[]),
        (
            "ending_light",
            &[("letter", "delivered_by_mirek")],
            true,
            &[],
        ),
        ("ending_light", &[("letter", "burned")], true, &[]),
        ("ending_light", &[("letter", "with_mirek")], false, &[]),
        ("ending_light", &[("letter", "hidden")], false, &[]),
        ("ending_light", &[("letter", "with_player")], true, &[]),
        (
            "ending_last_train",
            &[("offer", "accepted"), ("letter", "bench")],
            true,
            &[],
        ),
        (
            "ending_last_train",
            &[("offer", "accepted"), ("letter", "delivered")],
            false,
            &[],
        ),
        (
            "ending_last_train",
            &[("offer", "rejected"), ("letter", "burned")],
            true,
            &[],
        ),
        (
            "ending_last_train",
            &[("offer", "rejected"), ("letter", "confessed")],
            false,
            &[],
        ),
        ("last_333", &[("letter", "with_player")], false, &[0]),
        ("last_333", &[("letter", "with_player")], false, &[1]),
        ("last_333", &[("letter", "persuaded")], false, &[]),
        (
            "last_333_sold",
            &[("offer", "accepted"), ("letter", "bench")],
            false,
            &[],
        ),
        (
            "last_333_sold",
            &[("offer", "accepted"), ("letter", "with_player")],
            false,
            &[],
        ),
        (
            "franchise_last",
            &[("offer", "pending"), ("letter", "delivered")],
            false,
            &[0],
        ),
        (
            "franchise_last",
            &[("offer", "pending"), ("letter", "hidden")],
            false,
            &[1],
        ),
        ("act4_storm", &[], false, &[]),
        ("answer", &[("letter", "delivered_by_mirek")], false, &[]),
        // 0.3.3: the night after the signature (Šindelář carries the lamp out of the door, the
        // installers on the pavement), the first power cut, the storm after the sale
        ("franchise_moves_in", &[("offer", "accepted")], false, &[]),
        ("lamp_battery", &[], false, &[]),
        ("act4_storm", &[("offer", "accepted")], false, &[]),
        ("sindelar_storm", &[("offer", "accepted")], false, &[]),
        ("sindelar_storm", &[("offer", "pending")], false, &[]),
    ];
    use crate::cutscene::staging::ExteriorKind;
    let mut checked = 0;
    for (name, cafe) in ending_cafes(&c, &loc) {
        for (id, vars, good, picks) in cases {
            let mut g = GameScreen::new_story(&c, "cozy", true);
            g.world = cafe.world.clone();
            for (k, v) in vars.iter() {
                g.world.debug_set_var(k, v);
            }
            if *good {
                for f in arcs {
                    g.world.debug_set_flag(f);
                }
                g.world.debug_set_reputation(70.0);
            }
            // a sale: tonight's for the scene that comes for the lamp, an earlier one else
            if g.world.signed_franchise() {
                if *id == "franchise_moves_in" {
                    g.world.debug_signed_tonight();
                } else {
                    g.world.debug_franchise_moved_in(&c);
                }
            }
            let (n, shots) = play_checked_shots(&mut g, &c, &loc, id, picks);
            // (the first power cut is the lamp and a line: nobody walks on)
            assert!(
                n > 0 || *id == "lamp_battery",
                "{name}: {id} put somebody on stage"
            );
            checked += n;
            // the epilogues are seen from outside
            let want: &[ExteriorKind] = match *id {
                "ending_light" => &[ExteriorKind::Platform],
                "ending_last_train" => &[ExteriorKind::TrainWindow],
                _ => &[],
            };
            assert_eq!(shots, want, "{name}: {id} {vars:?}");
        }
        // the last morning's signature: nothing changes before her train, the café slides
        // past the train window with the installers at it
        let mut g = GameScreen::new_story(&c, "cozy", true);
        g.world = cafe.world.clone();
        g.world.debug_set_var("offer", "accepted");
        g.world.debug_set_flag("signed_last_morning");
        g.world.debug_signed_tonight();
        let (n, shots) = play_checked_shots(&mut g, &c, &loc, "ending_last_train", &[]);
        checked += n;
        assert_eq!(shots, [ExteriorKind::TrainWindow]);
        assert_eq!(
            super::exterior_shot::facade(&g.world, ExteriorKind::TrainWindow),
            crate::render::exterior::Facade::Changing
        );
    }
    assert!(checked > 2000, "actors were checked ({checked})");
}

/// The scenes' spots follow the player's own café: grandma's lamp moved to the middle window
/// takes the window spots with it (Karolina switches the lamp that is there), the sold window
/// table hands its role to the table by the lamp.
#[test]
fn scene_spots_follow_a_rearranged_cafe() {
    let c = content();
    let mut g = GameScreen::new_story(&c, "cozy", true);
    let spots = |g: &GameScreen| -> std::collections::HashMap<String, (i32, i32)> {
        super::scene_spots::live_spots(&g.world, &c)
            .into_iter()
            .collect()
    };
    // grandma's café: the tiles of cutscenes.ron
    let s = spots(&g);
    for k in [
        "window_lamp",
        "window_table",
        "window_chair",
        "bar",
        "bar_front",
        "bar_stool",
    ] {
        assert_eq!(
            s.get(k),
            c.cutscenes.spots.get(k),
            "{k} on grandma's layout"
        );
    }
    assert!(super::scene_spots::rearrange(&mut g.world, &c) >= 2);
    let s = spots(&g);
    let lamp = s["window_lamp"];
    let uid = g.world.window_light(&c).expect("a window lamp");
    let p = g.world.furniture_by_uid(uid).expect("placed");
    assert_eq!(lamp, (p.x, p.y), "the lamp that is there");
    assert_ne!(lamp, c.cutscenes.spots["window_lamp"], "it moved");
    let at = s["window_spot"];
    assert_eq!(
        (at.0 - lamp.0).abs() + (at.1 - lamp.1).abs(),
        1,
        "in front of it"
    );
    assert!(g.world.grid().walkable(at.0, at.1) && !g.world.grid().is_seat(at.0, at.1));
    let table = s["window_table"];
    assert_ne!(
        table, c.cutscenes.spots["window_table"],
        "the sold table's role moved"
    );
    let chair = s["window_chair"];
    assert_eq!(
        (chair.0 - table.0).abs() + (chair.1 - table.1).abs(),
        1,
        "a chair at it"
    );
    assert_eq!(s["facade"].0, lamp.0 - 1, "the street sees that window");
}

/// The façade follows the offer: the franchise's sign once it was accepted — also after a
/// save and a load — never in the sandbox; the storm's dark town only on its night.
#[test]
fn the_facade_follows_the_offer_across_save_and_load() {
    let c = content();
    let mut g = GameScreen::new_story(&c, "cozy", true);
    assert!(!g.world.sold_to_franchise());
    g.world.debug_set_var("offer", "pending");
    assert!(!g.world.sold_to_franchise());
    g.world.debug_set_var("offer", "accepted");
    assert!(
        !g.world.sold_to_franchise(),
        "signed tonight: the café still its own until the next night"
    );
    g.world.debug_franchise_moved_in(&c);
    assert!(g.world.sold_to_franchise());
    let text = g.world.save_to_string().expect("saves");
    let back = World::load_from_str(&text).expect("loads");
    assert!(
        back.sold_to_franchise(),
        "a loaded save still shows NONSTOP 24"
    );
    g.world.debug_set_var("offer", "rejected");
    let text = g.world.save_to_string().expect("saves");
    assert!(
        !World::load_from_str(&text)
            .expect("loads")
            .sold_to_franchise()
    );
    assert!(!g.world.city_dark(), "the town is lit on an ordinary night");
}

/// The lamp's name, story and chip exist in all four languages (cs/en/uk/ru), and the
/// story's first mentions of "the light" name the lamp in the window.
#[test]
fn the_window_lamp_has_its_name_in_every_language() {
    let root = env!("CARGO_MANIFEST_DIR");
    let i = load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
    for lang in crate::i18n::Lang::ALL {
        let loc = Locale::new(&i, lang);
        for key in [
            "lamp.window.name",
            "lamp.window.desc",
            "lamp.window.chip",
            "lamp.window.on",
            "lamp.window.off",
            "lamp.window.chip_tip",
            "lamp.window.chip_click",
            "scene.opening.15",
        ] {
            assert!(
                i.has(lang, key),
                "{key} in {lang:?} itself (no English fallback)"
            );
            assert!(!loc.tr(key).trim().is_empty(), "{key} in {lang:?}");
        }
    }
    let en = Locale::new(&i, crate::i18n::Lang::En);
    for key in [
        "scene.opening.10",
        "scene.opening.14",
        "scene.act4_storm.03",
        "app.checklist.light_window",
        "story.night.30.hint",
    ] {
        assert!(
            en.tr(key).to_lowercase().contains("lamp"),
            "{key} names the lamp: {}",
            en.tr(key)
        );
    }
}

/// Plays scene `id` over a new story's café (story `vars` / `flags` set) to its end with
/// `picks`, and returns every sound it asked for.
fn scene_audio(
    c: &Rc<Content>,
    loc: &Locale,
    id: &str,
    vars: &[(&str, &str)],
    flags: &[&str],
    picks: &[usize],
) -> Vec<crate::cutscene::AudioRequest> {
    let mut g = GameScreen::new_story(c, "cozy", true);
    for (k, v) in vars {
        g.world.debug_set_var(k, v);
    }
    for f in flags {
        g.world.debug_set_flag(f);
    }
    if g.world.signed_franchise() {
        if id == "franchise_moves_in" || flags.contains(&"signed_last_morning") {
            g.world.debug_signed_tonight();
        } else {
            g.world.debug_franchise_moved_in(c);
        }
    }
    g.stage_cutscene_at(c, loc, id, 0.0);
    let mut out = g.player.drain_audio_requests();
    let mut guard = 0;
    while g.player.is_playing() && guard < 6000 {
        g.player.fast_forward_with(loc, 0.25, picks);
        out.extend(g.player.drain_audio_requests());
        guard += 1;
    }
    assert!(!g.player.is_playing(), "{id} finishes");
    out
}

fn music_asked(reqs: &[crate::cutscene::AudioRequest]) -> Vec<Option<String>> {
    reqs.iter()
        .filter_map(|r| match r {
            crate::cutscene::AudioRequest::Music { track } => Some(track.clone()),
            _ => None,
        })
        .collect()
}

fn sounds_asked(reqs: &[crate::cutscene::AudioRequest]) -> Vec<String> {
    reqs.iter()
        .filter_map(|r| match r {
            crate::cutscene::AudioRequest::Sfx { id, volume } if *volume > 0.0 => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// The story's music and sounds (2026-12-10): the endings play their own themes to the end
/// (the train, the platform and the train's interior under the epilogues), the stranger at
/// 3:33 his cue and the train that stops for him, Šindelář his cold synth (the installers'
/// van, ladder, screwdriver and the sign switching on), the storm and the power cut theirs;
/// a scene's held loops let go when it ends. Every id is one the mixer knows.
#[test]
fn story_scenes_play_their_music_and_sounds() {
    use crate::audio::{AmbLoop, Sfx, Track};
    use crate::cutscene::AudioRequest;
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let good: &[&str] = &[
        "arc.mirek.good",
        "arc.hana.good",
        "arc.vera.good",
        "arc.filip.good",
    ];
    // (scene, vars, flags, picks, its music, sounds it must ask for, sounds it must not)
    type Case = (
        &'static str,
        &'static [(&'static str, &'static str)],
        &'static [&'static str],
        &'static [usize],
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    );
    let train_stops: &[&str] = &[
        "sfx_station_gong",
        "sfx_train_arrive",
        "sfx_train_doors",
        "sfx_train_depart",
    ];
    let cases: Vec<Case> = vec![
        (
            "ending_light",
            &[("letter", "delivered")],
            &[],
            &[],
            "mus_ending_light",
            &["amb_platform_evening", "sfx_train_depart"],
            &["amb_train_interior"],
        ),
        (
            "ending_light",
            &[("letter", "burned")],
            &[],
            &[],
            "mus_ending_light",
            &["amb_platform_evening", "sfx_train_depart"],
            &[],
        ),
        (
            "ending_last_train",
            &[("offer", "rejected"), ("letter", "burned")],
            &[],
            &[],
            "mus_ending_last_train",
            &[
                "sfx_station_gong",
                "sfx_train_arrive",
                "sfx_train_doors",
                "sfx_train_depart",
                "amb_train_interior",
            ],
            &["sfx_drill", "amb_platform_evening"],
        ),
        (
            "ending_last_train",
            &[("offer", "accepted"), ("letter", "bench")],
            &["signed_last_morning"],
            &[],
            "mus_ending_last_train",
            &["amb_train_interior", "sfx_drill"],
            &[],
        ),
        (
            "last_333",
            &[("letter", "with_player")],
            &[],
            &[1],
            "mus_stranger_333",
            train_stops,
            &[],
        ),
        (
            "last_333",
            &[("letter", "with_player")],
            &[],
            &[0],
            "mus_stranger_333",
            train_stops,
            &[],
        ),
        (
            "last_333_sold",
            &[("offer", "accepted"), ("letter", "bench")],
            &[],
            &[],
            "mus_stranger_333",
            &[],
            &[],
        ),
        (
            "guest333_first",
            &[],
            &[],
            &[],
            "mus_stranger_333",
            &[],
            &[],
        ),
        (
            "guest333_question",
            &[],
            &[],
            &[],
            "mus_stranger_333",
            &[],
            &[],
        ),
        (
            "answer",
            &[("letter", "delivered")],
            &[],
            &[],
            "mus_night_calm_loop",
            train_stops,
            &[],
        ),
        (
            "franchise_visit",
            &[],
            &[],
            &[],
            "mus_franchise_nonstop",
            &[],
            &[],
        ),
        (
            "franchise_decision",
            &[("offer", "pending")],
            &[],
            &[1],
            "mus_franchise_nonstop",
            &[],
            &[],
        ),
        (
            "franchise_last",
            &[("offer", "pending"), ("letter", "hidden")],
            &[],
            &[1],
            "mus_franchise_nonstop",
            &[],
            &[],
        ),
        (
            "franchise_moves_in",
            &[("offer", "accepted")],
            &[],
            &[],
            "mus_franchise_nonstop",
            &["sfx_van_arrive", "sfx_ladder", "sfx_drill", "sfx_neon_on"],
            &[],
        ),
        (
            "act4_storm",
            &[],
            &[],
            &[],
            "mus_storm_night",
            &["sfx_power_outage"],
            &[],
        ),
        (
            "sindelar_storm",
            &[("offer", "pending")],
            &[],
            &[],
            "mus_storm_night",
            &[],
            &[],
        ),
        (
            "lamp_battery",
            &[],
            &[],
            &[],
            "mus_storm_night",
            &["sfx_battery_click"],
            &[],
        ),
    ];
    for (id, vars, flags, picks, music, want, never) in cases {
        let flags: Vec<&str> = if id.starts_with("ending_light") {
            good.iter().chain(flags.iter()).copied().collect()
        } else {
            flags.to_vec()
        };
        let reqs = scene_audio(&c, &loc, id, vars, &flags, picks);
        let what = format!("{id} {vars:?} {flags:?} {picks:?}");
        // the scene's music is the last it asks for (the café's comes back after it)
        let tracks = music_asked(&reqs);
        assert!(
            tracks.contains(&Some(music.to_string())),
            "{what}: no {music} in {tracks:?}"
        );
        if id.starts_with("ending_") {
            assert_eq!(
                tracks.last(),
                Some(&Some(music.to_string())),
                "{what}: the theme plays to the end"
            );
        }
        let sounds = sounds_asked(&reqs);
        for s in want {
            assert!(
                sounds.iter().any(|x| x == s),
                "{what}: no {s} in {sounds:?}"
            );
        }
        for s in never {
            assert!(!sounds.iter().any(|x| x == s), "{what}: {s} in {sounds:?}");
        }
        // every id is one the mixer knows; every loop it held is let go at the end
        for r in &reqs {
            match r {
                AudioRequest::Music { track: Some(t) } => {
                    assert!(Track::from_id(t).is_some(), "{what}: music {t}")
                }
                AudioRequest::Sfx { id: s, .. } => assert!(
                    s == "amb_rain_window_loop"
                        || Sfx::from_id(s).is_some()
                        || AmbLoop::from_id(s).is_some(),
                    "{what}: sound {s}"
                ),
                _ => {}
            }
        }
        if sounds.iter().any(|s| AmbLoop::from_id(s).is_some()) {
            assert_eq!(reqs.last(), Some(&AudioRequest::ReleaseLoops), "{what}");
        }
    }
}

/// Skipping a scene (hold Esc) keeps its music (the last it asks for) but plays none of the
/// one-shots it skips over, and still lets its loops go.
#[test]
fn a_skipped_ending_keeps_its_theme_and_lets_its_loops_go() {
    use crate::cutscene::{AudioRequest, StepInput};
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = load_i18n(&format!("{root}/assets/i18n")).expect("i18n");
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.world.debug_set_var("offer", "rejected");
    g.world.debug_set_var("letter", "burned");
    // play into the train-window epilogue (its interior loop held), then skip the rest
    g.stage_cutscene_at(&c, &loc, "ending_last_train", 0.0);
    let mut guard = 0;
    while g.player.exterior().is_none() && guard < 6000 {
        g.player.fast_forward_with(&loc, 0.25, &[]);
        guard += 1;
    }
    assert!(g.player.exterior().is_some(), "in the epilogue");
    let before = g.player.drain_audio_requests();
    assert!(before.contains(&AudioRequest::Sfx {
        id: "amb_train_interior".into(),
        volume: 0.9
    }));
    g.player.step(
        &loc,
        0.1,
        StepInput {
            skip: true,
            ..Default::default()
        },
    );
    assert!(!g.player.is_playing());
    let after = g.player.drain_audio_requests();
    assert!(
        !after
            .iter()
            .any(|r| matches!(r, AudioRequest::Sfx { volume, .. } if *volume > 0.0)),
        "no one-shot on skip: {after:?}"
    );
    assert_eq!(after.last(), Some(&AudioRequest::ReleaseLoops));
}
