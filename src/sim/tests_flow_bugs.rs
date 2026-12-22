//! Bug hunt (simulation flow): each test reproduces a bug that was found and fixed.

use super::*;
use crate::content::Content;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data");

fn content() -> Content {
    Content::load(DATA).unwrap_or_else(|e| panic!("{e}"))
}

/// A cutscene that starts late in a minute (night 1's 22:04 tutorial step plays
/// `mirek_first`) paused the clock after the whole minute had already run; when the scene
/// finished, the same minute ran again: a second walk-in roll, a second minute on the
/// timesheet, reminders twice.
#[test]
fn a_minute_runs_once_when_a_cutscene_starts_in_it() {
    let c = content();
    let mut w = World::new_story(&c, Difficulty::Cozy);
    assert!(!w.sys.tutorial_off);
    bot::finish_cutscenes(&mut w, &c);
    w.start_night(&c);
    bot::finish_cutscenes(&mut w, &c);
    w.skip_prep(&c);
    let mut scenes = 0;
    while w.minute() < 10 {
        w.tick(&c);
        if w.playing_cutscene().is_some() {
            scenes += 1;
        }
        bot::finish_cutscenes(&mut w, &c);
    }
    assert!(scenes > 0, "a scene played before 22:10");
    let owner = w.staff.iter().find(|s| s.owner).unwrap();
    assert_eq!(owner.minutes_worked, w.minute(), "one timesheet minute per minute");
}

/// The weekly payroll (night 7, 14, …) was booked before the night's hours were added:
/// week 1's sheet missed night 7 (it went to week 2) and the overtime → náhradní volno
/// check ran on a week shifted by a night.
#[test]
fn the_weekly_payroll_books_the_whole_week() {
    let c = content();
    let mut w = World::new_sandbox(
        &c,
        SandboxSetup {
            seed: 21,
            difficulty: Difficulty::Cozy,
            ..Default::default()
        },
    );
    assert!(w.staff.iter().any(|s| !s.owner), "a helper to pay");
    while w.night() <= 7 {
        w.run_night_headless(&c);
    }
    let week = w.app().payroll.last().expect("week 1 payroll");
    assert_eq!(week.week, 1);
    assert!(week.total_hours > 0.0);
    for s in w.staff.iter().filter(|s| !s.owner) {
        assert_eq!(s.hours_week, 0.0, "{}'s night 7 is on week 1's sheet", s.name);
    }
}

/// A hire after someone was let go got `100 + crew size`, a colleague's osobní číslo still in
/// use (the payroll export lists both under one number).
#[test]
fn personal_numbers_stay_unique_after_a_firing() {
    let c = content();
    let mut w = World::new_sandbox(
        &c,
        SandboxSetup {
            seed: 5,
            difficulty: Difficulty::Cozy,
            ..Default::default()
        },
    );
    for _ in 0..2 {
        let cand = w.candidates()[0].id;
        w.apply(&c, Command::Hire { candidate: cand }).unwrap();
    }
    let first = w.staff.iter().find(|s| !s.owner).unwrap().id;
    w.apply(&c, Command::Fire { staff: first }).unwrap();
    let cand = w.candidates()[0].id;
    w.apply(&c, Command::Hire { candidate: cand }).unwrap();
    let mut nums: Vec<u32> = w.staff.iter().map(|s| s.personal_number).collect();
    let n = nums.len();
    nums.sort_unstable();
    nums.dedup();
    assert_eq!(nums.len(), n, "unique osobní čísla: {nums:?}");
}
