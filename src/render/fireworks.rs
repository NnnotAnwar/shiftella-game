//! Fireworks over the town (a special night's `visuals.fireworks`: Silvestr's midnight), seen
//! over the tracks in the outside band and as coloured light in the café's windows.
//!
//! Stateless like the rest of the outside: a function of the show's strength (from the game
//! clock, [`show`]) and `t`. A burst is a rocket's short climb, a flash and a ring of sparks
//! that slow, sink and fade; bursts come in time slots, more of them the stronger the show.
//! Calm motion (`ui::motion`): no bursts and no flashes — a still glow over the roofs with a
//! few fixed sparkles, and a steady tint in the windows ([`window_tint`]).
//!
//! Cost: at full strength about five bursts at once, each a glow and ~30 sparks (two dots
//! and a short line each; a big one, one in four, ~40). Each burst's flash comes with a soft,
//! far-off bang ([`bangs`], `screens::game::sound`).

use std::f32::consts::TAU;

use macroquad::prelude::*;

use super::draw::*;
use super::outside::bands;
use crate::map::TILE;

/// The colours of the sparks (gold, green, rose, sky, lavender-white).
const COLOURS: [Color; 5] = [
    Color::new(1.0, 0.8, 0.36, 1.0),
    Color::new(0.5, 0.92, 0.64, 1.0),
    Color::new(1.0, 0.5, 0.7, 1.0),
    Color::new(0.52, 0.84, 1.0, 1.0),
    Color::new(0.93, 0.89, 1.0, 1.0),
];

/// Seconds between two possible bursts.
const SLOT: f32 = 0.42;
/// A rocket's climb before it bursts, seconds.
const CLIMB: f32 = 0.55;
/// The sparks' life after the burst, seconds.
const SPARKS: f32 = 1.7;

/// How strong the show is at `rel` game minutes from the fireworks' time (fractional): an
/// early rocket now and then in the last twenty minutes before, the full show for ten minutes
/// after, tailing off over the next fifteen. 0..1.
pub fn show(rel: f32) -> f32 {
    if !(-20.0..25.0).contains(&rel) {
        0.0
    } else if rel < 0.0 {
        // early ones: few, a little more as midnight nears
        0.12 + 0.18 * (1.0 + rel / 20.0)
    } else if rel < 10.0 {
        1.0
    } else {
        let k = 1.0 - (rel - 10.0) / 15.0;
        k * k
    }
}

fn slot_hash(k: i64, i: u32) -> f32 {
    hash01((k as u32).wrapping_mul(2_654_435_761) ^ i.wrapping_mul(97))
}

/// When slot `k`'s rocket goes up, if it fires at this strength (seconds of `t`).
fn launch(k: i64, strength: f32) -> Option<f32> {
    (slot_hash(k, 1) <= strength * 0.92).then(|| k as f32 * SLOT + slot_hash(k, 2) * SLOT * 0.8)
}

/// How much bigger slot `k`'s burst is: most 1, about one in four a big one.
fn scale(k: i64) -> f32 {
    if slot_hash(k, 6) > 0.74 { 1.4 } else { 1.0 }
}

/// One burst of slot `k`, if it fires: (sky point, colour, seconds since it was launched).
fn burst(k: i64, strength: f32, t: f32, sky: Rect) -> Option<(Vec2, Color, f32)> {
    let h = |i: u32| slot_hash(k, i);
    let age = t - launch(k, strength)?;
    if !(0.0..CLIMB + SPARKS).contains(&age) {
        return None;
    }
    let at = vec2(
        sky.x + (0.04 + 0.92 * h(3)) * sky.w,
        sky.y + (0.15 + 0.5 * h(4)) * sky.h,
    );
    let col = COLOURS[(h(5) * COLOURS.len() as f32) as usize % COLOURS.len()];
    Some((at, col, age))
}

/// The bursts alive at `t` (newest last).
fn bursts(strength: f32, t: f32, sky: Rect) -> Vec<(Vec2, Color, f32, i64)> {
    if strength <= 0.0 || !t.is_finite() {
        return Vec::new();
    }
    let now = (t / SLOT).floor() as i64;
    let back = ((CLIMB + SPARKS) / SLOT).ceil() as i64 + 1;
    (now - back..=now)
        .filter_map(|k| burst(k, strength, t, sky).map(|(p, c, a)| (p, c, a, k)))
        .collect()
}

/// The bursts that go off (their flash) after `t0` up to `t1`, for their sound: how loud each
/// is (a big one louder). Empty with no show or after a jump in time (a pause); calm motion's
/// still show keeps the sound.
pub fn bangs(strength: f32, t0: f32, t1: f32) -> Vec<f32> {
    if strength <= 0.01 || !(t0.is_finite() && t1.is_finite()) || !(0.0..0.5).contains(&(t1 - t0)) {
        return Vec::new();
    }
    let first = ((t0 - CLIMB) / SLOT).floor() as i64 - 1;
    let last = ((t1 - CLIMB) / SLOT).ceil() as i64;
    (first..=last)
        .filter(|&k| launch(k, strength).is_some_and(|l| l + CLIMB > t0 && l + CLIMB <= t1))
        .map(|k| if scale(k) > 1.0 { 1.0 } else { 0.7 })
        .collect()
}

