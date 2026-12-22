//! «Lida's café, restored» (`restore.ron`, `sim::restore`): start → in progress → done, the
//! same day's undo, the gates, saves mid-project, old saves, Sandbox, the one-time line.

use super::*;
use crate::content::Content;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

/// The day of story night `n` (cutscenes done, money for restoring).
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

/// Plays tonight to the next morning (doors opened, everything automatic).
fn play_night(w: &mut World, c: &Content) -> Vec<SimEvent> {
    let mut out = Vec::new();
    w.start_night(c);
    let mut guard = 0;
    while w.phase() == Phase::Night && guard < 40_000 {
        if w.waiting_for_doors() {
            let _ = w.apply(c, Command::OpenDoors);
        } else if w.waiting_to_close() {
            let _ = w.apply(c, Command::CloseUp);
        }
        w.tick(c);
        bot::finish_cutscenes(w, c);
        out.extend(w.drain_events());
        guard += 1;
    }
    bot::finish_cutscenes(w, c);
    out.extend(w.drain_events());
    out
}

fn status(w: &World, c: &Content, id: &str) -> RestoreStatus {
    w.restorations(c)
        .cards
        .into_iter()
        .find(|k| k.id == id)
        .unwrap()
        .status
}

/// The coziness the finished projects add (measured: the same café with and without them).
fn cozy_gain(w: &mut World, c: &Content) -> f32 {
    let with = w.coziness().value;
    let saved = w.build.restore.clone();
    for p in w.build.restore.projects.values_mut() {
        p.done = None;
    }
    atmos::recompute(w, c);
    let without = w.coziness().value;
    w.build.restore = saved;
    atmos::recompute(w, c);
    with - without
}

#[test]
fn restore_content_is_sane() {
    let c = content();
    let r = &c.build.restore;
    let cafe: Vec<_> = r.projects.iter().filter(|p| !p.town).collect();
    assert!((6..=8).contains(&cafe.len()));
    let total: u32 = cafe.iter().map(|p| p.price).sum();
    // a late-game sink: most of the ≈55,000 CZK a Cozy story has by night 27, not all
    assert!((30_000..=60_000).contains(&total), "{total}");
    for p in &r.projects {
        assert!((3_000..=15_000).contains(&p.price), "{}", p.id);
        assert!((1..=2).contains(&p.days), "{}", p.id);
    }
    let cozy: f32 = r.projects.iter().map(|p| p.coziness).sum();
    assert!(cozy <= r.max_bonus + 0.01 && r.max_bonus <= 10.0);
    // «A gift to the town»: a short chain for the final act, about what a Cozy story has
    // left at its end (≈ 15–30 k)
    let town: Vec<_> = r.projects.iter().filter(|p| p.town).collect();
    assert!((2..=4).contains(&town.len()));
    let total: u32 = town.iter().map(|p| p.price).sum();
    assert!((15_000..=35_000).contains(&total), "{total}");
    assert!(town.iter().all(|p| p.from_night >= 18));
}

