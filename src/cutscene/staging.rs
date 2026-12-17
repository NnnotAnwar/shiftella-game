//! Stage directions: visual beats woven around the data-driven steps of a few cutscenes,
//! and the sounds tied to them (the content only says *what* happens; this says how it looks
//! and sounds: a staged train brakes, opens its doors and pulls away — `CutscenePlayer` plays
//! those with the train's stages — the installers' ladder and screwdriver, NONSTOP 24
//! switching on, the evening platform and the train's interior under the epilogues). Today only
//! the opening is staged: the train stops at Praha-Holešovice, you step out with a suitcase, walk to the
//! dark café, grandma's letter is written on a paper card, you go in with a warm light,
//! switch the lamps on one by one, and Shiftella greets you on the phone.
//!
//! Matching is by step kind / text key, so the content can be edited freely; a missing match
//! simply drops that beat.

use macroquad::prelude::*;

use crate::content::{CutsceneStep, Focus, Place};
use crate::map::TILE;

/// Train progress at which a stopping train stands in front of the platform spot.
pub const TRAIN_STOP: f32 = 0.492;
/// The door of the train standing at the platform (world px, feet): where you step out in
/// the opening and where people board.
pub const TRAIN_DOOR: Vec2 = vec2(14.6 * TILE, -4.92 * TILE);
/// Where people walk off to before they come in through the café's door, and come out after
/// leaving through it. A marker: the player puts it on the sidewalk in front of the live café's
/// door (in its back wall, facing the station — `CutscenePlayer::platform_end`), or for an old
/// save's café (its door on the street below) here, at the end of the platform towards it.
pub const PLATFORM_END: Vec2 = vec2(9.0 * TILE, -4.9 * TILE);

/// One item of the play queue.
#[derive(Debug, Clone)]
pub enum Op {
    Step(CutsceneStep),
    Stage(Stage),
}

/// A visual beat that isn't in the content data.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// Lamps off: the closed café.
    CafeDark,
    /// A train rolls in and stops at the platform (blocks until it stands).
    TrainArrive,
    /// The standing train leaves (non-blocking).
    TrainDepart,
    /// An actor appears at a world point.
    Appear {
        actor: String,
        at: Vec2,
        suitcase: bool,
    },
    /// Non-blocking walk.
    Walk {
        actor: String,
        to: Vec2,
    },
    /// The actor leaves the stage instantly (went through a door).
    Hide {
        actor: String,
    },
    /// Warm handheld light around the actor (also for its next appearance).
    HandLight {
        actor: String,
        on: bool,
    },
    /// Grandma's lines are written on a letter card instead of the dialogue box.
    LetterOn,
    LetterOff,
    /// Lamps switch on one by one (blocks).
    LightsCascade {
        seconds: f32,
    },
    /// Lamps switch off one by one, the window lamp last (blocks) — the endings.
    LightsOut {
        seconds: f32,
    },
    /// The Shiftella app slides up with a bot message (text key); waits for a click.
    Phone {
        message_key: String,
    },
    Pause(f32),
    /// Grandma's lamp in the window alone switches on / off (a short warm flicker; blocks
    /// for the flicker).
    WindowLamp {
        on: bool,
    },
    /// The town goes dark (the storm): the station, the street lamps, the signs.
    CityDark {
        on: bool,
    },
    /// The café's lamps go out one by one, grandma's lamp in the window stays lit (blocks).
    LightsOutButWindow {
        seconds: f32,
    },
    /// The façade switches to the franchise's sign and promo screen (`true`) or back.
    Sold {
        on: bool,
    },
    /// The actor walks back to where the live café has them (the end of a scene in the
    /// middle of the night: no jump back when the scene hands the café back). Blocks.
    BackToLive {
        actor: String,
    },
    /// The actor comes out on the platform at `from` (fading in) and walks to the door of
    /// the train standing at the platform, and boards it (blocks).
    Board {
        actor: String,
        from: Vec2,
    },
    /// The actor appears on the platform at `at` (fading in), facing the café.
    OnPlatform {
        actor: String,
        at: Vec2,
    },
    /// The actor walks off along the platform to `to` and is gone (blocks).
    WalkOff {
        actor: String,
        to: Vec2,
    },
    /// Waits until the scene's train has left (no train vanishing when the scene ends).
    TrainGone,
    /// Grandma's lamp is taken out of the window (Šindelář takes it): not drawn any more.
    WindowLampGone,
    /// The last morning's signature comes later in this scene (`signed_last_morning`): until
    /// then the façade is still the café's own.
    FacadeBeforeSigning,
    /// The actor picks grandma's lamp up out of the window and carries it (Šindelář, the
    /// night after the signature): the lamp leaves the window with them, still lit.
    TakeLamp {
        actor: String,
    },
    /// The screen cuts to the café seen from outside (`Some`) or back to the café (`None`):
    /// the endings' epilogues (`render::exterior`).
    Exterior {
        kind: Option<ExteriorKind>,
    },
    /// The outside shot's view glides to `to` (strip units, `render::exterior`) over
    /// `seconds` (non-blocking): the café sliding past the train window.
    ExteriorPan {
        to: f32,
        seconds: f32,
    },
    /// A train glides through the platform shot's foreground (non-blocking).
    ExteriorTrain,
}

