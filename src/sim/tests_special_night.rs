//! Special one-off nights (`sim::special_night`): Štědrý večer on story night 27 and once a
//! year in the sandbox's winter; its toast, moments and quieter station; the phase underneath
//! untouched; the «Challenge» keeps its numbers; the town's planner leaves the night free.
//! Silvestr (Sandbox only, the last night of winter): busier with a surge before midnight,
//! its toast and lentils, the midnight's confetti, the New Year's night service; the story
//! and every other night untouched.

use super::tests_sandbox::setup;
use super::*;
use crate::content::Content;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");
const ID: &str = "stedry_vecer";

fn content() -> Content {
    Content::load(DATA).expect("content")
}

fn story_at(c: &Content, night: u32) -> World {
    let mut w = World::new_story(c, Difficulty::Cozy);
    w.night = night;
    w.begin_day(c);
    w
}

#[test]
fn story_night_27_is_stedry_vecer_and_the_phase_stays_first_snow() {
    let c = content();
    for n in 25..=30 {
        let w = story_at(&c, n);
        let special = w.special_night(&c).map(|s| s.id.as_str());
        assert_eq!(special, (n == 27).then_some(ID), "night {n}");
    }
    let w = story_at(&c, 27);
    assert_eq!(
        w.season_phase(&c).map(|p| p.id.as_str()),
        Some("first_snow")
    );
    // no main-story cutscene is keyed to that night
    for cs in &c.cutscenes.cutscenes {
        let s = format!("{:?}", cs.trigger);
        assert!(
            !s.contains("(27)") && !s.contains("night: 27"),
            "{} is on night 27",
            cs.id
        );
    }
}

#[test]
fn the_night_plays_quieter_with_its_toast_its_moments_and_no_regional_train() {
    let c = content();
    let mut w = World::new_story(&c, Difficulty::Cozy);
    w.night = 27;
    w.begin_day(&c);
    let day = w.drain_events();
    assert!(
        day.iter().any(
            |e| matches!(e, SimEvent::Toast { key } if key == "special_night.stedry_vecer.toast")
        ),
        "the toast at day start"
    );
    bot::finish_cutscenes(&mut w, &c);
    w.start_night(&c);
    let mut seen = Vec::new();
    let mut trains = Vec::new();
    while w.phase() == Phase::Night {
        w.tick(&c);
        bot::finish_cutscenes(&mut w, &c);
        for e in w.drain_events() {
            match e {
                SimEvent::MomentAvailable { id, .. } => {
                    // resolve ours at once (Karolina walks over), so the follow-up comes
                    if id == "m_extra_plate" {
                        let _ = w.apply(
                            &c,
                            Command::ResolveMoment {
                                id: id.clone(),
                                option: "set".into(),
                            },
                        );
                    }
                    seen.push(id)
                }
                SimEvent::TrainPassing { train, .. } => trains.push(train),
                _ => {}
            }
        }
    }
    for m in ["m_extra_plate", "m_walnut_shells"] {
        assert!(seen.iter().any(|x| x == m), "{m} offered: {seen:?}");
    }
    assert!(
        seen.iter().any(|x| x == "m_extra_plate_guest"),
        "the guest the plate was for: {seen:?}"
    );
    assert!(!trains.iter().any(|t| t == "Os 2141" || t == "Nex 9002"));
    assert!(trains.iter().any(|t| t == "EN 471"), "the night train runs");
    // the next night is ordinary again, without the first-snow toast repeating
    w.begin_day(&c);
    let next = w.drain_events();
    assert!(w.special_night(&c).is_none());
    assert!(
        !next
            .iter()
            .any(|e| matches!(e, SimEvent::Toast { key } if key.starts_with("special_night"))),
    );
}