/// Where the fireworks burst in the outside band `street`: from what the camera shows of it
/// (`view_top`, the world y just under the HUD's top cards and the waiting strip) down to the
/// pavement — the sky over the far roofs when the camera looks up there, else low over the
/// platform and the street, where the town's own rockets go up (the café's usual view shows
/// little of the sky).
pub fn sky_rect(street: Rect, view_top: f32) -> Rect {
    let b = bands(street);
    let bottom = b.sidewalk.0 + 0.4 * (b.sidewalk.1 - b.sidewalk.0);
    let top = view_top.clamp(b.far.0, bottom - 2.4 * TILE);
    Rect::new(street.x, top, street.w, bottom - top)
}

/// The fireworks over the town in `sky` ([`sky_rect`]; draw after the outside band and
/// before the café's walls). `strength` from [`show`].
pub fn draw_fireworks(sky: Rect, strength: f32, t: f32) {
    if strength <= 0.01 {
        return;
    }
    if crate::ui::motion::calm() {
        draw_still(sky, strength);
        return;
    }
    for (at, col, age, k) in bursts(strength, t, sky) {
        let seed = k as u32;
        if age < CLIMB {
            // the rocket: a spark climbing from the roofs, a short fading tail
            let p = age / CLIMB;
            let ease = 1.0 - (1.0 - p) * (1.0 - p);
            let from = vec2(
                at.x + (hash01(seed ^ 7) - 0.5) * 0.6 * TILE,
                sky.y + sky.h + 0.1 * TILE,
            );
            let y = from.y + (at.y - from.y) * ease;
            let x = from.x + (at.x - from.x) * ease;
            let tail = 0.6 * TILE * (1.0 - p * 0.5);
            line(
                x,
                y,
                x - (at.x - from.x) * 0.04,
                y + tail,
                2.6,
                alpha(col, 0.45),
            );
            ellipse(x, y, 4.2, 4.2, alpha(mix(col, WHITE, 0.6), 0.95));
            continue;
        }
        let s = (age - CLIMB) / SPARKS;
        let fade = (1.0 - s).max(0.0);
        let big = scale(k);
        // the flash, then the soft cloud of light
        let flash = (1.0 - s * 4.0).max(0.0);
        glow(
            at.x,
            at.y,
            (1.8 + 2.2 * s.min(0.6)) * big * TILE,
            alpha(col, 0.34 * fade + 0.5 * flash),
        );
        // the ring of sparks: fast out, slowing, sinking, fading
        let n = ((24.0 + hash01(seed ^ 11) * 10.0) * big) as u32;
        let reach = (2.3 + 1.3 * hash01(seed ^ 13)) * big * TILE;
        let out = 1.0 - (1.0 - s.min(1.0)).powi(3);
        let sink = 0.6 * TILE * s * s;
        for i in 0..n {
            let a = TAU * (i as f32 + 0.3 * hash01(seed ^ i)) / n as f32;
            let r = reach * out * (0.85 + 0.15 * hash01(seed.wrapping_add(i * 3)));
            let p = at + vec2(a.cos() * r, a.sin() * r * 0.9 + sink);
            // a short trail back towards the centre while they fly fast
            if s < 0.5 {
                let back = at + vec2(a.cos() * r * 0.82, a.sin() * r * 0.74 + sink * 0.8);
                line(back.x, back.y, p.x, p.y, 2.6, alpha(col, 0.4 * fade));
            }
            // a few twinkle as they die
            let twinkle = if s > 0.55 && hash01(seed ^ (i * 5)) > 0.6 {
                0.5 + 0.5 * (t * 23.0 + i as f32).sin()
            } else {
                1.0
            };
            let a = fade * twinkle;
            ellipse(p.x, p.y, 9.0, 9.0, alpha(col, 0.22 * a));
            ellipse(p.x, p.y, 4.4, 4.4, alpha(mix(col, WHITE, 0.4), a));
        }
    }
}

