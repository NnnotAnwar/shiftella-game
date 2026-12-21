//! Special one-off nights (`sim::special_night`): Štědrý večer on story night 27 and once a
//! year in the sandbox's winter; its toast, moments and quieter station; the phase underneath
//! untouched; the «Challenge» keeps its numbers; the town's planner leaves the night free.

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
            w.special_night(&c).is_some()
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
    assert!(special_night::rate_mul(&w, &c) < 1.0);
    assert!(special_night::train_off(&w, &c, "Os 2141"));
    assert!(special_night::mix_mul(&w, &c, "nurses") > 1.0);
    assert!(special_night::event_off(&w, &c, "student_party"));
    // the Challenge: look and flavour only
    let mut ch = World::new_sandbox(&c, setup(&c, 5, Difficulty::Classic, "challenge"));
    assert!(challenge::enabled(&ch));
    ch.town.season = 3;
    ch.night = 24;
    assert!(ch.special_night(&c).is_some());
    assert_eq!(special_night::rate_mul(&ch, &c), 1.0);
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
            if (night - 1) % 30 + 1 == 24 {
                assert!(
                    w.happening_on(night).is_none(),
                    "seed {seed} night {night}: a happening on Štědrý večer"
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
