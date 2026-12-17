//! Grandma Lida's lamp in the window (`sim::lamp`, 0.3.3): fixed in build mode, put back in
//! old saves, lit through a power cut, and taken away only the night after the sale.

use super::*;
use crate::content::{Content, Effect};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

fn finish(w: &mut World, c: &Content) {
    super::bot::finish_cutscenes(w, c);
}

/// A story café on the day of `night` (the nights before skipped).
fn day_of(c: &Content, night: u32) -> World {
    let mut w = World::new_story(c, Difficulty::Cozy);
    finish(&mut w, c);
    w.night = night;
    w.begin_day(c);
    w
}

/// The night has begun and the doors are open; its first scenes are done.
fn open(w: &mut World, c: &Content) {
    w.start_night(c);
    finish(w, c);
    w.skip_prep(c);
    finish(w, c);
}

fn sign(w: &mut World, c: &Content) {
    let mut ctx = EffectCtx::default();
    logic::run(
        w,
        c,
        &EffectSrc::None,
        &[Effect::SetVar("offer".into(), "accepted".into())],
        &mut ctx,
    );
}

/// An old save (before 0.3.3) didn't know which lamp was grandma's.
fn as_old_save(w: &mut World) -> World {
    w.story.lida_lamp = None;
    w.story.signed_night = None;
    let text = w.save_to_string().expect("saves");
    World::load_from_str(&text).expect("loads")
}

#[test]
fn grandmas_lamp_stays_where_she_put_it() {
    let c = content();
    let mut w = day_of(&c, 3);
    let uid = w.lida_lamp().expect("grandma's lamp in a new story");
    assert_eq!(w.window_light(&c), Some(uid), "it is «the light»");
    let p = w.furniture_by_uid(uid).cloned().unwrap();
    assert_eq!((p.x, p.y), lamp::GRANDMA_TILE);
    for cmd in [
        Command::MoveFurniture {
            uid,
            x: 16,
            y: 1,
            rot: 0,
        },
        Command::RotateFurniture { uid },
        Command::RemoveFurniture { uid },
        Command::MoveGroup {
            moves: vec![PieceMove {
                uid,
                x: 15,
                y: 1,
                rot: 0,
            }],
        },
    ] {
        assert_eq!(
            w.apply(&c, cmd.clone()),
            Err(CommandError::Fixed),
            "{cmd:?}"
        );
    }
    assert_eq!(w.in_use_reason(uid), Some(InUseReason::Fixed));
    let after = w.furniture_by_uid(uid).cloned().unwrap();
    assert_eq!(
        (after.x, after.y, after.rot),
        (p.x, p.y, p.rot),
        "untouched"
    );
    // it can still be switched on and off
    w.apply(&c, Command::SetFurnitureOn { uid, on: true })
        .unwrap();
    assert!(w.furniture_by_uid(uid).unwrap().on);
    // a lamp she bought herself moves like any other piece
    w.debug_set_money(50_000);
    w.apply(
        &c,
        Command::PlaceFurniture {
            def: "floor_lamp".into(),
            x: 10,
            y: 4,
            rot: 0,
        },
    )
    .unwrap();
    let mine = w
        .furniture()
        .iter()
        .filter(|p| p.def == "floor_lamp" && p.uid != uid)
        .map(|p| p.uid)
        .next()
        .unwrap();
    assert_eq!(w.in_use_reason(mine), None);
    w.apply(
        &c,
        Command::MoveFurniture {
            uid: mine,
            x: 10,
            y: 6,
            rot: 0,
        },
    )
    .unwrap();
    assert_eq!(w.window_light(&c), Some(uid), "still grandma's");
    // the sandbox has no Lida: its window lamp is an ordinary lamp
    let sb = World::new_sandbox(&c, SandboxSetup::default());
    assert_eq!(sb.lida_lamp(), None);
}

