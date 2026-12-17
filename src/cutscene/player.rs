//! The cutscene player: runs a [`CutsceneDef`] step by step, animates camera / actors / train /
//! fades, and draws the dialogue chrome with the UI kit.

use std::collections::{HashMap, HashSet, VecDeque};

use macroquad::prelude::*;

use crate::content::{
    ChoiceOption, Condition, Content, CutsceneDef, CutsceneLib, CutsceneStep, Effect, Focus, Place,
};
use crate::map::{Map, TILE, Tile};
use crate::render::{Expression, Facing, draw_portrait};
use crate::settings::Locale;
use crate::ui::{
    ChoiceItem, DialogueBox, DialogueLabels, DialogueLine, RectExt, TextStyle, Ui, Weight,
};

use super::actors::{Actor, find_path, tile_feet};
use super::cards::{self, PhoneLabels};
use super::cast::{Cast, expression};
use super::locked::{self, LockReason};
use super::scene::{CafeScene, OVERVIEW_CENTER};
use super::staging::{self, ExteriorKind, Op, Stage, TRAIN_STOP};

/// A sound the integration should play (the player never touches `audio`).
#[derive(Debug, Clone, PartialEq)]
pub enum AudioRequest {
    /// Switch music (`None` = fade out). Ids from `content::MUSIC_TRACKS`.
    Music { track: Option<String> },
    /// One-shot or ambience (`amb_*` ids loop). Ids from `content::SFX_IDS`.
    Sfx { id: String, volume: f32 },
    /// The scene is over: every ambience loop it held fades out.
    ReleaseLoops,
}

/// One answered choice.
#[derive(Debug, Clone, PartialEq)]
pub struct ChoiceMade {
    /// Index in the step's `options` (as written in data, before hiding failed conditions).
    pub index: usize,
    pub label_key: String,
    pub set_flag: Option<String>,
}

/// Everything a finished cutscene did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CutsceneOutcome {
    pub id: String,
    pub choices: Vec<ChoiceMade>,
    /// Flags set by choices or `SetFlag` effects.
    pub flags: Vec<String>,
    /// Every effect in order (`Apply` steps, choice effects, `FindNote` for shown notes).
    pub effects: Vec<Effect>,
    /// Notes shown (and therefore found).
    pub notes: Vec<String>,
    /// The player held Esc to skip.
    pub skipped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CutsceneStatus {
    /// Nothing is playing.
    Idle,
    Playing,
    /// Returned once, on the frame the scene ends. Send `Command::CutsceneFinished`.
    Finished {
        id: String,
        choices: Vec<ChoiceMade>,
    },
}

/// Player input gathered by `draw_ui` (or synthesised by tests / fast-forward).
#[derive(Debug, Clone, Copy, Default)]
pub struct StepInput {
    pub advance: bool,
    pub choice: Option<usize>,
    /// Hold-to-skip completed.
    pub skip: bool,
    /// Ctrl / the Skip button: speed timers up.
    pub fast: bool,
}

enum Active {
    Text {
        speaker: Option<String>,
        expr: Expression,
        key: String,
        t: f32,
    },
    Choice {
        options: Vec<Shown>,
        t: f32,
    },
    Timer(f32),
    Fade {
        from: f32,
        to: f32,
        dur: f32,
        t: f32,
    },
    Walk(String),
    Train,
    Note {
        id: String,
        t: f32,
    },
    Lights,
    /// Waits for the scene's train to leave the picture.
    TrainGone,
    Phone {
        key: String,
        t: f32,
    },
}

/// An option on screen: its index in the data, the option, and why it's locked (greyed out,
/// not selectable) when its conditions fail.
#[derive(Debug, Clone)]
struct Shown {
    index: usize,
    opt: ChoiceOption,
    locked: Option<LockReason>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TrainPhase {
    Pass,
    Arriving,
    Stopped,
    Departing,
}

struct TrainAnim {
    phase: TrainPhase,
    t: f32,
    p: f32,
}

struct Cam {
    center: Vec2,
    zoom: f32,
    from: (Vec2, f32),
    to_center: Vec2,
    to_zoom: f32,
    t: f32,
    dur: f32,
    follow: Option<String>,
}

/// Plays cutscenes. Keep one; call `start` for each scene.
///
/// ```ignore
/// let mut player = CutscenePlayer::new(&content);
/// player.start(content.cutscene("opening").unwrap());
/// loop {
///     ui.begin_frame();
///     let loc = Locale::new(&i18n, settings.lang());
///     match player.update(&mut ui, &loc, ui.dt()) { CutsceneStatus::Finished { id, choices } => …, _ => {} }
///     player.draw_world();            // or draw the live world with player.world_camera()
///     ui.set_camera();
///     player.draw_ui(&mut ui, &loc);
///     for a in player.drain_audio_requests() { audio.request(a) }
///     ui.end_frame();
/// }
/// ```
pub struct CutscenePlayer {
    lib: CutsceneLib,
    cast: Cast,
    note_numbers: HashMap<String, u32>,
    pub scene: CafeScene,
    id: String,
    skippable: bool,
    queue: VecDeque<Op>,
    active: Option<Active>,
    playing: bool,
    finished_pending: bool,
    outcome: CutsceneOutcome,
    local_flags: HashSet<String>,
    local_items: HashSet<String>,
    /// Story vars set inside the running scene (a choice's `SetVar`): later `If`s see them
    /// (0.3.1: placing grandma's letter at 3:33 played "Nothing tonight either" — the host
    /// only knows the night as it was when the scene began).
    local_vars: HashMap<String, String>,
    host_check: Option<ConditionCheck>,
    audio: Vec<AudioRequest>,
    /// The scene held an ambience loop (`Sfx` with an `amb_` id): let go when it ends.
    holds_loops: bool,
    effects: Vec<Effect>,
    pub actors: Vec<Actor>,
    hand_light: HashSet<String>,
    cam: Cam,
    train: Option<TrainAnim>,
    fade: f32,
    bars: f32,
    bars_target: f32,
    letter: Option<Vec<String>>,
    letter_appear: f32,
    last_line: Option<(Option<String>, Expression, String)>,
    pending: StepInput,
    skip_hold: f32,
    typed: f32,
    card_appear: f32,
    time: f32,
    calls: u32,
    pub dialogue: DialogueBox,
    /// Lines advance on their own (settings → auto-advance; `A` toggles).
    pub auto_advance: bool,
    /// Walkability of the live café (paths go around the player's own furniture).
    nav: Option<Map>,
    /// Feet of people already in the live café, by cast id (regulars, `guest_anwar` …).
    live: HashMap<String, Vec2>,
    /// Seats of the live café (`None` = the stage's own chairs). A spot on a seat makes the
    /// actor sit down; a spot somebody already holds, or one on a table, sends them to the
    /// nearest free seat (0.2.6, 0.2.7).
    seats: Option<Vec<StageSeat>>,
    /// People of the live café sitting on a seat right now: tile, the way they face.
    live_seated: HashMap<String, ((i32, i32), Facing)>,
    /// Cast ids that never sit down in a scene (Karolina, the crew): they stand beside a seat.
    standing: HashSet<String>,
    /// Cast ids that left the stage during this scene (the live copy stays hidden).
    exited: HashSet<String>,
    /// Spots of the live café (its own window lamp, register, window table …) over the
    /// fixed tiles of grandma's layout in `cutscenes.ron` (see [`CutscenePlayer::set_spots`]).
    spots_live: HashMap<String, (i32, i32)>,
    /// Who said the line just before (a narration clears it): Karolina's line answers them.
    last_other_speaker: Option<String>,
    /// The café seen from outside instead of the café (the endings' epilogues).
    exterior: Option<Exterior>,
}

/// The outside shot on screen (`Stage::Exterior`): which one, how long it has been on, where
/// its view looks (strip units of `render::exterior`) and the train through its foreground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exterior {
    pub kind: ExteriorKind,
    /// Seconds since the cut.
    pub t: f32,
    /// The view's centre along the street (strip units).
    pub look_at: f32,
    /// A glide of the view: (from, to, seconds, elapsed).
    pan: Option<(f32, f32, f32, f32)>,
    /// Seconds since a train began to glide through the foreground (`None` = no train).
    pub train: Option<f32>,
}

impl Exterior {
    fn new(kind: ExteriorKind) -> Exterior {
        Exterior {
            kind,
            t: 0.0,
            look_at: match kind {
                ExteriorKind::TrainWindow => staging::view::STATION,
                ExteriorKind::Platform => staging::view::MIDDLE,
            },
            pan: None,
            train: None,
        }
    }

    fn update(&mut self, dt: f32) {
        self.t += dt;
        if let Some(tr) = &mut self.train {
            *tr += dt;
        }
        match &mut self.pan {
            Some((from, to, dur, t)) => {
                *t += dt;
                let k = (*t / dur.max(0.1)).min(1.0);
                let e = k * k * (3.0 - 2.0 * k);
                self.look_at = *from + (*to - *from) * e;
                if k >= 1.0 {
                    self.pan = None;
                }
            }
            // the platform shot breathes a little; the train keeps rolling
            None => match self.kind {
                ExteriorKind::Platform => self.look_at += 2.5 * dt,
                ExteriorKind::TrainWindow => self.look_at -= 6.0 * dt,
            },
        }
    }
}

/// A seat of the café an actor may sit on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageSeat {
    pub tile: (i32, i32),
    /// The way a sitter faces (to the table, or the way a sofa faces).
    pub facing: Facing,
    /// Nobody of the live café sits there or is on the way to it.
    pub free: bool,
}

/// Where an actor ends a walk.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Dest {
    Stand(Vec2),
    Sit((i32, i32), Facing),
}

/// Story-condition callback supplied by the integration.
type ConditionCheck = Box<dyn FnMut(&Condition) -> bool>;

const SKIP_HOLD_SECONDS: f32 = 0.8;

impl CutscenePlayer {
    pub fn new(content: &Content) -> CutscenePlayer {
        CutscenePlayer {
            lib: content.cutscenes.clone(),
            cast: Cast::from_content(content),
            note_numbers: content
                .story
                .notes
                .iter()
                .map(|n| (n.id.clone(), n.number))
                .collect(),
            scene: CafeScene::new(),
            id: String::new(),
            skippable: true,
            queue: VecDeque::new(),
            active: None,
            playing: false,
            finished_pending: false,
            outcome: CutsceneOutcome::default(),
            local_flags: HashSet::new(),
            local_items: HashSet::new(),
            local_vars: HashMap::new(),
            host_check: None,
            audio: Vec::new(),
            holds_loops: false,
            effects: Vec::new(),
            actors: Vec::new(),
            hand_light: HashSet::new(),
            cam: Cam {
                center: OVERVIEW_CENTER,
                zoom: 1.0,
                from: (OVERVIEW_CENTER, 1.0),
                to_center: OVERVIEW_CENTER,
                to_zoom: 1.0,
                t: 1.0,
                dur: 1.0,
                follow: None,
            },
            train: None,
            fade: 0.0,
            bars: 0.0,
            bars_target: 0.0,
            letter: None,
            letter_appear: 0.0,
            last_line: None,
            pending: StepInput::default(),
            skip_hold: 0.0,
            typed: 0.0,
            card_appear: 0.0,
            time: 0.0,
            calls: 0,
            dialogue: DialogueBox::new(),
            auto_advance: false,
            nav: None,
            live: HashMap::new(),
            seats: None,
            live_seated: HashMap::new(),
            standing: HashSet::new(),
            exited: HashSet::new(),
            spots_live: HashMap::new(),
            last_other_speaker: None,
            exterior: None,
        }
    }

    /// Spots of the live café, over `cutscenes.ron`'s (grandma's layout): where its own window
    /// lamp, register, window table … are. Call before [`CutscenePlayer::start`].
    pub fn set_spots(&mut self, spots: impl IntoIterator<Item = (String, (i32, i32))>) {
        self.spots_live = spots.into_iter().collect();
    }

    /// Story conditions for `If` steps and choice options, answered by the sim.
    /// Flags/items set inside the running scene are always known to the player itself.
    pub fn set_condition_check(&mut self, f: impl FnMut(&Condition) -> bool + 'static) {
        self.host_check = Some(Box::new(f));
    }

    /// Typewriter speed (`Settings::text_speed.chars_per_sec()`).
    pub fn set_text_speed(&mut self, chars_per_sec: f32) {
        self.dialogue.chars_per_sec = chars_per_sec;
    }

