//! The café's sounds over the sim (the decisions live in [`crate::soundscape`], the mixer in
//! [`crate::audio`]): what each sim event sounds like and where, the weather's bed, the
//! room's small sounds, the door, the station's chime before a train, the espresso machine
//! and the soup pot while they work.

use crate::audio::{AmbLoop, Audio, Sfx};
use crate::content::{Content, TrainKind};
use crate::soundscape::{self as ss, RoomTone};

use super::GameScreen;
use super::sim::{self, Phase, SimEvent, Task, TileKind};

/// The café's sound state (not saved).
pub(super) struct CafeSound {
    room: RoomTone,
    /// Parties that went through the door, and which way (`true`: out): the bell rings once
    /// per party coming in, the door shuts softly once per party going out.
    through_door: Vec<(u32, bool)>,
    /// The game minute the train chime was last looked for.
    last_minute: Option<i32>,
    /// The screen time the fireworks' bangs were last looked for.
    fireworks_t: Option<f32>,
}

impl CafeSound {
    pub(super) fn new(seed: u64) -> CafeSound {
        CafeSound {
            room: RoomTone::new(seed),
            through_door: Vec::new(),
            last_minute: None,
            fireworks_t: None,
        }
    }
}

/// Volume factor for a sound at world point `p` (px) from where the camera looks.
pub(super) fn place(g: &GameScreen, p: (f32, f32)) -> f32 {
    let s = crate::camera::screen_px();
    let c = g.cam.center;
    ss::spatial_gain((p.0 - c.x, p.1 - c.y), g.cam.zoom, (s.w, s.h))
}

fn tile_center(x: i32, y: i32) -> (f32, f32) {
    let t = crate::map::TILE;
    ((x as f32 + 0.5) * t, (y as f32 + 0.5) * t)
}

/// A staff member's place.
fn staff_at(g: &GameScreen, id: u32) -> Option<(f32, f32)> {
    g.world.staff().iter().find(|s| s.id == id).map(|s| s.pos)
}

/// A furniture piece's centre (its top-left tile; a piece is one or two tiles).
fn furniture_at(g: &GameScreen, uid: u32) -> Option<(f32, f32)> {
    g.world
        .furniture()
        .iter()
        .find(|p| p.uid == uid)
        .map(|p| tile_center(p.x, p.y))
}

/// The door tiles (wherever the door is: it follows the layout).
fn door_tiles(g: &GameScreen) -> Vec<(i32, i32)> {
    let grid = g.world.grid();
    let mut v = Vec::new();
    for y in 0..grid.height {
        for x in 0..grid.width {
            if grid.tile(x, y).is_some_and(|t| t.kind == TileKind::Door) {
                v.push((x, y));
            }
        }
    }
    v
}