/// Calm motion: a still, soft glow of colour over the roofs and a few sparkles that hold.
fn draw_still(sky: Rect, strength: f32) {
    let k = strength.clamp(0.0, 1.0);
    for i in 0..5u32 {
        let at = vec2(
            sky.x + (0.1 + 0.8 * hash01(i * 31 + 3)) * sky.w,
            sky.y + (0.25 + 0.35 * hash01(i * 17 + 5)) * sky.h,
        );
        let col = COLOURS[i as usize % COLOURS.len()];
        glow(at.x, at.y, 2.4 * TILE, alpha(col, 0.26 * k));
        for j in 0..9u32 {
            let a = TAU * j as f32 / 9.0 + hash01(i * 7 + j);
            let r = (0.6 + 0.9 * hash01(i * 13 + j * 3)) * TILE;
            let (x, y) = (at.x + a.cos() * r, at.y + a.sin() * r * 0.9);
            ellipse(x, y, 6.0, 6.0, alpha(col, 0.2 * k));
            ellipse(x, y, 3.0, 3.0, alpha(mix(col, WHITE, 0.4), 0.8 * k));
        }
    }
}

/// The colour the fireworks cast into the café's windows now, and how strong (0..1): the
/// sum of the live bursts' flashes, tinted by the brightest. Calm motion: a steady, soft
/// mix of the colours (no flicker).
pub fn window_tint(sky: Rect, strength: f32, t: f32) -> (Color, f32) {
    if strength <= 0.01 {
        return (WHITE, 0.0);
    }
    if crate::ui::motion::calm() {
        return (Color::new(0.86, 0.72, 0.95, 1.0), 0.25 * strength);
    }
    let mut best = (WHITE, 0.0f32);
    let mut sum = 0.0f32;
    for (_, col, age, _) in bursts(strength, t, sky) {
        if age < CLIMB {
            continue;
        }
        let s = (age - CLIMB) / SPARKS;
        let v = (1.0 - s).max(0.0).powi(2) * 0.5 + (1.0 - s * 4.0).max(0.0) * 0.5;
        sum += v;
        if v > best.1 {
            best = (col, v);
        }
    }
    (best.0, sum.min(1.0))
}

/// The platform side lit by the fireworks (`col`, `k` from [`window_tint`]): a soft wash of
/// their colour over the tracks, the platform and the wet street — what the café's camera
/// sees most of the outside band.
pub fn draw_street_fireworks(street: Rect, col: Color, k: f32) {
    if k <= 0.01 {
        return;
    }
    let r = street;
    let b = bands(r);
    let top = b.far.0 + (b.far.1 - b.far.0) * 0.3;
    rect_v(
        r.x,
        top,
        r.w,
        b.far.1 - top,
        alpha(col, 0.0),
        alpha(col, 0.16 * k),
    );
    rect_v(
        r.x,
        b.far.1,
        r.w,
        r.y + r.h - b.far.1,
        alpha(col, 0.14 * k),
        alpha(col, 0.05 * k),
    );
}

/// The panes of `glass` lit by the fireworks outside (`col`, `k` from [`window_tint`]).
pub fn draw_window_fireworks(glass: Rect, col: Color, k: f32) {
    if k <= 0.01 {
        return;
    }
    let g = glass;
    rect_v(
        g.x,
        g.y,
        g.w,
        g.h,
        alpha(mix(col, WHITE, 0.2), 0.42 * k),
        alpha(col, 0.18 * k),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_show_peaks_after_midnight_and_is_over_half_an_hour_later() {
        assert_eq!(show(-30.0), 0.0);
        assert!(
            show(-10.0) > 0.0 && show(-10.0) < 0.5,
            "a few early rockets"
        );
        assert_eq!(show(0.0), 1.0);
        assert_eq!(show(9.5), 1.0);
        assert!(show(15.0) < 1.0 && show(15.0) > 0.0);
        assert_eq!(show(25.0), 0.0);
    }

    #[test]
    fn a_full_show_always_has_bursts_in_the_sky() {
        let sky = Rect::new(0.0, 0.0, 1200.0, 150.0);
        for i in 0..400 {
            let t = i as f32 * 0.137;
            let live = bursts(1.0, t, sky);
            assert!(!live.is_empty(), "nothing at t = {t}");
            for (p, _, _, _) in live {
                assert!(sky.contains(p), "{p:?} outside the sky");
            }
        }
        assert!(bursts(0.0, 3.0, sky).is_empty());
    }

    #[test]
    fn every_burst_bangs_once_as_it_flashes() {
        // frame by frame over a minute of the full show: one bang per burst that flashed
        let dt = 1.0 / 60.0;
        let mut heard = 0;
        let mut t = 0.0f32;
        while t < 60.0 {
            heard += bangs(1.0, t, t + dt).len();
            t += dt;
        }
        let flashed = (0..((60.0 / SLOT) as i64))
            .filter_map(|k| launch(k, 1.0))
            .filter(|l| (0.0..60.0 - CLIMB).contains(l) && *l + CLIMB > 0.0)
            .count();
        assert!(heard.abs_diff(flashed) <= 2, "{heard} vs {flashed}");
        assert!(heard > 60, "a full show is busy: {heard}");
        // a pause or a jump in time is silent, and so is no show
        assert!(bangs(1.0, 3.0, 10.0).is_empty());
        assert!(bangs(0.0, 3.0, 3.1).is_empty());
    }
}
