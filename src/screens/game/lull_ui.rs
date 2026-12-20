//! The lull's chips beside Karolina: "It's quiet — ×2?" (the lull director's last suggestion,
//! never a speed-up by itself). They used to sit under the tip jar in the top-right corner,
//! far from where the player looks during a quiet moment, and were often missed; now they float
//! beside her head and follow her: right of her face, else left of it, else over her queue
//! chips, else under her feet — never over her face, her queue chips, a speech bubble, an
//! open panel or card, a HUD card or a toast, and always on screen. When none of that fits
//! (she is behind a panel, or out of the café), they go back under the tip jar.
//!
//! The other lull hints are not chips: Talk opens the regular's bubble with its Talk button
//! over the guest (`hands.rs`), a walk-in is a guest at the door, mud is a blot on the floor.

use macroquad::prelude::*;

use super::hands::karolina_acts;
use super::hud::world_to_ui;
use super::world_view::{self as wv, sim};
use super::{Ctx, GameScreen};
use crate::render::{emote_anchor, queue_chip_rects};
use crate::ui::draw::{fill_rrect, with_a};
use crate::ui::{Button, Glass, Icon, RectExt, Ui, motion};
use sim::{AgentRef, Phase};

/// Chip height (UI units): the speech bubble's Talk button, a step under the HUD's 28.
const CHIP_H: f32 = 26.0;
/// Room between the chips and what they keep clear of (and between two chips).
const GAP: f32 = 8.0;
/// Space kept to the screen's edges.
const MARGIN: f32 = 8.0;
/// Seconds the lull chip stays up after `LullHint::Speed` (`hands.rs`).
pub const LULL_SECS: f32 = 20.0;

/// Where the chips sit round Karolina.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    /// Right of her face (the first choice: the eye reads on to it).
    #[default]
    Right,
    Left,
    /// Over her head (and her queue chips).
    Above,
    /// Under her feet.
    Below,
}

impl Side {
    const ALL: [Side; 4] = [Side::Right, Side::Left, Side::Above, Side::Below];
}

/// Karolina on screen (UI units): `body` = her figure from the top of the head to the feet,
/// with the queue chips over her head when she has any; `face` = the height of her face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Her {
    pub body: Rect,
    pub face_y: f32,
}

/// Rects for chips of `sizes` round Karolina on a `screen`, stacked in a column (the first on
/// top), clear of `her` and of every rect in `avoid`. `prefer` (the side used last frame) is
/// tried first so the chips don't hop from side to side as she walks. `None` when no side has
/// room (the caller puts them back in the HUD).
pub fn place_chips(
    sizes: &[Vec2],
    her: Her,
    avoid: &[Rect],
    screen: Vec2,
    prefer: Side,
) -> Option<(Side, Vec<Rect>)> {
    if sizes.is_empty() {
        return None;
    }
    let w = sizes.iter().map(|s| s.x).fold(0.0, f32::max);
    let h = sizes.iter().map(|s| s.y).sum::<f32>() + GAP / 2.0 * (sizes.len() - 1) as f32;
    // the group must fit on the screen at all
    if w > screen.x - 2.0 * MARGIN || h > screen.y - 2.0 * MARGIN {
        return None;
    }
    let b = her.body;
    let order = std::iter::once(prefer).chain(Side::ALL.into_iter().filter(|s| *s != prefer));
    for side in order {
        let (x, y) = match side {
            Side::Right => (b.right() + GAP, her.face_y - h / 2.0),
            Side::Left => (b.x - GAP - w, her.face_y - h / 2.0),
            Side::Above => (b.center().x - w / 2.0, b.y - GAP - h),
            Side::Below => (b.center().x - w / 2.0, b.bottom() + GAP),
        };
        let group = Rect::new(
            x.clamp(MARGIN, screen.x - MARGIN - w),
            y.clamp(MARGIN, screen.y - MARGIN - h),
            w,
            h,
        );
        // (a clamp may push it back over her: she stands at the screen's edge)
        if group.overlaps(&b.grow(GAP / 2.0))
            || avoid.iter().any(|a| group.overlaps(&a.grow(GAP / 2.0)))
        {
            continue;
        }
        // the column: each chip lined up on the side that faces her
        let mut rects = Vec::with_capacity(sizes.len());
        let mut cy = group.y;
        for s in sizes {
            let cx = match side {
                Side::Right => group.x,
                Side::Left => group.right() - s.x,
                Side::Above | Side::Below => group.center().x - s.x / 2.0,
            };
            rects.push(Rect::new(cx, cy, s.x, s.y));
            cy += s.y + GAP / 2.0;
        }
        return Some((side, rects));
    }
    None
}