    /// Applies the player's settings (typewriter speed, auto-advance).
    pub fn apply_settings(&mut self, s: &crate::settings::Settings) {
        self.dialogue.chars_per_sec = s.text_speed.chars_per_sec();
        self.auto_advance = s.auto_advance;
    }

    /// Walkability of the live café for actor paths (`None` = the stage's own layout).
    pub fn set_nav_map(&mut self, map: Option<Map>) {
        self.nav = map;
    }

    /// People already in the live café, by cast id. A scene that moves, exits or looks at one
    /// of them starts from where they really are. Call before [`CutscenePlayer::start`].
    pub fn set_live_cast(&mut self, cast: impl IntoIterator<Item = (String, Vec2)>) {
        self.live = cast.into_iter().collect();
    }

    /// The live café's seats. Call before [`CutscenePlayer::start`].
    pub fn set_seats(&mut self, seats: Vec<StageSeat>) {
        self.seats = Some(seats);
    }

    /// People of the live café who sit right now (cast id, seat tile, facing): a scene that
    /// plays one of them starts with them in their seat, and one sent near it keeps it.
    pub fn set_live_seated(
        &mut self,
        seated: impl IntoIterator<Item = (String, (i32, i32), Facing)>,
    ) {
        self.live_seated = seated
            .into_iter()
            .map(|(id, tile, f)| (id, (tile, f)))
            .collect();
    }

    /// Cast ids of the live crew: like Karolina they never sit down in a scene.
    pub fn set_standing_cast(&mut self, ids: impl IntoIterator<Item = String>) {
        self.standing = ids.into_iter().collect();
    }

    /// The seats actors may use: the live café's, else the stage's own chairs (facing the
    /// table beside them).
    fn stage_seats(&self) -> Vec<StageSeat> {
        if let Some(s) = &self.seats {
            return s.clone();
        }
        let m = self.nav.as_ref().unwrap_or(&self.scene.map);
        let mut out = Vec::new();
        for y in 0..m.height {
            for x in 0..m.width {
                if m.get(x, y) != Some(Tile::Chair) {
                    continue;
                }
                let (x, y) = (x as i32, y as i32);
                let facing = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .find(|(dx, dy)| {
                        x + dx >= 0
                            && y + dy >= 0
                            && m.get((x + dx) as usize, (y + dy) as usize) == Some(Tile::Table)
                    })
                    .map_or(Facing::Down, |(dx, dy)| {
                        Facing::from_dir(vec2(dx as f32, dy as f32))
                    });
                out.push(StageSeat {
                    tile: (x, y),
                    facing,
                    free: true,
                });
            }
        }
        out
    }

    /// Where `actor` goes for `place` (0.2.6, 0.2.7 — Mrs Vera stood on the corner table):
    /// * a free floor tile: stands there;
    /// * a free seat: sits down on it (Karolina and the crew stand on the floor beside it);
    /// * a regular already sitting close by keeps their own seat;
    /// * a table, the counter: a free seat at it, else the free floor beside it;
    /// * a seat or a floor tile somebody holds: the nearest free seat close by, else the
    ///   nearest free floor tile.
    ///
    /// Street spots (outside the café's grid) are taken as they are.
    fn destination(&self, actor: &str, place: &Place) -> Dest {
        let to = self.place_px(place);
        let t = |p: Vec2| ((p.x / TILE).floor() as i32, (p.y / TILE).floor() as i32);
        let goal = t(to);
        let m = self.nav.as_ref().unwrap_or(&self.scene.map);
        let inside = |c: (i32, i32)| {
            c.0 >= 0 && c.1 >= 0 && (c.0 as usize) < m.width && (c.1 as usize) < m.height
        };
        if !inside(goal) {
            return Dest::Stand(to);
        }
        let can_sit = actor != "player" && !self.standing.contains(actor);
        let seats = self.stage_seats();
        let near = |a: (i32, i32)| (a.0 - goal.0).abs().max((a.1 - goal.1).abs());
        let dist2 = |a: (i32, i32)| (a.0 - goal.0).pow(2) + (a.1 - goal.1).pow(2);
        // already sitting close by (a regular at their table): stays in their seat
        if can_sit
            && let Some(&(tile, facing)) = self.live_seated.get(actor)
            && near(tile) <= 2
            && !self.actors.iter().any(|a| a.id == actor && !a.seated())
        {
            return Dest::Sit(tile, facing);
        }
        let taken: HashSet<(i32, i32)> = self
            .live
            .iter()
            .filter(|(id, _)| id.as_str() != actor)
            .map(|(_, p)| t(*p))
            .chain(
                self.actors
                    .iter()
                    .filter(|a| a.id != actor && !a.gone)
                    .flat_map(|a| {
                        [t(a.pos), t(a.target())]
                            .into_iter()
                            .chain(a.sit.map(|(s, _)| s))
                    }),
            )
            .collect();
        let seat_at = |c: (i32, i32)| seats.iter().find(|s| s.tile == c);
        let standable = |c: (i32, i32)| {
            inside(c)
                && seat_at(c).is_none()
                && matches!(
                    m.get(c.0 as usize, c.1 as usize),
                    Some(Tile::Floor | Tile::Door)
                )
        };
        if !taken.contains(&goal) {
            if standable(goal) {
                return Dest::Stand(to);
            }
            if can_sit && let Some(s) = seat_at(goal).filter(|s| s.free) {
                return Dest::Sit(s.tile, s.facing);
            }
        }
        // a spot on a thing (a table): a free seat at it, else the floor beside it — never a
        // seat at the next table (0.3.1: Mirek "put the letter on the table" from the table
        // below, both window chairs being taken by guests of the night)
        let on_thing = seat_at(goal).is_none() && !standable(goal);
        if can_sit
            && let Some(s) = seats
                .iter()
                .filter(|s| s.free && !taken.contains(&s.tile))
                .filter(|s| near(s.tile) <= if on_thing { 1 } else { 3 })
                .min_by_key(|s| (dist2(s.tile), s.tile))
        {
            return Dest::Sit(s.tile, s.facing);
        }
        // beside a thing: in front of it (below, facing the camera) before beside it, and
        // beside it before behind it
        let side = |c: (i32, i32)| match c.1 - goal.1 {
            d if d > 0 => 0,
            0 => 1,
            _ => 2,
        };
        let floor = (1..=6).find_map(|r| {
            (-r..=r)
                .flat_map(|dy| (-r..=r).map(move |dx| (goal.0 + dx, goal.1 + dy)))
                .filter(|c| standable(*c) && !taken.contains(c))
                .min_by_key(|c| (dist2(*c), side(*c), *c))
        });
        match floor {
            Some((x, y)) => Dest::Stand(tile_feet(x, y)),
            None => Dest::Stand(to),
        }
    }

    /// Cast ids the scene plays itself right now (on stage or gone through a door): the host
    /// hides its live copies of them.
    pub fn stage_cast(&self) -> impl Iterator<Item = &str> {
        self.actors
            .iter()
            .map(|a| a.id.as_str())
            .chain(self.exited.iter().map(String::as_str))
    }

    /// Cast ids the scene walked out of a door (`ActorExit`) and that did not come back.
    pub fn exited_cast(&self) -> impl Iterator<Item = &str> {
        self.exited.iter().map(String::as_str).filter(|id| {
            self.actors
                .iter()
                .all(|a| a.id != *id || a.gone || a.exit_on_arrive)
        })
    }

    /// Progress 0..1 of the scene's own train (`None` = no train).
    pub fn train_progress(&self) -> Option<f32> {
        self.train.as_ref().map(|t| t.p)
    }