/// Which outside shot (`Stage::Exterior`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExteriorKind {
    /// «Last Train»: from the 06:12's window, the café sliding past (sold this morning: the
    /// installers and Šindelář with the lamp; sold earlier: NONSTOP 24; closed: dark).
    TrainWindow,
    /// «Light in the Window»: the next evening from the platform across the tracks — the café
    /// at work, grandma's lamp lit in the window.
    Platform,
}

/// Where the outside shots look (strip units of `render::exterior`): the café's middle, its
/// sign, its door, and far down the line (the fog).
pub mod view {
    /// Past the café towards the station: the train window's first view.
    pub const STATION: f32 = 1180.0;
    /// The sign out front (the installers).
    pub const SIGN: f32 = 600.0;
    /// The middle of the café (the platform shot).
    pub const MIDDLE: f32 = 380.0;
    /// The house's end and the van (Šindelář carrying the lamp to it).
    pub const CORNER: f32 = -60.0;
    /// Down the line, into the fog.
    pub const AWAY: f32 = -1100.0;
}

fn is_text(step: &CutsceneStep, key: &str) -> bool {
    match step {
        CutsceneStep::Narration { text_key } | CutsceneStep::Line { text_key, .. } => {
            text_key == key
        }
        _ => false,
    }
}

/// Builds the play queue for `steps` of cutscene `id`. `top` = the whole scene (adds the
/// opening/closing beats); `false` for `If` branches and `Call`ed scenes.
pub fn expand(id: &str, steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    match id {
        "opening" => opening(steps, top),
        "act4_storm" => storm(steps, top),
        "last_333" => last_333(steps, top),
        "last_333_sold" => last_333_sold(steps),
        "franchise_last" => back_to_work(plain(steps), top),
        "franchise_moves_in" => franchise_moves_in(steps, top),
        "answer" => board_train(steps),
        "ending_light" => ending_light(steps, top),
        "ending_last_train" => ending_last_train(steps, top),
        "lori_platform" => lori_platform(steps, top),
        _ => steps.iter().cloned().map(Op::Step).collect(),
    }
}

fn plain(steps: &[CutsceneStep]) -> Vec<Op> {
    steps.iter().cloned().map(Op::Step).collect()
}

/// A sound step (`content::SFX_IDS`; an `amb_` loop is held until the scene ends).
fn sfx(id: &str, volume: f32) -> Op {
    Op::Step(CutsceneStep::Sfx {
        id: id.into(),
        volume,
    })
}

fn camera(focus: Focus, zoom: f32) -> Op {
    Op::Step(CutsceneStep::Camera { focus, zoom })
}

fn spot(name: &str) -> Focus {
    Focus::Spot(name.to_string())
}

/// A scene in the middle of the night that moved Karolina: she walks back to where she was
/// before the café is handed back (no jump), right before the letterbox lifts.
fn back_to_work(mut ops: Vec<Op>, top: bool) -> Vec<Op> {
    if !top {
        return ops;
    }
    let back = Op::Stage(Stage::BackToLive {
        actor: "player".into(),
    });
    let at = ops
        .iter()
        .rposition(|o| matches!(o, Op::Step(CutsceneStep::Letterbox { on: false })))
        .unwrap_or(ops.len());
    ops.insert(at, back);
    ops
}

