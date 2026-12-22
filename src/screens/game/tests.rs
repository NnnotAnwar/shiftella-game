//! Headless smoke tests of the game flow (no window): new story → opening → Day 1 →
//! night → morning summary → Day 2 → save → load.

use std::rc::Rc;

use super::*;
use crate::content::Content;
use crate::save::{SaveStore, Slot};
use crate::settings::load_i18n;

fn content() -> Rc<Content> {
    let root = env!("CARGO_MANIFEST_DIR");
    Rc::new(Content::load(&format!("{root}/assets/data")).expect("content"))
}

fn i18n() -> crate::i18n::I18n {
    let root = env!("CARGO_MANIFEST_DIR");
    load_i18n(&format!("{root}/assets/i18n")).expect("i18n")
}

#[test]
fn story_flow_day_night_morning_save_load() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", false);
    // the opening plays before Day 1
    assert!(g.cutscene_playing());
    g.finish_cutscene_now(&c, &loc);
    assert!(!g.cutscene_playing());
    assert!(g.extra.opening_seen.is_some());
    assert_eq!(g.world.phase(), Phase::Day);
    assert_eq!(g.world.night(), 1);

    // night 1: the sim asks for the opening again — it is answered at once
    g.start_night(&c);
    assert_eq!(g.world.phase(), Phase::Night);
    let mut guard = 0;
    while g.summary.is_none() && guard < 20_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        g.advance(&c, TICK_SECONDS * 3.0, Some(&loc));
        guard += 1;
    }
    let s = g.summary.clone().expect("morning summary after 06:00");
    assert_eq!(s.night, 1);
    assert_eq!(g.world.phase(), Phase::Day);
    assert_eq!(g.world.night(), 2);
    assert!(!g.ticker.is_empty(), "the night produced ticker lines");

    // save → load keeps the day
    let dir = std::env::temp_dir().join(format!("shiftella-flow-test-{}", crate::save::now()));
    let store = SaveStore::at(&dir);
    g.save(&c, &store, Slot::Manual(1)).unwrap();
    let f = store.read(Slot::Manual(1)).unwrap();
    assert_eq!(f.meta.night, 2);
    assert_eq!(f.meta.clock, "day");
    let g2 = GameScreen::from_save(&c, &f).unwrap();
    assert_eq!(g2.world.night(), 2);
    assert_eq!(g2.world.money(), g.world.money());
    assert!(g2.extra.opening_seen.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn speed_and_pause() {
    let c = content();
    let mut g = GameScreen::new_story(&c, "cozy", true);
    assert!(g.frozen(), "day phase is frozen");
    g.start_night(&c);
    g.set_speed(3);
    assert_eq!(g.speed, 3);
    g.toggle_pause();
    assert_eq!(g.speed, 0);
    assert!(g.frozen());
    g.toggle_pause();
    assert_eq!(g.speed, 3);
}

#[test]
fn fast_forward_reaches_night_and_minute() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 3, Some(90), true);
    assert_eq!(g.world.night(), 3);
    assert_eq!(g.world.phase(), Phase::Night);
    assert!(g.world.minute() >= 90);
}

#[test]
fn sandbox_starts_in_the_day() {
    let c = content();
    let g = GameScreen::new_sandbox(
        &c,
        sim::SandboxSetup {
            seed: 7,
            ..Default::default()
        },
    );
    assert_eq!(g.world.mode(), sim::Mode::Sandbox);
    assert_eq!(g.world.phase(), Phase::Day);
}

#[test]
fn story_reaches_an_ending_and_asks_for_credits() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 30, None, true);
    assert_eq!(g.world.night(), 30);
    g.start_night(&c);
    let mut exit = None;
    let mut guard = 0;
    while exit.is_none() && guard < 40_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        // the morning summary is closed like the player would
        g.summary = None;
        g.advance(&c, TICK_SECONDS * 4.0, Some(&loc));
        exit = g.exit();
        guard += 1;
    }
    match exit {
        Some(GameExit::Credits { ending, .. }) => {
            let e = ending.expect("an ending id");
            assert!(e == "light" || e == "last_train", "{e}");
        }
        other => panic!("expected credits, got {other:?}"),
    }
    assert!(g.extra.ending_played);
}

/// QA 2026-12-17: a windowed autoplay (`SHIFTELLA_AUTOPLAY=1`) sat on the night-30 summary
/// for good — the autoplayer closed every morning summary but the last one, so the ending
/// never played.
#[test]
fn the_autoplayer_closes_the_last_summary_and_the_ending_plays() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 30, None, true);
    g.start_night(&c);
    g.hands.autoplay = Some(hands::Autoplay {
        cooldown: 0.0,
        keyboard: false,
        skip_minigames: true,
    });
    g.play_headless(&c, &loc, 7200.0, &|_| false);
    let mut exit = None;
    let mut guard = 0;
    while exit.is_none() && guard < 2_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        g.autoplay_day(&c, 1.0, 0.0);
        g.advance(&c, 0.1, Some(&loc));
        exit = g.exit();
        guard += 1;
    }
    assert!(g.world.ending().is_some(), "night 30 brings an ending");
    assert!(
        matches!(exit, Some(GameExit::Credits { .. })),
        "the ending plays after the last summary: {exit:?}"
    );
}

/// Sandbox «Challenge»: a second missed season goal closes the café; the morning summary
/// carries the season lines, then the game asks for the Challenge's final page.
#[test]
fn a_challenge_run_closes_and_asks_for_its_final_page() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut s = sim::SandboxSetup {
        seed: 31,
        ..Default::default()
    };
    s.options.insert(sim::challenge::OPTION.into(), true);
    let mut g = GameScreen::new_sandbox(&c, s);
    g.automation = false;
    assert!(g.world.challenge(&c).is_some());
    // the season's last night, one strike already, a goal out of reach
    g.world.night = 60;
    g.world.challenge.strikes = 1;
    g.world.challenge.goal = 10_000_000;
    g.start_night(&c);
    let mut exit = None;
    let mut lines = Vec::new();
    let mut guard = 0;
    while exit.is_none() && guard < 40_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        if let Some(sm) = g.summary.take() {
            lines = sm.challenge.clone();
        }
        g.advance(&c, TICK_SECONDS * 4.0, Some(&loc));
        exit = g.exit();
        guard += 1;
    }
    assert!(
        lines.iter().any(|l| l.key == "challenge.line.goal_missed"),
        "{lines:?}"
    );
    match exit {
        Some(GameExit::Credits { ending, .. }) => assert_eq!(ending.as_deref(), Some("challenge")),
        other => panic!("expected the final page, got {other:?}"),
    }
    let r = g.world.challenge_report().unwrap();
    assert_eq!(r.reason, Some(sim::ChallengeEnd::Strikes));
    assert_eq!(r.seasons_survived, 0);
}

/// A windowed run (no screenshot automation) queues the night's story card before the
/// autoplayer takes over; the headless playback must not stall on it (the dev panel's
/// Mini-games openers landed on an empty café at 22:00).
#[test]
fn headless_playback_reads_past_a_queued_story_card() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.automation = false;
    g.start_night(&c);
    g.reading.push_back(ReadCard {
        icon: Icon::Note,
        title: "Story".into(),
        text: "A guest with an exclamation mark is waiting.".into(),
    });
    g.play_headless(&c, &loc, 900.0, &|g| g.world.minutes_since_open() >= 75);
    assert!(
        g.world.minutes_since_open() >= 75,
        "the night moved on: {} min",
        g.world.minutes_since_open()
    );
}