#[test]
fn the_sandbox_has_it_once_a_year_and_the_challenge_keeps_its_numbers() {
    let c = content();
    let mut w = World::new_sandbox(&c, setup(&c, 5, Difficulty::Cozy, "default"));
    w.town.season = 3;
    let found: Vec<u32> = (1..=30)
        .filter(|n| {
            w.night = *n;
            w.special_night(&c).is_some_and(|s| s.id == ID)
        })
        .collect();
    assert_eq!(found, vec![24]);
    for s in 0..3 {
        w.town.season = s;
        w.night = 24;
        assert!(w.special_night(&c).is_none(), "season {s}");
    }
    // Endless: the numbers apply
    w.town.season = 3;
    w.night = 24;
    assert!(special_night::rate_mul(&w, &c, 0) < 1.0);
    assert!(special_night::train_off(&w, &c, "Os 2141"));
    assert!(special_night::mix_mul(&w, &c, "nurses") > 1.0);
    assert!(special_night::event_off(&w, &c, "student_party"));
    // the Challenge: look and flavour only
    let mut ch = World::new_sandbox(&c, setup(&c, 5, Difficulty::Classic, "challenge"));
    assert!(challenge::enabled(&ch));
    ch.town.season = 3;
    ch.night = 24;
    assert!(ch.special_night(&c).is_some());
    assert_eq!(special_night::rate_mul(&ch, &c, 0), 1.0);
    assert!(!special_night::train_off(&ch, &c, "Os 2141"));
    assert_eq!(special_night::mix_mul(&ch, &c, "nurses"), 1.0);
    assert!(!special_night::event_off(&ch, &c, "student_party"));
    assert!(ch.train_runs(&c, "Os 2141"));
}

#[test]
fn the_towns_planner_leaves_the_night_free() {
    let c = content();
    for seed in 1..=8u64 {
        let mut w = World::new_sandbox(&c, setup(&c, seed, Difficulty::Cozy, "default"));
        w.town.season = 3;
        for night in 1..=150 {
            w.night = night;
            town_life::on_day_start(&mut w, &c);
            if [24, 30].contains(&((night - 1) % 30 + 1)) {
                assert!(
                    w.happening_on(night).is_none(),
                    "seed {seed} night {night}: a happening on a special night"
                );
            }
            if let Some(h) = w.happening_on(night) {
                let id = h.id.clone();
                w.town_life.history.push((night, id, false));
            }
        }
    }
}

#[test]
fn every_text_exists_in_four_languages() {
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = crate::settings::load_i18n(&format!("{root}/assets/i18n")).unwrap();
    let n = c
        .handson
        .seasons
        .nights
        .iter()
        .find(|n| n.id == ID)
        .unwrap();
    let mut keys = vec![
        n.name_key(),
        n.toast_key(),
        n.plan_key(),
        format!("special_night.{ID}.event.first_snow"),
    ];
    for (_, m) in &n.moments {
        keys.push(format!("journal.caption.moment.{m}"));
    }
    keys.push("journal.caption.moment.m_extra_plate_guest".into());
    for m in ["m_extra_plate", "m_extra_plate_guest", "m_walnut_shells"] {
        let d = c.handson.moment(m).unwrap();
        keys.extend([d.title_key(), d.text_key()]);
        for o in &d.options {
            keys.extend([d.option_key(&o.id), d.result_key(&o.id)]);
        }
    }
    keys.retain(|k| k != "journal.caption.moment.m_extra_plate");
    for k in &keys {
        for lang in crate::i18n::Lang::ALL {
            assert!(i.has(lang, k), "{lang:?}: {k}");
        }
    }
}

/// Christmas Eve's waiting strip was Conductors and Cabbies while the regional train and a
/// freight were off: a night that cuts trains brings fewer train crews, not more.
#[test]
fn a_night_with_trains_off_brings_fewer_train_crews() {
    let c = content();
    for n in c.handson.seasons.nights.iter().filter(|n| !n.trains_off.is_empty()) {
        let crew = n.mix.iter().find(|m| m.0 == "train_crew").map_or(1.0, |m| m.1);
        assert!(crew < 1.0, "{}: train_crew × {crew} with trains off", n.id);
        let taxi = n.mix.iter().find(|m| m.0 == "taxi_drivers").map_or(1.0, |m| m.1);
        assert!(taxi <= 1.0, "{}: taxi_drivers × {taxi}", n.id);
    }
}

