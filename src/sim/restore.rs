//! «Lida's café, restored» (`restore.ron`): a short list of restoration projects for the late
//! game — the 1979 station photos back on the wall, the espresso machine's brass, the window
//! frames, the jukebox cabinet, the parquet, the old platform clock. Something warm to spend
//! the late game's money on that also tells a little more of grandma Lida's café.
//!
//! * **Start** (`Command::Restore`, Day only): from `from_night` (every mode), with the money
//!   and the piece it `needs`. One tap; `Command::CancelRestore` undoes it the same day (a full
//!   refund) — no confirm popups.
//! * **In progress** for `days` nights: the render shows a ladder / a dust sheet.
//! * **Done** at the morning after the last night (`SimEvent::RestoreFinished`): the café's
//!   art changes, the coziness meter gains `coziness` points (all together ≤ `max_bonus`, the
//!   same route as the corners — no economy multipliers of its own), and on the first night
//!   after, `who` says a one-time line when they're in (Karolina says her own from
//!   `fallback_at` if they don't come) — `SimEvent::RestoreVignette`, one a night.
//!
//! The first day one can start (night 10), Karolina's hint goes to the log once per save
//! (`SimEvent::RestoreHint`; the planner's Restore row glows that day until opened).
//!
//! The headless balance bot never starts one, so a player who doesn't restore plays exactly
//! the old numbers. State: `World.build.restore` (serde-defaulted: old saves load).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::types::*;
use super::world::*;
use crate::content::Content;
use crate::content::build::{RestoreDef, RestoreLook};

/// One project's progress (missing = not started).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreProgress {
    /// The night whose day it was bought on.
    pub bought: u32,
    /// What it cost (the same day's undo refunds exactly this).
    pub paid: i64,
    /// The night whose morning it was finished on.
    pub done: Option<u32>,
    /// Its one-time line was said.
    pub told: bool,
}

/// The restorations' part of the world (`World.build.restore`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreState {
    pub projects: BTreeMap<String, RestoreProgress>,
    /// The night of the last one-time line (one a night).
    pub line_night: u32,
    /// The night whose day brought the first-unlock hint (0 = not yet; once per save).
    pub hint_night: u32,
    /// The same for «A gift to the town» (its first stage's day; once per save).
    pub town_hint_night: u32,
}

/// Where a project stands, for the planner's card.
#[derive(Debug, Clone, PartialEq)]
pub enum RestoreStatus {
    /// Offered from this night.
    Locked { night: u32 },
    /// The piece it restores isn't in the café (`furniture.<def>.name`).
    Needs { def: String },
    /// A stage waiting for the stage before it (`restore.<id>.name`) to be finished.
    After { id: String },
    /// The story ends before it could be finished (bought now, ready after its last morning).
    TooLate,
    /// Can start today (with the money).
    Available,
    /// The craftsman is at work; done at the morning of `ready`. `undo` = bought today.
    InProgress { ready: u32, undo: bool },
    /// Finished at the morning of this night.
    Done { night: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestoreCard {
    pub id: String,
    pub look: RestoreLook,
    pub price: u32,
    pub days: u32,
    pub coziness: f32,
    pub status: RestoreStatus,
    /// A stage of «A gift to the town» (its own section of the panel).
    pub town: bool,
}

/// The planner's «Lida's café, restored» list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RestoreView {
    /// Every project, the café's and the town's stages (`RestoreCard::town`), in data order.
    pub cards: Vec<RestoreCard>,
    /// The café's projects finished / in all («2 of 6 restored»).
    pub done: usize,
    pub total: usize,
    /// The town's gift: stages finished / in all.
    pub town_done: usize,
    pub town_total: usize,
    /// Projects that can start today, both lists (for the planner button's count).
    pub available: usize,
}

impl RestoreView {
    /// The café's projects.
    pub fn cafe(&self) -> impl Iterator<Item = &RestoreCard> {
        self.cards.iter().filter(|c| !c.town)
    }
    /// «A gift to the town»'s stages, in order.
    pub fn town(&self) -> impl Iterator<Item = &RestoreCard> {
        self.cards.iter().filter(|c| c.town)
    }
    /// The town's stage to show: the first one not finished (the last when all are).
    pub fn town_current(&self) -> Option<&RestoreCard> {
        self.town()
            .find(|c| !matches!(c.status, RestoreStatus::Done { .. }))
            .or_else(|| self.town().last())
    }
}

/// What the café's art shows: the project's look and whether it's finished (else in progress).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestoreVisual {
    pub look: RestoreLook,
    pub done: bool,
}