/// Night 1 played end to end through the same intents as the mouse and keyboard
/// (the autoplayer): orders taken, mini-games played, cups served, tips collected, tables
/// cleared — and the morning comes.
#[test]
fn night1_hands_on_end_to_end() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    g.set_speed(3);
    g.play_headless(&c, &loc, 3600.0, &|_| false);
    // the morning summary is waiting (or already shown)
    let s = g
        .summary
        .clone()
        .or_else(|| g.world.last_summary().cloned())
        .expect("night 1 ended");
    assert_eq!(s.night, 1);
    assert!(
        s.karolina_items >= 4,
        "Karolina served {}",
        s.karolina_items
    );
    assert!(s.minigames >= 1, "mini-games {}", s.minigames);
    assert!(g.world.tips_lifetime() > 0, "tips reached the jar");
    assert_eq!(s.guests_left_unhappy, 0, "Cozy: nobody leaves unhappy");
}

/// The order card opens on `PlayerOrderTaken`, Quick brews at once, By hand runs a
/// mini-game first; overlays slow the sim and clamp the speed.
#[test]
fn order_card_minigame_and_overlay_time() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    g.set_speed(3);
    let (full, tick) = g.sim_rate(&c);
    assert_eq!(full, 3.0);
    assert!((tick - g.world.real_seconds_per_tick(&c)).abs() < 1e-6);
    g.play_headless(&c, &loc, 1200.0, &|g| g.hands.order.is_some());
    let o = g.hands.order.clone().expect("an order card opened");
    let (slow, _) = g.sim_rate(&c);
    assert!(
        slow <= g.world.overlay_scale(&c) + 1e-6,
        "overlay: ×1 at most, scaled"
    );
    let recipe = g.world.best_matches(&c, o.guest)[0].0.clone();
    g.brew_chosen(&c, o.guest, &recipe, crate::ui::handson::BrewMode::ByHand);
    assert!(
        g.hands.minigame.is_some(),
        "by hand plays the mini-game first"
    );
    assert!(g.hands.order.is_none());
    g.minigame_done(&c, 0.9);
    assert!(g.hands.minigame.is_none());
    let acts = hands::karolina_acts(&g.world);
    assert!(
        acts.iter()
            .any(|a| matches!(a, sim::PlayerAct::Brew { .. })),
        "she goes and brews: {acts:?}"
    );
}

/// Night 1, Mirek's first order ("black, the way Lida poured it"): an easy first choice —
/// two chips, Black highlighted as the match and Tea with lemon (design/handson.md §8).
#[test]
fn mireks_first_order_offers_two_chips() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    g.set_speed(3);
    let mirek = |g: &GameScreen| {
        g.hands.order.as_ref().is_some_and(|o| {
            g.world
                .party_of_guest(o.guest)
                .is_some_and(|p| p.regular.as_deref() == Some("mirek") && p.wish_open)
        })
    };
    g.play_headless(&c, &loc, 1200.0, &|g| mirek(g));
    assert!(mirek(&g), "Mirek's order card opened");
    let guest = g.hands.order.as_ref().unwrap().guest;
    assert!(
        g.world.best_matches(&c, guest).len() > 2,
        "more recipes would fit his wish"
    );
    let (view, ids) = super::hands_ui::order_view(&g, &c, &loc, guest, false).unwrap();
    assert_eq!(ids, ["r_black", "r_lemon_tea"]);
    assert_eq!(view.recipes.len(), 2);
    assert!(view.recipes[0].highlight, "Black is the highlighted match");
    assert!(!view.recipes[1].highlight);
}

/// Keyboard-only chores: E finds the nearest thing to do, Enter takes a rail ticket.
#[test]
fn keyboard_intents_reach_the_sim() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    // the window light first (an opening checklist item)
    assert_eq!(g.next_chore(&c), Some(hands::Intent::Window));
    assert!(g.intent(&c, hands::Intent::Chore { front: false }));
    // a guest arrives: Enter on the rail takes the order once they sit / stand in the line
    // (no autoplayer here)
    g.set_speed(3);
    let mut guard = 0;
    while guard < 40_000
        && !g
            .world
            .ticket_rail(&c)
            .iter()
            .any(|t| matches!(t.stage, sim::TicketStage::Order) && g.world.party_settled(t.party))
    {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        g.advance(&c, 0.05, Some(&loc));
        guard += 1;
    }
    // Mirek's first scene plays as he walks in; the rail works once it's over
    if g.cutscene_playing() {
        g.finish_cutscene_now(&c, &loc);
    }
    let t = g
        .world
        .ticket_rail(&c)
        .into_iter()
        .find(|t| matches!(t.stage, sim::TicketStage::Order) && g.world.party_settled(t.party))
        .expect("a settled guest's order ticket");
    g.act_on_rail(&c);
    let claimed = g
        .world
        .parties()
        .iter()
        .find(|p| p.id == t.party)
        .is_some_and(|p| p.order_claim.is_some());
    assert!(
        claimed,
        "Enter on the rail sent Karolina to take the order: {t:?}"
    );
}

/// 0.2.2: a guest still walking in shows a dashed "still walking in" chip; clicking it takes
/// no order (nothing queued, nothing claimed), only a soft hint.
#[test]
fn a_guest_still_walking_in_cant_be_ordered_from_the_rail() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    g.set_speed(3);
    let mut guard = 0;
    let ticket =
        loop {
            if g.cutscene_playing() {
                g.finish_cutscene_now(&c, &loc);
            }
            if let Some(t) = g.world.ticket_rail(&c).into_iter().find(|t| {
                matches!(t.stage, sim::TicketStage::Order) && !g.world.party_settled(t.party)
            }) {
                break t;
            }
            g.advance(&c, 0.05, Some(&loc));
            guard += 1;
            assert!(guard < 40_000, "a guest walking in");
        };
    g.notices.clear();
    // (a wave to someone coming in is still fine — the order is not)
    g.intent(
        &c,
        hands::Intent::Ticket {
            party: ticket.party,
            guest: ticket.guest,
        },
    );
    let p = g
        .world
        .parties()
        .iter()
        .find(|p| p.id == ticket.party)
        .unwrap();
    assert!(p.order_claim.is_none());
    assert!(
        !g.world
            .player()
            .queue
            .contains(&sim::PlayerAct::TakeOrder { party: p.id })
    );
    assert!(
        g.notices
            .iter()
            .any(|n| matches!(n, Notice::Key { key, .. } if key == "ui.order.not_in_yet")),
        "a soft hint"
    );
}

// ───────────────────────── T8: the world's systems on screen ─────────────────────────