// ---------------------------------------------------------------------------------------------
// Silvestr
// ---------------------------------------------------------------------------------------------

const SILVESTR: &str = "silvestr";
const NIGHT_SERVICE: &str = "Os 3112";

fn winter_sandbox(c: &Content, seed: u64, diff: Difficulty, variant: &str, night: u32) -> World {
    let mut w = World::new_sandbox(c, setup(c, seed, diff, variant));
    w.town.season = 3;
    w.night = night;
    w
}

#[test]
fn silvestr_is_the_last_night_of_the_sandbox_winter_and_never_a_story_night() {
    let c = content();
    let mut w = winter_sandbox(&c, 5, Difficulty::Cozy, "default", 1);
    let found: Vec<u32> = (1..=30)
        .filter(|n| {
            w.night = *n;
            w.special_night(&c).is_some_and(|s| s.id == SILVESTR)
        })
        .collect();
    assert_eq!(found, vec![30]);
    // once a year: winter's night 30 in a later year too, never in the other seasons
    w.night = 150;
    assert_eq!(w.special_night(&c).map(|s| s.id.as_str()), Some(SILVESTR));
    for s in 0..3 {
        w.town.season = s;
        assert!(w.special_night(&c).is_none(), "season {s}");
    }
    // the story never has it, and keeps its timetable and its trains' minutes
    let def = c
        .handson
        .seasons
        .nights
        .iter()
        .find(|n| n.id == SILVESTR)
        .unwrap();
    assert!(def.story_night.is_none());
    let mut s = World::new_story(&c, Difficulty::Cozy);
    for n in 1..=30 {
        s.night = n;
        assert!(
            s.special_night(&c).is_none_or(|x| x.id != SILVESTR),
            "story night {n}"
        );
        assert!(!s.train_runs(&c, NIGHT_SERVICE), "story night {n}");
        assert!(
            !logic::train_minutes(&s, &c).contains(&160),
            "story night {n}"
        );
    }
    assert_eq!(
        logic::train_minutes(&s, &c),
        vec![47, 135, 232, 333, 440],
        "the story's train minutes are the timetable they always were"
    );
}

#[test]
fn silvestr_plays_its_toast_moments_midnight_and_night_service() {
    let c = content();
    let mut w = winter_sandbox(&c, 11, Difficulty::Cozy, "default", 30);
    w.begin_day(&c);
    let day = w.drain_events();
    assert!(
        day.iter()
            .any(|e| matches!(e, SimEvent::Toast { key } if key == "special_night.silvestr.toast")),
        "the toast at day start"
    );
    bot::finish_cutscenes(&mut w, &c);
    w.start_night(&c);
    let mut seen = Vec::new();
    let mut trains = Vec::new();
    let mut midnight = None;
    let mut confetti_before = None;
    while w.phase() == Phase::Night {
        let dirt = w.dirt();
        w.tick(&c);
        bot::finish_cutscenes(&mut w, &c);
        for e in w.drain_events() {
            match e {
                SimEvent::MomentAvailable { id, .. } => seen.push(id),
                SimEvent::TrainPassing { train, .. } => trains.push(train),
                SimEvent::Toast { key } if key == "special_night.silvestr.midnight" => {
                    midnight = Some(w.minute());
                    confetti_before = Some((dirt, w.dirt()));
                }
                _ => {}
            }
        }
        if w.phase() == Phase::Night && w.minute() == 119 {
            assert!(!w.confetti_on_floor(&c), "no confetti before midnight");
        }
        if w.phase() == Phase::Night && w.minute() == 121 {
            assert!(
                w.confetti_on_floor(&c),
                "the floor's blots are confetti after midnight"
            );
        }
    }
    for m in ["m_new_year_toast", "m_cocka"] {
        assert!(seen.iter().any(|x| x == m), "{m} offered: {seen:?}");
    }
    assert_eq!(midnight, Some(120), "the clock moment at 00:00");
    let (before, after) = confetti_before.unwrap();
    assert!(
        after > before + 0.2,
        "the confetti on the floor: {before} → {after}"
    );
    assert!(
        trains.iter().any(|t| t == NIGHT_SERVICE),
        "the night service: {trains:?}"
    );
    assert!(
        !trains.iter().any(|t| t == "Nex 9002"),
        "no freight tonight: {trains:?}"
    );
    assert!(
        trains.iter().any(|t| t == "EN 471"),
        "the night express runs"
    );
    // the morning after: still confetti on the floor till the next night opens; the next
    // night is an ordinary one (spring's first) without the night service
    assert_eq!(w.phase(), Phase::Day);
    assert!(w.confetti_on_floor(&c), "the morning after");
    assert!(w.special_night(&c).is_none());
    assert!(!w.train_runs(&c, NIGHT_SERVICE));
    w.start_night(&c);
    assert!(!w.confetti_on_floor(&c));
}

