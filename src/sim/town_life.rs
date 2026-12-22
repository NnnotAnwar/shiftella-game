//! Town life for the endless sandbox (docs/SIM.md §16): something to look forward to over
//! fifty nights and more, light and data-driven (`assets/data/town_life.ron`, compiled in).
//!
//! * **Happenings** — the town's calendar, tied to its institutions and the seasons: the
//!   college's exam week, the hospital's shift change at five, a premiere at the culture house,
//!   a market morning, the first snow, a quiet holiday night… Planned `plan_ahead` nights ahead
//!   with a stream derived from the seed and the night (so the planner can say "Tomorrow: …"),
//!   about one night in four, never two nights in a row. On the night: a toast at the doors, a
//!   goal (serve eight students; three spiced drinks by her own hand; nobody leaves unhappy),
//!   a HUD chip with the progress; met → a guest's thank-you line, a polaroid, a small reward.
//!   In Endless the happening also changes the guest mix, the arrivals, the wishes and brings a
//!   timed crowd; **the «Challenge» gets none of that** (its seasons keep their own numbers,
//!   `tests_town_life::the_challenge_keeps_its_numbers`): there a happening is announced and
//!   counted (planner, toast, HUD chip, thank-you line, morning line) — no polaroid, no reward.
//! * **Town regulars** (Endless) — 3–4 named people per town (role + name; strangers stay role-only), each
//!   of one of the town's guest archetypes. A regular is never an extra guest: on a night they
//!   are due, the first ordinary party of their archetype that walks in is led by them (their
//!   look seed and persona replace the stranger's), so the arrivals and the money are untouched.
//!   Trust grows with her own serves and happy visits; a short hello by trust tier when they sit
//!   down; the first time one becomes a friend, a polaroid.
//! * **Milestones** — the 10th, 25th, 50th, 100th night, then every `milestone_every`: the crew
//!   gathers round the till at `milestone_at` (emotes, a toast), the night's polaroid and a
//!   summary line; the journal titles that night. (The «Challenge»: the toast and the line.)
//!
//! **No draws from the world RNG** anywhere here (every roll is [`roll`]); the hooks are the
//! identity in the story. State: `World::town_life` (`#[serde(default)]`, bounded: the plan
//! holds `plan_ahead + 1` nights, the history `history_max`, the regulars 4, tonight's lists the
//! night's parties).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::names::Persona;
use super::purchases::PayoffLine;
use super::rng::{Rng, hash_str};
use super::systems::XTarget;
use super::types::*;
use super::world::*;
use crate::content::handson::{Fx, HighlightKind, Taste};
use crate::content::{ClockTime, Content, Season, Weekday};

// ---------------------------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------------------------

/// `assets/data/town_life.ron`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TownLifeData {
    /// No happening before this night (the first nights are busy enough).
    pub from_night: u32,
    /// Chance that a night may have one (rolled per planned night).
    pub chance: f32,
    /// After this many nights without one, the next possible night surely has one.
    pub max_quiet: u32,
    /// Nights planned beyond tonight (1 = "tomorrow").
    pub plan_ahead: u32,
    /// `Wishes` goals: her serve counts from this match.
    pub wish_match: f32,
    /// Past happenings kept (journal titles, the summary).
    pub history_max: usize,
    pub happenings: Vec<HappeningDef>,
    pub milestones: Vec<u32>,
    pub milestone_every: u32,
    pub milestone_at: ClockTime,
    pub regulars: RegularsDef,
}

fn one() -> f32 {
    1.0
}

/// One happening on the town's calendar.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HappeningDef {
    pub id: String,
    /// Only in a town with this institution.
    #[serde(default)]
    pub institution: Option<String>,
    #[serde(default)]
    pub seasons: Vec<Season>,
    /// Season phase ids (`seasons.ron`).
    #[serde(default)]
    pub phases: Vec<String>,
    #[serde(default)]
    pub weekdays: Vec<Weekday>,
    #[serde(default = "one")]
    pub weight: f32,
    /// Nights before the same happening may come again.
    pub gap: u32,
    /// Endless: (guest archetype, weight ×) for the night's walk-ins.
    #[serde(default)]
    pub mix: Vec<(String, f32)>,
    /// Endless: arrivals ×.
    #[serde(default = "one")]
    pub rate: f32,
    /// Endless: run as the night starts.
    #[serde(default)]
    pub effects: Vec<Fx>,
    /// Endless: run at a clock time.
    #[serde(default)]
    pub timed: Vec<TimedFx>,
    pub goal: Goal,
    /// Endless: run when the goal is met.
    #[serde(default)]
    pub reward: Vec<Fx>,
}