/// Audio reactions for a sim event (kept apart from the logic so tests stay silent). The
/// café's own life (cups, the till, a train) gives way on a busy night
/// ([`Audio::play_event`]); what needs her attention or is her own doing always plays.
pub(super) fn event_audio(g: &GameScreen, content: &Content, audio: &mut Audio, e: &SimEvent) {
    let at_staff = |id: u32| staff_at(g, id).map_or(1.0, |p| place(g, p));
    match e {
        // the bell rings as people step through the door (`cafe_life`), not as they appear
        SimEvent::Payment { .. } => audio.play_event(Sfx::CashRegister, 0.7),
        SimEvent::OrderReady { item, staff } => {
            let station = content.menu_item(item).map(|m| m.station.as_str());
            let (sfx, vol) = ss::order_ready_cue(station, item);
            audio.play_event(sfx, vol * at_staff(*staff));
        }
        SimEvent::OrderServed { staff, .. } => {
            audio.play_event(Sfx::CupSaucer, 0.7 * at_staff(*staff))
        }
        SimEvent::DishBroken { staff } => audio.play_event(Sfx::CupSaucer, at_staff(*staff)),
        // the train is a landmark of the night (it crosses the screen): it never gives way
        SimEvent::TrainPassing { .. } => {
            let outside = ss::bed(g.world.weather()).outside;
            audio.play_sfx_vol(Sfx::TrainPass, outside);
        }
        SimEvent::DoorsOpened { .. } => audio.play_sfx_vol(Sfx::DoorBell, 0.9),
        SimEvent::DoorsClosed => audio.play_sfx_vol(Sfx::DoorBell, 0.5),
        SimEvent::Blackout { on: true } => audio.play_sfx(Sfx::PowerOutage),
        SimEvent::ChoiceNeeded { .. } | SimEvent::EventStarted { .. } => {
            audio.play_sfx_vol(Sfx::EventAlert, 0.8)
        }
        // hands-on (design §14): existing sounds only
        SimEvent::PlayerServed { .. } => audio.play_sfx_vol(Sfx::CupSaucer, 0.7),
        SimEvent::PlayerGreeted { .. } => audio.play_sfx_vol(Sfx::UiClick, 0.3),
        SimEvent::RecordChanged { .. } => audio.play_sfx_vol(Sfx::UiClick, 0.3),
        SimEvent::RecordUnlocked { .. } | SimEvent::PractisedRecipe { .. } => {
            audio.play_sfx_vol(Sfx::UiClick, 0.5)
        }
        SimEvent::PlayerOrderTaken { .. } => audio.play_sfx_vol(Sfx::UiClick, 0.35),
        // package C: a corner forms, someone thanks you for what you built
        SimEvent::CornerFormed { .. } => audio.play_sfx_vol(Sfx::UiClick, 0.5),
        SimEvent::BuildWishFulfilled { .. } => audio.play_sfx_vol(Sfx::CupSaucer, 0.6),
        // package K: a blanket over a sleeping guest's shoulders
        SimEvent::MomentResolved { option, .. } if option == "blanket" => {
            audio.play_sfx_vol(Sfx::Blanket, 0.8)
        }
        // 0.2 H: stories and the storm
        SimEvent::StoryNoticed { .. } => audio.play_sfx_vol(Sfx::UiClick, 0.25),
        SimEvent::StoryAnswered { .. } => audio.play_sfx_vol(Sfx::CupSaucer, 0.55),
        SimEvent::StormCancelled { .. } => audio.play_sfx_vol(Sfx::EventAlert, 0.6),
        SimEvent::StormCared { act, .. } => match act {
            sim::StormAct::Blankets => audio.play_sfx_vol(Sfx::Blanket, 0.8),
            sim::StormAct::Soup => audio.play_sfx_vol(Sfx::PotLid, 0.7),
        },
        _ => {}
    }
}

/// The weather's bed and the café's life, every frame of the night (`dt` real seconds):
/// the room's small sounds, the bell as someone steps through the door, the station's chime
/// a minute before a passenger train, the espresso machine while a helper makes a coffee.
/// Nothing while the clock doesn't run (paused, a card held) — a frozen room is quiet.
pub(super) fn cafe_life(g: &mut GameScreen, content: &Content, audio: &mut Audio, dt: f32) {
    let w = &g.world;
    let night = w.phase() == Phase::Night;
    audio.set_clock(night.then(|| w.minutes_since_open()));
    audio.set_rain_level(ss::bed(w.weather()).rain);
    if !night || g.walk.is_open() {
        return;
    }
    let running = g.speed > 0 && !g.frozen();
    // the door: the bell as a party steps in (once per party, however many), the door
    // shutting softly behind a party going out — from where the door is
    let doors = door_tiles(g);
    let door = doors.first().map(|d| tile_center(d.0, d.1));
    let mut rings: Vec<(u32, bool)> = Vec::new();
    for x in g.world.guests() {
        if x.gone || !doors.contains(&x.tile()) {
            continue;
        }
        let out = g
            .world
            .parties()
            .iter()
            .find(|p| p.id == x.party)
            .is_some_and(|p| p.state == sim::PartyState::Leaving);
        let k = (x.party, out);
        if !g.sound.through_door.contains(&k) && !rings.contains(&k) {
            rings.push(k);
        }
    }
    // forget the parties that are gone (the list stays the size of the café)
    let live: Vec<u32> = g.world.parties().iter().map(|p| p.id).collect();
    g.sound.through_door.retain(|(p, _)| live.contains(p));
    g.sound.through_door.extend(rings.iter().copied());
    if !running {
        return;
    }
    let v = door.map_or(1.0, |p| place(g, p));
    for (_, out) in rings {
        if out {
            audio.play_ambient(Sfx::DoorOutside, 0.4 * v);
        } else {
            audio.play_event(Sfx::DoorBell, 0.6 * v);
        }
    }
    // the room: more small sounds the fuller it is
    let guests = g.world.guests_inside();
    if let Some((sfx, vol)) = g.sound.room.step(dt, guests) {
        audio.play_ambient(sfx, vol);
    }
    // a passenger train in a minute: the station's chime (freight just rumbles past; the
    // night line closed by the storm has none)
    let m = g.world.minutes_since_open();
    if g.sound.last_minute != Some(m) {
        g.sound.last_minute = Some(m);
        if train_due(g, content, m + 1) {
            let outside = ss::bed(g.world.weather()).outside;
            audio.play_sfx_vol(Sfx::StationGong, 0.55 * outside);
        }
        // a special night's distant bells (Štědrý večer: midnight, from across the tracks),
        // a soft ring and its fainter echo a minute later
        if let Some(at) = g.world.special_night(content).and_then(|n| n.visuals.bells) {
            let k = m - at.minutes_since_open();
            if k == 0 || k == 1 {
                let outside = ss::bed(g.world.weather()).outside;
                let v = if k == 0 { 0.32 } else { 0.18 };
                audio.play_sfx_vol(Sfx::TramBell, v * outside);
            }
        }
        // a special night's fireworks (Silvestr: midnight): the glasses clink inside, soft, as
        // the first rockets go up (their bangs: below, burst by burst)
        if g.world
            .special_night(content)
            .and_then(|n| n.visuals.fireworks)
            .is_some_and(|at| m == at.minutes_since_open())
        {
            audio.play_sfx_vol(Sfx::BottleClink, 0.45);
        }
    }
    // the fireworks over the tracks: each burst's soft, far-off bang as it flashes (at most
    // two a frame; through the walls, as loud as the outside is heard)
    let show = super::scene_fx::fireworks_show(&g.world, content);
    let now = g.time;
    let prev = g.sound.fireworks_t.replace(now);
    if show > 0.01
        && let Some(t0) = prev
    {
        let outside = ss::bed(g.world.weather()).outside;
        for v in crate::render::fireworks::bangs(show, t0, now)
            .into_iter()
            .take(2)
        {
            audio.play_ambient(Sfx::Firework, 0.5 * v * outside);
        }
    }
    // the espresso machine working for a helper: its steam, low, from where it stands
    let mut machine = 0.0f32;
    for s in g.world.staff() {
        if let Some(Task::Prepare { station, .. }) = &s.task
            && is_station(g, content, *station, "station:coffee")
        {
            let v = furniture_at(g, *station).map_or(1.0, |p| place(g, p));
            machine = machine.max(0.22 * v);
        }
    }
    if machine > 0.0 {
        audio.want_machine(machine);
    }
}