/// Someone leaves for the platform and the train (`ActorExit` to the platform, then the data's
/// `TrainPass`): the camera follows them out of the door; then the train stops, they come out
/// at the end of the platform, walk to it and board, and it leaves (0.3.1: they vanished at
/// the door and a train passed without stopping).
fn board_train(steps: &[CutsceneStep]) -> Vec<Op> {
    let mut out = Vec::new();
    let mut leaving: Option<String> = None;
    for step in steps {
        match step {
            CutsceneStep::ActorExit {
                actor,
                to_tile: Place::Spot(s),
            } if s == "platform" => {
                out.push(Op::Step(step.clone()));
                out.push(camera(Focus::Actor(actor.clone()), 1.5));
                // keeps the next camera for after the walk
                out.push(Op::Stage(Stage::Pause(0.2)));
                leaving = Some(actor.clone());
            }
            CutsceneStep::TrainPass if leaving.is_some() => {
                let actor = leaving.take().unwrap_or_default();
                out.push(camera(spot("platform"), 1.4));
                out.push(Op::Stage(Stage::TrainArrive));
                out.push(Op::Stage(Stage::Pause(0.3)));
                out.push(Op::Stage(Stage::Board {
                    actor,
                    from: PLATFORM_END,
                }));
                out.push(Op::Stage(Stage::TrainDepart));
            }
            _ => out.push(Op::Step(step.clone())),
        }
    }
    out
}

/// The storm (night 25): the town goes dark when the power goes, the café's lamps go out
/// one by one — grandma's lamp in the window stays lit (its battery); the scene ends with the
/// café warming up again as people come in.
fn storm(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let mut out = Vec::new();
    for step in steps {
        let last = top && matches!(step, CutsceneStep::Letterbox { on: false });
        if last {
            out.push(Op::Stage(Stage::LightsCascade { seconds: 2.0 }));
            out.push(Op::Stage(Stage::BackToLive {
                actor: "player".into(),
            }));
        }
        out.push(Op::Step(step.clone()));
        if matches!(step, CutsceneStep::Sfx { id, .. } if id == "sfx_power_outage") {
            out.push(Op::Stage(Stage::CityDark { on: true }));
            out.push(Op::Stage(Stage::LightsOutButWindow { seconds: 2.4 }));
            out.push(Op::Stage(Stage::Pause(0.5)));
        }
    }
    out
}

/// 3:33 on the last night: the train really stops; the stranger steps out on the platform,
/// walks off towards the café and comes in through the door. He stays (the train leaves
/// empty) or goes back and boards it. Karolina goes back to work at the end.
fn last_333(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let guest = || "guest_333".to_string();
    let mut out = Vec::new();
    let mut arrived = false;
    for op in board_train(steps) {
        match &op {
            Op::Step(CutsceneStep::TrainPass) if top && !arrived => {
                arrived = true;
                out.push(Op::Stage(Stage::TrainArrive));
                continue;
            }
            Op::Step(s) if top && is_text(s, "scene.last_333.01") => {
                out.push(op);
                // the doors open and he steps out
                out.push(sfx("sfx_train_doors", 0.9));
                out.push(Op::Stage(Stage::OnPlatform {
                    actor: guest(),
                    at: TRAIN_DOOR,
                }));
                out.push(Op::Stage(Stage::Pause(0.6)));
                out.push(Op::Stage(Stage::WalkOff {
                    actor: guest(),
                    to: PLATFORM_END,
                }));
                out.push(sfx("sfx_door_bell", 1.0));
                continue;
            }
            // he stays till morning: the train leaves empty
            Op::Step(s) if is_text(s, "scene.last_333.10") => {
                out.push(op);
                out.push(Op::Stage(Stage::TrainDepart));
                continue;
            }
            _ => {}
        }
        out.push(op);
    }
    if top {
        let at = out
            .iter()
            .rposition(|o| matches!(o, Op::Step(CutsceneStep::Letterbox { on: false })))
            .unwrap_or(out.len());
        out.insert(at, Op::Stage(Stage::TrainGone));
    }
    back_to_work(out, top)
}