impl HappeningDef {
    pub fn name_key(&self) -> String {
        format!("happening.{}.name", self.id)
    }
    pub fn hint_key(&self) -> String {
        format!("happening.{}.hint", self.id)
    }
    /// The goal's label ("Students served"; the screens add `: {done}/{n}`).
    pub fn goal_key(&self) -> String {
        format!("happening.{}.goal", self.id)
    }
    pub fn thanks_key(&self) -> String {
        format!("happening.{}.thanks", self.id)
    }
    pub fn caption_key(&self) -> String {
        format!("journal.caption.happening.{}", self.id)
    }
}

/// Effects at a clock time of the night.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimedFx {
    pub at: ClockTime,
    pub effects: Vec<Fx>,
}

/// What the town would love tonight.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum Goal {
    /// Guests of this archetype served (anyone's hands).
    Served { guest: String, count: u32 },
    /// Karolina's own serves of a recipe with this taste (match ≥ `wish_match`).
    Wishes { tag: Taste, count: u32 },
    /// At least `served` guests served and nobody left unhappy (checked at 06:00).
    Calm { served: u32 },
}

impl Goal {
    pub fn count(&self) -> u32 {
        match self {
            Goal::Served { count, .. } | Goal::Wishes { count, .. } => *count,
            Goal::Calm { served } => *served,
        }
    }
}

/// The town's regulars (`town_life.ron` → `regulars`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegularsDef {
    pub count: (u32, u32),
    pub from_night: u32,
    pub visit_chance: f32,
    /// + this × trust / 100 to the visit chance.
    pub trust_chance: f32,
    pub by_hand: f32,
    pub match_bonus: f32,
    pub served: f32,
    pub happy: f32,
    pub unhappy: f32,
    /// Trust where a regular becomes familiar, a friend.
    pub tiers: (f32, f32),
    /// Lines per tier (`town.regular.hello.<tier>.<1..=lines>`).
    pub lines: u32,
}

const DATA: &str = include_str!("../../assets/data/town_life.ron");

/// Parses a town-life file (tests).
pub fn parse(text: &str) -> Result<TownLifeData, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

/// The data (parsed once; a broken file is a test failure).
pub fn data() -> &'static TownLifeData {
    static D: OnceLock<TownLifeData> = OnceLock::new();
    D.get_or_init(|| parse(DATA).unwrap_or_else(|e| panic!("assets/data/town_life.ron: {e}")))
}

/// A happening by id.
pub fn def(id: &str) -> Option<&'static HappeningDef> {
    data().happenings.iter().find(|h| h.id == id)
}

/// Is `night` a milestone night (10, 25, 50, 100, then every `milestone_every`)?
pub fn is_milestone(night: u32) -> bool {
    let d = data();
    if d.milestones.contains(&night) {
        return true;
    }
    let last = d.milestones.iter().copied().max().unwrap_or(0);
    d.milestone_every > 0 && night > last && (night - last).is_multiple_of(d.milestone_every)
}

// ---------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------

/// Town life (`World::town_life`; older saves start empty and plan from the next day).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TownLifeState {
    /// Tonight and the nights ahead: (night, happening or a quiet night).
    pub calendar: Vec<(u32, Option<String>)>,
    /// Happening → the last night it was planned for (bounded by the number of happenings).
    pub last: BTreeMap<String, u32>,
    /// Tonight's happening.
    pub tonight: Option<Tonight>,
    /// Past happenings: (night, id, met), the last `history_max`.
    pub history: Vec<(u32, String, bool)>,
    pub met_total: u32,
    /// The town's regulars (generated on the first sandbox day).
    pub regulars: Vec<TownRegular>,
    pub generated: bool,
    /// Regulars due tonight (indices into `regulars`).
    pub due: Vec<usize>,
    /// Regulars in tonight: (regular, party, leader guest, greeted, served by a helper).
    pub visits: Vec<RegularVisit>,
    /// The milestone moment is done tonight.
    pub milestone_done: bool,
    /// Facts from `World::emit` waiting for the minute (they need the content).
    pub inbox: Vec<Fact>,
    /// Tests: town life does nothing (the «Challenge» neutrality check).
    #[serde(skip)]
    pub off: bool,
}

/// Tonight's happening and how it goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tonight {
    pub id: String,
    pub done: u32,
    pub goal: u32,
    pub met: bool,
    /// The doors-open toast was shown.
    #[serde(default)]
    pub announced: bool,
    /// `timed` entries already run.
    #[serde(default)]
    pub timed_done: Vec<u8>,
    /// Parties already counted (a `Served` goal).
    #[serde(default)]
    pub counted: Vec<u32>,
}

/// One of the town's regulars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TownRegular {
    pub archetype: String,
    /// Their look (the render dresses `stranger_look(seed, archetype)`).
    pub seed: u64,
    pub persona: Persona,
    pub visits: u32,
    pub trust: f32,
    pub last_night: u32,
    /// Next hello line.
    pub line: u32,
    /// Became a friend (the polaroid was offered).
    #[serde(default)]
    pub friend: bool,
}

