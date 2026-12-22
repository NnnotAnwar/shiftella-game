//! Sandbox town life (`sim::town_life`): the town's calendar of happenings (announced a day
//! ahead, sensible frequency, institution / season / weekday rules), the town's own regulars,
//! the milestone nights, bounded state over long runs, save/load, and the «Challenge» kept
//! exactly as it was (a happening there is announced and counted, nothing more).

use super::tests_sandbox::{bot_for, setup};
use super::town_life::{self, Goal};
use super::*;
use crate::content::handson::{Fx, HighlightKind};
use crate::content::{Content, Effect, Weekday};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).expect("content")
}

fn endless(c: &Content, seed: u64) -> World {
    World::new_sandbox(c, setup(c, seed, Difficulty::Cozy, "default"))
}

type Calendar = Vec<(u32, Option<String>)>;

/// Walks the calendar alone (no nights played): (night, happening) for nights 1..=n.
fn calendar(c: &Content, w: &mut World, n: u32) -> Calendar {
    let mut out = Vec::new();
    for night in 1..=n {
        w.night = night;
        town_life::on_day_start(w, c);
        let id = w.happening_on(night).map(|h| h.id.clone());
        // (as end_night does: the past goes into the history)
        if let Some(id) = &id {
            w.town_life.history.push((night, id.clone(), false));
        }
        out.push((night, id));
    }
    out
}

#[test]
fn the_data_is_valid_and_every_text_exists_in_four_languages() {
    let c = content();
    let d = town_life::data();
    assert!(d.happenings.len() >= 12, "a varied calendar");
    let root = env!("CARGO_MANIFEST_DIR");
    let i = crate::settings::load_i18n(&format!("{root}/assets/i18n")).unwrap();
    let mut keys: Vec<String> = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for h in &d.happenings {
        assert!(ids.insert(h.id.clone()), "{} twice", h.id);
        if let Some(inst) = &h.institution {
            assert!(
                c.sandbox.institutions.iter().any(|x| &x.id == inst),
                "{}: unknown institution {inst}",
                h.id
            );
        }
        for (g, _) in &h.mix {
            assert!(c.guest(g).is_some(), "{}: unknown guest {g}", h.id);
        }
        if let Goal::Served { guest, .. } = &h.goal {
            assert!(c.guest(guest).is_some(), "{}: unknown guest {guest}", h.id);
        }
        assert!(h.goal.count() > 0);
        // a small reward: reputation ≤ 3
        for fx in &h.reward {
            if let Fx::Core(Effect::Reputation(r)) = fx {
                assert!(*r <= 3.0, "{}: reputation {r}", h.id);
            }
        }
        keys.extend([
            h.name_key(),
            h.hint_key(),
            h.goal_key(),
            h.thanks_key(),
            h.caption_key(),
        ]);
    }
    for tier in ["new", "back", "familiar", "friend"] {
        for n in 1..=d.regulars.lines {
            keys.push(format!("town.regular.hello.{tier}.{n}"));
        }
        keys.push(format!("town.summary.regular.{tier}"));
    }
    for k in [
        "town.plan.tonight",
        "town.plan.milestone",
        "town.plan.milestone_hint",
        "town.tomorrow",
        "town.goal.target",
        "town.goal.progress",
        "town.hud.met",
        "town.hud.missed",
        "town.toast.tonight",
        "town.toast.met",
        "town.toast.met_body",
        "town.toast.milestone",
        "town.toast.milestone_body",
        "town.regular.label",
        "town.journal.milestone",
        "town.summary.title",
        "town.summary.met",
        "town.summary.missed",
        "town.summary.milestone",
        "town.summary.tomorrow",
        "town.log.tonight",
        "town.log.met",
        "town.log.milestone",
        "town.log.friend",
        "journal.caption.milestone",
        "journal.caption.town_regular",
    ] {
        keys.push(k.into());
    }
    for k in &keys {
        for lang in crate::i18n::Lang::ALL {
            assert!(i.has(lang, k), "{k} missing in {lang:?}");
        }
    }
    // the journal knows the three new polaroids
    for kind in [
        HighlightKind::Happening,
        HighlightKind::Milestone,
        HighlightKind::TownRegular,
    ] {
        assert!(
            c.handson.journal.rules.iter().any(|r| r.kind == kind),
            "{kind:?} has no journal rule"
        );
    }
}