/// A moment's marker → its card → an option: Karolina walks over (her queue shows the walk)
/// and the moment resolves; the result line becomes a toast.
#[test]
fn moments_open_a_card_and_resolve_through_the_screen() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    g.set_speed(3);
    g.play_headless(&c, &loc, 1500.0, &|g| {
        g.world
            .active_moments()
            .iter()
            .any(|m| m.resolving.is_none())
    });
    let m = g
        .world
        .active_moments()
        .iter()
        .find(|m| m.resolving.is_none())
        .cloned()
        .expect("a moment appeared on night 1");
    assert!(g.open_moment(&m.id));
    assert!(g.hands.overlay(), "a moment card slows the night");
    let opt = g.world.moment_options(&c, &m.id)[0].clone();
    assert!(g.moment_option(&c, &m.id, &opt));
    assert!(g.hands.moment.is_none(), "the card closes at once");
    let resolving = g
        .world
        .active_moments()
        .iter()
        .any(|x| x.id == m.id && x.resolving.is_some());
    assert!(resolving, "Karolina is on her way");
    let id = m.id.clone();
    g.play_headless(&c, &loc, 600.0, &move |g| {
        !g.world.active_moments().iter().any(|x| x.id == id)
    });
    assert!(
        g.world.systems().moments.resolved_ever.contains(&m.id),
        "{} resolved",
        m.id
    );
}

/// The morning shows the night's polaroids; closing the summary keeps the chosen one; the
/// journal's snapshots map onto the render's scene snaps.
#[test]
fn the_morning_polaroid_goes_into_the_journal() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    g.set_speed(3);
    g.play_headless(&c, &loc, 3600.0, &|_| false);
    let (night, cands) = g
        .world
        .pending_polaroids()
        .expect("candidates in the morning");
    assert_eq!(night, 1);
    let snap = journal_ui::snap_of(&c, &cands[0].snap);
    assert_eq!(
        snap.tiles.len(),
        snap.size.0 as usize * snap.size.1 as usize
    );
    assert!(!journal_ui::caption(&loc, &cands[0]).contains("journal.caption"));
    g.photos.pick = cands.len().saturating_sub(1);
    journal_ui::keep_morning(&mut g, &c);
    assert!(g.world.pending_polaroids().is_none());
    assert_eq!(g.world.journal().len(), 1);
    assert_eq!(
        journal_ui::night_date(&c, &g.world, 1),
        g.world.journal()[0].date
    );
}

/// The book's pantry: Try sends the experiment; by day the result shows on the page.
#[test]
fn a_day_experiment_from_the_pantry() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.open_book(None);
    let jars: Vec<String> = g.world.pantry().iter().take(2).cloned().collect();
    assert!(
        g.command(&c, sim::Command::TryExperiment { ingredients: jars })
            .is_ok()
    );
    // the next frame handles the result (it carries text)
    g.drain_and_handle(&c, Some(&loc));
    let note = g
        .hands
        .book
        .as_ref()
        .and_then(|b| b.note.clone())
        .expect("the result is on the page");
    assert!(note.key.starts_with("experiment."), "{}", note.key);
}

/// The soups stir their own pot; the singular guest name; deep links open the panels.
#[test]
fn soups_names_and_links() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let soup = c.handson.recipe("r_garlic_soup").unwrap();
    let (kind, v) = hands::playable(soup, 1);
    assert_eq!(kind, crate::minigame::MiniGameKind::SoupStir);
    assert_eq!(v, "garlic");
    let (_, v) = hands::playable(c.handson.recipe("r_borscht").unwrap(), 1);
    assert_eq!(v, "borscht");
    let (kind, v) = hands::playable(c.handson.recipe("r_svarak").unwrap(), 1);
    assert_eq!(
        (kind, v.as_str()),
        (crate::minigame::MiniGameKind::MulledSpice, "svarak")
    );
    let (kind, v) = hands::playable(c.handson.recipe("r_chai").unwrap(), 5);
    assert_eq!(
        (kind, v.as_str()),
        (crate::minigame::MiniGameKind::TeaSteep, "chai")
    );
    assert_eq!(world_view::guest_one(&loc, "travelers"), "Traveller");
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.follow_link(crate::content::handson::AppLink::Journal);
    assert_eq!(g.panel, Some(Panel::Journal));
    g.follow_link(crate::content::handson::AppLink::Rozpis);
    assert_eq!((g.panel, g.ui_state.app_tab), (Some(Panel::App), 0));
    g.follow_link(crate::content::handson::AppLink::Pantry);
    assert_eq!(g.hands.book.as_ref().map(|b| b.state.tab), Some(3));
}

/// Three nights through the screen's autoplayer (its day planned by the player-bot): the
/// rituals, the handover, experiments, a polaroid every morning.
#[test]
fn three_autoplayed_nights_touch_the_systems() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.hands.autoplay = Some(hands::Autoplay {
        cooldown: 0.0,
        keyboard: false,
        skip_minigames: false,
    });
    for _ in 0..3 {
        let mut guard = 0;
        while g.world.phase() == Phase::Day && guard < 20 {
            if g.cutscene_playing() {
                g.finish_cutscene_now(&c, &loc);
            }
            g.autoplay_day(&c, 1.0, 0.0);
            guard += 1;
        }
        g.set_speed(3);
        g.play_headless(&c, &loc, 3600.0, &|_| false);
        assert_eq!(
            g.world.systems().tool.rituals,
            [true, true],
            "night {}: opening and closing; open items {:?}",
            g.world.night(),
            g.world
                .app()
                .checklist
                .iter()
                .filter(|c| !c.done)
                .map(|c| c.id.clone())
                .collect::<Vec<_>>()
        );
    }
    g.autoplay_day(&c, 1.0, 0.0);
    assert_eq!(g.world.journal().len(), 3, "a polaroid a morning");
    assert!(
        !g.world.knowledge().tried.is_empty(),
        "experiments in the lulls"
    );
}

/// T10: a full story's journal (one polaroid per night) survives a save and every entry can
/// be re-drawn from the loaded data (the save keeps data, never images).
#[test]
fn thirty_polaroids_survive_a_save_and_rebuild_their_scenes() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 30, None, true);
    g.start_night(&c);
    let mut guard = 0;
    while g.world.ending().is_none() && guard < 40_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        g.summary = None;
        g.advance(&c, TICK_SECONDS * 4.0, Some(&loc));
        guard += 1;
    }
    // the last morning's polaroid is kept when the ending closes the story
    let nights: Vec<u32> = g.world.journal().iter().map(|e| e.night).collect();
    let pending = g.world.pending_polaroids().map(|(n, _)| n);
    let mut all = nights.clone();
    all.extend(pending);
    all.sort();
    all.dedup();
    assert_eq!(all, (1..=30).collect::<Vec<_>>(), "one polaroid per night");
    assert_eq!(
        nights.len() + usize::from(pending.is_some()),
        30,
        "exactly one each"
    );
    let file = g.save_file(&c).unwrap();
    let back = GameScreen::from_save(&c, &file).unwrap();
    assert_eq!(back.world.journal(), g.world.journal());
    for e in back.world.journal() {
        let snap = journal_ui::snap_of(&c, &e.highlight.snap);
        assert!(!snap.tiles.is_empty(), "night {}: an empty photo", e.night);
        assert!(
            !e.highlight.caption_key.is_empty()
                && loc.tr(&e.highlight.caption_key) != e.highlight.caption_key,
            "night {}: caption {}",
            e.night,
            e.highlight.caption_key
        );
    }
}