impl TownRegular {
    /// `new` (the first visit), `back`, `familiar`, `friend` — the hello lines and the
    /// morning line (`town.regular.hello.<tier>.<n>`, `town.summary.regular.<tier>`).
    pub fn tier_id(&self) -> &'static str {
        if self.visits <= 1 {
            "new"
        } else {
            ["back", "familiar", "friend"][self.tier() as usize]
        }
    }
    /// The first name as a `persona:` arg (the screens show it in the player's script).
    pub fn name_arg(&self) -> String {
        super::stories::persona_arg(&self.persona)
    }
    /// By trust: 0, 1 familiar, 2 friend.
    pub fn tier(&self) -> u8 {
        let (a, b) = data().regulars.tiers;
        if self.trust >= b {
            2
        } else if self.trust >= a {
            1
        } else {
            0
        }
    }
    /// `guest.<archetype>.role.<f|m>`.
    pub fn role_key(&self) -> String {
        format!(
            "guest.{}.role.{}",
            self.archetype,
            if self.persona.female { "f" } else { "m" }
        )
    }
}

/// A regular in the café tonight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegularVisit {
    pub regular: usize,
    pub party: u32,
    pub guest: u32,
    pub greeted: bool,
    pub served: bool,
    pub left: bool,
}

/// Something that happened, for the next minute.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Fact {
    /// A party got an item (`by_owner`: Karolina carried it).
    Served {
        party: u32,
        archetype: String,
        size: u32,
        by_owner: bool,
    },
    /// Karolina served a recipe of her own.
    ByHand {
        guest: u32,
        recipe: String,
        matched: f32,
    },
    Left {
        party: u32,
        satisfaction: f32,
        served: bool,
    },
}

/// The HUD chip / planner view of tonight's happening.
#[derive(Debug, Clone, PartialEq)]
pub struct HappeningView {
    pub id: String,
    pub done: u32,
    pub goal: u32,
    pub met: bool,
    /// Can't be met tonight any more (a calm night with someone gone upset).
    pub missed: bool,
}

// ---------------------------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------------------------

fn on(w: &World) -> bool {
    w.mode == Mode::Sandbox && !w.town_life.off
}

/// Endless: the happening may touch guests, wishes, money and reputation.
fn endless(w: &World) -> bool {
    on(w) && !super::challenge::enabled(w)
}