/// Karolina on screen now (`None`: no figure of hers in the café).
fn her_on_screen(g: &mut GameScreen, ui: &Ui) -> Option<Her> {
    let k = g.world.karolina()?.id;
    let v = g
        .scene
        .people
        .iter()
        .find(|v| v.agent == AgentRef::Staff(k))?
        .clone();
    let pose = wv::person_pose(&v, g.time);
    let feet = pose.feet;
    let sit = v.pose == sim::Pose::Sit;
    // her figure in world px (a person is ~28 px wide; the head top ~92 over the feet,
    // as `SceneView::head_of` measures it), the face ~70 over the feet
    let top = if sit { 72.0 } else { 94.0 };
    let face = if sit { 52.0 } else { 70.0 };
    let mut world = Rect::new(feet.x - 15.0, feet.y - top, 30.0, top + 4.0);
    let n = karolina_acts(&g.world).len();
    if n > 0 {
        let look = g.scene.look(&v.look);
        for r in queue_chip_rects(emote_anchor(&look, &pose), n) {
            world = world.combine_with(r.grow(2.0));
        }
    }
    let a = world_to_ui(g, ui, vec2(world.x, world.y));
    let b = world_to_ui(g, ui, vec2(world.right(), world.bottom()));
    let face_y = world_to_ui(g, ui, vec2(feet.x, feet.y - face)).y;
    Some(Her {
        body: Rect::new(a.x, a.y, b.x - a.x, b.y - a.y),
        face_y,
    })
}

/// What the chips keep clear of: every card, chip and panel drawn so far this frame, the
/// speech bubble, the last open panel and the toasts.
fn avoid_rects(g: &GameScreen, ui: &Ui) -> Vec<Rect> {
    g.anchors
        .iter()
        .filter(|a| a.0 != "hud.lull")
        .map(|a| a.1)
        .chain(g.bubble_rect)
        .chain(g.panel_rect)
        .chain(ui.toast_stack_rect())
        .collect()
}

/// The HUD place they go back to: under the tip jar and what hangs under it.
fn hud_spot(g: &GameScreen, ui: &Ui, w: f32) -> Rect {
    let sw = ui.screen().w;
    let x0 = sw - 12.0 - w;
    let below = g
        .anchors
        .iter()
        .filter(|a| {
            matches!(a.0, "hud.tipjar" | "hud.jar_goal" | "hud.napkin")
                || (a.0 == "rail" && a.1.right() > x0)
        })
        .map(|a| a.1.bottom())
        .fold(90.0, f32::max);
    Rect::new(x0, below + 6.0, w, CHIP_H)
}