/// T10: three manual slots and the autosave live side by side, Continue takes the newest,
/// and a save of a finished story loads straight to the credits.
#[test]
fn manual_slots_continue_and_a_finished_story() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let dir = std::env::temp_dir().join(format!(
        "shiftella-slots-test-{}-{}",
        std::process::id(),
        crate::save::now()
    ));
    let store = SaveStore::at(&dir);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    for (k, slot) in [
        Slot::Auto,
        Slot::Manual(1),
        Slot::Manual(2),
        Slot::Manual(3),
    ]
    .into_iter()
    .enumerate()
    {
        g.fast_forward(&c, &loc, k as u32 + 2, None, true);
        let mut f = g.save_file(&c).unwrap();
        f.meta.saved_at = 1_000 + k as u64; // a clock tick apart
        store.write(slot, &f).unwrap();
    }
    let list = store.list();
    assert_eq!(list.len(), 4, "auto + three manual slots");
    let (latest, meta) = store.latest().unwrap();
    assert_eq!((latest, meta.night), (Slot::Manual(3), 5));
    let back = GameScreen::from_save(&c, &store.read(latest).unwrap()).unwrap();
    assert_eq!(back.world.night(), 5);
    // a finished story: the meta says so (the menu hides Continue) and it loads to the credits
    let mut done = GameScreen::new_story(&c, "cozy", true);
    done.fast_forward(&c, &loc, 30, None, true);
    done.start_night(&c);
    let mut guard = 0;
    while done.world.ending().is_none() && guard < 40_000 {
        if done.cutscene_playing() {
            done.finish_cutscene_now(&c, &loc);
        }
        done.summary = None;
        done.advance(&c, TICK_SECONDS * 4.0, Some(&loc));
        guard += 1;
    }
    let f = done.save_file(&c).unwrap();
    assert!(f.meta.finished);
    let mut again = GameScreen::from_save(&c, &f).unwrap();
    let mut exit = None;
    for _ in 0..200 {
        if again.cutscene_playing() {
            again.finish_cutscene_now(&c, &loc);
        }
        again.summary = None;
        again.advance(&c, 0.1, Some(&loc));
        exit = again.exit();
        if exit.is_some() {
            break;
        }
    }
    assert!(matches!(exit, Some(GameExit::Credits { .. })), "{exit:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Night 1's first coach marks (the window, the machine, the opening list) belong to the
/// preparation half hour: they can show from 21:30, well before Mirek at 22:04.
#[test]
fn night_one_tutorial_starts_in_the_preparation_half_hour() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", false);
    g.finish_cutscene_now(&c, &loc);
    g.start_tutorial();
    g.start_night(&c);
    while g.cutscene_playing() || g.world.playing_cutscene().is_some() {
        g.finish_cutscene_now(&c, &loc);
    }
    assert!(g.world.in_prep());
    assert_eq!(g.world.clock_label(), "21:30");
    assert!(super::coach::trigger(&g, &c, "light_window"));
    let mark = |g: &mut GameScreen, id: &str| {
        if let Some(p) = &mut g.extra.tutorial {
            p.coach_done.push(id.to_string());
        }
    };
    // she lights the window; the machine step follows
    g.command(
        &c,
        Command::TickChecklist {
            id: "light_window".into(),
        },
    )
    .unwrap();
    mark(&mut g, "light_window");
    assert!(super::coach::trigger(&g, &c, "machine"));
    mark(&mut g, "machine");
    // a few real seconds later it's still before the doors open (and before 21:35)
    g.play_headless(&c, &loc, 4.0, &|_| false);
    assert!(g.world.in_prep());
    assert!(
        g.world.minutes_since_open() <= -25,
        "{}",
        g.world.clock_label()
    );
    // Mirek isn't there yet; he comes at 22:04 as before
    assert!(
        !g.world
            .parties()
            .iter()
            .any(|p| p.regular.as_deref() == Some("mirek"))
    );
}

/// A day-2 coach mark (the recipe book) left on screen when the night starts doesn't sit
/// over the order card and the mini-games all night: it lapses (unlearned) with the day.
/// The HUD read "23 / 22" on a busy Classic night: it counted everybody inside (the queue,
/// the to-go cups, people walking out) against the seats. It counts taken seats now.
#[test]
fn the_hud_guest_count_never_runs_past_the_seats() {
    let c = content();
    let mut over = 0;
    for seed in 1..=3u64 {
        let mut w = sim::World::new_story_seeded(&c, sim::Difficulty::Classic, seed);
        w.night = 8;
        w.begin_day(&c);
        sim::bot::finish_cutscenes(&mut w, &c);
        w.start_night(&c);
        // a busy night: four times the walk-ins
        w.mods.push(sim::Modifier {
            kind: sim::ModKind::GuestRate,
            mul: 4.0,
            until: None,
            event: None,
        });
        while w.phase() == sim::Phase::Night {
            w.tick(&c);
            sim::bot::finish_cutscenes(&mut w, &c);
            w.drain_events();
            let cap = super::hud::capacity(&c, &w) as usize;
            assert!(w.seats_taken() <= cap, "{} / {cap}", w.seats_taken());
            over += usize::from(w.guests_inside() > cap);
        }
    }
    // (the old count did run over: the test watches a busy enough night)
    assert!(over > 0, "a night busy enough to fill every seat");
}

/// Christmas Eve's ticker read "22:00 First snow" (the story's snow beat): on that night the
/// event has a Christmas Eve title, and the day-start toast names the night.
#[test]
fn christmas_eve_names_itself_in_the_ticker() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    let last = |g: &GameScreen| g.ticker.last().map(|t| t.text.clone()).unwrap_or_default();
    g.world.night = 26;
    g.handle_event(&c, SimEvent::EventStarted { id: "first_snow".into() }, Some(&loc));
    assert_eq!(last(&g), "First snow");
    g.world.night = 27;
    g.handle_event(&c, SimEvent::EventStarted { id: "first_snow".into() }, Some(&loc));
    assert_eq!(last(&g), "Christmas Eve — and the first snow");
    g.handle_event(
        &c,
        SimEvent::Toast {
            key: "special_night.stedry_vecer.toast".into(),
        },
        Some(&loc),
    );
    assert_eq!(last(&g), "Tonight · Štědrý večer");
}

/// Silvestr (sandbox winter night 30): its day-start toast names it, its midnight is a toast
/// of its own in the ticker, and a student party that night reads as New Year's Eve's.
#[test]
fn silvestr_names_itself_and_its_midnight_in_the_ticker() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_sandbox(
        &c,
        sim::SandboxSetup {
            seed: 7,
            ..Default::default()
        },
    );
    g.world.debug_set_season(3);
    g.world.night = 30;
    let last = |g: &GameScreen| g.ticker.last().map(|t| t.text.clone()).unwrap_or_default();
    g.handle_event(
        &c,
        SimEvent::Toast {
            key: "special_night.silvestr.toast".into(),
        },
        Some(&loc),
    );
    assert_eq!(last(&g), "Tonight · Silvestr");
    g.handle_event(
        &c,
        SimEvent::Toast {
            key: "special_night.silvestr.midnight".into(),
        },
        Some(&loc),
    );
    assert_eq!(last(&g), "Happy New Year! Fireworks over the town.");
    g.handle_event(
        &c,
        SimEvent::EventStarted {
            id: "student_party".into(),
        },
        Some(&loc),
    );
    assert_eq!(last(&g), "New Year's Eve — students between parties");
}

