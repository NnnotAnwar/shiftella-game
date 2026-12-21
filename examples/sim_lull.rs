//! Lull pacing check: plays the first story nights headless with the player-bot (as
//! `sim_balance` does) and reports Karolina's idle stretches — runs of open-hours time with
//! nothing to do (`World::karolina_idle`) — in real seconds at ×1 (`sim::bot::IdleStretches`).
//!
//! ```text
//! cargo run --release --example sim_lull -- [nights] [seeds] [cozy|classic|both]
//! ```
//! Prints per difficulty and night: the longest stretch per night (p50 / p90 / max, quiet hour
//! left out, then with it), stretches over 8 / 10 s, idle seconds, parties (guests), lull firings, and
//! money / reputation after the night, the most mini-games in a night (and nights over 16).

use shiftella_game::content::Content;
use shiftella_game::sim::bot::{BotConfig, IdleStretches, PlayerBot};
use shiftella_game::sim::{Difficulty, SimEvent, World};

fn pct(v: &mut [f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let i = ((v.len() - 1) as f32 * p).round() as usize;
    v[i]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let nights: u32 = args.first().and_then(|s| s.parse().ok()).unwrap_or(2);
    let seeds: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
    let diffs: Vec<Difficulty> = match args.get(2).map(|s| s.as_str()) {
        Some("cozy") => vec![Difficulty::Cozy],
        Some("classic") => vec![Difficulty::Classic],
        _ => vec![Difficulty::Cozy, Difficulty::Classic],
    };
    let content = Content::load("assets/data").expect("content");
    for difficulty in diffs {
        // per night: longest (no quiet), longest (with quiet), >10 s count, idle s, parties, lulls
        let mut longest: Vec<Vec<f32>> = vec![Vec::new(); nights as usize];
        let mut longest_q: Vec<Vec<f32>> = vec![Vec::new(); nights as usize];
        let mut over10 = vec![0u32; nights as usize];
        let mut over8 = vec![0u32; nights as usize];
        let mut idle_s = vec![0f32; nights as usize];
        let mut parties = vec![0u32; nights as usize];
        let mut guests = vec![0u32; nights as usize];
        let mut lulls = vec![0u32; nights as usize];
        let mut money = vec![0f32; nights as usize];
        let mut mg_max = vec![0u32; nights as usize];
        let mut mg_over = vec![0u32; nights as usize];
        let mut rep = vec![0f32; nights as usize];
        let mut worst: Vec<(f32, u64, u32, u32)> = Vec::new();
        for seed in 1..=seeds {
            let seed = seed * 7919 + 13;
            let mut world = World::new_story_seeded(&content, difficulty, seed);
            let plan = if difficulty == Difficulty::Classic {
                vec![3, 8, 15]
            } else {
                vec![3, 5, 9]
            };
            let mut bot = PlayerBot::new(BotConfig {
                hire_nights: plan,
                seed,
                ..Default::default()
            });
            for n in 0..nights as usize {
                if world.is_closed() {
                    break;
                }
                let mut watch = IdleStretches::default();
                let events =
                    bot.run_night_watched(&mut world, &content, |w| watch.observe(w, &content));
                watch.close();
                longest[n].push(watch.longest(false));
                longest_q[n].push(watch.longest(true));
                for s in &watch.stretches {
                    idle_s[n] += s.seconds;
                    if !s.quiet && s.seconds > 10.0 {
                        over10[n] += 1;
                    }
                    if !s.quiet && s.seconds > 8.0 {
                        over8[n] += 1;
                    }
                    if !s.quiet {
                        worst.push((s.seconds, seed, n as u32 + 1, s.from_minute));
                    }
                }
                parties[n] += events
                    .iter()
                    .filter(|e| matches!(e, SimEvent::GuestArrived { .. }))
                    .count() as u32;
                guests[n] += events
                    .iter()
                    .map(|e| match e {
                        SimEvent::GuestArrived { size, .. } => *size,
                        _ => 0,
                    })
                    .sum::<u32>();
                lulls[n] += world.hands_tally().lull_fired;
                money[n] += world.money() as f32;
                let mg = world.last_summary().map_or(0, |s| s.minigames);
                mg_max[n] = mg_max[n].max(mg);
                mg_over[n] += u32::from(mg > 16);
                rep[n] += world.reputation();
            }
        }
        println!("== {difficulty:?}, {seeds} seeds ==");
        let k = seeds as f32;
        for n in 0..nights as usize {
            let (l, lq) = (&mut longest[n], &mut longest_q[n]);
            println!(
                "night {}: longest idle (no quiet hour) p50 {:.1}s p90 {:.1}s max {:.1}s | with quiet hour p50 {:.1}s max {:.1}s | stretches >8s {:.2}/night >10s {:.2}/night | idle {:.0}s/night | parties {:.1} ({:.1} guests) | lulls {:.1} | money {:.0} | rep {:.1} | mini-games max {} (>16: {})",
                n + 1,
                pct(l, 0.5),
                pct(l, 0.9),
                pct(l, 1.0),
                pct(lq, 0.5),
                pct(lq, 1.0),
                over8[n] as f32 / k,
                over10[n] as f32 / k,
                idle_s[n] / k,
                parties[n] as f32 / k,
                guests[n] as f32 / k,
                lulls[n] as f32 / k,
                money[n] / k,
                rep[n] / k,
                mg_max[n],
                mg_over[n],
            );
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        let w: Vec<String> = worst
            .iter()
            .take(5)
            .map(|(s, seed, n, m)| format!("{s:.1}s (seed {seed}, night {n}, minute {m})"))
            .collect();
        println!("worst: {}", w.join(", "));
    }
}
