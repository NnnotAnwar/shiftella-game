//! QA: how varied is a long sandbox game? Plays `nights` with the player-bot and prints, per
//! night, the random events, stranger stories, moments, journal highlights, the town happening
//! and the money; then totals of what repeated.
//!
//! ```text
//! cargo run --release --example sandbox_variety -- [nights] [seed] [cozy|classic] [--challenge]
//! ```

use std::collections::BTreeMap;

use shiftella_game::content::Content;
use shiftella_game::sim::bot::{BotConfig, PlayerBot};
use shiftella_game::sim::{Difficulty, SandboxSetup, SimEvent, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let challenge = args.iter().any(|a| a == "--challenge");
    let pos: Vec<&String> = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let nights: u32 = pos.first().and_then(|s| s.parse().ok()).unwrap_or(60);
    let seed: u64 = pos.get(1).and_then(|s| s.parse().ok()).unwrap_or(7);
    let difficulty = match pos.get(2).map(|s| s.as_str()) {
        Some("classic") => Difficulty::Classic,
        _ => Difficulty::Cozy,
    };
    let content = Content::load("assets/data").expect("content");
    let mut setup = SandboxSetup {
        seed,
        difficulty,
        ..Default::default()
    };
    if challenge {
        setup.options.insert("challenge".into(), true);
    }
    let mut w = World::new_sandbox(&content, setup);
    println!(
        "{} · {} · institutions {:?} · character {}",
        w.cafe_name(),
        w.town().name,
        w.town().institutions,
        w.town().character
    );
    let mut bot = PlayerBot::new(BotConfig {
        seed,
        hire_nights: vec![3, 5, 9],
        ..Default::default()
    });
    let mut events: BTreeMap<String, u32> = BTreeMap::new();
    let mut stories: BTreeMap<String, u32> = BTreeMap::new();
    let mut moments: BTreeMap<String, u32> = BTreeMap::new();
    let mut highlights: BTreeMap<String, u32> = BTreeMap::new();
    let mut happenings: BTreeMap<String, u32> = BTreeMap::new();
    for _ in 0..nights {
        if w.is_closed() {
            println!("CLOSED at night {}", w.night());
            break;
        }
        let ev = bot.run_night(&mut w, &content);
        let mut e = Vec::new();
        let mut s = Vec::new();
        let mut m = Vec::new();
        let mut h = Vec::new();
        for x in &ev {
            match x {
                SimEvent::EventStarted { id } => e.push(id.clone()),
                SimEvent::StoryNoticed { story, .. } => s.push(story.clone()),
                SimEvent::MomentAvailable { id, .. } => m.push(id.clone()),
                SimEvent::HighlightCaptured { kind, .. } => h.push(format!("{kind:?}")),
                _ => {}
            }
        }
        for x in &e {
            *events.entry(x.clone()).or_default() += 1;
        }
        for x in &s {
            *stories.entry(x.clone()).or_default() += 1;
        }
        for x in &m {
            *moments.entry(x.clone()).or_default() += 1;
        }
        for x in &h {
            *highlights.entry(x.clone()).or_default() += 1;
        }
        let hap = w.happening_tonight_id().unwrap_or_default();
        if !hap.is_empty() {
            *happenings.entry(hap.clone()).or_default() += 1;
        }
        let sm = w.last_summary().cloned().unwrap_or_default();
        println!(
            "n{:>3} {:>8} rep {:>5.1} served {:>3} | hap [{}] | ev {:?} | st {:?} | mo {:?} | hl {:?}",
            sm.night,
            w.money(),
            w.reputation(),
            sm.guests_served,
            hap,
            e,
            s,
            m,
            h
        );
    }
    let print = |name: &str, m: &BTreeMap<String, u32>| {
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        println!("\n{name} ({} kinds):", v.len());
        for (k, n) in v {
            println!("  {n:>4}  {k}");
        }
    };
    print("events", &events);
    print("stories", &stories);
    print("moments", &moments);
    print("highlights", &highlights);
    print("happenings", &happenings);
    println!("\njournal entries {}", w.journal().len());
}