#[test]
fn happenings_come_about_one_night_in_four_by_the_rules() {
    let c = content();
    let d = town_life::data();
    let (mut busy, mut nights) = (0, 0);
    let mut kinds = std::collections::HashSet::new();
    for seed in 1..=8u64 {
        let mut w = endless(&c, seed);
        let cal = calendar(&c, &mut w, 240);
        let mut last_of: std::collections::HashMap<String, u32> = Default::default();
        let mut quiet_run = 0;
        let mut longest_quiet = 0;
        for (i, (night, id)) in cal.iter().enumerate() {
            if *night < d.from_night {
                assert!(id.is_none(), "seed {seed}: a happening on night {night}");
                continue;
            }
            nights += 1;
            let Some(id) = id else {
                quiet_run += 1;
                longest_quiet = longest_quiet.max(quiet_run);
                continue;
            };
            busy += 1;
            quiet_run = 0;
            kinds.insert(id.clone());
            // never two nights in a row
            assert!(
                cal[i - 1].1.is_none(),
                "seed {seed}: nights {} and {night} both busy",
                night - 1
            );
            let h = town_life::def(id).unwrap();
            if let Some(inst) = &h.institution {
                assert!(
                    w.town().institutions.contains(inst),
                    "seed {seed}: {id} without {inst}"
                );
            }
            if !h.weekdays.is_empty() {
                let wd = Weekday::ALL[((night - 1) % 7) as usize];
                assert!(h.weekdays.contains(&wd), "{id} on {wd:?}");
            }
            if let Some(prev) = last_of.insert(id.clone(), *night) {
                assert!(
                    night - prev >= h.gap,
                    "{id} again after {} nights",
                    night - prev
                );
            }
        }
        // (a long quiet stretch only when nothing fits)
        assert!(
            longest_quiet <= 12,
            "seed {seed}: {longest_quiet} quiet nights in a row"
        );
    }
    let share = busy as f32 / nights as f32;
    assert!(
        (0.2..=0.45).contains(&share),
        "happenings on {:.0} % of nights",
        share * 100.0
    );
    assert!(kinds.len() >= 10, "only {} kinds over 8 towns", kinds.len());
}

#[test]
fn tomorrow_is_announced_and_stays_as_announced() {
    let c = content();
    let mut w = endless(&c, 5);
    let mut announced: Option<(u32, Option<String>)> = None;
    let mut seen = 0;
    for night in 1..=90u32 {
        w.night = night;
        town_life::on_day_start(&mut w, &c);
        let tonight = w.happening_on(night).map(|h| h.id.clone());
        if let Some((n, id)) = &announced {
            assert_eq!(*n, night);
            assert_eq!(id, &tonight, "night {night} changed since the day before");
        }
        seen += usize::from(tonight.is_some());
        if let Some(id) = &tonight {
            w.town_life.history.push((night, id.clone(), false));
        }
        announced = Some((night + 1, w.happening_on(night + 1).map(|h| h.id.clone())));
        assert!(w.town_life().calendar.len() <= town_life::data().plan_ahead as usize + 1);
    }
    assert!(seen >= 15);
}

#[test]
fn the_town_has_its_own_regulars() {
    let c = content();
    for seed in 1..=6u64 {
        let a = endless(&c, seed);
        let b = endless(&c, seed);
        let r = a.town_regulars();
        assert!(
            (3..=4).contains(&r.len()),
            "seed {seed}: {} regulars",
            r.len()
        );
        assert_eq!(r, b.town_regulars(), "deterministic per seed");
        let mut names = std::collections::HashSet::new();
        for x in r {
            assert!(names.insert(x.persona.name.clone()), "a name twice");
            assert_ne!(x.archetype, "travelers");
            let g = c.guest(&x.archetype).expect("archetype");
            if let Some(i) = &g.institution {
                assert!(a.town().institutions.contains(i));
            }
            assert!(!x.persona.name.is_empty() && !x.persona.name_ru.is_empty());
        }
    }
    // the story has none
    let s = World::new_story(&c, Difficulty::Classic);
    assert!(s.town_regulars().is_empty());
    assert!(s.happening_on(5).is_none());
}