/// A stream for `night` and `salt` (never the world RNG).
fn roll(w: &World, night: u32, salt: &str) -> Rng {
    Rng::new(
        w.seed
            ^ hash_str("town_life")
            ^ hash_str(salt)
            ^ (night as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
    )
}

/// The town's season on a future `night` (it turns every 30 nights, like `begin_day`).
fn season_on(w: &World, night: u32) -> u8 {
    let now = (w.night.max(1) - 1) / 30;
    let then = (night.max(1) - 1) / 30;
    ((w.town.season as u32 + then.saturating_sub(now)) % 4) as u8
}

fn season_enum(s: u8) -> Season {
    match s {
        0 => Season::Spring,
        1 => Season::Summer,
        2 => Season::Autumn,
        _ => Season::Winter,
    }
}

fn eligible(w: &World, content: &Content, h: &HappeningDef, night: u32) -> bool {
    let season = season_enum(season_on(w, night));
    let weekday = Weekday::ALL[((night.max(1) - 1) % 7) as usize];
    let phase = content
        .handson
        .seasons
        .sandbox_phase(season, (night.max(1) - 1) % 30 + 1)
        .map(|p| p.id.as_str());
    h.institution
        .as_ref()
        .is_none_or(|i| w.town.institutions.iter().any(|x| x == i))
        && (h.seasons.is_empty() || h.seasons.contains(&season))
        && (h.phases.is_empty() || phase.is_some_and(|p| h.phases.iter().any(|x| x == p)))
        && (h.weekdays.is_empty() || h.weekdays.contains(&weekday))
        && w.town_life
            .last
            .get(&h.id)
            .is_none_or(|l| night >= l + h.gap.max(1))
}

/// The planned happening of a night (`None`: quiet, or not planned yet).
fn planned_on(st: &TownLifeState, night: u32) -> Option<&str> {
    st.calendar
        .iter()
        .find(|p| p.0 == night)
        .and_then(|p| p.1.as_deref())
}

/// The last night before `night` that had (or will have) a happening.
fn last_busy_before(st: &TownLifeState, night: u32) -> u32 {
    let planned = st
        .calendar
        .iter()
        .filter(|p| p.0 < night && p.1.is_some())
        .map(|p| p.0)
        .max();
    let past = st.history.iter().map(|h| h.0).filter(|n| *n < night).max();
    planned.max(past).unwrap_or(0)
}

/// Plans tonight and the next `plan_ahead` nights (a night already planned stays as it is).
fn plan(w: &mut World, content: &Content) {
    let d = data();
    let night = w.night;
    w.town_life.calendar.retain(|p| p.0 >= night);
    for k in night..=night + d.plan_ahead {
        if w.town_life.calendar.iter().any(|p| p.0 == k) {
            continue;
        }
        let pick = pick_for(w, content, k);
        if let Some(id) = &pick {
            w.town_life.last.insert(id.clone(), k);
        }
        w.town_life.calendar.push((k, pick));
    }
    w.town_life.calendar.sort_by_key(|p| p.0);
}

fn pick_for(w: &World, content: &Content, night: u32) -> Option<String> {
    let d = data();
    if night < d.from_night {
        return None;
    }
    // a special night (Štědrý večer) is the town's night already
    if super::special_night::sandbox_on(content, season_on(w, night), (night.max(1) - 1) % 30 + 1) {
        return None;
    }
    let st = &w.town_life;
    let last = last_busy_before(st, night);
    // never two nights in a row
    if last + 1 == night {
        return None;
    }
    let quiet = night.saturating_sub(last.max(d.from_night.saturating_sub(1)) + 1);
    let mut r = roll(w, night, "plan");
    let go = quiet >= d.max_quiet || r.chance(d.chance);
    if !go {
        return None;
    }
    let list: Vec<&HappeningDef> = d
        .happenings
        .iter()
        .filter(|h| eligible(w, content, h, night))
        .collect();
    let weights: Vec<f32> = list.iter().map(|h| h.weight.max(0.01)).collect();
    r.weighted(&weights).map(|i| list[i].id.clone())
}

/// The town's guest archetypes a regular can be: present in the town, not just passing
/// through, weighted by how often they come.
fn regular_archetypes(w: &World, content: &Content) -> Vec<(String, f32)> {
    content
        .guests
        .iter()
        .filter(|g| {
            g.institution
                .as_ref()
                .is_none_or(|i| w.town.institutions.iter().any(|x| x == i))
                && g.id != "travelers"
        })
        .map(|g| (g.id.clone(), (0..8).map(|h| g.weight_at(h)).sum::<f32>()))
        .filter(|(_, wt)| *wt > 0.0)
        .collect()
}

/// The town's regulars, once per save (sandbox).
fn ensure_regulars(w: &mut World, content: &Content) {
    if w.town_life.generated {
        return;
    }
    w.town_life.generated = true;
    let d = &data().regulars;
    let mut r = roll(w, 0, "regulars");
    let n = r.range_u32(d.count.0, d.count.1) as usize;
    let mut pool = regular_archetypes(w, content);
    let mut out: Vec<TownRegular> = Vec::new();
    for i in 0..n {
        if pool.is_empty() {
            pool = regular_archetypes(w, content);
            if pool.is_empty() {
                break;
            }
        }
        let weights: Vec<f32> = pool.iter().map(|p| p.1).collect();
        let Some(k) = r.weighted(&weights) else { break };
        // a different archetype each while the town has them
        let arch = pool.remove(k).0;
        let mut persona = None;
        let mut seed = 0;
        for t in 0..12u64 {
            let s = w.seed ^ hash_str(&format!("town_regular:{i}:{t}")) ^ hash_str(&arch);
            let p = super::names::new_persona(w, s, &arch);
            if !out.iter().any(|o| o.persona.name == p.name) {
                persona = Some(p);
                seed = s;
                break;
            }
        }
        let Some(mut persona) = persona else { continue };
        persona.known = true;
        out.push(TownRegular {
            archetype: arch,
            seed,
            persona,
            visits: 0,
            trust: 0.0,
            last_night: 0,
            line: 0,
            friend: false,
        });
    }
    w.town_life.regulars = out;
}

// ---------------------------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------------------------

/// A new day: the regulars (once) and the calendar.
pub(crate) fn on_day_start(w: &mut World, content: &Content) {
    if !on(w) {
        return;
    }
    ensure_regulars(w, content);
    plan(w, content);
}

/// The night starts: tonight's happening, the regulars due, Endless effects.
pub(crate) fn on_night_start(w: &mut World, content: &Content) {
    let st = &mut w.town_life;
    st.tonight = None;
    st.due.clear();
    st.visits.clear();
    st.inbox.clear();
    st.milestone_done = false;
    if !on(w) {
        return;
    }
    // a save from before town life: plan now
    if !w.town_life.calendar.iter().any(|p| p.0 == w.night) {
        ensure_regulars(w, content);
        plan(w, content);
    }
    let night = w.night;
    if let Some(h) = planned_on(&w.town_life, night).and_then(def) {
        w.town_life.tonight = Some(Tonight {
            id: h.id.clone(),
            done: 0,
            goal: h.goal.count(),
            met: false,
            announced: false,
            timed_done: Vec::new(),
            counted: Vec::new(),
        });
        if endless(w) {
            super::xlogic::run(w, content, &h.effects, &XTarget::default());
        }
    }
    // the town's regulars: Endless only (the «Challenge» has its own regulars' strength)
    let d = &data().regulars;
    if night >= d.from_night && endless(w) {
        let mut r = roll(w, night, "regulars_due");
        // a special night may bring the lonely ones (Silvestr; 0.0 otherwise)
        let more = super::special_night::regulars_more(w, content);
        let due: Vec<usize> = w
            .town_life
            .regulars
            .iter()
            .enumerate()
            .filter(|(_, x)| {
                let p = d.visit_chance + d.trust_chance * x.trust / 100.0 + more;
                r.chance(p.clamp(0.0, 1.0))
            })
            .map(|(i, _)| i)
            .collect();
        w.town_life.due = due;
    }
}

/// Each minute with the doors open.
pub(crate) fn on_minute(w: &mut World, content: &Content) {
    if !on(w) {
        return;
    }
    let m = w.minute();
    // the doors are open: tonight's happening is announced
    if let Some(t) = w.town_life.tonight.as_mut()
        && !t.announced
    {
        t.announced = true;
        let id = t.id.clone();
        w.emit(SimEvent::HappeningTonight { id: id.clone() });
        if let Some(h) = def(&id) {
            w.log_key("town.log.tonight", vec![("name".into(), h.name_key())]);
        }
    }
    // Endless: the timed crowds
    if endless(w)
        && let Some(t) = w.town_life.tonight.clone()
        && let Some(h) = def(&t.id)
    {
        for (i, tf) in h.timed.iter().enumerate() {
            let at = tf.at.minutes_since_open();
            if at >= 0 && m >= at as u32 && !t.timed_done.contains(&(i as u8)) {
                if let Some(tt) = w.town_life.tonight.as_mut() {
                    tt.timed_done.push(i as u8);
                }
                super::xlogic::run(w, content, &tf.effects, &XTarget::default());
            }
        }
    }
    process_inbox(w, content);
    // a calm night counts the served as it goes (met only at 06:00, if nobody left upset)
    if let Some(t) = w.town_life.tonight.as_mut()
        && let Some(Goal::Calm { served }) = def(&t.id).map(|h| &h.goal)
    {
        t.done = w.tonight.guests_served.min(*served);
    }
    greet_regulars(w, content);
    // the milestone: the crew round the till
    let at = data().milestone_at.minutes_since_open();
    if is_milestone(w.night) && !w.town_life.milestone_done && at >= 0 && m >= at as u32 {
        milestone(w, content);
    }
}

/// 06:00 (from `end_night`, before the journal takes the night's polaroids).
pub(crate) fn on_night_end(w: &mut World, content: &Content) {
    if !on(w) {
        return;
    }
    process_inbox(w, content);
    if is_milestone(w.night) && !w.town_life.milestone_done {
        milestone(w, content);
    }
    let mut lines: Vec<PayoffLine> = Vec::new();
    if let Some(t) = w.town_life.tonight.clone() {
        let h = def(&t.id);
        if let Some(Goal::Calm { served }) = h.map(|h| &h.goal) {
            let ok = w.tonight.guests_served >= *served && w.tonight.guests_left_unhappy == 0;
            if let Some(tt) = w.town_life.tonight.as_mut() {
                tt.done = w.tonight.guests_served.min(*served);
            }
            if ok && !t.met {
                meet(w, content);
            }
        }
        let t = w.town_life.tonight.clone().unwrap_or(t);
        if let Some(h) = h {
            let name = format!("@{}", h.name_key());
            lines.push(PayoffLine {
                key: if t.met {
                    "town.summary.met".into()
                } else {
                    "town.summary.missed".into()
                },
                args: vec![
                    ("name".into(), name),
                    ("done".into(), t.done.to_string()),
                    ("n".into(), t.goal.to_string()),
                ],
                money: 0,
            });
        }
        let night = w.night;
        let st = &mut w.town_life;
        st.history.push((night, t.id.clone(), t.met));
        let cap = data().history_max.max(1);
        if st.history.len() > cap {
            let cut = st.history.len() - cap;
            st.history.drain(0..cut);
        }
    }
    if is_milestone(w.night) {
        lines.push(PayoffLine {
            key: "town.summary.milestone".into(),
            args: vec![
                ("n".into(), w.night.to_string()),
                ("cafe".into(), w.cafe_name.clone()),
            ],
            money: 0,
        });
    }
    // the regulars who came (two at most)
    let came: Vec<usize> = w.town_life.visits.iter().map(|v| v.regular).collect();
    for i in came.into_iter().take(2) {
        let Some(r) = w.town_life.regulars.get(i) else {
            continue;
        };
        lines.push(PayoffLine {
            key: format!("town.summary.regular.{}", r.tier_id()),
            args: vec![
                ("name".into(), super::stories::persona_arg(&r.persona)),
                ("role".into(), format!("@{}", r.role_key())),
                ("visits".into(), r.visits.to_string()),
            ],
            money: 0,
        });
    }
    // tomorrow on the town's calendar
    if let Some(h) = planned_on(&w.town_life, w.night + 1).and_then(def) {
        lines.push(PayoffLine {
            key: "town.summary.tomorrow".into(),
            args: vec![("name".into(), format!("@{}", h.name_key()))],
            money: 0,
        });
    }
    w.tonight.town = lines;
}

/// Watches the events (`World::emit`): a regular walks in instead of a stranger; serves and
/// leavings go to the inbox for the next minute.
pub(crate) fn observe(w: &mut World, e: &SimEvent) {
    if !on(w) {
        return;
    }
    match e {
        SimEvent::GuestArrived {
            party,
            archetype,
            regular: None,
            ..
        } => arrive(w, *party, archetype),
        SimEvent::OrderServed { party, staff, .. } => {
            let Some(p) = w.parties.iter().find(|p| p.id == *party) else {
                return;
            };
            let fact = Fact::Served {
                party: *party,
                archetype: p.archetype.clone(),
                size: p.members.len() as u32,
                by_owner: super::pacing::owner_id(w) == Some(*staff),
            };
            w.town_life.inbox.push(fact);
        }
        SimEvent::PlayerServed {
            guest,
            recipe,
            match_score,
            ..
        } => w.town_life.inbox.push(Fact::ByHand {
            guest: *guest,
            recipe: recipe.clone(),
            matched: *match_score,
        }),
        SimEvent::GuestLeft {
            party,
            satisfaction,
            served,
        } if w.town_life.visits.iter().any(|v| v.party == *party) => {
            w.town_life.inbox.push(Fact::Left {
                party: *party,
                satisfaction: *satisfaction,
                served: *served,
            });
        }
        _ => {}
    }
}

/// An ordinary party walked in: led by a regular due tonight of that archetype?
fn arrive(w: &mut World, party: u32, archetype: &str) {
    let st = &w.town_life;
    let Some(i) = st.due.iter().copied().find(|i| {
        st.regulars
            .get(*i)
            .is_some_and(|r| r.archetype == archetype)
            && !st.visits.iter().any(|v| v.regular == *i)
    }) else {
        return;
    };
    let Some(leader) = w
        .parties
        .iter()
        .find(|p| p.id == party)
        .and_then(|p| p.leader())
    else {
        return;
    };
    let night = w.night;
    let r = &mut w.town_life.regulars[i];
    r.visits += 1;
    r.last_night = night;
    let (seed, persona, visits) = (r.seed, r.persona.clone(), r.visits);
    if let Some(g) = w.guests.iter_mut().find(|g| g.id == leader) {
        g.look_seed = seed;
        g.persona = Some(persona);
    }
    w.town_life.visits.push(RegularVisit {
        regular: i,
        party,
        guest: leader,
        greeted: false,
        served: false,
        left: false,
    });
    w.events.push(SimEvent::TownRegularArrived {
        guest: leader,
        visits,
    });
}

fn trust(w: &mut World, i: usize, add: f32) {
    if let Some(r) = w.town_life.regulars.get_mut(i) {
        r.trust = (r.trust + add).clamp(0.0, 100.0);
    }
}

fn process_inbox(w: &mut World, content: &Content) {
    let facts = std::mem::take(&mut w.town_life.inbox);
    if facts.is_empty() {
        return;
    }
    let d = data();
    let rd = &d.regulars;
    let goal = w
        .town_life
        .tonight
        .as_ref()
        .and_then(|t| def(&t.id))
        .map(|h| h.goal.clone());
    for f in facts {
        match f {
            Fact::Served {
                party,
                archetype,
                size,
                by_owner,
            } => {
                if let (Some(Goal::Served { guest, .. }), Some(t)) =
                    (&goal, w.town_life.tonight.as_mut())
                    && *guest == archetype
                    && !t.counted.contains(&party)
                {
                    t.counted.push(party);
                    t.done += size;
                }
                if let Some(v) = w
                    .town_life
                    .visits
                    .iter_mut()
                    .find(|v| v.party == party && !v.served)
                    && !by_owner
                {
                    v.served = true;
                    let i = v.regular;
                    trust(w, i, rd.served);
                }
            }
            Fact::ByHand {
                guest,
                recipe,
                matched,
            } => {
                if let (Some(Goal::Wishes { tag, .. }), Some(t)) =
                    (&goal, w.town_life.tonight.as_mut())
                    && matched >= d.wish_match
                    && content
                        .handson
                        .recipe(&recipe)
                        .is_some_and(|r| r.tags.contains(tag))
                {
                    t.done += 1;
                }
                if let Some(i) = w
                    .town_life
                    .visits
                    .iter()
                    .find(|v| v.guest == guest)
                    .map(|v| v.regular)
                {
                    trust(w, i, rd.by_hand + rd.match_bonus * matched.clamp(0.0, 1.0));
                }
            }
            Fact::Left {
                party,
                satisfaction,
                served,
            } => {
                let Some(v) = w
                    .town_life
                    .visits
                    .iter_mut()
                    .find(|v| v.party == party && !v.left)
                else {
                    continue;
                };
                v.left = true;
                let i = v.regular;
                if served && satisfaction >= 60.0 {
                    trust(w, i, rd.happy);
                } else if !served || satisfaction < 35.0 {
                    trust(w, i, -rd.unhappy);
                }
            }
        }
    }
    // a regular became a friend: once, a polaroid
    let n = w.town_life.regulars.len();
    for i in 0..n {
        let r = &w.town_life.regulars[i];
        if r.friend || r.tier() < 2 {
            continue;
        }
        let Some(v) = w.town_life.visits.iter().find(|v| v.regular == i) else {
            continue;
        };
        let guest = v.guest;
        let args = vec![
            ("name".into(), super::stories::persona_arg(&r.persona)),
            ("role".into(), format!("@{}", r.role_key())),
        ];
        w.town_life.regulars[i].friend = true;
        let focus = w.guests.iter().find(|g| g.id == guest).map(|g| g.tile());
        super::journal::capture(w, content, HighlightKind::TownRegular, None, args, focus);
        w.log_key(
            "town.log.friend",
            vec![(
                "name".into(),
                super::stories::persona_arg(&w.town_life.regulars[i].persona),
            )],
        );
    }
    if let Some(t) = &w.town_life.tonight
        && !t.met
        && t.done >= t.goal
        && !matches!(goal, Some(Goal::Calm { .. }))
    {
        meet(w, content);
    }
}

/// Tonight's happening goal is met.
fn meet(w: &mut World, content: &Content) {
    let Some(t) = w.town_life.tonight.as_mut() else {
        return;
    };
    if t.met {
        return;
    }
    t.met = true;
    let id = t.id.clone();
    w.town_life.met_total += 1;
    let Some(h) = def(&id) else { return };
    // a thank-you from someone of the town tonight: a regular first, else a guest of the
    // happening's people, else anyone settled
    let want = match &h.goal {
        Goal::Served { guest, .. } => Some(guest.clone()),
        _ => None,
    };
    let speaker = w
        .town_life
        .visits
        .iter()
        .filter(|v| !v.left)
        .map(|v| v.guest)
        .find(|g| w.guests.iter().any(|x| x.id == *g && !x.gone))
        .or_else(|| {
            let pick = |arch: Option<&str>| {
                w.parties
                    .iter()
                    .filter(|p| {
                        p.regular.is_none()
                            && p.state != PartyState::Leaving
                            && arch.is_none_or(|a| p.archetype == a)
                            && super::guests::settled(w, p)
                    })
                    .find_map(|p| p.leader())
            };
            pick(want.as_deref()).or_else(|| pick(None))
        });
    let focus = speaker.and_then(|g| w.guests.iter().find(|x| x.id == g).map(|x| x.tile()));
    if let Some(g) = speaker {
        w.emit(SimEvent::Speech {
            speaker: "town".into(),
            agent: Some(AgentRef::Guest(g)),
            key: h.thanks_key(),
        });
    }
    w.emit(SimEvent::HappeningMet { id: id.clone() });
    w.log_key("town.log.met", vec![("name".into(), h.name_key())]);
    // Endless: the polaroid and the reward (in the «Challenge» a polaroid more would only
    // change which one the morning offers — kept out so the mode stays exactly as it was)
    if endless(w) {
        super::journal::capture(
            w,
            content,
            HighlightKind::Happening,
            Some(&id),
            Vec::new(),
            focus,
        );
        super::xlogic::run(w, content, &h.reward, &XTarget::default());
    }
}

/// A regular sat down: a short hello by trust tier.
fn greet_regulars(w: &mut World, _content: &Content) {
    let n = data().regulars.lines.max(1);
    for k in 0..w.town_life.visits.len() {
        let v = &w.town_life.visits[k];
        if v.greeted || v.left {
            continue;
        }
        let Some(p) = w.parties.iter().find(|p| p.id == v.party) else {
            continue;
        };
        if !super::guests::settled(w, p) {
            continue;
        }
        let (i, guest) = (v.regular, v.guest);
        w.town_life.visits[k].greeted = true;
        let Some(r) = w.town_life.regulars.get_mut(i) else {
            continue;
        };
        let line = r.line % n + 1;
        r.line += 1;
        let tier_id = r.tier_id();
        w.emit(SimEvent::Speech {
            speaker: "town".into(),
            agent: Some(AgentRef::Guest(guest)),
            key: format!("town.regular.hello.{tier_id}.{line}"),
        });
    }
}

/// The milestone moment: the crew round the till, a little cake, the night's polaroid.
fn milestone(w: &mut World, content: &Content) {
    w.town_life.milestone_done = true;
    let night = w.night;
    // (night ticks: the cake beat lasts into the closing half hour)
    let until = w.tick + 300;
    // (Endless: the crew's little cheer and the polaroid; the «Challenge» gets the toast and
    // the morning line only)
    let endless = endless(w);
    for s in w.staff.iter_mut().filter(|s| s.present() && endless) {
        s.emote = Some((
            if s.owner {
                SimEmote::Heart
            } else {
                SimEmote::Sparkle
            },
            until,
        ));
    }
    w.emit(SimEvent::MilestoneNight { night });
    w.log_key("town.log.milestone", vec![("n".into(), night.to_string())]);
    let args = vec![
        ("n".into(), night.to_string()),
        ("cafe".into(), w.cafe_name.clone()),
    ];
    if endless {
        super::journal::capture(w, content, HighlightKind::Milestone, None, args, None);
    }
}

// ---------------------------------------------------------------------------------------------
// Guest flow (Endless)
// ---------------------------------------------------------------------------------------------

/// Endless, a happening night: walk-ins of these archetypes × weight.
pub(crate) fn mix_mul(w: &World, archetype: &str) -> f32 {
    if !endless(w) {
        return 1.0;
    }
    w.town_life
        .tonight
        .as_ref()
        .and_then(|t| def(&t.id))
        .and_then(|h| h.mix.iter().find(|m| m.0 == archetype).map(|m| m.1))
        .unwrap_or(1.0)
}

/// Endless, a happening night: arrivals ×.
pub(crate) fn rate_mul(w: &World) -> f32 {
    if !endless(w) {
        return 1.0;
    }
    w.town_life
        .tonight
        .as_ref()
        .and_then(|t| def(&t.id))
        .map(|h| h.rate)
        .unwrap_or(1.0)
}

/// Is this party led by one of the town's regulars tonight (no stranger's story for them)?
pub(crate) fn regular_party(w: &World, party: u32) -> bool {
    endless(w) && w.town_life.visits.iter().any(|v| v.party == party)
}

// ---------------------------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------------------------

impl World {
    /// Town life (tests, QA).
    pub fn town_life(&self) -> &TownLifeState {
        &self.town_life
    }

    /// The happening planned for `night` (tonight, tomorrow, the day after; sandbox).
    pub fn happening_on(&self, night: u32) -> Option<&'static HappeningDef> {
        if self.mode != Mode::Sandbox {
            return None;
        }
        planned_on(&self.town_life, night).and_then(def)
    }

    /// Tonight's happening id (QA).
    pub fn happening_tonight_id(&self) -> Option<String> {
        self.town_life.tonight.as_ref().map(|t| t.id.clone())
    }

    /// Tonight's happening and its goal so far (the HUD chip).
    pub fn happening_tonight(&self) -> Option<HappeningView> {
        self.town_life.tonight.as_ref().map(|t| HappeningView {
            id: t.id.clone(),
            done: t.done.min(t.goal),
            goal: t.goal,
            met: t.met,
            // a calm night with someone gone upset can't be met any more
            missed: !t.met
                && matches!(def(&t.id).map(|h| &h.goal), Some(Goal::Calm { .. }))
                && self.tonight.guests_left_unhappy > 0,
        })
    }

    /// Is `night` one of the sandbox's milestone nights (10, 25, 50, 100, …)?
    pub fn is_milestone_night(&self, night: u32) -> bool {
        self.mode == Mode::Sandbox && is_milestone(night)
    }

    /// The town's regulars.
    pub fn town_regulars(&self) -> &[TownRegular] {
        &self.town_life.regulars
    }

    /// The town regular this guest is (tonight), if any.
    pub fn town_regular_of_guest(&self, guest: u32) -> Option<&TownRegular> {
        self.town_life
            .visits
            .iter()
            .find(|v| v.guest == guest)
            .and_then(|v| self.town_life.regulars.get(v.regular))
    }

    /// A sandbox night's title for the journal: a milestone, else the happening it had
    /// (key, args).
    pub fn town_night_title(&self, night: u32) -> Option<(String, Vec<(String, String)>)> {
        if self.mode != Mode::Sandbox {
            return None;
        }
        if is_milestone(night) {
            return Some((
                "town.journal.milestone".into(),
                vec![("n".into(), night.to_string())],
            ));
        }
        self.town_life
            .history
            .iter()
            .rev()
            .find(|h| h.0 == night)
            .and_then(|h| def(&h.1))
            .map(|h| (h.name_key(), Vec::new()))
    }
}