#[test]
fn silvestr_in_the_challenge_is_look_and_flavour_only() {
    let c = content();
    let w = winter_sandbox(&c, 5, Difficulty::Classic, "challenge", 30);
    assert!(challenge::enabled(&w));
    assert_eq!(w.special_night(&c).map(|s| s.id.as_str()), Some(SILVESTR));
    for h in 0..8 {
        assert_eq!(special_night::rate_mul(&w, &c, h), 1.0);
    }
    assert_eq!(special_night::mix_mul(&w, &c, "clubbers"), 1.0);
    assert_eq!(special_night::regulars_more(&w, &c), 0.0);
    assert!(w.train_runs(&c, "Nex 9002"));
    assert!(
        !w.train_runs(&c, NIGHT_SERVICE),
        "no extra train in the Challenge"
    );
    assert!(!logic::train_minutes(&w, &c).contains(&160));
    // Endless: the numbers apply
    let e = winter_sandbox(&c, 5, Difficulty::Cozy, "default", 30);
    assert!(
        special_night::rate_mul(&e, &c, 1) > 1.3,
        "the surge before midnight"
    );
    assert!(
        special_night::rate_mul(&e, &c, 2) < 1.0,
        "the quiet right after"
    );
    assert!(special_night::mix_mul(&e, &c, "clubbers") > 1.0);
    assert!(special_night::regulars_more(&e, &c) > 0.0);
    assert!(e.train_runs(&c, NIGHT_SERVICE));
    assert!(!e.train_runs(&c, "Nex 9002"));
    assert!(special_night::event_off(&e, &c, "health_inspection"));
    assert!(!special_night::event_off(&e, &c, "student_party"));
}