#[test]
fn an_old_save_keeps_a_moved_lamp_and_gets_a_sold_one_back() {
    let c = content();
    // moved before 0.3.3: it stays where the player put it, locked now
    let mut w = day_of(&c, 5);
    let uid = w.lida_lamp().unwrap();
    w.debug_move_piece(&c, uid, 16, 1, 0).unwrap();
    let mut back = as_old_save(&mut w);
    back.rebuild_caches(&c);
    assert_eq!(back.lida_lamp(), Some(uid));
    let p = back.furniture_by_uid(uid).unwrap();
    assert_eq!((p.x, p.y), (16, 1), "left where it is");
    assert_eq!(
        back.apply(&c, Command::RemoveFurniture { uid }),
        Err(CommandError::Fixed)
    );
    // sold before 0.3.3: back at grandma's spot, for nothing
    let mut w = day_of(&c, 5);
    let uid = w.lida_lamp().unwrap();
    w.debug_remove_piece(&c, uid);
    assert!(w.furniture_by_uid(uid).is_none());
    let mut back = as_old_save(&mut w);
    assert!(!back.furniture().iter().any(|p| p.def == "floor_lamp"));
    back.rebuild_caches(&c);
    let new = back.lida_lamp().expect("put back");
    let p = back.furniture_by_uid(new).unwrap();
    assert_eq!((p.x, p.y, p.def.as_str()), (6, 1, "floor_lamp"));
    assert_eq!(p.paid, 0, "never sold back for money");
    assert_eq!(back.window_light(&c), Some(new));
    // sold, and something stands on grandma's spot: the nearest free spot under a window
    let mut w = day_of(&c, 5);
    let uid = w.lida_lamp().unwrap();
    w.debug_remove_piece(&c, uid);
    assert!(super::commands::place_free(
        &mut w,
        &c,
        "plant_tall",
        6,
        1,
        0
    ));
    let mut back = as_old_save(&mut w);
    back.rebuild_caches(&c);
    let p = back.furniture_by_uid(back.lida_lamp().unwrap()).unwrap();
    assert_ne!((p.x, p.y), (6, 1));
    assert!(
        (p.x - 6).abs() <= 2 && p.y <= 2,
        "beside grandma's spot, under the window: {:?}",
        (p.x, p.y)
    );
    assert_eq!(back.window_light(&c), back.lida_lamp(), "by a window");
}

#[test]
fn the_lamp_burns_through_a_power_cut_and_tells_why_once() {
    let c = content();
    let mut w = day_of(&c, 6);
    open(&mut w, &c);
    let uid = w.lida_lamp().unwrap();
    w.apply(&c, Command::SetFurnitureOn { uid, on: true })
        .unwrap();
    assert!(w.window_light_on(&c));
    w.debug_fire_event(&c, "power_outage");
    assert!(w.blackout());
    assert!(w.window_light_on(&c), "its battery: WindowLightOn holds");
    assert!(w.eval_conditions(&c, &[crate::content::Condition::WindowLightOn]));
    let views = w.furniture_views(&c);
    for (p, v) in w.furniture().iter().zip(&views) {
        let light = c.furniture_def(&p.def).is_some_and(|d| d.has_tag("light"));
        if p.uid == uid {
            assert!(v.active, "grandma's lamp is lit");
        } else if light {
            assert!(!v.active, "{} goes dark", p.def);
        }
    }
    assert_eq!(
        w.playing_cutscene(),
        Some(lamp::BATTERY_SCENE),
        "why it stays lit"
    );
    finish(&mut w, &c);
    // the next power cut doesn't tell it again
    for _ in 0..70 * TICKS_PER_MINUTE {
        w.tick(&c);
    }
    assert!(!w.blackout());
    w.debug_fire_event(&c, "power_outage");
    assert_ne!(w.playing_cutscene(), Some(lamp::BATTERY_SCENE));
    // with the lamp off, a power cut has nothing to explain
    let mut w = day_of(&c, 6);
    open(&mut w, &c);
    w.apply(&c, Command::SetFurnitureOn { uid, on: false })
        .unwrap();
    w.debug_fire_event(&c, "power_outage");
    assert!(!w.window_light_on(&c));
    assert!(!w.story().played.contains(lamp::BATTERY_SCENE));
    // the sandbox's window lamp goes dark like the rest (no battery, no Lida)
    let mut sb = World::new_sandbox(&c, SandboxSetup::default());
    sb.start_night(&c);
    sb.skip_prep(&c);
    finish(&mut sb, &c);
    if let Some(l) = sb.window_light(&c) {
        sb.apply(&c, Command::SetFurnitureOn { uid: l, on: true })
            .unwrap();
        sb.debug_fire_event(&c, "power_outage");
        assert!(!sb.window_light_on(&c));
    }
}