/// After the sale, 3:33: the stranger stands on the platform looking at the promo screen in
/// the window, then walks off down the platform.
fn last_333_sold(steps: &[CutsceneStep]) -> Vec<Op> {
    let guest = || "guest_333".to_string();
    let mut out = Vec::new();
    for step in steps {
        if is_text(step, "scene.last_333_sold.02") {
            out.push(Op::Stage(Stage::OnPlatform {
                actor: guest(),
                at: vec2(12.5 * TILE, -5.0 * TILE),
            }));
            out.push(camera(Focus::Actor(guest()), 1.8));
            out.push(Op::Stage(Stage::Pause(0.5)));
        }
        out.push(Op::Step(step.clone()));
        if is_text(step, "scene.last_333_sold.04") {
            out.push(Op::Stage(Stage::WalkOff {
                actor: guest(),
                to: vec2(-3.0 * TILE, -5.0 * TILE),
            }));
        }
    }
    out
}

/// «Light in the Window»: the lamps go out at six (the window lamp last); after the fade,
/// the epilogue (the data's `ending_light.24`–`.26`, after the fade to black): the next
/// evening seen from the platform across the tracks — a train glides out of the way and the
/// café is at work behind it, guests at the tables, Karolina taking an order at the window
/// table, the sign lit, grandma's lamp burning beside her (`render::exterior`).
fn ending_light(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let mut out = Vec::new();
    if top {
        // the last night's lamp is still lit in the window when the morning comes
        out.push(Op::Stage(Stage::WindowLamp { on: true }));
    }
    for step in steps {
        // the next evening, from the platform: the shot is there while the screen is black
        if top && is_text(step, "scene.ending_light.24") {
            out.push(Op::Stage(Stage::Pause(0.6)));
            out.push(Op::Stage(Stage::Exterior {
                kind: Some(ExteriorKind::Platform),
            }));
            // the evening platform under the epilogue; the train pulls away in front of it
            out.push(sfx("amb_platform_evening", 0.85));
            out.push(Op::Stage(Stage::ExteriorTrain));
            out.push(sfx("sfx_train_depart", 0.8));
            out.push(Op::Step(CutsceneStep::Fade {
                to_black: false,
                seconds: 2.2,
            }));
        }
        out.push(Op::Step(step.clone()));
        if is_text(step, "scene.ending_light.17") {
            out.push(Op::Stage(Stage::LightsOut { seconds: 2.6 }));
            out.push(Op::Stage(Stage::Pause(0.6)));
        }
    }
    out
}

/// «Last Train»: the façade as it is (signed this morning: still the café's own — the
/// installers come at seven, after her train); the lamps go out; she leaves through the door
/// and boards the 06:12; then the epilogue through the train window (`ending_last_train.17`
/// on): the café slides past — the installers swapping the sign and Šindelář carrying the
/// lamp out (signed this morning), NONSTOP 24 with no lamp (signed earlier), or dark (closed).
fn ending_last_train(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let mut out = Vec::new();
    if top {
        out.push(Op::Stage(Stage::FacadeBeforeSigning));
        out.push(Op::Stage(Stage::WindowLamp { on: true }));
    }
    let pan = |to: f32, seconds: f32| Op::Stage(Stage::ExteriorPan { to, seconds });
    // the line after `.17` (which of the three the café is now: an `If`) sees the van
    let mut after_17 = false;
    for op in board_train(steps) {
        if std::mem::take(&mut after_17) {
            out.push(pan(view::CORNER, 9.0));
        }
        match &op {
            // the train has left: from its window, the café slides past
            Op::Step(s) if top && is_text(s, "scene.ending_last_train.17") => {
                out.push(Op::Stage(Stage::Exterior {
                    kind: Some(ExteriorKind::TrainWindow),
                }));
                // inside the moving train: the wheels' clack under the epilogue
                out.push(sfx("amb_train_interior", 0.9));
                out.push(pan(view::SIGN, 5.0));
                out.push(op);
                after_17 = true;
                continue;
            }
            Op::Step(s) if top && is_text(s, "scene.ending_last_train.30") => {
                out.push(pan(view::AWAY, 7.0));
                out.push(op);
                continue;
            }
            _ => {}
        }
        let after: Vec<Op> = match &op {
            Op::Step(s) if is_text(s, "scene.ending_last_train.15") => vec![
                Op::Stage(Stage::LightsOut { seconds: 3.6 }),
                Op::Stage(Stage::Pause(0.9)),
            ],
            _ => Vec::new(),
        };
        out.push(op);
        out.extend(after);
    }
    out
}