fn is_station(g: &GameScreen, content: &Content, uid: u32, tag: &str) -> bool {
    g.world
        .furniture()
        .iter()
        .find(|p| p.uid == uid)
        .and_then(|p| content.furniture_def(&p.def))
        .is_some_and(|d| d.tags.iter().any(|t| t == tag))
}

/// A passenger train (one that stops: regional, express, night) arrives at minute `m`
/// tonight. The phantom has its own scene; the freight passes without a chime.
pub(super) fn train_due(g: &GameScreen, content: &Content, m: i32) -> bool {
    if g.world.storm().cancelled_at.is_some() {
        return false;
    }
    content.trains.trains.iter().any(|t| {
        t.arrives.minutes_since_open() == m
            && t.announce_if.is_empty()
            && g.world.train_runs(content, &t.id)
            && matches!(
                t.kind,
                TrainKind::Regional | TrainKind::Express | TrainKind::Night
            )
    })
}

/// The loops inside the café (package K + the weather's bed): the soup pot simmering on the
/// stove (one loop however many stoves, louder while it bubbles and asks for a stir, softer
/// far from the camera), the rain drumming on the awning when it pours, the wind round the
/// café in a storm. Not while Karolina is out on the walk home or the back step.
pub(super) fn ambience_loops(g: &GameScreen, content: &Content, audio: &mut Audio, night: bool) {
    if !night || g.walk.is_open() {
        return;
    }
    if let Some(p) = &g.world.equipment().pot {
        let t = g.world.minutes_since_open();
        let level = if p.bubbling_until.is_some_and(|u| t < u) {
            1.0
        } else if p.stirred_until.is_some_and(|u| t < u) {
            0.7
        } else {
            0.45
        };
        let stove = g
            .world
            .furniture()
            .iter()
            .find(|f| is_station(g, content, f.uid, "station:stove"))
            .map(|f| tile_center(f.x, f.y));
        let v = stove.map_or(1.0, |s| place(g, s));
        audio.want_amb(AmbLoop::Soup, level * v);
    }
    let bed = ss::bed(g.world.weather());
    if bed.awning > 0.0 {
        audio.want_amb(AmbLoop::RainAwning, bed.awning);
    }
    if bed.wind > 0.0 {
        audio.want_amb(AmbLoop::Storm, bed.wind);
    }
    // the storm night: the wind round the café, a little louder once the line is closed
    let storm = g.world.storm();
    if storm.tonight {
        let level = if storm.cancelled_at.is_some() {
            0.6
        } else {
            0.4
        };
        audio.want_amb(AmbLoop::Storm, level);
    }
}