#[test]
fn a_broken_town_chain_fails_validation() {
    let mut c = content();
    let i18n =
        crate::i18n::I18n::load(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/i18n")).unwrap();
    assert!(c.validate(&i18n).is_ok());
    let i = c
        .build
        .restore
        .projects
        .iter()
        .position(|p| p.id == "awning")
        .unwrap();
    c.build.restore.projects[i].after = Some("book_box".into());
    let problems = c.validate(&i18n).unwrap_err();
    assert!(
        problems.iter().any(|p| p.contains("`awning`")),
        "{problems:?}"
    );
}

#[test]
fn a_project_is_bought_worked_on_and_finished() {
    let c = content();
    let mut w = day(&c, 12);
    let id = "windows";
    let days = c.build.restore_project(id).unwrap().days;
    assert_eq!(status(&w, &c, id), RestoreStatus::Available);
    let money = w.money();
    w.apply(&c, Command::Restore { id: id.into() }).unwrap();
    let ev = w.drain_events();
    assert!(
        ev.iter()
            .any(|e| matches!(e, SimEvent::RestoreStarted { id: i, .. } if i == id))
    );
    assert_eq!(w.money(), money - 7_000);
    assert!(matches!(
        status(&w, &c, id),
        RestoreStatus::InProgress {
            ready: 13,
            undo: true
        }
    ));
    assert_eq!(w.restore_visuals(&c).len(), 1);
    assert!(!w.restore_visuals(&c)[0].done);
    // twice? no
    assert_eq!(
        w.apply(&c, Command::Restore { id: id.into() }),
        Err(CommandError::AlreadyPlaced)
    );
    assert_eq!(w.restore_bonus(&c), 0.0);
    let mut finished = false;
    for _ in 0..days {
        let ev = play_night(&mut w, &c);
        finished |= ev
            .iter()
            .any(|e| matches!(e, SimEvent::RestoreFinished { id: i } if i == id));
    }
    assert!(finished);
    assert_eq!(status(&w, &c, id), RestoreStatus::Done { night: 12 + days });
    assert!(w.restore_visuals(&c)[0].done);
    assert_eq!(w.restored(&c), vec![(id.to_string(), 12 + days)]);
    // the coziness meter gains exactly the project's points
    let gain = cozy_gain(&mut w, &c);
    assert!((gain - 1.5).abs() < 0.01, "{gain}");
    assert!((w.restore_bonus(&c) - 1.5).abs() < 0.01);
}

#[test]
fn a_two_night_project_is_still_in_progress_after_one_night() {
    let c = content();
    let mut w = day(&c, 16);
    w.apply(
        &c,
        Command::Restore {
            id: "parquet".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    assert!(matches!(
        status(&w, &c, "parquet"),
        RestoreStatus::InProgress {
            ready: 18,
            undo: false
        }
    ));
    play_night(&mut w, &c);
    assert_eq!(status(&w, &c, "parquet"), RestoreStatus::Done { night: 18 });
}

#[test]
fn undo_refunds_the_same_day_only() {
    let c = content();
    let mut w = day(&c, 12);
    let money = w.money();
    w.apply(
        &c,
        Command::Restore {
            id: "photos".into(),
        },
    )
    .unwrap();
    w.apply(
        &c,
        Command::CancelRestore {
            id: "photos".into(),
        },
    )
    .unwrap();
    assert_eq!(w.money(), money);
    assert_eq!(status(&w, &c, "photos"), RestoreStatus::Available);
    assert!(w.build.restore.projects.is_empty());
    // bought again, the night played: the work has begun
    w.apply(
        &c,
        Command::Restore {
            id: "photos".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    assert!(
        w.apply(
            &c,
            Command::CancelRestore {
                id: "photos".into()
            }
        )
        .is_err()
    );
    assert_eq!(
        w.apply(&c, Command::CancelRestore { id: "brass".into() }),
        Err(CommandError::NothingToUndo)
    );
}

#[test]
fn the_gates_hold() {
    let c = content();
    // too early
    let mut w = day(&c, 5);
    assert_eq!(status(&w, &c, "clock"), RestoreStatus::Locked { night: 24 });
    assert_eq!(
        w.apply(&c, Command::Restore { id: "clock".into() }),
        Err(CommandError::NotUnlocked)
    );
    // not enough money
    let mut w2 = day(&c, 24);
    w2.econ.money = 1_000;
    assert!(matches!(
        w2.apply(&c, Command::Restore { id: "clock".into() }),
        Err(CommandError::NotEnoughMoney { need: 14_000, .. })
    ));
    // the piece it restores isn't in the café
    let juke: Vec<u32> = w2
        .furniture()
        .iter()
        .filter(|p| p.def == "jukebox")
        .map(|p| p.uid)
        .collect();
    if !juke.is_empty() {
        w2.econ.money = 100_000;
        for uid in juke {
            let _ = w2.apply(&c, Command::RemoveFurniture { uid });
        }
        if !w2.furniture().iter().any(|p| p.def == "jukebox") {
            assert_eq!(
                status(&w2, &c, "jukebox"),
                RestoreStatus::Needs {
                    def: "jukebox".into()
                }
            );
            assert_eq!(
                w2.apply(
                    &c,
                    Command::Restore {
                        id: "jukebox".into()
                    }
                ),
                Err(CommandError::Locked)
            );
        }
    }
    // only by day
    w.night = 12;
    w.start_night(&c);
    assert_eq!(
        w.apply(
            &c,
            Command::Restore {
                id: "photos".into()
            }
        ),
        Err(CommandError::WrongPhase)
    );
    assert!(matches!(
        w.apply(&c, Command::Restore { id: "nope".into() }),
        Err(CommandError::UnknownId(_))
    ));
}

#[test]
fn a_save_mid_project_loads_and_finishes() {
    let c = content();
    let mut w = day(&c, 14);
    w.apply(
        &c,
        Command::Restore {
            id: "jukebox".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    let text = w.save_to_string().unwrap();
    let mut back = World::load_from_str(&text).unwrap();
    back.rebuild_caches(&c);
    assert_eq!(back.build.restore, w.build.restore);
    assert!(matches!(
        status(&back, &c, "jukebox"),
        RestoreStatus::InProgress {
            ready: 16,
            undo: false
        }
    ));
    play_night(&mut back, &c);
    assert_eq!(
        status(&back, &c, "jukebox"),
        RestoreStatus::Done { night: 16 }
    );
}

#[test]
fn old_saves_load_with_nothing_restored() {
    let c = content();
    for text in [
        include_str!("testdata/save_v1_story_day3.ron"),
        include_str!("testdata/save_v1_sandbox_night.ron"),
    ] {
        let mut w = World::load_from_str(text).unwrap();
        w.rebuild_caches(&c);
        assert_eq!(w.build.restore, restore::RestoreState::default());
        assert!(w.restore_visuals(&c).is_empty());
        assert_eq!(w.restorations(&c).done, 0);
        for _ in 0..50 {
            w.tick(&c);
        }
    }
}

#[test]
fn sandbox_restores_too() {
    let c = content();
    let mut w = World::new_sandbox(
        &c,
        SandboxSetup {
            seed: 7,
            difficulty: Difficulty::Cozy,
            ..Default::default()
        },
    );
    w.sys.tutorial_off = true;
    w.night = 12;
    w.begin_day(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.econ.money = 50_000;
    w.drain_events();
    w.apply(
        &c,
        Command::Restore {
            id: "photos".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    assert_eq!(status(&w, &c, "photos"), RestoreStatus::Done { night: 13 });
    // the line comes the night after (Mirek doesn't come to a sandbox: Karolina says hers)
    let ev = play_night(&mut w, &c);
    let lines: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e, SimEvent::RestoreVignette { .. }))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(w.build.restore.projects["photos"].told);
}

#[test]
fn one_line_a_night_and_each_line_once() {
    let c = content();
    let mut w = day(&c, 16);
    for id in ["photos", "brass", "windows"] {
        w.apply(&c, Command::Restore { id: id.into() }).unwrap();
    }
    play_night(&mut w, &c);
    let mut said = Vec::new();
    for _ in 0..4 {
        let ev = play_night(&mut w, &c);
        let n: Vec<String> = ev
            .iter()
            .filter_map(|e| match e {
                SimEvent::RestoreVignette { id, speaker, .. } => Some(format!("{id}:{speaker}")),
                _ => None,
            })
            .collect();
        assert!(n.len() <= 1, "{n:?}");
        said.extend(n);
    }
    let mut ids: Vec<&str> = said.iter().map(|s| s.split(':').next().unwrap()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), said.len(), "a line twice: {said:?}");
    assert_eq!(said.len(), 3, "{said:?}");
}

#[test]
fn the_first_unlock_day_hints_once() {
    let c = content();
    let first = c
        .build
        .restore
        .projects
        .iter()
        .map(|p| p.from_night)
        .min()
        .unwrap();
    let mut w = day(&c, first - 1);
    assert_eq!(w.build.restore.hint_night, 0);
    let ev = play_night(&mut w, &c);
    let hints = |ev: &[SimEvent]| {
        ev.iter()
            .filter(|e| matches!(e, SimEvent::RestoreHint))
            .count()
    };
    assert_eq!(hints(&ev), 1);
    assert_eq!(w.build.restore.hint_night, first);
    // once per save: not again, also not after a save / load
    let text = w.save_to_string().unwrap();
    let mut w = World::load_from_str(&text).unwrap();
    w.rebuild_caches(&c);
    let ev = play_night(&mut w, &c);
    assert_eq!(hints(&ev), 0);
    assert_eq!(w.build.restore.hint_night, first);
}

/// The headless balance bot never restores the café, and on Classic it never reaches the
/// town's gift while payments are due (Classic stays exactly as hard).
#[test]
fn the_balance_bot_never_restores() {
    let c = content();
    let mut w = World::new_story_seeded(&c, Difficulty::Classic, 99);
    let mut bot = bot::PlayerBot::new(bot::BotConfig {
        seed: 99,
        ..Default::default()
    });
    while w.night() < 28 && !w.is_closed() {
        let _ = bot.run_night(&mut w, &c);
    }
    assert!(w.build.restore.projects.is_empty());
}

// ───────────────────────── «A gift to the town» ─────────────────────────

const TOWN: [&str; 3] = ["bench", "awning", "book_box"];

#[test]
fn the_town_gift_waits_for_its_night() {
    let c = content();
    let mut w = day(&c, 19);
    for id in TOWN {
        assert_eq!(status(&w, &c, id), RestoreStatus::Locked { night: 20 });
    }
    assert_eq!(
        w.apply(&c, Command::Restore { id: "bench".into() }),
        Err(CommandError::NotUnlocked)
    );
    // its first day: Karolina's hint, once per save
    let ev = play_night(&mut w, &c);
    let hints = |ev: &[SimEvent]| {
        ev.iter()
            .filter(|e| matches!(e, SimEvent::TownGiftHint))
            .count()
    };
    assert_eq!(hints(&ev), 1);
    assert_eq!(w.build.restore.town_hint_night, 20);
    assert_eq!(status(&w, &c, "bench"), RestoreStatus::Available);
    let ev = play_night(&mut w, &c);
    assert_eq!(hints(&ev), 0);
}

#[test]
fn the_town_gift_is_built_stage_by_stage() {
    let c = content();
    let mut w = day(&c, 20);
    assert_eq!(status(&w, &c, "bench"), RestoreStatus::Available);
    assert_eq!(
        status(&w, &c, "awning"),
        RestoreStatus::After { id: "bench".into() }
    );
    assert_eq!(
        status(&w, &c, "book_box"),
        RestoreStatus::After {
            id: "awning".into()
        }
    );
    // a later stage can't jump the queue
    assert_eq!(
        w.apply(
            &c,
            Command::Restore {
                id: "awning".into()
            }
        ),
        Err(CommandError::Locked)
    );
    let v = w.restorations(&c);
    assert_eq!((v.done, v.total, v.town_done, v.town_total), (0, 6, 0, 3));
    assert_eq!(
        v.available, 6,
        "five café projects (the clock from 24) + the bench"
    );
    assert_eq!(v.town_current().unwrap().id, "bench");
    let money = w.money();
    w.apply(&c, Command::Restore { id: "bench".into() })
        .unwrap();
    assert_eq!(w.money(), money - 6_000);
    // the next stage still waits while the bench is being worked on
    assert_eq!(
        status(&w, &c, "awning"),
        RestoreStatus::After { id: "bench".into() }
    );
    assert_eq!(w.town_gift_next(&c), None);
    play_night(&mut w, &c);
    assert_eq!(status(&w, &c, "bench"), RestoreStatus::Done { night: 21 });
    assert_eq!(w.town_gift_next(&c), Some(("awning".into(), 12_000)));
    w.apply(
        &c,
        Command::Restore {
            id: "awning".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    assert!(matches!(
        status(&w, &c, "awning"),
        RestoreStatus::InProgress { ready: 23, .. }
    ));
    play_night(&mut w, &c);
    w.apply(
        &c,
        Command::Restore {
            id: "book_box".into(),
        },
    )
    .unwrap();
    let ev = play_night(&mut w, &c);
    assert!(
        ev.iter()
            .any(|e| matches!(e, SimEvent::RestoreFinished { id } if id == "book_box"))
    );
    let v = w.restorations(&c);
    assert_eq!((v.done, v.town_done), (0, 3));
    assert_eq!(v.town_current().unwrap().id, "book_box");
    assert_eq!(w.town_gift_next(&c), None);
    // the café's art shows all three, the meter has their two points
    let looks: Vec<_> = w
        .restore_visuals(&c)
        .iter()
        .map(|v| (v.look, v.done))
        .collect();
    assert_eq!(looks.len(), 3);
    assert!(looks.iter().all(|l| l.1));
    assert!((w.restore_bonus(&c) - 2.0).abs() < 0.01);
    assert!((cozy_gain(&mut w, &c) - 2.0).abs() < 0.3);
}

#[test]
fn the_town_gift_counts_under_the_shared_cap() {
    let c = content();
    let mut w = day(&c, 26);
    for d in &c.build.restore.projects {
        w.debug_restore(&c, &d.id, true, true);
    }
    assert!((w.restore_bonus(&c) - c.build.restore.max_bonus).abs() < 0.01);
}

#[test]
fn a_save_mid_town_gift_loads_and_goes_on() {
    let c = content();
    let mut w = day(&c, 20);
    w.apply(&c, Command::Restore { id: "bench".into() })
        .unwrap();
    play_night(&mut w, &c);
    w.apply(
        &c,
        Command::Restore {
            id: "awning".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    let text = w.save_to_string().unwrap();
    let mut back = World::load_from_str(&text).unwrap();
    back.rebuild_caches(&c);
    assert_eq!(back.build.restore, w.build.restore);
    assert_eq!(back.build.restore.town_hint_night, 20);
    assert!(matches!(
        status(&back, &c, "awning"),
        RestoreStatus::InProgress {
            ready: 23,
            undo: false
        }
    ));
    play_night(&mut back, &c);
    assert_eq!(
        status(&back, &c, "awning"),
        RestoreStatus::Done { night: 23 }
    );
    assert_eq!(status(&back, &c, "book_box"), RestoreStatus::Available);
}

#[test]
fn a_town_stage_says_its_line_once() {
    let c = content();
    let mut w = day(&c, 20);
    w.apply(&c, Command::Restore { id: "bench".into() })
        .unwrap();
    play_night(&mut w, &c);
    let mut said = Vec::new();
    for _ in 0..3 {
        for e in play_night(&mut w, &c) {
            if let SimEvent::RestoreVignette { id, .. } = e {
                said.push(id);
            }
        }
    }
    assert_eq!(said, vec!["bench".to_string()]);
}

/// The player-bot's rule: a stage only with every debt payment still due put aside.
#[test]
fn the_bot_builds_the_town_gift_only_with_the_payments_safe() {
    let c = content();
    for (diff, money, buys) in [
        // night 26: 15 000 (n28) + 30 000 (n30) still due
        (Difficulty::Classic, 55_000, false),
        (Difficulty::Classic, 62_000, true),
        (Difficulty::Cozy, 52_000, false),
        (Difficulty::Cozy, 57_000, true),
    ] {
        let mut w = World::new_story(&c, diff);
        w.sys.tutorial_off = true;
        w.night = 26;
        w.begin_day(&c);
        bot::finish_cutscenes(&mut w, &c);
        w.econ.money = money;
        bot::build_town_gift(&mut w, &c);
        assert_eq!(
            w.build.restore.projects.contains_key("bench"),
            buys,
            "{diff:?} {money}"
        );
    }
    // a sandbox has no debt: with money to spare the bot builds stage after stage
    let mut w = World::new_sandbox(
        &c,
        SandboxSetup {
            seed: 3,
            difficulty: Difficulty::Cozy,
            ..Default::default()
        },
    );
    w.sys.tutorial_off = true;
    w.night = 20;
    w.begin_day(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.econ.money = 90_000;
    for _ in 0..5 {
        bot::build_town_gift(&mut w, &c);
        play_night(&mut w, &c);
    }
    assert_eq!(w.restorations(&c).town_done, 3);
}

#[test]
fn the_story_offers_no_project_it_cannot_finish() {
    let c = content();
    assert_eq!(c.story.nights_total, 30);
    // day 29: a one-night project is ready on the last morning, a two-night one never would be
    let mut w = day(&c, 29);
    assert_eq!(status(&w, &c, "photos"), RestoreStatus::Available);
    assert_eq!(status(&w, &c, "parquet"), RestoreStatus::TooLate);
    let money = w.econ.money;
    assert!(
        w.apply(
            &c,
            Command::Restore {
                id: "parquet".into()
            }
        )
        .is_err()
    );
    assert_eq!(w.econ.money, money, "nothing is paid for a refused project");
    w.apply(
        &c,
        Command::Restore {
            id: "photos".into(),
        },
    )
    .unwrap();
    play_night(&mut w, &c);
    assert_eq!(status(&w, &c, "photos"), RestoreStatus::Done { night: 30 });
    // day 30: nothing new can start
    let w = day(&c, 30);
    assert_eq!(status(&w, &c, "photos"), RestoreStatus::TooLate);
    assert_eq!(w.restorations(&c).available, 0);
    // a sandbox night 30 has more nights after it
    let mut s = World::new_sandbox(
        &c,
        SandboxSetup {
            seed: 7,
            difficulty: Difficulty::Cozy,
            ..Default::default()
        },
    );
    s.sys.tutorial_off = true;
    s.night = 30;
    s.begin_day(&c);
    bot::finish_cutscenes(&mut s, &c);
    assert_eq!(status(&s, &c, "parquet"), RestoreStatus::Available);
}