#[test]
fn a_day_coach_mark_lapses_when_the_night_starts() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 2, None, false);
    assert_eq!(g.world.phase(), Phase::Day);
    g.coach.shown = Some(("book".into(), g.time, g.hands.tut.clone()));
    // by day it stays
    super::coach::lapse_out_of_phase(&mut g);
    assert!(g.coach.shown.is_some());
    g.start_night(&c);
    assert_eq!(g.world.phase(), Phase::Night);
    super::coach::lapse_out_of_phase(&mut g);
    assert!(g.coach.shown.is_none(), "the day's tip lapses at night");
    let learned = g.extra.tutorial.as_ref().is_some_and(|p| p.coach_done.iter().any(|d| d == "book"));
    assert!(!learned, "a lapsed tip isn't counted as learned");
    // a night step stays at night
    g.coach.shown = Some(("jukebox".into(), g.time, g.hands.tut.clone()));
    super::coach::lapse_out_of_phase(&mut g);
    assert!(g.coach.shown.is_some());
}

/// The HUD bar spans 21:30 → 06:30 and the door chip works ("Open the doors" → 22:00).
#[test]
fn open_the_doors_from_the_hud_and_the_door_toast() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    while g.cutscene_playing() || g.world.playing_cutscene().is_some() {
        g.finish_cutscene_now(&c, &loc);
    }
    assert!(g.world.in_prep());
    g.command(&c, Command::OpenDoors).unwrap();
    g.drain_and_handle(&c, Some(&loc));
    assert!(g.world.doors_open());
    assert_eq!(g.world.clock_label(), "22:00");
    assert!(g.scene.doors_opened_at.is_some(), "the door sign flips");
    assert!(
        g.ticker
            .iter()
            .any(|t| t.text == loc.tr("prep.toast.doors_open.title")),
        "ticker: doors open"
    );
    let p = g.world.evening_progress();
    let want = sim::PREP_MINUTES as f32 / sim::evening_span() as f32;
    assert!((p - want).abs() < 1e-4, "{p}");
}

/// fix/closing: in the closing half hour the doors chip / O count the till — the closing's
/// last step — and that brings the morning (the clock waits at 06:29 until she does).
#[test]
fn counting_the_till_brings_the_morning() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 2, Some(485), true);
    assert!(g.world.in_closing());
    assert!(!g.world.till_counted());
    // the chip's action: Karolina has the till in her hands
    assert!(g.count_till(&c));
    assert!(matches!(
        g.world.checklist_mark(sim::TILL_ITEM),
        sim::ChecklistMark::Taken { karolina: true, .. }
    ));
    // a second press doesn't cancel it (the chip is "Counting the till…")
    assert!(!g.count_till(&c));
    let mut guard = 0;
    while g.world.phase() == sim::Phase::Night && guard < 20_000 {
        g.world.tick(&c);
        g.drain_and_handle(&c, Some(&loc));
        guard += 1;
    }
    assert_eq!(g.world.phase(), sim::Phase::Day);
    assert!(g.summary.is_some() || g.summary_pending.is_some());
    let s = g.world.summaries().last().unwrap();
    assert_eq!(s.night, 2);
}

/// The closing half hour on screen: at 06:00 the sign flips back with a toast, the chip
/// says "Close up" and closing up brings the morning summary.
#[test]
fn the_doors_close_at_six_and_close_up_brings_the_morning() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 2, Some(485), true);
    assert!(g.world.in_closing(), "{}", g.world.clock_label());
    assert_eq!(g.world.clock_label(), "06:05");
    assert!(!g.world.doors_open(), "the sign says Closed");
    assert!(g.world.guests_inside() == 0, "the café is empty");
    // the light in the window goes off now (closing time), by the window click
    // (or someone is already on her way to it)
    let on_it = g
        .world
        .app()
        .checklist
        .iter()
        .any(|c| c.id == "light_off_at_six" && c.claim.is_some());
    assert!(super::hands::lights_off_due(&g) || on_it || !g.world.window_light_on(&c));
    assert!(g.summary.is_none() && g.summary_pending.is_none());
    g.command(&c, Command::CloseUp).unwrap();
    g.drain_and_handle(&c, Some(&loc));
    assert_eq!(g.world.phase(), sim::Phase::Day);
    assert!(
        g.summary.is_some() || g.summary_pending.is_some(),
        "the morning summary comes now"
    );
    // and the toast at 06:00 (fresh night, run to the doors closing)
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 2, Some(479), true);
    for _ in 0..40 {
        g.world.tick(&c);
        g.drain_and_handle(&c, Some(&loc));
    }
    assert!(g.world.in_closing());
    assert!(
        g.ticker
            .iter()
            .any(|t| t.text == loc.tr("close.toast.doors_closed.title")),
        "ticker: doors closed"
    );
}

/// v0.2 appliances: after the window, **E** reaches the appliances; a click on one queues
/// its chore; the hold speeds a hold chore; a lamp click toggles it; the fridge with nothing
/// to do opens the pantry.
#[test]
fn appliances_by_click_and_by_e() {
    let c = content();
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    assert!(g.world.in_prep());
    assert_eq!(g.next_chore(&c), Some(hands::Intent::Window));
    assert!(g.intent(&c, hands::Intent::Chore { front: false }));
    // then the nearest appliance with something on offer
    let Some(hands::Intent::Equip { uid, .. }) = g.next_chore(&c) else {
        panic!("E should reach an appliance: {:?}", g.next_chore(&c));
    };
    assert!(g.world.equipment_action(&c, uid).is_some());
    // a click on the machine: warm it up (a hold chore)
    let machine = g
        .world
        .furniture()
        .iter()
        .find(|p| g.world.equipment_kind(&c, p.uid) == Some(sim::EquipKind::Machine))
        .map(|p| p.uid)
        .unwrap();
    assert!(g.intent(
        &c,
        hands::Intent::Equip {
            uid: machine,
            front: true
        }
    ));
    assert!(hands::karolina_acts(&g.world).iter().any(|a| matches!(
        a,
        sim::PlayerAct::Use {
            action: sim::EquipAction::WarmUp,
            ..
        }
    )));
    // she walks there; holding (mouse / E) finishes it quickly
    let mut guard = 0;
    while !g.at_hold_chore() && guard < 2000 {
        g.world.tick(&c);
        guard += 1;
    }
    assert!(g.at_hold_chore(), "she reached the machine");
    for _ in 0..20 {
        g.equip_input(&c, true, 0.1);
        g.world.tick(&c);
    }
    g.equip_input(&c, false, 0.0);
    let ev = g.world.drain_events();
    assert!(ev.iter().any(|e| matches!(
        e,
        sim::SimEvent::EquipmentUsed {
            action: sim::EquipAction::WarmUp,
            ..
        }
    )));
    // a pendant lamp toggles
    let lamp = g
        .world
        .furniture()
        .iter()
        .find(|p| p.def == "pendant_lamp")
        .map(|p| (p.uid, p.on))
        .unwrap();
    assert!(g.intent(&c, hands::Intent::Lamp { uid: lamp.0 }));
    assert_eq!(g.world.furniture_by_uid(lamp.0).unwrap().on, !lamp.1);
    // the fridge: the milk first, afterwards the pantry
    let fridge = g
        .world
        .furniture()
        .iter()
        .find(|p| g.world.equipment_kind(&c, p.uid) == Some(sim::EquipKind::Fridge))
        .map(|p| p.uid)
        .unwrap();
    g.world.hands.equip.milk_done = true;
    for x in g.world.app.checklist.iter_mut() {
        if x.id == "check_stock" {
            x.done = true;
        }
    }
    assert_eq!(g.world.equipment_action(&c, fridge), None);
    assert!(g.intent(
        &c,
        hands::Intent::Equip {
            uid: fridge,
            front: false
        }
    ));
    assert!(g.hands.book.is_some(), "the pantry opened");
}
/// 0.1.1 bug: during the preparation half hour the night tick stands still, so the drawn
/// people froze on the spot while they walked and worked, then jumped at 22:00.
#[test]
fn people_are_drawn_walking_during_the_preparation_half_hour() {
    let c = content();
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    assert!(g.world.in_prep());
    // Karolina goes to light the window
    assert!(g.intent(&c, hands::Intent::Window));
    let karolina = |g: &GameScreen| {
        g.scene
            .people
            .iter()
            .find(|v| matches!(v.agent, sim::AgentRef::Staff(_)))
            .map(|v| v.feet)
            .expect("Karolina is drawn")
    };
    g.scene.refresh(&g.world, 0.0, 0.0);
    let start = karolina(&g);
    let mut moved = 0.0f32;
    let mut last = start;
    for i in 0..90 {
        g.advance(&c, 1.0 / 30.0, None);
        g.scene.refresh(&g.world, i as f32 / 30.0, 0.5);
        let now = karolina(&g);
        let step = ((now.0 - last.0).powi(2) + (now.1 - last.1).powi(2)).sqrt();
        assert!(
            step < 1.5 * crate::map::TILE,
            "a jump of {step} px in one frame"
        );
        moved += step;
        last = now;
    }
    assert!(g.world.in_prep(), "still the preparation");
    assert!(
        moved > 0.5 * crate::map::TILE,
        "drawn Karolina walked {moved} px"
    );
}