/// The same café on the same night with and without Silvestr (seasons.ron without it): more
/// guests, more of them young, a surge in the hour before midnight — and no more turned away
/// at the door than a little (within capacity).
#[test]
fn silvestr_brings_more_guests_and_a_surge_before_midnight_within_capacity() {
    let c = content();
    let mut plain = c.clone();
    plain.handson.seasons.nights.retain(|n| n.id != SILVESTR);
    #[derive(Default, Debug)]
    struct Tally {
        arrived: u32,
        turned_away: u32,
        hour_23: u32,
        hour_00: u32,
        young: u32,
    }
    let play = |content: &Content, seed: u64| -> Tally {
        let mut w = winter_sandbox(content, seed, Difficulty::Cozy, "default", 30);
        let mut b = super::tests_sandbox::bot_for(seed, Difficulty::Cozy);
        let mut t = Tally::default();
        let mut at_23 = 0;
        let mut at_00 = 0;
        let mut at_01 = 0;
        let mut young = std::collections::BTreeSet::new();
        b.run_night_watched(&mut w, content, |w| {
            for p in &w.parties {
                if p.archetype == "clubbers" || p.archetype == "students" {
                    young.insert(p.id);
                }
            }
            if w.phase() != Phase::Night || w.in_prep() {
                return;
            }
            let m = w.minute();
            let n = w.tonight.guests_arrived;
            if m <= 60 {
                at_23 = n;
            }
            if m <= 120 {
                at_00 = n;
            }
            if m <= 180 {
                at_01 = n;
            }
        });
        let s = w.summaries.last().unwrap();
        t.arrived = s.guests_arrived;
        t.turned_away = s.guests_turned_away;
        t.hour_23 = at_00 - at_23;
        t.hour_00 = at_01 - at_00;
        t.young = young.len() as u32;
        t
    };
    let (mut a, mut b) = (Tally::default(), Tally::default());
    // (`SILVESTR_SEEDS=n` for a longer look; the numbers are noisy below ~20 nights)
    let seeds: u64 = std::env::var("SILVESTR_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    for seed in 1..=seeds {
        let x = play(&c, seed);
        let y = play(&plain, seed);
        for (sum, one) in [(&mut a, x), (&mut b, y)] {
            sum.arrived += one.arrived;
            sum.turned_away += one.turned_away;
            sum.hour_23 += one.hour_23;
            sum.hour_00 += one.hour_00;
            sum.young += one.young;
        }
    }
    eprintln!("silvestr {a:?}\nplain    {b:?}");
    assert!(a.arrived > b.arrived, "more guests: {a:?} vs {b:?}");
    assert!(
        (a.arrived as f32) < b.arrived as f32 * 1.4,
        "a moderate bump, not a rush: {a:?} vs {b:?}"
    );
    assert!(
        a.hour_23 > b.hour_23,
        "the surge before midnight: {a:?} vs {b:?}"
    );
    // right after midnight the walk-ins drop (everybody's out under the fireworks); the night
    // express and the New Year's night service still bring their passengers in that hour
    assert!(
        a.hour_00 as f32 / b.hour_00 as f32 + 0.15 < a.hour_23 as f32 / b.hour_23 as f32,
        "the surge is before midnight, not after: {a:?} vs {b:?}"
    );
    assert!(
        (a.hour_00 as f32) < b.hour_00 as f32 * 1.1,
        "no rush after midnight: {a:?} vs {b:?}"
    );
    assert!(
        a.young > b.young,
        "the young and the partygoers: {a:?} vs {b:?}"
    );
    assert!(
        a.turned_away <= b.turned_away + a.arrived / 10,
        "within capacity: {a:?} vs {b:?}"
    );
}

#[test]
fn silvestr_texts_exist_in_four_languages() {
    let c = content();
    let root = env!("CARGO_MANIFEST_DIR");
    let i = crate::settings::load_i18n(&format!("{root}/assets/i18n")).unwrap();
    let n = c
        .handson
        .seasons
        .nights
        .iter()
        .find(|n| n.id == SILVESTR)
        .unwrap();
    let mut keys = vec![
        n.name_key(),
        n.toast_key(),
        n.plan_key(),
        n.midnight_key(),
        "train.os_3112.name".to_string(),
    ];
    for e in ["first_snow", "student_party", "concert_crowd"] {
        keys.push(format!("special_night.{SILVESTR}.event.{e}"));
    }
    for (_, m) in &n.moments {
        keys.push(format!("journal.caption.moment.{m}"));
        let d = c.handson.moment(m).unwrap();
        keys.extend([d.title_key(), d.text_key()]);
        for o in &d.options {
            keys.extend([d.option_key(&o.id), d.result_key(&o.id)]);
        }
    }
    for k in &keys {
        for lang in crate::i18n::Lang::ALL {
            assert!(i.has(lang, k), "{lang:?}: {k}");
        }
    }
}