/// The night after the signature (`franchise_moves_in`): the café still its own when it
/// opens; Šindelář picks grandma's lamp up and carries it out of the door, still lit; out
/// front the installers stand at the sign, it switches to NONSTOP 24 under the narration,
/// and they walk off down the street when the scene ends.
fn franchise_moves_in(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let mut out = Vec::new();
    let installers = ["installer", "installer_2"];
    if top {
        out.push(Op::Stage(Stage::Sold { on: false }));
    }
    for step in steps {
        if is_text(step, "scene.franchise_moves_in.05") {
            for (i, id) in installers.iter().enumerate() {
                out.push(Op::Stage(Stage::Appear {
                    actor: (*id).into(),
                    at: INSTALLER_AT[i],
                    suitcase: false,
                }));
            }
            // a ladder against the wall, the screwdriver at the old sign's bracket
            out.push(sfx("sfx_ladder", 0.8));
            out.push(Op::Stage(Stage::Pause(0.5)));
            out.push(sfx("sfx_drill", 0.8));
        }
        if top && matches!(step, CutsceneStep::Letterbox { on: false }) {
            for (i, id) in installers.iter().enumerate() {
                out.push(Op::Stage(Stage::WalkOff {
                    actor: (*id).into(),
                    to: vec2(INSTALLER_AT[i].x + 7.0 * TILE, INSTALLER_AT[i].y),
                }));
            }
        }
        out.push(Op::Step(step.clone()));
        // the camera stays with him and the lamp until he is out of the door
        if matches!(step, CutsceneStep::ActorExit { actor, .. } if actor == "sindelar") {
            out.push(Op::Stage(Stage::Pause(3.2)));
        }
        if is_text(step, "scene.franchise_moves_in.04") {
            out.push(Op::Stage(Stage::TakeLamp {
                actor: "sindelar".into(),
            }));
            out.push(Op::Stage(Stage::Pause(0.5)));
            // the camera goes with him and the lamp to the door (close: the hall, not the
            // street and its sign at the frame's edge)
            out.push(camera(Focus::Actor("sindelar".into()), 2.2));
        }
        // the sign switches while the narration says so
        if is_text(step, "scene.franchise_moves_in.05") {
            out.push(Op::Stage(Stage::Pause(0.4)));
            out.push(Op::Stage(Stage::Sold { on: true }));
            // NONSTOP 24 lights: a click and a buzz
            out.push(sfx("sfx_neon_on", 1.0));
            out.push(Op::Stage(Stage::Pause(0.6)));
        }
    }
    back_to_work(out, top)
}

/// Where the installers stand on the pavement beside the sign's post (feet, world px).
pub const INSTALLER_AT: [Vec2; 2] = [
    vec2(19.6 * TILE, -1.72 * TILE),
    vec2(22.4 * TILE, -1.72 * TILE),
];

/// Where Lori sings on the platform, under the shelter (world px, feet).
pub const SINGER_ON_PLATFORM: Vec2 = vec2(14.5 * TILE, -5.0 * TILE);
/// Where she walks off towards the café's door before coming in: the sidewalk in front of it
/// (the live café's spot: an old save's door is away from the station — the platform's end).
const SINGER_OFF: &str = "street_door";

/// Lori's first night (night 11, 22:40): she is on the platform singing when the camera gets
/// there, walks off along it towards the café, the door bell rings, and she comes in through
/// the door (0.3.0: the platform was empty and she was already inside the café).
fn lori_platform(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let lori = || "lori".to_string();
    let mut out = Vec::new();
    if top {
        out.push(Op::Stage(Stage::Appear {
            actor: lori(),
            at: SINGER_ON_PLATFORM,
            suitcase: false,
        }));
    }
    for step in steps {
        if top && matches!(step, CutsceneStep::ActorEnter { actor, .. } if actor == "lori") {
            out.push(Op::Step(CutsceneStep::ActorExit {
                actor: lori(),
                to_tile: crate::content::Place::Spot(SINGER_OFF.into()),
            }));
            out.push(sfx("sfx_door_bell", 1.0));
        }
        out.push(Op::Step(step.clone()));
    }
    out
}