    /// Starts (or restarts) a scene. The stage is reset: lights on, no actors.
    pub fn start(&mut self, def: &CutsceneDef) {
        self.release_loops();
        self.id = def.id.clone();
        self.skippable = def.skippable;
        self.queue = staging::expand(&def.id, &def.steps, true).into();
        self.active = None;
        self.playing = true;
        self.finished_pending = false;
        self.outcome = CutsceneOutcome {
            id: def.id.clone(),
            ..Default::default()
        };
        self.local_flags.clear();
        self.local_items.clear();
        self.local_vars.clear();
        self.actors.clear();
        self.exited.clear();
        self.hand_light.clear();
        self.train = None;
        self.scene.train = None;
        self.scene.set_lights(true);
        let lamp = self
            .spot("window_lamp")
            .map(|(x, y)| vec2(x as f32, y as f32) * TILE);
        self.scene.set_window_lamp(lamp);
        self.scene.reset_outside();
        self.last_other_speaker = None;
        self.exterior = None;
        // a scene that starts in the dark café must not flash lit for a frame
        while let Some(Op::Stage(Stage::CafeDark)) = self.queue.front() {
            self.queue.pop_front();
            self.scene.set_lights(false);
        }
        self.fade = 0.0;
        self.letter = None;
        self.letter_appear = 0.0;
        self.last_line = None;
        self.pending = StepInput::default();
        self.skip_hold = 0.0;
        self.calls = 0;
        self.cam.follow = None;
        self.cam.t = self.cam.dur;
        let hist = std::mem::take(&mut self.dialogue.history);
        let (cps, skip) = (self.dialogue.chars_per_sec, false);
        self.dialogue = DialogueBox::new();
        self.dialogue.chars_per_sec = cps;
        self.dialogue.skip_on = skip;
        drop(hist);
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }
    /// Dialogue, narration, a choice, a note, the letter or the phone message is on screen
    /// (the music ducks under it).
    pub fn text_on_screen(&self) -> bool {
        self.playing
            && matches!(
                self.active,
                Some(
                    Active::Text { .. }
                        | Active::Choice { .. }
                        | Active::Note { .. }
                        | Active::Phone { .. }
                )
            )
    }
    pub fn current_id(&self) -> &str {
        &self.id
    }
    /// The line / narration on screen right now (its text key), if any.
    pub fn current_text(&self) -> Option<&str> {
        match &self.active {
            Some(Active::Text { key, .. }) => Some(key),
            _ => None,
        }
    }
    pub fn outcome(&self) -> &CutsceneOutcome {
        &self.outcome
    }
    pub fn drain_audio_requests(&mut self) -> Vec<AudioRequest> {
        std::mem::take(&mut self.audio)
    }
    /// Effects applied since the last call (apply them live so later `If` steps see them).
    pub fn drain_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }
    /// Current camera (world centre, zoom multiplier — 1.0 = overview).
    pub fn camera_view(&self) -> (Vec2, f32) {
        (self.cam.center, self.cam.zoom)
    }
    /// The macroquad camera for drawing the world of this cutscene.
    pub fn world_camera(&self) -> Camera2D {
        self.scene.camera(self.cam.center, self.cam.zoom)
    }
    /// The café seen from outside, if a scene cut to it (the endings' epilogues).
    pub fn exterior(&self) -> Option<&Exterior> {
        self.exterior.as_ref().filter(|_| self.playing)
    }
    /// Seconds since the player was created (world animation time).
    pub fn time(&self) -> f32 {
        self.time
    }

    // ───────────────────────── frame ─────────────────────────

    /// Advances the scene. Reads skip / auto keys; dialogue clicks come from the last `draw_ui`.
    pub fn update(&mut self, ui: &mut Ui, loc: &Locale, dt: f32) -> CutsceneStatus {
        if !self.playing {
            if self.finished_pending {
                self.finished_pending = false;
                return CutsceneStatus::Finished {
                    id: self.outcome.id.clone(),
                    choices: self.outcome.choices.clone(),
                };
            }
            self.tick_world(dt);
            return CutsceneStatus::Idle;
        }
        let mut input = std::mem::take(&mut self.pending);
        if !ui.wants_keyboard() {
            if self.skippable && is_key_down(KeyCode::Escape) {
                self.skip_hold += dt;
                if self.skip_hold >= SKIP_HOLD_SECONDS {
                    input.skip = true;
                    self.skip_hold = 0.0;
                }
            } else {
                self.skip_hold = (self.skip_hold - dt * 3.0).max(0.0);
            }
            if ui.key(KeyCode::A) {
                self.auto_advance = !self.auto_advance;
            }
        }
        input.fast |= self.dialogue.skip_on || ui.ctrl();
        self.step(loc, dt, input)
    }

    /// Pure logic step (tests, fast-forward). `update` = input gathering + this.
    pub fn step(&mut self, loc: &Locale, dt: f32, input: StepInput) -> CutsceneStatus {
        if !self.playing {
            return CutsceneStatus::Idle;
        }
        if input.skip && self.skippable {
            self.skip_to_end(loc);
        } else {
            let k = if input.fast { 4.0 } else { 1.0 };
            self.tick_world(dt * k);
            self.run(loc, dt * k, input);
        }
        if !self.playing {
            self.finished_pending = false;
            return CutsceneStatus::Finished {
                id: self.outcome.id.clone(),
                choices: self.outcome.choices.clone(),
            };
        }
        CutsceneStatus::Playing
    }

    /// Auto-plays `seconds` of the scene at the default pace (demos jump with `SHIFTELLA_T`).
    /// Choices pick their first option.
    pub fn fast_forward(&mut self, loc: &Locale, seconds: f32) {
        self.fast_forward_with(loc, seconds, &[]);
    }

    /// [`Self::fast_forward`] answering the choices with `picks` (indices into each choice's
    /// full option list, in order; an option not on offer or a missing pick → the first one).
    pub fn fast_forward_with(&mut self, loc: &Locale, seconds: f32, picks: &[usize]) {
        let auto = self.auto_advance;
        self.auto_advance = true;
        let dt = 1.0 / 30.0;
        let mut t = 0.0;
        let mut next = 0;
        while t < seconds && self.playing {
            let choice = match &self.active {
                Some(Active::Choice { t, options }) if *t > 1.2 => {
                    let want = picks.get(next).copied();
                    next += 1;
                    let open = |o: &Shown| o.locked.is_none();
                    want.and_then(|w| options.iter().position(|o| o.index == w && open(o)))
                        .or_else(|| options.iter().position(open))
                }
                _ => None,
            };
            self.step(
                loc,
                dt,
                StepInput {
                    choice,
                    ..Default::default()
                },
            );
            t += dt;
        }
        self.auto_advance = auto;
    }

    /// Auto-plays up to `seconds` of the scene until the line / narration `key` is on screen
    /// (screenshots of one beat: `SHIFTELLA_BEAT`), answering choices with `picks` like
    /// [`Self::fast_forward_with`], then lets the stage settle for `settle` seconds more
    /// (walks and camera moves started with the line). Returns whether the line is up.
    pub fn fast_forward_to_text(
        &mut self,
        loc: &Locale,
        key: &str,
        seconds: f32,
        picks: &[usize],
        settle: f32,
    ) -> bool {
        let dt = 1.0 / 30.0;
        let mut t = 0.0;
        let on =
            |p: &CutscenePlayer| matches!(&p.active, Some(Active::Text { key: k, .. }) if k == key);
        let mut answered = 0;
        while t < seconds && self.playing && !on(self) {
            let before = self.outcome.choices.len();
            let rest = picks.get(answered..).unwrap_or(&[]);
            self.fast_forward_with(loc, dt, rest);
            answered += self.outcome.choices.len() - before;
            t += dt;
        }
        if !on(self) {
            return false;
        }
        // hold the line on screen while the world catches up
        let auto = self.auto_advance;
        self.auto_advance = false;
        let mut s = 0.0;
        while s < settle {
            self.step(loc, dt, StepInput::default());
            s += dt;
        }
        self.auto_advance = auto;
        true
    }

    /// Auto-plays up to `seconds` of the scene until a choice is on screen (screenshots of a
    /// choice). Returns whether one is.
    pub fn fast_forward_to_choice(&mut self, loc: &Locale, seconds: f32) -> bool {
        let auto = self.auto_advance;
        self.auto_advance = true;
        let dt = 1.0 / 30.0;
        let mut t = 0.0;
        while t < seconds && self.playing && !matches!(self.active, Some(Active::Choice { .. })) {
            self.step(loc, dt, StepInput::default());
            t += dt;
        }
        self.auto_advance = auto;
        matches!(self.active, Some(Active::Choice { .. }))
    }

    fn tick_world(&mut self, dt: f32) {
        self.time += dt;
        self.scene.update(dt);
        for a in &mut self.actors {
            a.update(dt);
        }
        self.actors.retain(|a| !a.gone);
        if let Some(e) = &mut self.exterior {
            e.update(dt);
        }
        let ease = |x: f32| x * x * (3.0 - 2.0 * x);
        // train
        if let Some(tr) = &mut self.train {
            tr.t += dt;
            match tr.phase {
                TrainPhase::Pass => tr.p = tr.t / 7.5,
                TrainPhase::Arriving => {
                    let k = (tr.t / 4.5).min(1.0);
                    tr.p = TRAIN_STOP * (1.0 - (1.0 - k).powi(3));
                    if k >= 1.0 {
                        tr.phase = TrainPhase::Stopped;
                        tr.t = 0.0;
                    }
                }
                TrainPhase::Stopped => tr.p = TRAIN_STOP,
                TrainPhase::Departing => {
                    let k = tr.t / 5.0;
                    tr.p = TRAIN_STOP + (1.0 - TRAIN_STOP) * k * k;
                }
            }
            if tr.p > 1.0 {
                self.train = None;
            }
        }
        self.scene.train = self.train.as_ref().map(|t| t.p);
        // camera
        let follow_pos = self
            .cam
            .follow
            .as_ref()
            .and_then(|id| self.actors.iter().find(|a| &a.id == id))
            .map(|a| a.pos - vec2(0.0, 0.4 * TILE) + vec2(0.0, 2.4 * TILE / self.cam.to_zoom));
        if let Some(p) = follow_pos {
            self.cam.to_center = p;
        }
        if self.cam.t < self.cam.dur {
            self.cam.t += dt;
            let k = ease((self.cam.t / self.cam.dur).min(1.0));
            self.cam.center = self.cam.from.0.lerp(self.cam.to_center, k);
            self.cam.zoom = (self.cam.from.1.ln() * (1.0 - k) + self.cam.to_zoom.ln() * k).exp();
        } else if follow_pos.is_some() {
            let k = 1.0 - (-dt / 0.35).exp();
            self.cam.center = self.cam.center.lerp(self.cam.to_center, k);
        }
        // letterbox, cards
        let bk = dt / 0.6;
        self.bars = if self.bars < self.bars_target {
            (self.bars + bk).min(self.bars_target)
        } else {
            (self.bars - bk).max(self.bars_target)
        };
        let la = if self.letter.is_some() { 1.0 } else { 0.0 };
        // move towards the target (`signum(0.0)` is 1.0, which made the card flicker)
        let step = dt / 0.45;
        self.letter_appear = if self.letter_appear < la {
            (self.letter_appear + step).min(la)
        } else {
            (self.letter_appear - step).max(la)
        };
        self.card_appear = (self.card_appear + dt / 0.45).min(1.0);
        let cps = self.dialogue.chars_per_sec;
        self.typed += if cps <= 0.0 { 1.0e6 } else { cps * dt };
    }

    fn text_len(loc: &Locale, key: &str) -> usize {
        loc.tr_owned(key).chars().count()
    }

    fn auto_time(&self, chars: usize) -> f32 {
        let cps = self.dialogue.chars_per_sec;
        let reveal = if cps <= 0.0 { 0.0 } else { chars as f32 / cps };
        reveal + (1.1 + chars as f32 * 0.03).min(5.0)
    }

    fn run(&mut self, loc: &Locale, dt: f32, input: StepInput) {
        let mut budget = 400;
        let mut dt = dt;
        let mut input = input;
        loop {
            budget -= 1;
            if budget == 0 {
                break;
            }
            if self.active.is_none() {
                let Some(op) = self.queue.pop_front() else {
                    self.finish();
                    return;
                };
                self.begin(loc, op);
                continue;
            }
            if self.update_active(loc, dt, &input) {
                self.active = None;
                dt = 0.0;
                input = StepInput::default();
                continue;
            }
            break;
        }
    }

    fn finish(&mut self) {
        self.release_loops();
        self.playing = false;
        self.bars_target = 0.0;
        self.letter = None;
        self.active = None;
        for a in &mut self.actors {
            a.hand_light = false;
        }
    }

    /// A sound request (an `amb_` id held by the scene until it ends).
    fn sound(&mut self, id: &str, volume: f32) {
        if id.starts_with("amb_") && volume > 0.0 {
            self.holds_loops = true;
        }
        self.audio.push(AudioRequest::Sfx {
            id: id.to_string(),
            volume,
        });
    }

    /// The loops this scene held fade out (it ended, or another one starts).
    fn release_loops(&mut self) {
        if std::mem::take(&mut self.holds_loops) {
            self.audio.push(AudioRequest::ReleaseLoops);
        }
    }

    fn update_active(&mut self, loc: &Locale, dt: f32, input: &StepInput) -> bool {
        let auto = self.auto_advance;
        if let Some(Active::Text { key, t, .. }) = &mut self.active {
            *t += dt;
            let (key, elapsed) = (key.clone(), *t);
            let need = self.auto_time(Self::text_len(loc, &key));
            let done = input.advance || (auto && elapsed >= need);
            if done {
                self.end_text(loc);
            }
            return done;
        }
        match &mut self.active {
            None | Some(Active::Text { .. }) => true,
            Some(Active::Choice { options, t }) => {
                *t += dt;
                // a locked option is on screen but can't be answered (whatever the input)
                if let Some(i) = input.choice
                    && let Some(o) = options.get(i).filter(|o| o.locked.is_none())
                {
                    let (index, opt) = (o.index, o.opt.clone());
                    self.pick(index, &opt);
                    return true;
                }
                false
            }
            Some(Active::Timer(left)) => {
                *left -= dt;
                *left <= 0.0
            }
            Some(Active::Fade { from, to, dur, t }) => {
                *t += dt;
                let k = (*t / dur.max(1e-3)).min(1.0);
                self.fade = *from + (*to - *from) * k;
                k >= 1.0
            }
            Some(Active::Walk(id)) => {
                let id = id.clone();
                self.actors
                    .iter()
                    .find(|a| a.id == id)
                    .is_none_or(|a| a.arrived())
            }
            Some(Active::Train) => match &self.train {
                None => true,
                Some(tr) => match tr.phase {
                    TrainPhase::Pass => tr.p >= 0.3,
                    TrainPhase::Arriving => false,
                    _ => true,
                },
            },
            Some(Active::Note { t, .. }) => {
                *t += dt;
                input.advance || (auto && *t > 6.0)
            }
            Some(Active::Lights) => self.scene.cascade_done(),
            Some(Active::TrainGone) => self.train.is_none(),
            Some(Active::Phone { t, .. }) => {
                *t += dt;
                input.advance || (auto && *t > 6.0)
            }
        }
    }

    fn end_text(&mut self, loc: &Locale) {
        if let Some(Active::Text { speaker, key, .. }) = &self.active
            && let Some(letter) = &mut self.letter
            && speaker.as_deref() == Some("grandma")
        {
            letter.push(loc.tr_owned(key));
        }
    }

    fn pick(&mut self, index: usize, opt: &ChoiceOption) {
        self.outcome.choices.push(ChoiceMade {
            index,
            label_key: opt.label_key.clone(),
            set_flag: opt.set_flag.clone(),
        });
        for e in &opt.effects {
            self.apply_effect(e.clone());
        }
        if let Some(f) = &opt.set_flag {
            self.apply_effect(Effect::SetFlag(f.clone()));
        }
    }

    fn apply_effect(&mut self, e: Effect) {
        match &e {
            Effect::SetFlag(f) => {
                self.local_flags.insert(f.clone());
                self.outcome.flags.push(f.clone());
            }
            Effect::ClearFlag(f) => {
                self.local_flags.remove(f);
            }
            Effect::GiveItem(i) => {
                self.local_items.insert(i.clone());
            }
            Effect::TakeItem(i) => {
                self.local_items.remove(i);
            }
            Effect::SetVar(v, val) => {
                self.local_vars.insert(v.clone(), val.clone());
            }
            _ => {}
        }
        self.outcome.effects.push(e.clone());
        self.effects.push(e);
    }

    fn check(&mut self, conds: &[Condition]) -> bool {
        conds.iter().all(|c| self.check_one(c))
    }

    /// One condition: what the scene itself changed (flags, items, vars) first — inside
    /// `Not` / `Any` / `All` too — the host for the rest.
    fn check_one(&mut self, c: &Condition) -> bool {
        match c {
            Condition::Flag(f) if self.local_flags.contains(f) => true,
            Condition::NotFlag(f) if self.local_flags.contains(f) => false,
            Condition::HasItem(i) if self.local_items.contains(i) => true,
            Condition::VarIs(v, val) if self.local_vars.contains_key(v) => {
                self.local_vars.get(v) == Some(val)
            }
            Condition::Not(inner) => !self.check_one(inner),
            Condition::Any(list) => list.iter().any(|x| self.check_one(x)),
            Condition::All(list) => list.iter().all(|x| self.check_one(x)),
            _ => match &mut self.host_check {
                Some(f) => f(c),
                None => matches!(c, Condition::NotFlag(_)),
            },
        }
    }

    fn spot(&self, name: &str) -> Option<(i32, i32)> {
        self.spots_live
            .get(name)
            .or_else(|| self.lib.spots.get(name))
            .copied()
    }

    fn place_px(&self, p: &Place) -> Vec2 {
        match p {
            Place::Tile(x, y) => tile_feet(*x, *y),
            Place::Spot(s) => self
                .spot(s)
                .map(|(x, y)| tile_feet(x, y))
                .unwrap_or(OVERVIEW_CENTER),
        }
    }

    fn door_px(&self) -> Vec2 {
        let (x, y) = self.spot("door").unwrap_or((22, 1));
        tile_feet(x, y)
    }

    /// The café's door is in its back wall, facing the station (0.3.11; an old save's café has
    /// it in the front wall, on the street below).
    fn door_faces_station(&self) -> bool {
        self.spot("door").is_some_and(|(_, y)| y <= 2)
            && self.spot("street_door").is_some_and(|(_, y)| y < 0)
    }

    /// The sidewalk just outside the door in the back wall (feet, world px): where people
    /// from the platform walk to before they come in, and where they come out.
    fn street_door_px(&self) -> Vec2 {
        let (x, y) = self.spot("street_door").unwrap_or((22, -2));
        tile_feet(x, y)
    }

    /// In the doorway of the door in the back wall (feet, world px): the wall hides whoever
    /// stands here — people go in and come out of the café through it.
    fn doorway_px(&self) -> Vec2 {
        vec2(self.door_px().x, -0.3 * TILE)
    }

    /// Where people from the station side come out of the café's door to walk to the train
    /// (the doorway, the door in the back wall) — or, for an old save's café, its door away
    /// from the station, the platform's end as before.
    fn platform_end(&self) -> Vec2 {
        if self.door_faces_station() {
            self.doorway_px()
        } else {
            staging::PLATFORM_END
        }
    }

    /// The way in from the station side: to the sidewalk in front of the door and into the
    /// doorway (an old save's café: off along the platform to its end).
    fn way_in_from_outside(&self) -> Vec<Vec2> {
        if self.door_faces_station() {
            vec![self.street_door_px(), self.doorway_px()]
        } else {
            vec![staging::PLATFORM_END]
        }
    }

    /// A walk out of the café ends in the doorway of the door in the back wall, out of sight
    /// (from inside: to the door and through it; from the sidewalk in front of it: in).
    fn out_of_the_door(&self, path: &mut Vec<Vec2>) {
        if !self.door_faces_station() {
            return;
        }
        let near = |a: Vec2, b: Vec2| a.distance(b) < 0.3 * TILE;
        if path
            .last()
            .is_some_and(|p| near(*p, self.door_px()) || near(*p, self.street_door_px()))
        {
            path.push(self.doorway_px());
        }
    }

    fn camera_to(&mut self, focus: &Focus, zoom: f32) {
        let (center, follow) = match focus {
            Focus::Tile(x, y) => (vec2(*x as f32 + 0.5, *y as f32 + 0.5) * TILE, None),
            Focus::Spot(s) => (
                self.spot(s)
                    .map(|(x, y)| vec2(x as f32 + 0.5, y as f32 + 0.5) * TILE)
                    .unwrap_or(OVERVIEW_CENTER),
                None,
            ),
            Focus::Overview => (OVERVIEW_CENTER, None),
            Focus::Actor(a) => match self.actors.iter().find(|x| &x.id == a) {
                Some(x) => (x.pos - vec2(0.0, 0.4 * TILE), Some(a.clone())),
                None => match self.live.get(a) {
                    Some(p) => (*p - vec2(0.0, 0.4 * TILE), None),
                    None => (self.cam.to_center, None),
                },
            },
        };
        let zoom = zoom.clamp(0.4, 4.0);
        // frame people/spots in the upper part of the view: the dialogue box covers the bottom
        let center = match focus {
            Focus::Overview => center,
            _ => center + vec2(0.0, 2.4 * TILE / zoom),
        };
        let dist = self.cam.center.distance(center) / TILE;
        let dz = (zoom / self.cam.zoom).ln().abs();
        self.cam.from = (self.cam.center, self.cam.zoom);
        self.cam.to_center = center;
        self.cam.to_zoom = zoom;
        // calm motion (Settings → Accessibility): a cut, not a glide
        self.cam.dur = if crate::ui::motion::calm() {
            0.001
        } else {
            (1.1 + dist * 0.06 + dz * 0.8).min(2.6)
        };
        self.cam.t = 0.0;
        self.cam.follow = follow;
    }

    /// Snap the camera (start of a scene, skipping).
    fn camera_snap(&mut self) {
        self.cam.t = self.cam.dur;
        self.cam.center = self.cam.to_center;
        self.cam.zoom = self.cam.to_zoom;
    }

    fn actor_mut(&mut self, id: &str) -> Option<&mut Actor> {
        self.actors.iter_mut().find(|a| a.id == id && !a.gone)
    }

    fn spawn(&mut self, id: &str, at: Vec2) -> &mut Actor {
        self.actors.retain(|a| a.id != id);
        // back on stage: no longer one who left (the scene's end hands them over, not out)
        self.exited.remove(id);
        let mut a = Actor::new(id, self.cast.look(id), at);
        a.hand_light = self.hand_light.contains(id);
        self.actors.push(a);
        self.actors.last_mut().expect("just pushed")
    }

    /// An actor goes to a [`Dest`]: walks there and stands, or walks there and sits down
    /// (one already sitting in that seat just stays).
    fn go(&mut self, id: &str, to: Dest, enter: bool) {
        match to {
            Dest::Stand(p) => self.walk(id, p, false, enter),
            Dest::Sit(tile, facing) => {
                let seated_there = |p: &CutscenePlayer| {
                    p.actors.iter().any(|a| {
                        a.id == id && !a.gone && a.seated() && a.sit.map(|s| s.0) == Some(tile)
                    })
                };
                if !seated_there(self) && self.actor_mut(id).is_none() {
                    // a live sitter on that very seat: on stage as they are, still sitting
                    if self.live_seated.get(id).map(|s| s.0) == Some(tile) {
                        let at = self
                            .live
                            .get(id)
                            .copied()
                            .unwrap_or(tile_feet(tile.0, tile.1));
                        let a = self.spawn(id, at);
                        a.alpha = 1.0;
                        a.sit = Some((tile, facing));
                    }
                }
                if seated_there(self) {
                    if let Some(a) = self.actor_mut(id) {
                        a.facing = facing;
                    }
                    return;
                }
                self.walk(id, tile_feet(tile.0, tile.1), false, enter);
                if let Some(a) = self.actor_mut(id) {
                    a.sit = Some((tile, facing));
                }
            }
        }
    }

    /// A spot on a thing (a table, the counter, the lamp in the window) leaves a standing
    /// actor beside it: once there they turn to look at it.
    fn face_goal(&mut self, id: &str, place: &Place, to: Dest) {
        let Dest::Stand(p) = to else {
            return;
        };
        let t = |v: Vec2| ((v.x / TILE).floor() as i32, (v.y / TILE).floor() as i32);
        let goal = t(self.place_px(place));
        if t(p) != goal
            && let Some(a) = self.actor_mut(id)
        {
            a.face_to = Some(vec2(goal.0 as f32 + 0.5, goal.1 as f32 + 0.5) * TILE);
        }
    }

    /// Where `id` is on stage (or in the live café), if they are.
    fn where_is(&self, id: &str) -> Option<Vec2> {
        match self.actors.iter().find(|a| a.id == id && !a.gone) {
            Some(a) => Some(a.pose(0.0).feet),
            None if self.exited.contains(id) => None,
            None => self.live.get(id).copied(),
        }
    }

    /// A line is said to someone: the speaker turns to Karolina (her own line answers the one
    /// before), and the one spoken to turns back — unless walking or sitting. Nobody turns to
    /// a voice that isn't on stage (grandma's letter, the phone).
    fn turn_to_talk(&mut self, speaker: &str) {
        let listener = if speaker == "player" {
            self.last_other_speaker.clone()
        } else {
            Some("player".to_string())
        };
        self.last_other_speaker = (speaker != "player").then(|| speaker.to_string());
        let (Some(l), Some(sp)) = (listener, self.where_is(speaker)) else {
            return;
        };
        let Some(lp) = self.where_is(&l) else {
            return;
        };
        if sp.distance(lp) > 9.0 * TILE {
            return;
        }
        for (who, at) in [(speaker, lp), (l.as_str(), sp)] {
            if let Some(a) = self.actors.iter_mut().find(|a| a.id == who && !a.gone)
                && !a.walking()
                && !a.seated()
            {
                a.face_to = None;
                a.face(at);
            }
        }
    }

    /// The camera finds whoever speaks: an actor on stage (not Karolina) outside the shot
    /// (or under the dialogue box) gets framed.
    fn frame_speaker(&mut self, speaker: &str) {
        // Karolina's own lines are often said to the window, the street, grandma: the shot
        // stays where the scene put it
        if speaker == "player" {
            return;
        }
        let Some(p) = self
            .actors
            .iter()
            .find(|a| a.id == speaker && !a.gone && a.alpha > 0.05)
            .map(|a| a.pose(0.0).feet)
        else {
            return;
        };
        let zoom = self.cam.to_zoom;
        let half = super::scene::OVERVIEW_SIZE / zoom / 2.0;
        let c = self.cam.to_center;
        let seen = (p.x - c.x).abs() < half.x * 0.85
            && p.y > c.y - half.y * 0.85
            && p.y < c.y + half.y * 0.3;
        if !seen {
            self.camera_to(&Focus::Actor(speaker.to_string()), zoom.max(1.5));
        }
    }

    fn walk(&mut self, id: &str, to: Vec2, exit: bool, enter: bool) {
        let exists = self.actor_mut(id).is_some();
        // left the stage earlier in this scene (the singer walking off the platform): comes
        // back in through the door, not from where the live café has them
        let came_back = self.exited.contains(id);
        if !exists
            && !came_back
            && let Some(at) = self.live.get(id).copied()
        {
            // already in the café: start from where they sit / stand, fully visible
            self.spawn(id, at).alpha = 1.0;
        } else if !exists || enter && !exists {
            let start = if to.y < 0.0 {
                vec2(self.scene.street.x + 2.0 * TILE, to.y)
            } else {
                self.door_px()
            };
            self.spawn(id, start);
        }
        let from = self.actor_mut(id).map(|a| a.pos).unwrap_or(to);
        let nav = self.nav.as_ref().unwrap_or(&self.scene.map);
        let mut path = if from.y < 0.0 && to.y >= 0.0 && self.door_faces_station() {
            // from the street into the café: to the doorway, in through the door, then around
            // the tables and the counter (not straight across them — Karolina out on the
            // street when the ending began walked over the bar)
            let door = self.door_px();
            let mut p = vec![self.doorway_px(), door];
            p.extend(find_path(nav, door, to));
            p
        } else if from.y >= 0.0 && to.y < 0.0 && self.door_faces_station() {
            // and back out onto the street the same way, never through the back wall
            let mut p = find_path(nav, from, self.door_px());
            p.extend([self.doorway_px(), to]);
            p
        } else {
            find_path(nav, from, to)
        };
        if exit {
            self.out_of_the_door(&mut path);
        }
        if let Some(a) = self.actor_mut(id) {
            a.exit_on_arrive = exit;
            a.walk(path);
        }
        // camera steps right after a walk start together with it
        while let Some(Op::Step(CutsceneStep::Camera { .. })) = self.queue.front() {
            if let Some(Op::Step(CutsceneStep::Camera { focus, zoom })) = self.queue.pop_front() {
                self.camera_to(&focus, zoom);
            }
        }
        self.active = Some(Active::Walk(id.to_string()));
    }

    fn begin(&mut self, loc: &Locale, op: Op) {
        self.typed = 0.0;
        match op {
            Op::Step(step) => self.begin_step(loc, step),
            Op::Stage(stage) => self.begin_stage(stage),
        }
    }

    fn begin_step(&mut self, loc: &Locale, step: CutsceneStep) {
        match step {
            CutsceneStep::Narration { text_key } => {
                self.last_other_speaker = None;
                self.last_line = Some((None, Expression::Neutral, text_key.clone()));
                self.active = Some(Active::Text {
                    speaker: None,
                    expr: Expression::Neutral,
                    key: text_key,
                    t: 0.0,
                });
            }
            CutsceneStep::Line {
                speaker,
                expression: e,
                text_key,
            } => {
                let expr = expression(e);
                self.turn_to_talk(&speaker);
                self.frame_speaker(&speaker);
                self.last_line = Some((Some(speaker.clone()), expr, text_key.clone()));
                self.active = Some(Active::Text {
                    speaker: Some(speaker),
                    expr,
                    key: text_key,
                    t: 0.0,
                });
            }
            CutsceneStep::Choice { options } => {
                let shown: Vec<Shown> = options
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, opt)| {
                        let failing: Vec<Condition> = opt
                            .conditions
                            .iter()
                            .filter(|c| !self.check(std::slice::from_ref(c)))
                            .cloned()
                            .collect();
                        if !failing.is_empty() && opt.hidden_when_locked {
                            return None;
                        }
                        let locked = (!failing.is_empty()).then(|| {
                            let refs: Vec<&Condition> = failing.iter().collect();
                            locked::reason(&opt, &refs, |k| loc.has(k))
                        });
                        Some(Shown { index, opt, locked })
                    })
                    .collect();
                // nothing to answer: the step passes (a choice of locked options only is skipped)
                if shown.iter().any(|o| o.locked.is_none()) {
                    self.active = Some(Active::Choice {
                        options: shown,
                        t: 0.0,
                    });
                }
            }
            CutsceneStep::Camera { focus, zoom } => {
                self.camera_to(&focus, zoom);
                // the first camera of a scene that starts in black snaps
                if self.fade >= 0.99 {
                    self.camera_snap();
                }
            }
            CutsceneStep::ActorEnter { actor, to_tile } => {
                let to = self.destination(&actor, &to_tile);
                self.go(&actor, to, true);
                self.face_goal(&actor, &to_tile, to);
            }
            CutsceneStep::ActorMove { actor, to_tile } => {
                let to = self.destination(&actor, &to_tile);
                self.go(&actor, to, false);
                self.face_goal(&actor, &to_tile, to);
            }
            CutsceneStep::ActorAt { actor, to_tile } => {
                let to = self.destination(&actor, &to_tile);
                let on_stage = self.actor_mut(&actor).is_some();
                let live = self.live.contains_key(&actor) && !self.exited.contains(&actor);
                if on_stage || live {
                    // in the café already: comes over from where they are
                    self.go(&actor, to, false);
                } else {
                    // not in the café: there when the shot opens (fades in, no walk)
                    let (at, sit) = match to {
                        Dest::Stand(p) => (p, None),
                        Dest::Sit(tile, f) => (tile_feet(tile.0, tile.1), Some((tile, f))),
                    };
                    let a = self.spawn(&actor, at);
                    a.sit = sit;
                    if let Some((_, f)) = sit {
                        a.facing = f;
                    }
                }
                self.face_goal(&actor, &to_tile, to);
            }
            CutsceneStep::ActorExit { actor, to_tile } => {
                let mut to = self.place_px(&to_tile);
                // from inside the café to the street or the platform: out through the door,
                // never straight through a wall (0.3.0: Lori "went back to the platform" across
                // the hall and the back wall)
                let from = self
                    .actor_mut(&actor)
                    .map(|a| a.pos)
                    .or_else(|| self.live.get(&actor).copied());
                if to.y < 0.0 && from.is_some_and(|p| p.y >= 0.0) {
                    to = self.door_px();
                }
                if self.actor_mut(&actor).is_some() || self.live.contains_key(&actor) {
                    self.walk(&actor, to, true, false);
                    self.exited.insert(actor);
                }
            }
            CutsceneStep::Wait { seconds } => self.active = Some(Active::Timer(seconds)),
            CutsceneStep::Fade { to_black, seconds } => {
                let to = if to_black { 1.0 } else { 0.0 };
                if seconds <= 0.0 {
                    self.fade = to;
                } else {
                    self.active = Some(Active::Fade {
                        from: self.fade,
                        to,
                        dur: seconds,
                        t: 0.0,
                    });
                }
            }
            CutsceneStep::Music { track } => self.audio.push(AudioRequest::Music { track }),
            CutsceneStep::Sfx { id, volume } => self.sound(&id, volume),
            CutsceneStep::TrainPass => {
                self.train = Some(TrainAnim {
                    phase: TrainPhase::Pass,
                    t: 0.0,
                    p: 0.0,
                });
                self.audio.push(AudioRequest::Sfx {
                    id: "amb_train_pass_far".into(),
                    volume: 1.0,
                });
                self.active = Some(Active::Train);
            }
            CutsceneStep::Letterbox { on } => self.bars_target = if on { 1.0 } else { 0.0 },
            CutsceneStep::ShowNote { note_id } => {
                self.outcome.notes.push(note_id.clone());
                self.apply_effect(Effect::FindNote(note_id.clone()));
                self.card_appear = 0.0;
                self.active = Some(Active::Note {
                    id: note_id,
                    t: 0.0,
                });
            }
            CutsceneStep::If {
                conditions,
                then,
                otherwise,
            } => {
                let branch = if self.check(&conditions) {
                    then
                } else {
                    otherwise
                };
                for op in staging::expand(&self.id, &branch, false).into_iter().rev() {
                    self.queue.push_front(op);
                }
            }
            CutsceneStep::Call { cutscene } => {
                self.calls += 1;
                if self.calls < 16
                    && let Some(def) = self.lib.get(&cutscene)
                {
                    let steps = def.steps.clone();
                    for op in staging::expand(&cutscene, &steps, false).into_iter().rev() {
                        self.queue.push_front(op);
                    }
                }
            }
            CutsceneStep::Apply { effects } => {
                for e in effects {
                    self.apply_effect(e);
                }
            }
        }
    }

    fn begin_stage(&mut self, stage: Stage) {
        match stage {
            Stage::CafeDark => self.scene.set_lights(false),
            // a train already standing at the platform stays (no second arrival)
            Stage::TrainArrive
                if self
                    .train
                    .as_ref()
                    .is_some_and(|t| t.phase == TrainPhase::Stopped) => {}
            Stage::TrainArrive => {
                self.train = Some(TrainAnim {
                    phase: TrainPhase::Arriving,
                    t: 0.0,
                    p: 0.0,
                });
                // a regional train braking to a stop (it used to be the far pass)
                self.sound("sfx_train_arrive", 1.0);
                self.active = Some(Active::Train);
            }
            Stage::TrainDepart => {
                if let Some(tr) = &mut self.train {
                    tr.phase = TrainPhase::Departing;
                    tr.t = 0.0;
                    // the doors' beeps, then it pulls away
                    self.sound("sfx_train_depart", 1.0);
                }
            }
            Stage::Appear {
                actor,
                at,
                suitcase,
            } => {
                let a = self.spawn(&actor, at);
                a.suitcase = suitcase;
                a.facing = crate::render::Facing::Down;
            }
            Stage::Walk { actor, to } => {
                let from = self.actor_mut(&actor).map(|a| a.pos);
                if let Some(from) = from {
                    let path = find_path(self.nav.as_ref().unwrap_or(&self.scene.map), from, to);
                    if let Some(a) = self.actor_mut(&actor) {
                        a.walk(path);
                    }
                }
            }
            Stage::Hide { actor } => {
                if let Some(a) = self.actor_mut(&actor) {
                    a.gone = true;
                }
                self.exited.insert(actor.clone());
                self.actors.retain(|a| !a.gone);
            }
            Stage::HandLight { actor, on } => {
                if on {
                    self.hand_light.insert(actor.clone());
                } else {
                    self.hand_light.remove(&actor);
                }
                if let Some(a) = self.actor_mut(&actor) {
                    a.hand_light = on;
                }
            }
            Stage::LetterOn => {
                self.letter = Some(Vec::new());
            }
            Stage::LetterOff => {
                self.letter = None;
                self.active = Some(Active::Timer(0.35));
            }
            Stage::LightsCascade { seconds } => {
                self.scene.lights_cascade(seconds);
                self.active = Some(Active::Lights);
            }
            Stage::LightsOut { seconds } => {
                self.scene.lights_out(seconds);
                self.active = Some(Active::Lights);
            }
            Stage::Phone { message_key } => {
                self.card_appear = 0.0;
                self.audio.push(AudioRequest::Sfx {
                    id: "ui_alert_event".into(),
                    volume: 0.7,
                });
                self.active = Some(Active::Phone {
                    key: message_key,
                    t: 0.0,
                });
            }
            Stage::Pause(s) => self.active = Some(Active::Timer(s)),
            Stage::WindowLamp { on } => {
                self.scene.window_lamp_on(on);
                self.active = Some(Active::Timer(0.45));
            }
            Stage::CityDark { on } => self.scene.set_city_dark(on),
            Stage::LightsOutButWindow { seconds } => {
                self.scene.lights_out_but_window(seconds);
                self.active = Some(Active::Lights);
            }
            Stage::Sold { on } => self.scene.sold = Some(on),
            Stage::BackToLive { actor } => {
                if let Some(home) = self.live.get(&actor).copied()
                    && self
                        .actor_mut(&actor)
                        .is_some_and(|a| a.pos.distance(home) > 0.3 * TILE)
                {
                    self.walk(&actor, home, false, false);
                }
            }
            Stage::Board { actor, from } => {
                let from = if from == staging::PLATFORM_END {
                    self.platform_end()
                } else {
                    from
                };
                // the doors slide open for them
                self.sound("sfx_train_doors", 0.9);
                let suitcase = actor == "player";
                let door = staging::TRAIN_DOOR;
                // (out of the door in the back wall: onto the sidewalk first)
                let out = (from.distance(self.doorway_px()) < 1.0 && self.door_faces_station())
                    .then(|| self.street_door_px());
                let a = self.spawn(&actor, from);
                a.suitcase = suitcase;
                a.walk(out.into_iter().chain([door]).collect());
                a.exit_on_arrive = true;
                self.exited.insert(actor.clone());
                self.active = Some(Active::Walk(actor));
            }
            Stage::WindowLampGone => self.scene.window_lamp_gone = true,
            Stage::TakeLamp { actor } => {
                self.scene.window_lamp_gone = true;
                let lamp = self.scene.window_lamp() + vec2(0.5, 0.5) * TILE;
                if let Some(a) = self.actor_mut(&actor) {
                    a.carry_lamp = true;
                    a.face(lamp);
                }
            }
            Stage::Exterior { kind } => self.exterior = kind.map(Exterior::new),
            Stage::ExteriorPan { to, seconds } => {
                if let Some(e) = &mut self.exterior {
                    e.pan = Some((e.look_at, to, seconds, 0.0));
                }
            }
            Stage::ExteriorTrain => {
                if let Some(e) = &mut self.exterior {
                    e.train = Some(0.0);
                }
            }
            Stage::TrainGone => {
                if self.train.is_some() {
                    self.active = Some(Active::TrainGone);
                }
            }
            Stage::FacadeBeforeSigning => {
                if self.check(&[Condition::Flag("signed_last_morning".into())]) {
                    self.scene.sold = Some(false);
                }
            }
            Stage::OnPlatform { actor, at } => {
                let a = self.spawn(&actor, at);
                a.facing = crate::render::Facing::Down;
            }
            Stage::WalkOff { actor, to } => {
                let path = if to == staging::PLATFORM_END {
                    self.way_in_from_outside()
                } else {
                    vec![to]
                };
                if let Some(a) = self.actor_mut(&actor) {
                    a.walk(path);
                    a.exit_on_arrive = true;
                    self.exited.insert(actor.clone());
                    self.active = Some(Active::Walk(actor));
                }
            }
        }
    }

    /// Hold-to-skip: runs the rest instantly (effects, notes, music state), choices unanswered.
    /// Hold-Esc skip: runs the rest of the scene at once — effects, notes, actors, music —
    /// but stops at a story choice that has options to offer (skipping must never answer, or
    /// silently drop, a choice an arc depends on). Skip again after choosing.
    fn skip_to_end(&mut self, loc: &Locale) {
        self.outcome.skipped = true;
        let mut last_music = None;
        if matches!(self.active, Some(Active::Choice { .. })) {
            // already asking: the choice stays on screen
            return;
        }
        self.active = None;
        let mut guard = 0;
        let mut asking = false;
        while let Some(op) = self.queue.pop_front() {
            guard += 1;
            if guard > 2000 {
                break;
            }
            match op {
                Op::Step(CutsceneStep::Music { track }) => last_music = Some(track),
                Op::Step(CutsceneStep::Fade { to_black, .. }) => {
                    self.fade = if to_black { 1.0 } else { 0.0 }
                }
                Op::Step(step @ CutsceneStep::Choice { .. }) => {
                    self.begin_step(loc, step);
                    if matches!(self.active, Some(Active::Choice { .. })) {
                        asking = true;
                        break;
                    }
                }
                Op::Step(CutsceneStep::Narration { .. })
                | Op::Step(CutsceneStep::Line { .. })
                | Op::Step(CutsceneStep::Wait { .. })
                | Op::Step(CutsceneStep::Sfx { .. })
                | Op::Step(CutsceneStep::TrainPass)
                | Op::Step(CutsceneStep::Letterbox { .. }) => {}
                Op::Step(CutsceneStep::ShowNote { note_id }) => {
                    self.outcome.notes.push(note_id.clone());
                    self.apply_effect(Effect::FindNote(note_id));
                }
                Op::Step(
                    step @ (CutsceneStep::If { .. }
                    | CutsceneStep::Call { .. }
                    | CutsceneStep::Apply { .. }
                    | CutsceneStep::Camera { .. }),
                ) => self.begin_step(loc, step),
                Op::Step(
                    step @ (CutsceneStep::ActorEnter { .. }
                    | CutsceneStep::ActorMove { .. }
                    | CutsceneStep::ActorAt { .. }
                    | CutsceneStep::ActorExit { .. }),
                ) => {
                    self.begin_step(loc, step);
                    self.active = None;
                }
                Op::Stage(Stage::LightsCascade { .. }) => self.scene.set_lights(true),
                Op::Stage(Stage::LightsOut { .. }) => self.scene.set_lights(false),
                Op::Stage(Stage::LightsOutButWindow { .. }) => {
                    self.scene.set_lights(false);
                    self.scene.window_lamp_on(true);
                }
                Op::Stage(Stage::Board { actor, .. } | Stage::WalkOff { actor, .. }) => {
                    if let Some(a) = self.actor_mut(&actor) {
                        a.gone = true;
                    }
                    self.exited.insert(actor);
                }
                Op::Stage(
                    Stage::Phone { .. }
                    | Stage::Pause(_)
                    | Stage::TrainArrive
                    | Stage::TrainDepart
                    | Stage::BackToLive { .. }
                    | Stage::TrainGone
                    | Stage::OnPlatform { .. },
                ) => {}
                Op::Stage(s) => {
                    self.begin_stage(s);
                    self.active = None;
                }
            }
        }
        for a in &mut self.actors {
            a.finish();
        }
        self.actors.retain(|a| !a.gone);
        self.train = None;
        self.camera_snap();
        if let Some(track) = last_music {
            self.audio.push(AudioRequest::Music { track });
        }
        if !asking {
            self.finish();
        }
    }

    // ───────────────────────── drawing ─────────────────────────

    /// Draws the café/street stage with the cutscene camera. Leaves the world camera set.
    pub fn draw_world(&mut self) {
        let cam = self.world_camera();
        let t = self.time;
        self.scene.draw(&cam, t, &self.actors);
    }

    /// Dialogue, narration, choices, cards, letterbox and fade. Call after `ui.set_camera()`.
    pub fn draw_ui(&mut self, ui: &mut Ui, loc: &Locale) {
        let screen = ui.screen();
        let bars = ui.letterbox(self.bars);
        let bar_h = bars.y;
        self.dialogue.bottom_inset = (bar_h - 12.0).max(0.0);
        if !self.playing {
            ui.fade(self.fade);
            return;
        }
        let labels = DialogueLabels {
            skip: loc.tr("ui.cutscene.skip"),
            log: loc.tr("ui.log.title"),
            history: loc.tr("ui.log.title"),
        };
        let mut input = StepInput::default();
        let t = self.time;
        let typed = self.typed as usize;

        // grandma's letter stays on screen while it is open
        if self.letter_appear > 0.0 {
            let letter = self.letter.clone().unwrap_or_default();
            let mut lines = letter.clone();
            let mut visible = usize::MAX;
            if let Some(Active::Text {
                speaker: Some(s),
                key,
                ..
            }) = &self.active
                && s == "grandma"
            {
                lines.push(loc.tr_owned(key));
                visible = typed;
            }
            cards::letter_card(
                ui,
                loc.tr("cutsceneui.letter.envelope"),
                &lines,
                visible,
                self.letter_appear,
                t,
            );
        }

        match &self.active {
            Some(Active::Text {
                speaker, expr, key, ..
            }) => {
                let text = loc.tr_owned(key);
                let in_letter = self.letter.is_some() && speaker.as_deref() == Some("grandma");
                if in_letter {
                    if Self::card_advance(ui) {
                        if typed < text.chars().count() {
                            self.typed = 1.0e6;
                        } else {
                            input.advance = true;
                        }
                    }
                    self.hint(ui, loc, bar_h);
                } else if let Some(sp) = speaker {
                    let name = self.cast.name(loc, sp);
                    let portrait = self.cast.has_portrait(sp);
                    let line = DialogueLine::new(&name, &text)
                        .portrait(portrait)
                        .color(self.cast.color(sp))
                        .labels(labels);
                    let r = self.dialogue.dialogue_box(ui, &line);
                    if let Some(pr) = r.portrait {
                        draw_portrait(&self.cast.look(sp), *expr, pr, t);
                    }
                    input.advance = r.advance;
                } else {
                    let r = self.dialogue.narration_box(ui, &text);
                    input.advance = r.advance;
                }
            }
            Some(Active::Choice { options, .. }) => {
                let labels_txt: Vec<String> = options
                    .iter()
                    .map(|o| loc.tr_owned(&o.opt.label_key))
                    .collect();
                let reasons: Vec<Option<String>> = options
                    .iter()
                    .map(|o| o.locked.as_ref().map(|r| r.text(loc)))
                    .collect();
                let above = match &self.last_line {
                    Some((Some(sp), expr, key)) => {
                        let name = self.cast.name(loc, sp);
                        let text = loc.tr_owned(key);
                        let line = DialogueLine::new(&name, &text)
                            .portrait(self.cast.has_portrait(sp))
                            .color(self.cast.color(sp))
                            .awaiting_choice(true)
                            .labels(labels);
                        let r = self.dialogue.dialogue_box(ui, &line);
                        if let Some(pr) = r.portrait {
                            draw_portrait(&self.cast.look(sp), *expr, pr, t);
                        }
                        r.rect
                    }
                    _ => Rect::new(screen.w / 2.0 - 300.0, screen.h - bar_h - 60.0, 600.0, 40.0),
                };
                let items: Vec<ChoiceItem> = labels_txt
                    .iter()
                    .zip(&reasons)
                    .map(|(label, why)| ChoiceItem {
                        label,
                        locked: why.as_deref(),
                    })
                    .collect();
                input.choice = ui.choice_list_items(
                    ("cutscene_choice", self.outcome.choices.len()),
                    above,
                    &items,
                );
            }
            Some(Active::Note { id, .. }) => {
                let text = loc.tr_owned(&format!("note.{id}.text"));
                let wh = loc.tr_owned(&format!("note.{id}.where"));
                let num = self
                    .note_numbers
                    .get(id)
                    .map(|n| format!("{n} / 10"))
                    .unwrap_or_default();
                cards::note_card(ui, &wh, &num, &text, typed, self.card_appear);
                if Self::card_advance(ui) {
                    if typed < text.chars().count() {
                        self.typed = 1.0e6;
                    } else {
                        input.advance = true;
                    }
                }
                self.hint(ui, loc, bar_h);
            }
            Some(Active::Phone { key, .. }) => {
                let msg = loc.tr_owned(key);
                let today = loc.tr("cutsceneui.phone.today");
                let pl = PhoneLabels {
                    time: "22:04",
                    title: loc.tr("ui.app.title"),
                    subtitle: "Café Nocturne · Holešovice",
                    today,
                    bot_handle: "@shiftella_bot",
                    tab_schedule: loc.tr("ui.app.tab.schedule"),
                    tab_bot: loc.tr("ui.app.tab.bot"),
                    tab_board: loc.tr("ui.app.tab.announcements"),
                    tab_checklists: loc.tr("ui.app.tab.checklists"),
                };
                let delay = 0.9;
                let shown =
                    ((self.typed - delay * self.dialogue.chars_per_sec.max(1.0)).max(0.0)) as usize;
                cards::phone_bot(ui, &pl, &msg, shown, self.card_appear, t);
                // a caption on the left: the night begins
                let cap = TextStyle::new(22.0, Weight::Bold, ui.theme.text).tracking(-0.3);
                let sub = ui.theme.body().color(ui.theme.text_dim);
                let x = 64.0;
                let y = screen.h * 0.42;
                let shade = Rect::new(0.0, 0.0, 560.0, screen.h);
                let ink = ui.theme.canvas[0];
                crate::ui::draw::fill_rrect(
                    shade,
                    0.0,
                    crate::ui::Paint::horizontal(
                        shade,
                        crate::ui::draw::with_a(ink, 0.85 * self.card_appear),
                        crate::ui::draw::with_a(ink, 0.0),
                    ),
                );
                ui.fonts
                    .draw(loc.tr("cutsceneui.phone.caption"), x, y, &cap);
                ui.fonts
                    .draw(loc.tr("cutsceneui.phone.caption_sub"), x, y + 26.0, &sub);
                if Self::card_advance(ui) {
                    if shown < msg.chars().count() {
                        self.typed = 1.0e6;
                    } else {
                        input.advance = true;
                    }
                }
                self.hint(ui, loc, bar_h);
            }
            _ => {}
        }

        // corner chrome: hold-to-skip + auto
        let micro = ui.theme.small().size(11.0);
        let right = screen.w - 20.0;
        let y = (bar_h * 0.5 + 4.0).max(22.0);
        if self.skippable {
            let label = loc.tr("ui.cutscene.hold_to_skip");
            let w = ui.fonts.measure(label, &micro);
            ui.fonts.draw(
                label,
                right - w,
                y,
                &micro.color(crate::ui::draw::with_a(ui.theme.text_dim, 0.75)),
            );
            if self.skip_hold > 0.0 {
                let k = (self.skip_hold / SKIP_HOLD_SECONDS).min(1.0);
                let c = vec2(right - w - 14.0, y - 4.0);
                crate::ui::draw::arc(
                    c,
                    6.0,
                    -std::f32::consts::FRAC_PI_2,
                    -std::f32::consts::FRAC_PI_2 + k * std::f32::consts::TAU,
                    2.0,
                    ui.theme.indigo_300,
                );
            }
        }
        if self.auto_advance {
            let label = loc.tr("cutsceneui.auto");
            ui.chip(
                vec2(20.0, y - 15.0),
                label,
                crate::ui::Tone::Accent,
                Some(crate::ui::Icon::Play),
            );
        }
        ui.fade(self.fade);
        self.pending.advance |= input.advance;
        if input.choice.is_some() {
            self.pending.choice = input.choice;
        }
    }

    fn card_advance(ui: &mut Ui) -> bool {
        let s = ui.screen();
        ui.region(s);
        let id = ui.id("cutscene_card_catch");
        let c = ui.interact(id, s);
        let k = ui.take_key(KeyCode::Space) || ui.enter();
        c.clicked || k
    }

    fn hint(&self, ui: &mut Ui, loc: &Locale, bar_h: f32) {
        let s = ui.screen();
        let st = ui
            .theme
            .small()
            .color(crate::ui::draw::with_a(ui.theme.text_dim, 0.8));
        let label = loc.tr("ui.cutscene.next");
        let w = ui.fonts.measure(label, &st);
        let blink = 0.55 + 0.45 * (self.time * 2.6).sin();
        crate::ui::draw::push_alpha(blink);
        ui.fonts.draw(
            label,
            (s.w - w) / 2.0,
            s.h - bar_h.max(24.0) * 0.5 - 0.0 + 4.0 - (if bar_h > 0.0 { 0.0 } else { 12.0 }),
            &st,
        );
        crate::ui::draw::pop_alpha();
        let _ = s.inset(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{ChoiceOption, CutsceneTrigger, Focus};
    use crate::i18n::{I18n, Lang};

    const ROOT: &str = env!("CARGO_MANIFEST_DIR");

    fn setup() -> (CutscenePlayer, I18n, Content) {
        let content = Content::load(&format!("{ROOT}/assets/data")).expect("content");
        let i18n = crate::settings::load_i18n(&format!("{ROOT}/assets/i18n")).expect("i18n");
        (CutscenePlayer::new(&content), i18n, content)
    }

    fn def(id: &str, steps: Vec<CutsceneStep>) -> CutsceneDef {
        CutsceneDef {
            id: id.into(),
            trigger: CutsceneTrigger::Manual,
            conditions: vec![],
            skippable: true,
            repeat: false,
            steps,
        }
    }

    fn narration(k: &str) -> CutsceneStep {
        CutsceneStep::Narration { text_key: k.into() }
    }

    fn opt(label: &str, flag: Option<&str>, conds: Vec<Condition>) -> ChoiceOption {
        ChoiceOption {
            label_key: label.into(),
            effects: vec![Effect::Money(-10)],
            set_flag: flag.map(str::to_string),
            conditions: conds,
            locked_hint: None,
            hidden_when_locked: false,
        }
    }

    fn advance() -> StepInput {
        StepInput {
            advance: true,
            ..Default::default()
        }
    }

    #[test]
    fn steps_run_in_order_and_wait_for_clicks() {
        let (mut p, i18n, _) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        p.start(&def(
            "t",
            vec![
                CutsceneStep::Music {
                    track: Some("mus_night_calm_loop".into()),
                },
                narration("scene.opening.01"),
                CutsceneStep::Wait { seconds: 1.0 },
                CutsceneStep::Sfx {
                    id: "sfx_door_bell".into(),
                    volume: 1.0,
                },
                CutsceneStep::Camera {
                    focus: Focus::Overview,
                    zoom: 1.2,
                },
                narration("scene.opening.03"),
            ],
        ));
        // music starts at once, then the first narration waits
        for _ in 0..30 {
            assert_eq!(
                p.step(&loc, 0.1, StepInput::default()),
                CutsceneStatus::Playing
            );
        }
        assert_eq!(
            p.drain_audio_requests(),
            vec![AudioRequest::Music {
                track: Some("mus_night_calm_loop".into())
            }]
        );
        p.step(&loc, 0.016, advance());
        // the wait blocks the sfx for a second
        p.step(&loc, 0.5, StepInput::default());
        assert!(p.drain_audio_requests().is_empty());
        p.step(&loc, 0.6, StepInput::default());
        assert_eq!(p.drain_audio_requests().len(), 1);
        // the camera is non-blocking: we are on the last narration now
        assert_eq!(
            p.step(&loc, 0.1, advance()),
            CutsceneStatus::Finished {
                id: "t".into(),
                choices: vec![]
            }
        );
        assert!(!p.is_playing());
    }

    #[test]
    fn choices_are_collected_with_their_flags_and_branches() {
        let (mut p, i18n, _) = setup();
        let loc = Locale::new(&i18n, Lang::Cs);
        p.set_condition_check(|c| !matches!(c, Condition::Flag(f) if f == "never"));
        p.start(&def(
            "c",
            vec![
                CutsceneStep::Choice {
                    options: vec![
                        opt("a", None, vec![]),
                        opt("hidden", None, vec![Condition::Flag("never".into())]),
                        opt("b", Some("picked_b"), vec![]),
                    ],
                },
                CutsceneStep::If {
                    conditions: vec![Condition::Flag("picked_b".into())],
                    then: vec![CutsceneStep::Apply {
                        effects: vec![Effect::GiveItem("old_coin".into())],
                    }],
                    otherwise: vec![],
                },
            ],
        ));
        p.step(&loc, 0.1, StepInput::default());
        // the locked option is on screen (greyed) but answering it does nothing
        let pick = |i| StepInput {
            choice: Some(i),
            ..Default::default()
        };
        assert_eq!(p.step(&loc, 0.1, pick(1)), CutsceneStatus::Playing);
        let status = p.step(&loc, 0.1, pick(2));
        let CutsceneStatus::Finished { choices, .. } = status else {
            panic!("should finish, got {status:?}");
        };
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].index, 2);
        assert_eq!(choices[0].set_flag.as_deref(), Some("picked_b"));
        let o = p.outcome().clone();
        assert_eq!(o.flags, vec!["picked_b".to_string()]);
        assert!(o.effects.contains(&Effect::GiveItem("old_coin".into())));
        assert!(o.effects.contains(&Effect::Money(-10)));
        assert_eq!(p.drain_effects().len(), o.effects.len());
    }

    #[test]
    fn a_locked_option_is_shown_with_its_reason_but_never_chosen() {
        let (mut p, i18n, _) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        p.set_condition_check(|c| !matches!(c, Condition::HasFurniture(_)));
        let mut hinted = opt(
            "scene.hana_asleep.04",
            None,
            vec![Condition::HasFurniture("radio".into())],
        );
        hinted.locked_hint = Some("scene.hana_asleep.05.locked".into());
        p.start(&def(
            "l",
            vec![CutsceneStep::Choice {
                options: vec![
                    opt(
                        "scene.hana_asleep.05",
                        Some("corner"),
                        vec![
                            Condition::HasFurniture("armchair".into()),
                            Condition::HasFurniture("floor_lamp".into()),
                        ],
                    ),
                    opt(
                        "scene.x.none",
                        None,
                        vec![Condition::HasFurniture("armchair".into())],
                    ),
                    hinted,
                    opt("scene.hana_asleep.03", Some("woken"), vec![]),
                    {
                        let mut alt =
                            opt("scene.alt", None, vec![Condition::HasFurniture("x".into())]);
                        alt.hidden_when_locked = true;
                        alt
                    },
                ],
            }],
        ));
        p.step(&loc, 0.1, StepInput::default());
        let Some(Active::Choice { options, .. }) = &p.active else {
            panic!("asks");
        };
        // locked options stay on screen; a `hidden_when_locked` alternative doesn't
        assert_eq!(options.len(), 4, "locked options stay on screen");
        let keys: Vec<Option<&str>> = options
            .iter()
            .map(|o| o.locked.as_ref().map(|r| r.key.as_str()))
            .collect();
        assert_eq!(
            keys,
            vec![
                // the authored reason by convention (`<label>.locked`)
                Some("scene.hana_asleep.05.locked"),
                // no text authored: derived from the condition
                Some(locked::FURNITURE),
                // explicit `locked_hint`
                Some("scene.hana_asleep.05.locked"),
                None,
            ]
        );
        let derived = options[1].locked.as_ref().unwrap().text(&loc);
        assert!(derived.contains("Armchair"), "{derived}");
        // neither a click / number key (choice index) on a locked row picks it
        for i in 0..3 {
            let st = p.step(
                &loc,
                0.1,
                StepInput {
                    choice: Some(i),
                    ..Default::default()
                },
            );
            assert_eq!(st, CutsceneStatus::Playing, "locked row {i} was picked");
        }
        // the fast-forward (autoplay) skips locked options too
        p.fast_forward_with(&loc, 5.0, &[0]);
        assert_eq!(p.outcome().choices.len(), 1);
        assert_eq!(p.outcome().choices[0].index, 3);
        assert_eq!(p.outcome().flags, vec!["woken".to_string()]);
    }

    #[test]
    fn hold_skip_stops_at_a_choice_then_finishes() {
        let (mut p, i18n, _) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        p.start(&def(
            "s",
            vec![
                narration("scene.opening.01"),
                CutsceneStep::Apply {
                    effects: vec![Effect::GiveItem("cafe_keys".into())],
                },
                CutsceneStep::Choice {
                    options: vec![opt("a", Some("x"), vec![]), opt("b", Some("y"), vec![])],
                },
                narration("scene.opening.01"),
            ],
        ));
        p.step(&loc, 0.1, StepInput::default());
        let skip = StepInput {
            skip: true,
            ..Default::default()
        };
        assert_eq!(p.step(&loc, 0.1, skip), CutsceneStatus::Playing);
        assert!(matches!(p.active, Some(Active::Choice { .. })), "asks");
        assert!(
            p.outcome()
                .effects
                .contains(&Effect::GiveItem("cafe_keys".into()))
        );
        // skipping again keeps asking; answering, then skipping, finishes with the answer
        assert_eq!(p.step(&loc, 0.1, skip), CutsceneStatus::Playing);
        p.step(
            &loc,
            1.5,
            StepInput {
                choice: Some(1),
                ..Default::default()
            },
        );
        let status = p.step(&loc, 0.1, skip);
        assert!(
            matches!(status, CutsceneStatus::Finished { ref choices, .. } if choices.len() == 1)
        );
        assert_eq!(p.outcome().flags, vec!["y".to_string()]);
    }

    #[test]
    fn hold_skip_runs_past_a_choice_with_nothing_to_offer() {
        let (mut p, i18n, _) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        p.start(&def(
            "s",
            vec![
                narration("scene.opening.01"),
                CutsceneStep::Choice {
                    options: vec![opt("a", Some("x"), vec![Condition::Flag("never".into())])],
                },
                CutsceneStep::ShowNote {
                    note_id: "note_01".into(),
                },
                CutsceneStep::Apply {
                    effects: vec![Effect::GiveItem("cafe_keys".into())],
                },
                CutsceneStep::Music { track: None },
            ],
        ));
        p.step(&loc, 0.1, StepInput::default());
        let status = p.step(
            &loc,
            0.1,
            StepInput {
                skip: true,
                ..Default::default()
            },
        );
        assert!(
            matches!(status, CutsceneStatus::Finished { ref choices, .. } if choices.is_empty())
        );
        let o = p.outcome().clone();
        assert!(o.skipped);
        assert_eq!(o.notes, vec!["note_01".to_string()]);
        assert!(o.effects.contains(&Effect::GiveItem("cafe_keys".into())));
        assert!(o.flags.is_empty());
        assert!(
            p.drain_audio_requests()
                .contains(&AudioRequest::Music { track: None })
        );
    }

    #[test]
    fn overlays_never_blink_between_frames() {
        // the letter card used to oscillate 0 → 0.04 → 0 every frame (signum(0.0) == 1.0)
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        p.start(content.cutscene("opening").expect("opening exists"));
        let mut prev = p.letter_appear;
        let mut was_open = p.letter.is_some();
        let dt = 1.0 / 60.0;
        for frame in 0..60 * 120 {
            p.auto_advance = true;
            p.step(&loc, dt, StepInput::default());
            let open = p.letter.is_some();
            if open == was_open {
                // while the letter state holds, the card only moves one way
                if open {
                    assert!(
                        p.letter_appear >= prev,
                        "frame {frame}: card faded while open"
                    );
                } else {
                    assert!(
                        p.letter_appear <= prev,
                        "frame {frame}: card flashed while closed"
                    );
                }
            }
            if !open && !was_open {
                assert!(p.letter_appear == 0.0 || p.letter_appear < prev);
            }
            prev = p.letter_appear;
            was_open = open;
            if !p.is_playing() {
                break;
            }
        }
    }

    #[test]
    fn the_opening_plays_through_with_its_stage_directions() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::Uk);
        p.start(content.cutscene("opening").expect("opening exists"));
        assert!(p.scene.light_level() < 0.01, "the café starts dark");
        p.fast_forward(&loc, 400.0);
        assert!(!p.is_playing(), "auto-play reaches the end");
        assert!(p.scene.light_level() > 0.99, "the lamps are on at the end");
        assert!(
            p.outcome()
                .effects
                .contains(&Effect::GiveItem("cafe_keys".into()))
        );
        assert!(p.actors.iter().any(|a| a.id == "player"));
    }

    /// 0.2.6: the stranger sat down on a guest who already had the window chair — a spot
    /// somebody holds sends the actor to the nearest free seat (else free floor) instead.
    #[test]
    fn an_actor_never_takes_a_spot_somebody_is_on() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        let chair = content.cutscenes.spots["window_chair"];
        let enter = |a: &str| CutsceneStep::ActorEnter {
            actor: a.into(),
            to_tile: Place::Spot("window_chair".into()),
        };
        let tile_of = |p: &CutscenePlayer, id: &str| {
            let a = p.actors.iter().find(|a| a.id == id).expect("on stage");
            (
                (a.pos.x / TILE).floor() as i32,
                (a.pos.y / TILE).floor() as i32,
            )
        };
        // a guest of the live café sits there; a free seat two tiles away
        let seat = (chair.0 + 2, chair.1);
        let at = |tile: (i32, i32), free: bool| StageSeat {
            tile,
            facing: Facing::Right,
            free,
        };
        p.set_live_cast([("night_wanderer".to_string(), tile_feet(chair.0, chair.1))]);
        p.set_seats(vec![at((30, 30), true), at(chair, false), at(seat, true)]);
        p.start(&def(
            "t",
            vec![enter("guest_333"), narration("scene.guest333_first.01")],
        ));
        p.fast_forward(&loc, 30.0);
        assert_eq!(tile_of(&p, "guest_333"), seat, "the nearest free seat");
        // nobody there: the spot itself
        p.set_live_cast(Vec::<(String, Vec2)>::new());
        p.set_seats(vec![at(chair, true), at(seat, true)]);
        p.start(&def(
            "t",
            vec![enter("guest_333"), narration("scene.guest333_first.01")],
        ));
        p.fast_forward(&loc, 30.0);
        assert_eq!(tile_of(&p, "guest_333"), chair);
        // two actors for one chair: the second one takes another place
        p.set_seats(vec![at(chair, true)]);
        p.start(&def(
            "t",
            vec![
                enter("guest_333"),
                enter("mirek"),
                narration("scene.guest333_first.01"),
            ],
        ));
        p.fast_forward(&loc, 30.0);
        assert_eq!(tile_of(&p, "guest_333"), chair);
        assert_ne!(tile_of(&p, "mirek"), chair);
    }

    /// Where an actor is, as the stage sees it: (tile, sitting).
    fn place_of(a: &Actor) -> ((i32, i32), bool) {
        match a.sit.filter(|_| a.seated()) {
            Some((tile, _)) => (tile, true),
            None => (
                (
                    (a.pos.x / TILE).floor() as i32,
                    (a.pos.y / TILE).floor() as i32,
                ),
                false,
            ),
        }
    }

    /// 0.2.7: Mrs Vera walked onto the corner table (the spot is grandma's table tile) and
    /// stood there. A spot on a table sends a guest to a chair at it — sitting, facing the
    /// table — and Karolina to the floor beside it; a spot on a free chair sits them down.
    #[test]
    fn a_spot_on_a_table_seats_the_actor_at_it() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        let table = content.cutscenes.spots["corner_table"];
        assert_eq!(
            p.scene.map.get(table.0 as usize, table.1 as usize),
            Some(Tile::Table)
        );
        let enter = |a: &str, spot: &str| CutsceneStep::ActorEnter {
            actor: a.into(),
            to_tile: Place::Spot(spot.into()),
        };
        p.start(&def(
            "t",
            vec![
                enter("vera", "corner_table"),
                enter("player", "corner_table"),
                enter("guest_333", "window_chair"),
                narration("scene.vera_first.01"),
            ],
        ));
        p.fast_forward(&loc, 30.0);
        let find = |id: &str| p.actors.iter().find(|a| a.id == id).expect("on stage");
        let vera = find("vera");
        let (tile, sitting) = place_of(vera);
        assert!(sitting, "Vera sits");
        assert_eq!(
            p.scene.map.get(tile.0 as usize, tile.1 as usize),
            Some(Tile::Chair)
        );
        assert_eq!(
            (tile.0 - table.0).abs() + (tile.1 - table.1).abs(),
            1,
            "at the table"
        );
        let pose = vera.pose(0.0);
        assert_eq!(pose.pose, crate::render::Pose::Sit);
        let to_table = vec2((table.0 - tile.0) as f32, (table.1 - tile.1) as f32);
        assert_eq!(pose.facing, Facing::from_dir(to_table), "facing the table");
        let (tile, sitting) = place_of(find("player"));
        assert!(!sitting, "Karolina stands");
        assert_eq!(
            p.scene.map.get(tile.0 as usize, tile.1 as usize),
            Some(Tile::Floor)
        );
        let chair = content.cutscenes.spots["window_chair"];
        assert_eq!(
            place_of(find("guest_333")),
            (chair, true),
            "sits on the chair"
        );
    }

    /// A regular already sitting near the spot keeps their seat (no walk over to the table
    /// they're sitting at); one sitting far away gets up and comes.
    #[test]
    fn a_regular_sitting_near_the_spot_stays_seated() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        let table = content.cutscenes.spots["corner_table"];
        let seat = (table.0 + 1, table.1);
        p.set_live_cast([("vera".to_string(), tile_feet(seat.0, seat.1))]);
        p.set_live_seated([("vera".to_string(), seat, Facing::Left)]);
        let enter = CutsceneStep::ActorEnter {
            actor: "vera".into(),
            to_tile: Place::Spot("corner_table".into()),
        };
        p.start(&def(
            "t",
            vec![enter.clone(), narration("scene.vera_first.01")],
        ));
        // at once: she's on stage, sitting where she was, nobody walks
        p.fast_forward(&loc, 0.05);
        let vera = p.actors.iter().find(|a| a.id == "vera").expect("on stage");
        assert_eq!(place_of(vera), (seat, true));
        assert!(!vera.walking());
        assert_eq!(vera.alpha, 1.0, "no fade-in for someone already there");
        // far away (the window table): she gets up and sits down at the corner table
        let far = (3, 5);
        p.set_live_cast([("vera".to_string(), tile_feet(far.0, far.1))]);
        p.set_live_seated([("vera".to_string(), far, Facing::Right)]);
        p.start(&def("t", vec![enter, narration("scene.vera_first.01")]));
        p.fast_forward(&loc, 30.0);
        let vera = p.actors.iter().find(|a| a.id == "vera").expect("on stage");
        let (tile, sitting) = place_of(vera);
        assert!(sitting && tile != far);
        assert_eq!((tile.0 - table.0).abs() + (tile.1 - table.1).abs(), 1);
    }

    /// Every actor of every real scene, at every moment it isn't walking, stands on the
    /// floor (or the street) or sits on a chair — never on a table, the counter or a chair.
    #[test]
    fn no_scene_leaves_anybody_standing_on_furniture() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        // the endings' "good" branches bring everybody in
        p.set_condition_check(|_| true);
        for def in &content.cutscenes.cutscenes {
            p.start(def);
            let mut guard = 0;
            while p.is_playing() && guard < 4000 {
                p.fast_forward_with(&loc, 0.25, &[0]);
                let map = &p.scene.map;
                for a in p.actors.iter().filter(|a| !a.walking() && !a.gone) {
                    let (tile, sitting) = place_of(a);
                    let kind = (tile.0 >= 0 && tile.1 >= 0)
                        .then(|| map.get(tile.0 as usize, tile.1 as usize))
                        .flatten();
                    let ok = match (kind, sitting) {
                        (None, false) => true, // the street, the platform
                        (Some(Tile::Floor | Tile::Door), false) => true,
                        (Some(Tile::Chair), true) => a.id != "player",
                        _ => false,
                    };
                    assert!(
                        ok,
                        "{}: {} at {tile:?} ({kind:?}, sitting {sitting})",
                        def.id, a.id
                    );
                }
                guard += 1;
            }
        }
    }

    /// Nobody of any real scene ever walks through a wall or a window (0.3.0: Lori sent away
    /// and the last-train stranger walked from inside the café straight up to the platform
    /// across the back wall), in either branch of a choice.
    #[test]
    fn no_scene_walks_anybody_through_a_wall() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        // both branches of every `If` and both options of every choice
        for (pick, holds) in [(0usize, true), (1, false)] {
            p.set_condition_check(move |_| holds);
            for def in &content.cutscenes.cutscenes {
                p.start(def);
                let mut guard = 0;
                while p.is_playing() && guard < 40_000 {
                    p.fast_forward_with(&loc, 1.0 / 30.0, &[pick; 8]);
                    let map = &p.scene.map;
                    for a in p.actors.iter().filter(|a| !a.gone && a.alpha > 0.05) {
                        let t = (
                            (a.pos.x / TILE).floor() as i32,
                            (a.pos.y / TILE).floor() as i32,
                        );
                        let kind = (t.0 >= 0 && t.1 >= 0)
                            .then(|| map.get(t.0 as usize, t.1 as usize))
                            .flatten();
                        assert!(
                            !matches!(kind, Some(Tile::Wall | Tile::Window)),
                            "{} (option {pick}): {} inside the wall at {t:?}",
                            def.id,
                            a.id
                        );
                    }
                    guard += 1;
                }
            }
        }
    }

    /// The singer of night 11 (0.3.0: the platform was empty and Lori already inside): she
    /// sings on the platform when the camera gets there, walks off along it, and comes in
    /// through the door — never from inside the café, even when the café has her already.
    #[test]
    fn lori_sings_on_the_platform_then_comes_in_through_the_door() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        let def = content.cutscene("lori_platform").expect("lori_platform");
        let door = p.door_px();
        for live in [None, Some(tile_feet(3, 2))] {
            match live {
                Some(at) => p.set_live_cast([("lori".to_string(), at)]),
                None => p.set_live_cast(Vec::<(String, Vec2)>::new()),
            }
            p.start(def);
            p.fast_forward(&loc, 0.05);
            let lori = p.actors.iter().find(|a| a.id == "lori").expect("on stage");
            assert!(
                lori.pos.y < 0.0,
                "on the platform first, not at {:?}",
                lori.pos
            );
            let mut first_inside: Option<Vec2> = None;
            let mut guard = 0;
            while p.is_playing()
                && guard < 20_000
                && !matches!(p.active, Some(Active::Choice { .. }))
            {
                p.fast_forward_with(&loc, 1.0 / 30.0, &[0]);
                if let Some(a) = p.actors.iter().find(|a| a.id == "lori" && !a.gone)
                    && a.pos.y >= 0.0
                    && first_inside.is_none()
                {
                    first_inside = Some(a.pos);
                }
                guard += 1;
            }
            let at = first_inside.expect("she comes in");
            assert!(
                at.distance(door) < 0.5 * TILE,
                "she comes in through the door, not from {at:?} (live {live:?})"
            );
        }
    }

    /// The door is in the back wall, facing the station (0.3.11): whoever leaves the café for
    /// the platform (the stranger of 3:33 after the answer) crosses the back wall only through
    /// the door, and the way in from the station side ends in its doorway.
    #[test]
    fn people_leave_and_come_in_through_the_door_in_the_back_wall() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        assert!(p.door_faces_station());
        let doorway = p.doorway_px();
        let def = content.cutscene("answer").expect("answer");
        p.start(def);
        let mut prev: Option<Vec2> = None;
        let mut crossed_at: Option<f32> = None;
        let mut guard = 0;
        while p.is_playing() && guard < 40_000 {
            p.fast_forward_with(&loc, 1.0 / 30.0, &[0; 8]);
            if let Some(a) = p.actors.iter().find(|a| a.id == "guest_333" && !a.gone) {
                if let Some(b) = prev
                    && b.y >= 0.0
                    && a.pos.y < 0.0
                {
                    crossed_at = Some(a.pos.x);
                }
                prev = Some(a.pos);
            }
            guard += 1;
        }
        let x = crossed_at.expect("he leaves for the platform");
        assert!(
            (doorway.x - x).abs() < 1.0 * TILE,
            "he crosses the back wall at x {x}, not through the door at {}",
            doorway.x
        );
        let way = p.way_in_from_outside();
        assert_eq!(way.last(), Some(&doorway));
        assert!(way[0].y < 0.0 && way[0].distance(doorway) < 2.0 * TILE);
    }

    #[test]
    fn every_real_cutscene_finishes_on_auto_play() {
        let (mut p, i18n, content) = setup();
        let loc = Locale::new(&i18n, Lang::En);
        for def in &content.cutscenes.cutscenes {
            p.start(def);
            p.fast_forward(&loc, 900.0);
            assert!(!p.is_playing(), "cutscene {} did not finish", def.id);
        }
    }
}