fn status(w: &World, content: &Content, def: &RestoreDef) -> RestoreStatus {
    if let Some(p) = w.build.restore.projects.get(&def.id) {
        return match p.done {
            Some(n) => RestoreStatus::Done { night: n },
            None => RestoreStatus::InProgress {
                ready: p.bought + def.days.max(1),
                undo: p.bought == w.night && w.phase == Phase::Day,
            },
        };
    }
    if w.night < def.from_night {
        return RestoreStatus::Locked {
            night: def.from_night,
        };
    }
    if let Some(a) = &def.after
        && w.build
            .restore
            .projects
            .get(a)
            .is_none_or(|p| p.done.is_none())
    {
        return RestoreStatus::After { id: a.clone() };
    }
    if let Some(n) = &def.needs
        && !w.furniture.iter().any(|p| &p.def == n)
        && content.furniture_def(n).is_some()
    {
        return RestoreStatus::Needs { def: n.clone() };
    }
    // the story's last morning is night `nights_total`'s: a project ready later never finishes
    if w.mode == Mode::Story && w.night + def.days.max(1) > content.story.nights_total {
        return RestoreStatus::TooLate;
    }
    RestoreStatus::Available
}

/// `Command::Restore` (Day only).
pub(crate) fn start(w: &mut World, content: &Content, id: &str) -> Result<(), CommandError> {
    let def = content
        .build
        .restore_project(id)
        .ok_or_else(|| CommandError::UnknownId(id.to_string()))?;
    if w.phase != Phase::Day {
        return Err(CommandError::WrongPhase);
    }
    match status(w, content, def) {
        RestoreStatus::Available => {}
        RestoreStatus::Locked { .. } => return Err(CommandError::NotUnlocked),
        RestoreStatus::Needs { .. } | RestoreStatus::After { .. } | RestoreStatus::TooLate => {
            return Err(CommandError::Locked);
        }
        RestoreStatus::InProgress { .. } | RestoreStatus::Done { .. } => {
            return Err(CommandError::AlreadyPlaced);
        }
    }
    let price = def.price as i64;
    if w.econ.money < price {
        return Err(CommandError::NotEnoughMoney {
            need: price,
            have: w.econ.money,
        });
    }
    super::economy::spend_on_cafe(w, price);
    let night = w.night;
    w.build.restore.projects.insert(
        id.to_string(),
        RestoreProgress {
            bought: night,
            paid: price,
            done: None,
            told: false,
        },
    );
    w.emit(SimEvent::RestoreStarted {
        id: id.to_string(),
        price,
    });
    Ok(())
}

/// `Command::CancelRestore`: the same day's undo — a full refund, as if never bought.
pub(crate) fn cancel(w: &mut World, content: &Content, id: &str) -> Result<(), CommandError> {
    content
        .build
        .restore_project(id)
        .ok_or_else(|| CommandError::UnknownId(id.to_string()))?;
    if w.phase != Phase::Day {
        return Err(CommandError::WrongPhase);
    }
    let Some(p) = w.build.restore.projects.get(id) else {
        return Err(CommandError::NothingToUndo);
    };
    if p.bought != w.night || p.done.is_some() {
        return Err(CommandError::Invalid("the work has begun".into()));
    }
    let refund = p.paid;
    w.build.restore.projects.remove(id);
    w.econ.money += refund;
    w.emit(SimEvent::RestoreCancelled {
        id: id.to_string(),
        refund,
    });
    Ok(())
}

/// The morning: projects whose last night is over are done.
pub(crate) fn on_day_start(w: &mut World, content: &Content) {
    let night = w.night;
    // the first day a project can start: one gentle hint, once per save
    if w.build.restore.hint_night == 0
        && content
            .build
            .restore
            .projects
            .iter()
            .any(|d| d.from_night <= night)
    {
        w.build.restore.hint_night = night;
        w.emit(SimEvent::RestoreHint);
    }
    // the town's gift has its own first day (the final act's)
    if w.build.restore.town_hint_night == 0
        && content
            .build
            .restore
            .projects
            .iter()
            .any(|d| d.town && d.after.is_none() && d.from_night <= night)
    {
        w.build.restore.town_hint_night = night;
        w.emit(SimEvent::TownGiftHint);
    }
    let mut finished = Vec::new();
    for def in &content.build.restore.projects {
        if let Some(p) = w.build.restore.projects.get_mut(&def.id)
            && p.done.is_none()
            && night >= p.bought + def.days.max(1)
        {
            p.done = Some(night);
            finished.push(def.id.clone());
        }
    }
    if finished.is_empty() {
        return;
    }
    for id in finished {
        w.emit(SimEvent::RestoreFinished { id });
    }
    super::atmos::recompute(w, content);
}

/// Seated-ish parties only (arriving / leaving people don't stop to talk).
fn settled(p: &Party) -> bool {
    matches!(
        p.state,
        PartyState::Queue | PartyState::WaitOrder | PartyState::WaitFood | PartyState::Eating
    )
}