/// Where Karolina stops on the sidewalk in the opening, beside the door by the sign (feet,
/// world px; the door is in the back wall, x 22–23).
pub const OPENING_AT_DOOR: Vec2 = vec2(24.3 * TILE, -2.25 * TILE);

fn opening(steps: &[CutsceneStep], top: bool) -> Vec<Op> {
    let player = || "player".to_string();
    let mut out = Vec::new();
    if top {
        out.push(Op::Stage(Stage::CafeDark));
    }
    let mut train_done = false;
    for step in steps {
        // ── before
        if is_text(step, "scene.opening.03") {
            out.push(Op::Stage(Stage::TrainDepart));
        }
        // across the road to the café: she stops by its door, under the sign (grandma's key
        // under the mat, her letter), then goes in
        if is_text(step, "scene.opening.04") {
            out.push(Op::Stage(Stage::Walk {
                actor: player(),
                to: OPENING_AT_DOOR,
            }));
        }
        if matches!(step, CutsceneStep::Sfx { id, .. } if id == "sfx_door_bell") {
            out.push(Op::Stage(Stage::WalkOff {
                actor: player(),
                to: PLATFORM_END,
            }));
            out.push(Op::Stage(Stage::HandLight {
                actor: player(),
                on: true,
            }));
        }
        if is_text(step, "scene.opening.14") {
            out.push(Op::Stage(Stage::HandLight {
                actor: player(),
                on: false,
            }));
            out.push(Op::Stage(Stage::WindowLamp { on: true }));
            out.push(Op::Stage(Stage::Pause(0.5)));
        }
        // ── the step itself
        if matches!(step, CutsceneStep::TrainPass) && !train_done {
            train_done = true;
            out.push(Op::Stage(Stage::TrainArrive));
            out.push(sfx("sfx_train_doors", 0.9));
            out.push(Op::Stage(Stage::Pause(0.5)));
            out.push(Op::Stage(Stage::Appear {
                actor: player(),
                at: vec2(14.6, -4.92) * TILE,
                suitcase: true,
            }));
            out.push(Op::Stage(Stage::Pause(0.6)));
        } else {
            out.push(Op::Step(step.clone()));
        }
        // ── after
        if is_text(step, "scene.opening.06") {
            out.push(Op::Stage(Stage::LetterOn));
        }
        if is_text(step, "scene.opening.11") {
            out.push(Op::Stage(Stage::LetterOff));
        }
        // grandma's lamp in the window lights up alone (seen close, then from the street),
        // then the rest of the café one by one
        if is_text(step, "scene.opening.15") {
            out.push(camera(Focus::Overview, 1.0));
            out.push(Op::Stage(Stage::LightsCascade { seconds: 4.5 }));
            out.push(Op::Stage(Stage::Pause(0.8)));
        }
    }
    if top {
        out.push(Op::Stage(Stage::Phone {
            message_key: "app.bot.hello".into(),
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_scenes_are_untouched() {
        let steps = vec![CutsceneStep::TrainPass, CutsceneStep::Wait { seconds: 1.0 }];
        let ops = expand("mirek_first", &steps, true);
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[0], Op::Step(CutsceneStep::TrainPass)));
    }

    #[test]
    fn opening_gets_its_beats() {
        let steps = vec![
            CutsceneStep::TrainPass,
            CutsceneStep::Narration {
                text_key: "scene.opening.06".into(),
            },
            CutsceneStep::Narration {
                text_key: "scene.opening.14".into(),
            },
        ];
        let ops = expand("opening", &steps, true);
        let stages: Vec<&Stage> = ops
            .iter()
            .filter_map(|o| match o {
                Op::Stage(s) => Some(s),
                _ => None,
            })
            .collect();
        assert_eq!(stages[0], &Stage::CafeDark);
        assert!(stages.contains(&&Stage::TrainArrive));
        assert!(stages.contains(&&Stage::LetterOn));
        assert!(matches!(stages.last(), Some(Stage::Phone { .. })));
        assert!(
            !ops.iter()
                .any(|o| matches!(o, Op::Step(CutsceneStep::TrainPass))),
            "the opening train stops instead of passing"
        );
    }
}