/// 0.2.0 bug: Mirek walked in in his scene, then popped back to the street and walked in a
/// second time. After a scene, a regular it played goes on from where the scene left them.
#[test]
fn a_regular_goes_on_from_where_their_scene_left_them() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.start_night(&c);
    let mut guard = 0;
    while g.world.playing_cutscene() != Some("mirek_first") && guard < 200_000 {
        g.advance(&c, 1.0 / 30.0, Some(&loc));
        guard += 1;
    }
    assert_eq!(g.world.playing_cutscene(), Some("mirek_first"));
    // play the scene through like a player would (actors walk to their spots)
    let mut guard = 0;
    while g.cutscene_playing() && guard < 20_000 {
        g.player.fast_forward(&loc, 0.5);
        if let Some(end) = g
            .player
            .actors
            .iter()
            .find(|a| a.id == "mirek")
            .map(|a| a.pos)
        {
            let _ = end;
        }
        g.finish_cutscene_now(&c, &loc);
        guard += 1;
    }
    let mirek = g
        .world
        .parties()
        .iter()
        .find(|p| p.regular.as_deref() == Some("mirek"))
        .and_then(|p| p.leader())
        .and_then(|l| {
            g.world
                .guest_views()
                .into_iter()
                .find(|v| v.agent == sim::AgentRef::Guest(l))
        })
        .expect("Mirek is in the café");
    let tile = (
        (mirek.feet.0 / crate::map::TILE).floor() as i32,
        (mirek.feet.1 / crate::map::TILE).floor() as i32,
    );
    let rows = g.world.grid().height;
    assert!(
        tile.1 < rows - 3,
        "Mirek stands inside where the scene left him, not back at the street: {tile:?}"
    );
}

/// Save / load of a late story (night 29: the full journal, the knowledge, the crew's
/// history) stay well inside a frame budget's order of magnitude: the autosave runs on the
/// main thread at the start of a day. Prints the timings and the file size
/// (`cargo test --release save_and_load_times -- --nocapture`).
#[test]
fn save_and_load_times_of_a_late_story() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 29, None, true);
    let dir = std::env::temp_dir().join(format!("shiftella-save-times-{}", crate::save::now()));
    let store = SaveStore::at(&dir);
    let t0 = std::time::Instant::now();
    g.save(&c, &store, Slot::Manual(1)).unwrap();
    let save = t0.elapsed();
    let t1 = std::time::Instant::now();
    let f = store.read(Slot::Manual(1)).unwrap();
    let g2 = GameScreen::from_save(&c, &f).unwrap();
    let load = t1.elapsed();
    let size: u64 = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok()?.metadata().ok())
        .map(|m| m.len())
        .sum();
    println!(
        "night 29: save {:.1} ms, load {:.1} ms, {} KB on disk",
        save.as_secs_f64() * 1000.0,
        load.as_secs_f64() * 1000.0,
        size / 1024
    );
    assert_eq!(g2.world.night(), 29);
    // generous bounds: a debug build on a loaded machine
    assert!(save.as_secs_f64() < 5.0, "save took {save:?}");
    assert!(load.as_secs_f64() < 5.0, "load took {load:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 0.2.5 (a player's report): the opening's gestures were a race — Karolina did the item
/// herself before the player could begin (her own work at the piece is under a second), and a
/// gesture finished while she was still on her way opened again from the start. Now the card
/// holds her from the moment it shows, and a finished one stays shut for that act.
#[test]
fn an_opening_gesture_waits_for_the_player_and_never_starts_over() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let hints = std::collections::BTreeSet::new();
    // the window is a walk away, the warm-up and the float are right by her
    for id in ["light_window", "coffee_warmup", "count_float"] {
        let mut g = GameScreen::new_story(&c, "cozy", true);
        g.start_night(&c);
        g.rituals.staged = true;
        g.world
            .apply(&c, sim::Command::TickChecklist { id: id.into() })
            .unwrap();
        let dt = 1.0 / 30.0;
        let (mut opens, mut was_open, mut shown) = (0, false, 0.0f32);
        for _ in 0..(40.0 / dt) as u32 {
            if g.cutscene_playing() {
                g.finish_cutscene_now(&c, &loc);
            }
            rituals_ui::sync(&mut g, &c, &loc, &hints, false);
            let open = g.rituals.open.is_some();
            if open && !was_open {
                opens += 1;
                shown = 0.0;
            }
            was_open = open;
            // a player who looks for two seconds, then plays it
            let input = match g.rituals.open.as_ref() {
                Some(o) if shown >= 2.0 => o.gesture.autoplay_input(),
                _ => Default::default(),
            };
            shown += dt;
            rituals_ui::step(&mut g, &c, &input, dt);
            g.advance(&c, dt, Some(&loc));
            if matches!(g.world.checklist_mark(id), sim::ChecklistMark::Done { .. }) {
                break;
            }
        }
        assert!(
            matches!(g.world.checklist_mark(id), sim::ChecklistMark::Done { .. }),
            "{id} done"
        );
        assert!(
            g.world.ritual_by_hand(id).is_some(),
            "{id}: the player's gesture did it, not her own work"
        );
        assert_eq!(
            opens, 1,
            "{id}: the card opened once, it never started over"
        );
    }
}