/// Draws the lull's chips (after the HUD, the bubble, the panels and the cards, so it knows
/// where they are).
pub fn draw(g: &mut GameScreen, ui: &mut Ui, cx: &mut Ctx) {
    if g.world.phase() != Phase::Night
        || g.summary.is_some()
        || g.time >= g.hands.lull_until
        || g.speed >= 2
        || g.overlay_open()
        || g.hands.records_open
    {
        g.hands.lull_at = None;
        return;
    }
    let loc = cx.loc;
    let s2 = crate::settings::keys::label(crate::settings::keys::Action::Speed2);
    let b = Button::new(loc.tr("ui.lull.speed"))
        .secondary()
        .icon(Icon::Fast)
        .shortcut(&s2);
    let bw = ui.button_width(&b);
    let s = ui.screen();
    let placed = her_on_screen(g, ui).and_then(|her| {
        let avoid = avoid_rects(g, ui);
        place_chips(
            &[vec2(bw, CHIP_H)],
            her,
            &avoid,
            vec2(s.w, s.h),
            g.hands.lull_side,
        )
    });
    let br = match placed {
        Some((side, rects)) => {
            g.hands.lull_side = side;
            rects[0]
        }
        None => hud_spot(g, ui, bw),
    };
    // under the mouse it holds still (she may walk on while the player reaches for it)
    let br = match g.hands.lull_at {
        Some(last) if last.w == br.w && last.grow(4.0).contains(ui.mouse()) => last,
        _ => br,
    };
    g.hands.lull_at = Some(br);
    g.anchors.push(("hud.lull", br));
    // a soft glow round it while it is up (steady with calm motion); it fades in
    let born = g.hands.lull_until - LULL_SECS;
    let appear = ((g.time - born) / 0.25).clamp(0.0, 1.0);
    let appear = if motion::calm() || g.time < born {
        1.0
    } else {
        appear
    };
    let pulse = motion::pulse(g.time * 2.4);
    fill_rrect(
        br.grow(3.0),
        10.0,
        with_a(ui.theme.amber, 0.14 * pulse * appear),
    );
    crate::ui::draw::push_alpha(appear);
    // a glass card under the (see-through) button: it reads over the lit floor and the guests
    ui.glass(br, &Glass::hud().radius(6.0));
    let clicked = ui.button("lull_speed", br, &b).clicked;
    crate::ui::draw::pop_alpha();
    if clicked {
        g.set_speed(2);
        g.hands.lull_until = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = vec2(1280.0, 720.0);
    const CHIP: Vec2 = vec2(150.0, CHIP_H);

    fn her_at(x: f32, y: f32) -> Her {
        // a figure ~30×70 UI units, her face 20 under the top of the head
        Her {
            body: Rect::new(x - 15.0, y, 30.0, 70.0),
            face_y: y + 20.0,
        }
    }

    fn on_screen(r: Rect, screen: Vec2) -> bool {
        r.x >= MARGIN - 0.01
            && r.y >= MARGIN - 0.01
            && r.right() <= screen.x - MARGIN + 0.01
            && r.bottom() <= screen.y - MARGIN + 0.01
    }

    #[test]
    fn the_chip_sits_right_of_her_face_in_the_open() {
        let her = her_at(600.0, 400.0);
        let (side, r) = place_chips(&[CHIP], her, &[], SCREEN, Side::Right).unwrap();
        assert_eq!(side, Side::Right);
        let r = r[0];
        assert!(!r.overlaps(&her.body));
        // beside her face, close enough to read as hers
        assert!((r.center().y - her.face_y).abs() < 1.0);
        assert!(r.x - her.body.right() <= GAP + 0.01);
    }

    #[test]
    fn the_chip_never_covers_her_or_what_is_open_and_stays_on_screen() {
        // a crew card on the left, the rail and the cards at the top, a bubble and the dock
        let panel = Rect::new(12.0, 88.0, 340.0, 560.0);
        let avoid = [
            panel,
            Rect::new(360.0, 80.0, 560.0, 70.0),
            Rect::new(560.0, 300.0, 240.0, 44.0),
            Rect::new(12.0, 680.0, 700.0, 32.0),
        ];
        let mut placed = 0;
        for x in (0..=1280).step_by(20) {
            for y in (0..=720).step_by(20) {
                let her = her_at(x as f32, y as f32 - 35.0);
                for prefer in Side::ALL {
                    let Some((_, rects)) = place_chips(&[CHIP], her, &avoid, SCREEN, prefer)
                    else {
                        continue;
                    };
                    placed += 1;
                    let r = rects[0];
                    assert!(on_screen(r, SCREEN), "{r:?} off screen for her at {x},{y}");
                    assert!(!r.overlaps(&her.body), "{r:?} over her at {x},{y}");
                    for a in &avoid {
                        assert!(!r.overlaps(a), "{r:?} over {a:?} for her at {x},{y}");
                    }
                }
            }
        }
        assert!(placed > 1000, "it finds a place almost everywhere ({placed})");
    }

    #[test]
    fn at_the_right_edge_it_goes_left_and_keeps_its_side() {
        let her = her_at(1250.0, 400.0);
        let (side, _) = place_chips(&[CHIP], her, &[], SCREEN, Side::Right).unwrap();
        assert_eq!(side, Side::Left);
        // a step back into the open: still on the left (no hopping while she walks)
        let her = her_at(1100.0, 400.0);
        let (side, _) = place_chips(&[CHIP], her, &[], SCREEN, Side::Left).unwrap();
        assert_eq!(side, Side::Left);
    }

    #[test]
    fn a_bubble_beside_her_sends_it_to_the_other_side() {
        let her = her_at(600.0, 400.0);
        let bubble = Rect::new(625.0, 380.0, 240.0, 44.0);
        let (side, r) = place_chips(&[CHIP], her, &[bubble], SCREEN, Side::Right).unwrap();
        assert_eq!(side, Side::Left);
        assert!(!r[0].overlaps(&bubble));
    }

    #[test]
    fn several_chips_stack_tidily_in_a_column() {
        let her = her_at(600.0, 400.0);
        let sizes = [vec2(150.0, CHIP_H), vec2(110.0, CHIP_H), vec2(180.0, CHIP_H)];
        for prefer in Side::ALL {
            let (side, r) = place_chips(&sizes, her, &[], SCREEN, prefer).unwrap();
            assert_eq!(side, prefer);
            assert_eq!(r.len(), 3);
            for (i, a) in r.iter().enumerate() {
                assert!(!a.overlaps(&her.body));
                assert!(on_screen(*a, SCREEN));
                for b in &r[i + 1..] {
                    assert!(!a.overlaps(b), "{a:?} over {b:?}");
                }
            }
            // lined up on the side facing her
            match side {
                Side::Right => assert!(r.iter().all(|c| c.x == r[0].x)),
                Side::Left => assert!(r.iter().all(|c| c.right() == r[0].right())),
                _ => assert!(r.iter().all(|c| (c.center().x - r[0].center().x).abs() < 0.01)),
            }
        }
    }

    #[test]
    fn a_full_screen_panel_leaves_no_place() {
        let her = her_at(600.0, 400.0);
        let wide = Rect::new(0.0, 0.0, 1280.0, 720.0);
        assert!(place_chips(&[CHIP], her, &[wide], SCREEN, Side::Right).is_none());
    }
}