/// A long Endless run: happenings met and photographed, the milestones, regulars who keep
/// coming and grow trust, the strangers' stories that start over, bounded state, save/load.
#[test]
fn a_long_endless_run_stays_lively_and_bounded() {
    let c = content();
    let seed = 7;
    let mut w = endless(&c, seed);
    let mut b = bot_for(seed, Difficulty::Cozy);
    let (mut tonight, mut met, mut arrived, mut late_stories) = (0, 0, 0, 0);
    let mut milestones = Vec::new();
    let mut town_lines = 0;
    while w.night() <= 105 {
        // the morning's polaroid: the best one (the bot takes the second one in four nights,
        // which made night 100's milestone photo hang on the bot's dice)
        if w.pending_polaroids().is_some() {
            w.apply(&c, Command::PickPolaroid { index: 0 }).unwrap();
        }
        let ev = b.run_night(&mut w, &c);
        for e in &ev {
            match e {
                SimEvent::HappeningTonight { .. } => tonight += 1,
                SimEvent::HappeningMet { .. } => met += 1,
                SimEvent::MilestoneNight { night } => milestones.push(*night),
                SimEvent::TownRegularArrived { .. } => arrived += 1,
                SimEvent::StoryNoticed { .. } if w.night() > 40 => late_stories += 1,
                _ => {}
            }
        }
        town_lines += w.last_summary().map_or(0, |s| s.town.len());
        let st = w.town_life();
        let d = town_life::data();
        assert!(st.history.len() <= d.history_max);
        assert!(st.calendar.len() <= d.plan_ahead as usize + 1);
        assert!(st.last.len() <= d.happenings.len());
        assert!(st.visits.len() <= st.regulars.len());
    }
    assert!(
        (20..=45).contains(&tonight),
        "{tonight} happenings in 105 nights"
    );
    assert!(met * 3 >= tonight, "only {met} of {tonight} happenings met");
    assert_eq!(milestones, vec![10, 25, 50, 100]);
    assert!(arrived >= 40, "the town's regulars came {arrived} times");
    assert!(
        w.town_regulars().iter().any(|r| r.tier() >= 1),
        "nobody grew familiar: {:?}",
        w.town_regulars()
            .iter()
            .map(|r| r.trust)
            .collect::<Vec<_>>()
    );
    assert!(
        late_stories >= 10,
        "strangers' stories after night 40: {late_stories}"
    );
    assert!(town_lines >= 60, "{town_lines} town lines in the mornings");
    // the journal shows them (and stays capped)
    let kinds: Vec<HighlightKind> = w.journal().iter().map(|e| e.highlight.kind).collect();
    assert!(kinds.contains(&HighlightKind::Milestone));
    assert!(kinds.contains(&HighlightKind::Happening));
    let jd = &c.handson.journal;
    assert!(w.journal().len() <= (jd.sandbox_recent + jd.sandbox_keepsakes) as usize);
    let m = w
        .journal()
        .iter()
        .find(|e| e.night == 100)
        .expect("night 100 kept");
    assert_eq!(m.highlight.kind, HighlightKind::Milestone);
    assert_eq!(
        w.town_night_title(100).map(|t| t.0),
        Some("town.journal.milestone".into())
    );
    // save → load → the same town and the same nights after
    let text = w.save_to_string().unwrap();
    let mut back = World::load_from_str(&text).unwrap();
    assert_eq!(back.town_life(), w.town_life());
    let mut b2 = bot_for(seed, Difficulty::Cozy);
    for _ in 0..3 {
        b.run_night(&mut w, &c);
        b2.run_night(&mut back, &c);
    }
    assert_eq!(back.town_life().calendar, w.town_life().calendar);
    assert_eq!(back.town_life().history, w.town_life().history);
    assert_eq!(back.town_regulars().len(), w.town_regulars().len());
}

/// «Challenge»: town life adds nothing — the same run with it switched off plays out to the
/// same money, reputation and season takings; the happening is still announced.
#[test]
fn the_challenge_keeps_its_numbers() {
    let c = content();
    for seed in [3u64, 11] {
        let run = |off: bool| {
            let mut w = World::new_sandbox(&c, setup(&c, seed, Difficulty::Classic, "challenge"));
            w.town_life.off = off;
            let mut b = bot_for(seed, Difficulty::Classic);
            let mut rows = Vec::new();
            let mut tonight = 0;
            while w.night() <= 32 && !w.is_closed() {
                let ev = b.run_night(&mut w, &c);
                tonight += ev
                    .iter()
                    .filter(|e| matches!(e, SimEvent::HappeningTonight { .. }))
                    .count();
                rows.push((w.money(), w.reputation(), w.challenge.earned));
            }
            (rows, tonight)
        };
        let (on, n_on) = run(false);
        let (off, n_off) = run(true);
        assert_eq!(on, off, "seed {seed}: town life changed the challenge");
        assert!(n_on >= 5, "seed {seed}: {n_on} happenings announced");
        assert_eq!(n_off, 0);
    }
}

/// Endless: a happening night really changes the night — its people come.
#[test]
fn an_endless_happening_brings_its_people() {
    let c = content();
    let (mut more, mut total) = (0, 0);
    for seed in 1..=6u64 {
        let mut w = endless(&c, seed);
        let mut b = bot_for(seed, Difficulty::Cozy);
        while w.night() <= 36 {
            let h = w.happening_on(w.night()).cloned();
            let ev = b.run_night(&mut w, &c);
            let Some(Goal::Served { guest, .. }) = h.map(|h| h.goal) else {
                continue;
            };
            total += 1;
            let came = ev
                .iter()
                .filter(
                    |e| matches!(e, SimEvent::GuestArrived { archetype, .. } if *archetype == guest),
                )
                .count();
            if came >= 3 {
                more += 1;
            }
        }
    }
    assert!(total >= 10, "only {total} served-goal happenings");
    assert!(
        more * 4 >= total * 3,
        "{more} of {total} brought 3+ parties"
    );
}