/// 0.2.6 (a player's report): in the stranger's first scene he walked to the window chair
/// although a guest sat there, left through the door — and after the scene popped back to
/// where the café had him. Now the scene seats him elsewhere and his party is gone after it.
#[test]
fn the_stranger_who_leaves_in_his_scene_is_gone_after_it() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut w = sim::World::new_story_seeded(&c, sim::Difficulty::Cozy, 77);
    let mut bot = sim::bot::PlayerBot::new(Default::default());
    while w.night() < 4 {
        bot.run_night(&mut w, &c);
    }
    bot.day(&mut w, &c);
    bot.finish_scenes(&mut w, &c);
    let mut g = GameScreen::with_world(&c, w, Default::default());
    g.start_night(&c);
    let mut guard = 0;
    while g.world.playing_cutscene() != Some("guest333_first") && guard < 400_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        // keep the window lit (his visit needs it)
        if !g.world.window_light_on(&c) {
            let _ = g.world.apply(
                &c,
                sim::Command::TickChecklist {
                    id: "light_window".into(),
                },
            );
        }
        g.advance(&c, 1.0 / 30.0, Some(&loc));
        guard += 1;
    }
    assert_eq!(g.world.playing_cutscene(), Some("guest333_first"));
    // someone sits on the window chair the scene asks for
    let chair = c.cutscenes.spots["window_chair"];
    g.player.set_live_cast([(
        "someone".to_string(),
        crate::cutscene::actors::tile_feet(chair.0, chair.1),
    )]);
    let mut guard = 0;
    let mut sat_on = false;
    while g.cutscene_playing() && guard < 20_000 {
        g.player.fast_forward(&loc, 0.25);
        if let Some(a) = g.player.actors.iter().find(|a| a.id == "guest_333") {
            let t = crate::map::TILE;
            let tile = ((a.pos.x / t).floor() as i32, (a.pos.y / t).floor() as i32);
            sat_on |= tile == chair && !a.walking();
        }
        g.finish_cutscene_now(&c, &loc);
        guard += 1;
    }
    assert!(!sat_on, "he never stood on the taken chair");
    let present = |g: &GameScreen| {
        g.world.parties().iter().any(|p| {
            p.regular.as_deref() == Some("guest_333") && p.state != sim::PartyState::Leaving
        })
    };
    assert!(!present(&g), "his party left with him");
    // and he does not walk in a second time tonight
    for _ in 0..(30 * 60) {
        g.advance(&c, 1.0 / 30.0, Some(&loc));
        assert!(!present(&g), "he came back");
    }
}

#[test]
fn journal_shows_a_riddle_for_an_unfound_note() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.finish_cutscene_now(&c, &loc);
    g.world.story.notes = vec!["note_01".to_string()];
    let slips = super::journal_ui::note_slips(&g.world, &c, &loc);
    assert_eq!(slips.len(), 10);
    assert_eq!(
        slips.iter().map(|s| s.number).collect::<Vec<_>>(),
        (1..=10).collect::<Vec<_>>()
    );
    let found = &slips[0];
    let riddle = &slips[1];
    assert!(found.found);
    assert_eq!(found.place, "Under the register");
    assert!(found.text.starts_with("Don't switch off"), "{}", found.text);
    // note 2 isn't found on day 1: its place reads as a riddle, the text stays hidden
    assert!(!riddle.found);
    assert_eq!(
        riddle.place,
        "In the cupboard behind the counter, once everything is spotless"
    );
    assert!(riddle.text.is_empty());
    // every riddle is translated in every language (no raw keys)
    for lang in crate::i18n::Lang::ALL {
        let l = Locale::new(&i, lang);
        for s in super::journal_ui::note_slips(&g.world, &c, &l) {
            assert!(!s.place.starts_with("note."), "{lang:?}: {}", s.place);
        }
    }
}

/// The café's music over the sim (2026-12-10): a blackout at night plays the storm music
/// quietly (the jukebox is dead) and the lamp's battery clicks in after the power cut — not
/// on top of `lamp_battery`, which has the click itself; the morning summary plays the dawn
/// walk; once an ending is reached its scene's theme is left playing for the credits.
#[test]
fn cafe_music_blackout_battery_dawn_and_ending() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    let mut a = Audio::silent();
    let settle = |g: &mut GameScreen| {
        for _ in 0..8 {
            g.finish_cutscene_now(&c, &loc);
            crate::sim::bot::finish_cutscenes(&mut g.world, &c);
            g.drain_and_handle(&c, Some(&loc));
        }
    };
    g.start_night(&c);
    settle(&mut g);
    g.update_audio(&c, &mut a, 0.1);
    assert_ne!(
        a.music(),
        Some(Track::StormNight),
        "no storm before the power cut"
    );

    // grandma's lamp lit, the power goes
    let lamp = g.world.lida_lamp().expect("grandma's lamp");
    g.world
        .apply(
            &c,
            sim::Command::SetFurnitureOn {
                uid: lamp,
                on: true,
            },
        )
        .unwrap();
    g.world.debug_fire_event(&c, "power_outage");
    assert!(g.world.blackout() && g.world.window_light_on(&c));
    for e in g.world.drain_events() {
        g.watch_power_cut(&c, &e);
        g.handle_event(&c, e, Some(&loc));
    }
    assert!(g.battery_click.is_some(), "the battery is due to click in");
    // the first one is `lamp_battery`'s: the scene plays the click, the café doesn't
    assert!(g.cutscene_playing() || g.world.playing_cutscene().is_some());
    g.battery_click_tick(&mut a, 0.1);
    assert_eq!(g.battery_click, None);
    settle(&mut g);
    g.update_audio(&c, &mut a, 0.1);
    assert_eq!(a.music(), Some(Track::StormNight));
    let vol = a.mix.track_volume[Track::StormNight as usize];
    assert_eq!(vol, c.handson.records.house.blackout_volume);
    assert!(vol < 1.0, "quietly");
    // a later power cut (no scene): the click comes a moment after the outage
    g.watch_power_cut(&c, &SimEvent::Blackout { on: true });
    g.battery_click_tick(&mut a, BATTERY_CLICK_AFTER * 0.5);
    assert!(g.battery_click.is_some(), "not at once");
    g.battery_click_tick(&mut a, BATTERY_CLICK_AFTER);
    assert_eq!(g.battery_click, None, "clicked");
    // the lamp off: nothing to click
    g.world
        .apply(
            &c,
            sim::Command::SetFurnitureOn {
                uid: lamp,
                on: false,
            },
        )
        .unwrap();
    g.watch_power_cut(&c, &SimEvent::Blackout { on: true });
    assert_eq!(g.battery_click, None);

    // the shift is over: the summary plays the dawn walk
    let mut guard = 0;
    while g.summary.is_none() && guard < 20_000 {
        settle(&mut g);
        g.advance(&c, TICK_SECONDS * 3.0, Some(&loc));
        guard += 1;
    }
    assert!(g.summary.is_some());
    assert!(g.dawn_music());
    g.update_audio(&c, &mut a, 0.1);
    assert_eq!(a.music(), Some(Track::DawnWalk));
    // the day planning after it: the day theme again
    g.summary = None;
    g.update_audio(&c, &mut a, 0.1);
    assert_eq!(a.music(), Some(Track::Menu));

    // an ending reached: the café no longer overrides the scene's theme
    a.set_music(Some(Track::EndingLight));
    g.ending = Some("light".into());
    g.update_audio(&c, &mut a, 0.1);
    assert_eq!(a.music(), Some(Track::EndingLight));
}