#[test]
fn the_sale_changes_the_cafe_the_next_night() {
    let c = content();
    let mut w = day_of(&c, 22);
    open(&mut w, &c);
    let lamp_uid = w.lida_lamp().unwrap();
    sign(&mut w, &c);
    assert_eq!(w.signed_night(), Some(22));
    assert!(w.signed_franchise());
    assert!(!w.sold_to_franchise(), "tonight it is still Café Nocturne");
    assert_eq!(
        w.lida_lamp(),
        Some(lamp_uid),
        "the lamp is still in the window"
    );
    // a save tonight keeps the night of the signature
    let text = w.save_to_string().unwrap();
    let back = World::load_from_str(&text).unwrap();
    assert_eq!(back.signed_night(), Some(22));
    assert!(!back.sold_to_franchise());
    // the night ends; the day of night 23 still shows the café's own front
    w.run_night_headless(&c);
    finish(&mut w, &c);
    assert_eq!(w.night(), 23);
    assert!(!w.sold_to_franchise());
    assert!(w.lida_lamp().is_some());
    // night 23 opens with Šindelář coming for the lamp
    w.start_night(&c);
    assert_eq!(w.playing_cutscene(), Some(lamp::MOVE_IN_SCENE));
    assert!(!w.sold_to_franchise(), "not before the scene");
    finish(&mut w, &c);
    assert!(w.sold_to_franchise(), "NONSTOP 24 from now on");
    assert_eq!(w.lida_lamp(), None);
    assert!(w.furniture_by_uid(lamp_uid).is_none(), "he took it");
    assert_eq!(w.window_lamp_spot(), Some(lamp::GRANDMA_TILE));
    assert_eq!(w.window_light(&c), None);
    // nothing comes back on load
    let text = w.save_to_string().unwrap();
    let mut back = World::load_from_str(&text).unwrap();
    back.rebuild_caches(&c);
    assert!(back.sold_to_franchise());
    assert_eq!(back.lida_lamp(), None);
    assert!(!back.furniture().iter().any(|p| p.def == "floor_lamp"));
}

#[test]
fn an_old_save_after_the_sale_catches_up_on_load() {
    let c = content();
    // 0.3.2: signed on night 22, saved on day 26 — the sign was NONSTOP 24 already
    let mut w = day_of(&c, 26);
    w.debug_set_var("offer", "accepted");
    let mut back = as_old_save(&mut w);
    back.rebuild_caches(&c);
    assert_eq!(back.signed_night(), Some(22));
    assert!(
        back.sold_to_franchise(),
        "no second scene, it has been days"
    );
    assert_eq!(back.lida_lamp(), None);
    // signed on the last morning (a save of the ending): nothing changes before her train
    let mut w = day_of(&c, 30);
    w.debug_set_var("offer", "accepted");
    w.debug_set_flag("signed_last_morning");
    let mut back = as_old_save(&mut w);
    back.rebuild_caches(&c);
    assert_eq!(back.signed_night(), Some(30));
    assert!(!back.sold_to_franchise());
    assert!(back.lida_lamp().is_some());
}