/// Each night minute: a finished project's one-time line (one a night) — its regular's when
/// they're in, Karolina's own from `fallback_at`.
pub(crate) fn on_minute(w: &mut World, content: &Content) {
    if w.phase != Phase::Night || w.build.restore.line_night == w.night {
        return;
    }
    let fallback = content.build.restore.fallback_at.minutes_since_open();
    let late = fallback >= 0 && w.minute() >= fallback as u32;
    for def in &content.build.restore.projects {
        let Some(p) = w.build.restore.projects.get(&def.id) else {
            continue;
        };
        if p.told || p.done.is_none_or(|n| n > w.night) {
            continue;
        }
        let guest = w
            .story
            .regulars
            .get(&def.who)
            .and_then(|r| r.party)
            .and_then(|pid| w.parties.iter().find(|p| p.id == pid && settled(p)))
            .and_then(|p| p.members.first().copied());
        let (speaker, agent) = match guest {
            Some(g) => (def.who.clone(), Some(AgentRef::Guest(g))),
            None if late => (
                "player".to_string(),
                w.staff
                    .iter()
                    .find(|s| s.owner)
                    .map(|s| AgentRef::Staff(s.id)),
            ),
            None => continue,
        };
        if let Some(p) = w.build.restore.projects.get_mut(&def.id) {
            p.told = true;
        }
        w.build.restore.line_night = w.night;
        w.emit(SimEvent::RestoreVignette {
            id: def.id.clone(),
            speaker,
            agent,
        });
        return;
    }
}

/// The finished projects' coziness points (capped).
pub(crate) fn coziness_bonus(w: &World, content: &Content) -> f32 {
    let r = &content.build.restore;
    let sum: f32 = r
        .projects
        .iter()
        .filter(|d| {
            w.build
                .restore
                .projects
                .get(&d.id)
                .is_some_and(|p| p.done.is_some())
        })
        .map(|d| d.coziness)
        .sum();
    sum.min(r.max_bonus.max(0.0))
}

impl World {
    /// «Lida's café, restored»: every project with where it stands (`restore.ron` order).
    pub fn restorations(&self, content: &Content) -> RestoreView {
        let cards: Vec<RestoreCard> = content
            .build
            .restore
            .projects
            .iter()
            .map(|d| RestoreCard {
                id: d.id.clone(),
                look: d.look,
                price: d.price,
                days: d.days.max(1),
                coziness: d.coziness,
                status: status(self, content, d),
                town: d.town,
            })
            .collect();
        let done = |town: bool| {
            cards
                .iter()
                .filter(|c| c.town == town && matches!(c.status, RestoreStatus::Done { .. }))
                .count()
        };
        RestoreView {
            done: done(false),
            total: cards.iter().filter(|c| !c.town).count(),
            town_done: done(true),
            town_total: cards.iter().filter(|c| c.town).count(),
            available: cards
                .iter()
                .filter(|c| c.status == RestoreStatus::Available)
                .count(),
            cards,
        }
    }

    /// What the café's art shows (in progress or done), for the render.
    pub fn restore_visuals(&self, content: &Content) -> Vec<RestoreVisual> {
        content
            .build
            .restore
            .projects
            .iter()
            .filter_map(|d| {
                let p = self.build.restore.projects.get(&d.id)?;
                Some(RestoreVisual {
                    look: d.look,
                    done: p.done.is_some(),
                })
            })
            .collect()
    }

    /// The finished projects `(id, night)` in the order they were finished (the journal).
    pub fn restored(&self, content: &Content) -> Vec<(String, u32)> {
        let mut v: Vec<(String, u32)> = content
            .build
            .restore
            .projects
            .iter()
            .filter_map(|d| {
                let n = self.build.restore.projects.get(&d.id)?.done?;
                Some((d.id.clone(), n))
            })
            .collect();
        v.sort_by_key(|x| x.1);
        v
    }

    /// Their coziness points together (already part of `coziness().value`).
    pub fn restore_bonus(&self, content: &Content) -> f32 {
        coziness_bonus(self, content)
    }

    /// The next stage of «A gift to the town» that can start today, if any (the bot's).
    pub fn town_gift_next(&self, content: &Content) -> Option<(String, u32)> {
        content
            .build
            .restore
            .projects
            .iter()
            .filter(|d| d.town)
            .find(|d| status(self, content, d) == RestoreStatus::Available)
            .map(|d| (d.id.clone(), d.price))
    }

    /// Debug helper (screenshots): today is the first-unlock day — the hint is (re)sent.
    pub fn debug_restore_hint(&mut self) {
        self.build.restore.hint_night = self.night;
        self.emit(SimEvent::RestoreHint);
    }

    /// Debug helper (screenshots): today is the town gift's first day — its hint is (re)sent.
    pub fn debug_town_hint(&mut self) {
        self.build.restore.town_hint_night = self.night;
        self.emit(SimEvent::TownGiftHint);
    }

    /// Debug helper (screenshots): a project as if bought `days` ago — in progress, or done
    /// (`told` = its line already said).
    pub fn debug_restore(&mut self, content: &Content, id: &str, done: bool, told: bool) {
        let Some(def) = content.build.restore_project(id) else {
            return;
        };
        let night = self.night;
        let bought = if done {
            night.saturating_sub(def.days.max(1))
        } else {
            night
        };
        self.build.restore.projects.insert(
            id.to_string(),
            RestoreProgress {
                bought,
                paid: def.price as i64,
                done: done.then_some(night),
                told,
            },
        );
        super::atmos::recompute(self, content);
    }
}