/// Progressive disclosure (`hud::Reveal`): the story's solo first night has a small HUD; the
/// book and building come on day 2, the crew and the duties board on day 3; what has just
/// arrived glows until opened, only on its own night; the sandbox shows everything at once.
#[test]
fn the_hud_fills_in_as_the_story_goes() {
    use super::hud::Reveal;
    let all = [
        Reveal::Crew,
        Reveal::Duties,
        Reveal::Build,
        Reveal::Book,
        Reveal::Camera,
        Reveal::Backstep,
    ];
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let g = GameScreen::new_story(&c, "cozy", true);
    for r in all {
        assert!(!r.shown(&g), "{r:?} waits on night 1");
        assert!(!r.is_new(&g));
    }
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 2, None, true);
    for r in [
        Reveal::Build,
        Reveal::Book,
        Reveal::Camera,
        Reveal::Backstep,
    ] {
        assert!(r.shown(&g) && r.is_new(&g), "{r:?} arrives on night 2");
    }
    assert!(!Reveal::Crew.shown(&g) && !Reveal::Duties.shown(&g));
    Reveal::Book.seen(&mut g);
    assert!(!Reveal::Book.is_new(&g), "opened once: no more glow");
    assert!(Reveal::Build.is_new(&g));
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 3, None, true);
    assert!(Reveal::Crew.shown(&g) && Reveal::Duties.shown(&g));
    assert!(Reveal::Crew.is_new(&g));
    assert!(
        !Reveal::Build.is_new(&g),
        "the glow is for its own night only"
    );
    let g = GameScreen::new_sandbox(&c, Default::default());
    for r in all {
        assert!(r.shown(&g) && !r.is_new(&g), "{r:?} in the sandbox");
    }
}

/// QA 2026-12-17: on day 10 Karolina's restoration hint went to the ticker, and the day's
/// new wishes pushed it out at once. It stays the ticker's line that day until the Restore
/// panel is opened; then the latest line is back.
#[test]
fn the_restore_hint_holds_the_ticker_until_the_panel_is_opened() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 9, None, true);
    g.start_night(&c);
    let mut guard = 0;
    while g.world.phase() != Phase::Day && guard < 40_000 {
        if g.cutscene_playing() {
            g.finish_cutscene_now(&c, &loc);
        }
        g.advance(&c, TICK_SECONDS * 4.0, Some(&loc));
        guard += 1;
    }
    assert_eq!(g.world.night(), 10);
    let hint = super::restore_ui::hint_line(&loc);
    assert!(
        g.ticker.iter().any(|t| t.text == hint),
        "the hint is in the log"
    );
    g.summary = None;
    g.push_ticker(Icon::Build, "New wish: a departures board".into());
    assert_eq!(super::hud::ticker_line(&g, &loc).2, hint);
    super::restore_ui::toggle(&mut g);
    assert_eq!(
        super::hud::ticker_line(&g, &loc).2,
        "New wish: a departures board"
    );
}

/// The café's faces follow a visit (`scene::guest_expression`, 0.4.2 playtest): a guest
/// nobody looks after goes from calm to impatient while the wait runs out, and smiles once
/// served well.
#[test]
fn a_waiting_guests_face_turns_impatient_then_smiles_once_served() {
    use crate::render::Expression;
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", false);
    g.finish_cutscene_now(&c, &loc);
    // story night 2 at 22:20, no helpers: nobody but Karolina takes an order
    g.fast_forward(&c, &loc, 2, Some(20), false);
    let face = |g: &GameScreen, pid: u32| {
        g.world
            .parties()
            .iter()
            .find(|p| p.id == pid)
            .map(super::scene::guest_expression)
    };
    // the next stranger to sit down: watched from their first calm minute
    let mut watched = None;
    for _ in 0..4000 {
        g.world.tick(&c);
        sim::bot::finish_cutscenes(&mut g.world, &c);
        g.world.drain_events();
        watched = g
            .world
            .parties()
            .iter()
            .find(|p| p.regular.is_none() && p.state == sim::PartyState::WaitOrder)
            .map(|p| p.id);
        if watched.is_some() {
            break;
        }
    }
    let pid = watched.expect("a stranger sits down");
    let mut seen = vec![face(&g, pid).expect("there")];
    // nobody serves them: the wait runs out
    for _ in 0..4000 {
        g.world.tick(&c);
        sim::bot::finish_cutscenes(&mut g.world, &c);
        g.world.drain_events();
        let Some(f) = face(&g, pid) else { break };
        if seen.last() != Some(&f) {
            seen.push(f);
        }
        if f == Expression::Impatient {
            break;
        }
    }
    // then Karolina (the player-bot) looks after the hall
    let mut bot = sim::bot::PlayerBot::new(sim::bot::BotConfig {
        seed: 7,
        ..Default::default()
    });
    let mut served_face = None;
    for _ in 0..6000 {
        bot.step(&mut g.world, &c);
        g.world.tick(&c);
        sim::bot::finish_cutscenes(&mut g.world, &c);
        g.world.drain_events();
        let Some(p) = g.world.parties().iter().find(|p| p.id == pid) else {
            break;
        };
        let f = super::scene::guest_expression(p);
        if seen.last() != Some(&f) {
            seen.push(f);
        }
        if p.state == sim::PartyState::Eating {
            served_face = Some(f);
        }
    }
    assert_eq!(seen[0], Expression::Neutral, "{seen:?}");
    assert!(seen.contains(&Expression::Impatient), "{seen:?}");
    assert_eq!(served_face, Some(Expression::Smile), "{seen:?}");
    // a happy guest walking out after being served smiles; one whose food never came doesn't
    let mut p = g.world.parties()[0].clone();
    p.angry = false;
    p.satisfaction = 80.0;
    p.state = sim::PartyState::Leaving;
    p.served_at = Some(100);
    assert_eq!(super::scene::guest_expression(&p), Expression::Smile);
    p.served_at = None;
    assert_eq!(super::scene::guest_expression(&p), Expression::Neutral);
}

/// «A gift to the town»: its first day holds the ticker with its own line (not the café
/// restorations' hint), until the Restore panel is opened.
#[test]
fn the_town_gift_hint_holds_the_ticker_with_its_own_line() {
    let c = content();
    let i = i18n();
    let loc = Locale::new(&i, crate::i18n::Lang::En);
    let mut g = GameScreen::new_story(&c, "cozy", true);
    g.fast_forward(&c, &loc, 20, None, true);
    g.summary = None;
    g.world.debug_town_hint();
    for e in g.world.drain_events() {
        g.handle_event(&c, e, Some(&loc));
    }
    let hint = super::restore_ui::town_hint_line(&loc);
    assert_ne!(hint, super::restore_ui::hint_line(&loc));
    assert!(g.ticker.iter().any(|t| t.text == hint));
    g.push_ticker(Icon::Build, "New wish: a departures board".into());
    assert_eq!(super::hud::ticker_line(&g, &loc).2, hint);
    super::restore_ui::toggle(&mut g);
    assert_eq!(
        super::hud::ticker_line(&g, &loc).2,
        "New wish: a departures board"
    );
}
