//! The weather, felt inside the café: what the guests bring in with them and what the
//! night does to the windows. Graphics only — stateless, a function of the arguments and `t`
//! (the trail of wet footprints and who came in when live in the game screen,
//! `screens::game::indoor_weather`).
//!
//! - People: [`draw_footprint`] (a wet or slushy shoe print on the boards),
//!   [`draw_furled_umbrella`] (closed, dripping — in hand or leaning by the chair),
//!   [`draw_open_umbrella`] (out on the platform side in the rain), [`draw_snow_dusting`]
//!   (snow on the shoulders and the head that melts away).
//! - Windows: [`draw_window_mist`] (condensation late in a full house),
//!   [`draw_window_flash`] (the panes lit by lightning), [`draw_window_fog`] (milky glass).
//! - The outside band: [`draw_fog_haze`] (soft drifting haze, halos round the streetlamps),
//!   [`draw_street_flash`] (a storm's flash over the platform side).
//! - Pure helpers (tested): [`lightning`] — the storm's flash schedule, [`window_mist`] — how
//!   misted the glass is.
//!
//! Cost: a handful of small shapes per person / pane / lamp; no full-screen pass (the flash
//! is the outside band's rect and the panes, the hall gets it through the windows' light).
//! The street's haze and flash are drawn over the outside band after its weather, apart from
//! the pavement layer. Calm motion (`ui::motion`): no lightning, drops and fog banks hold still.

use std::f32::consts::{PI, TAU};

use macroquad::prelude::*;

use super::draw::*;
use super::look::{Facing, Pose};
use super::outside::{bands, lamp_xs};
use crate::map::TILE;

/// Calm motion (Settings → Accessibility): drops, runs and fog banks hold still at their
/// rest place (they still show) — the time stands at 0.
fn still(t: f32) -> f32 {
    if crate::ui::motion::calm() { 0.0 } else { t }
}

/// The brightest a lightning flash gets (0..1). Kept soft: a flash lifts the windows and the
/// platform side, it never whites out the screen.
pub const FLASH_PEAK: f32 = 0.55;

/// One schedule window of the storm (seconds): at most one flash (a double flicker) in each.
const FLASH_WINDOW: f32 = 9.0;
/// Share of the windows that get a flash (≈ one every 20 s).
const FLASH_CHANCE: f32 = 0.45;

/// The storm's lightning at real time `t` (seconds): 0 most of the time, up to
/// [`FLASH_PEAK`] for a few tenths of a second — a bright flicker and a smaller echo.
/// Deterministic in `t`; `strength` (0..1) scales it (0 = no storm).
pub fn lightning(t: f32, strength: f32) -> f32 {
    if strength <= 0.0 || !t.is_finite() || t < 0.0 {
        return 0.0;
    }
    let i = (t / FLASH_WINDOW).floor();
    let mut v = 0.0f32;
    // the flash may spill a little into the next window: look at this one and the last
    for w in [i - 1.0, i] {
        if w < 0.0 {
            continue;
        }
        let k = w as u32;
        if hash01(k.wrapping_mul(7) + 3) > FLASH_CHANCE {
            continue;
        }
        let at = w * FLASH_WINDOW + 0.5 + hash01(k.wrapping_mul(13) + 5) * (FLASH_WINDOW - 2.0);
        let d = t - at;
        // the first strike: a fast rise and a quick fade
        let pulse = |d: f32, len: f32| -> f32 {
            if d < 0.0 {
                0.0
            } else if d < 0.05 {
                d / 0.05
            } else {
                (1.0 - (d - 0.05) / len).max(0.0).powi(2)
            }
        };
        let echo = 0.55 + 0.3 * hash01(k.wrapping_mul(17) + 9);
        v = v.max(pulse(d, 0.28)).max(echo * pulse(d - 0.22, 0.4));
    }
    (v * FLASH_PEAK * strength.min(1.0)).min(FLASH_PEAK)
}

/// How misted the windows are (0..1): late in the night (`progress` 0 = 22:00 … 1 = 06:00)
/// with the house full (`fullness` = guests / places), more on a cold or wet night.
pub fn window_mist(progress: f32, fullness: f32, cold: bool, wet: bool) -> f32 {
    let s = |a: f32, b: f32, x: f32| {
        let k = ((x - a) / (b - a)).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    let late = s(0.3, 0.6, progress);
    let crowd = s(0.4, 0.8, fullness);
    let air = if cold {
        1.0
    } else if wet {
        0.85
    } else {
        0.6
    };
    (late * crowd * air).clamp(0.0, 1.0)
}

/// A shoe print on the floor at `p` (world px), heading `dir` (unit, the way she walked),
/// `k` how wet (0..1, fades as it dries); `snow` — slush instead of water.
pub fn draw_footprint(p: Vec2, dir: Vec2, k: f32, snow: bool) {
    if k <= 0.01 {
        return;
    }
    let dir = if dir.length_squared() > 1e-4 {
        dir.normalize()
    } else {
        vec2(0.0, 1.0)
    };
    // seen from above, squashed a little by the oblique view
    let rot = dir.y.atan2(dir.x).to_degrees();
    let toe = p + vec2(dir.x * 2.6, dir.y * 1.9);
    let heel = p - vec2(dir.x * 2.8, dir.y * 2.0);
    let (body, edge) = if snow {
        (
            Color::new(0.9, 0.92, 1.0, 0.42 * k),
            Color::new(0.55, 0.55, 0.72, 0.22 * k),
        )
    } else {
        (
            Color::new(0.08, 0.07, 0.14, 0.32 * k),
            Color::new(0.72, 0.78, 1.0, 0.16 * k),
        )
    };
    draw_ellipse(toe.x, toe.y, 2.7, 1.7, rot, body);
    draw_ellipse(heel.x, heel.y, 1.9, 1.4, rot, body);
    // a wet glint (water) / a grey rim (slush) on the far side
    draw_ellipse(toe.x - 0.5, toe.y - 0.5, 1.2, 0.7, rot, edge);
}

/// The colour of a guest's umbrella from a seed (muted, the café's palette).
pub fn umbrella_color(seed: u32) -> Color {
    const COLS: [u32; 7] = [
        0x4f46e5, 0x2f3a5c, 0x7c3aed, 0x3f6b6b, 0x8a3b4a, 0x2a2838, 0x5b6f9a,
    ];
    Color::from_hex(COLS[(hash(seed) % COLS.len() as u32) as usize])
}

/// A closed umbrella from its handle (`top`, world px) down to its tip on the floor (`tip`),
/// `col` its canopy; `drip` (0..1) water still running off it — drops fall off the tip into
/// a small puddle.
pub fn draw_furled_umbrella(top: Vec2, tip: Vec2, col: Color, drip: f32, t: f32, seed: u32) {
    let t = still(t);
    let axis = tip - top;
    let len = axis.length().max(1.0);
    let u = axis / len;
    let n = vec2(-u.y, u.x);
    // the puddle under the tip
    if drip > 0.02 {
        ellipse(
            tip.x,
            tip.y + 0.8,
            5.0 + 2.0 * drip,
            1.8 + 0.6 * drip,
            Color::new(0.55, 0.62, 0.95, 0.22 * drip),
        );
    }
    // shaft
    line(
        top.x,
        top.y,
        tip.x,
        tip.y,
        1.4,
        Color::new(0.2, 0.18, 0.26, 0.95),
    );
    // the folded canopy: a slim spindle round the lower two thirds
    let a = top + axis * 0.28;
    let b = tip - axis * 0.1;
    let mid = top + axis * 0.62;
    let w = 3.4;
    let pts = [a, mid + n * w, b, mid - n * w * 0.8];
    poly(&pts, shade(col, 0.85));
    poly(&[a, mid + n * w, b], col);
    // the strap
    let s = top + axis * 0.5;
    line(
        s.x - n.x * 2.6,
        s.y - n.y * 2.6,
        s.x + n.x * 2.6,
        s.y + n.y * 2.6,
        1.0,
        tint_light(col, 0.35),
    );
    // the J of the handle
    let h = top - u * 1.0;
    arc(
        h + n * 2.4,
        2.6,
        2.6,
        PI,
        TAU,
        1.8,
        Color::new(0.36, 0.24, 0.18, 1.0),
    );
    // drops
    if drip > 0.02 {
        let rate = 0.7 + 0.4 * hash01(seed);
        let ph = ((t * rate + hash01(seed + 1)) * 1.0).fract();
        let y = tip.y + ph * 5.0;
        ellipse(
            tip.x,
            y,
            0.8,
            1.1,
            Color::new(0.8, 0.86, 1.0, 0.75 * drip * (1.0 - ph * 0.6)),
        );
        // a bead on the canopy's lower end
        ellipse(
            b.x + n.x * 1.4,
            b.y,
            0.8,
            0.9,
            Color::new(0.9, 0.93, 1.0, 0.6 * drip),
        );
    }
}

/// An open umbrella over a person walking in the rain outside. `head` — the top of the head
/// (world px, see `render::emote_anchor`), `hand` where the shaft is held.
pub fn draw_open_umbrella(head: Vec2, hand: Vec2, col: Color, t: f32, seed: u32) {
    let t = still(t);
    let c = head + vec2(0.0, -7.0);
    let rx = 19.0;
    let ry = 9.0;
    // shaft from the hand up to the canopy's centre
    line(
        hand.x,
        hand.y,
        c.x,
        c.y,
        1.1,
        Color::new(0.2, 0.18, 0.26, 0.95),
    );
    // the canopy: a half dome, lit from the top
    let mut pts = Vec::with_capacity(12);
    for i in 0..=10 {
        let a = PI + PI * i as f32 / 10.0;
        pts.push(c + vec2(a.cos() * rx, a.sin() * ry * 1.6));
    }
    poly_v(&pts, tint_light(col, 0.18), shade(col, 0.8));
    // scalloped rim
    for i in 0..4 {
        let x0 = c.x - rx + (i as f32 + 0.5) * rx * 0.5;
        ellipse(x0, c.y, rx * 0.26, 1.6, shade(col, 0.7));
    }
    // ribs
    for i in 1..4 {
        let x = c.x - rx + i as f32 * rx * 0.5;
        line(
            c.x,
            c.y - ry * 1.55,
            x,
            c.y,
            0.6,
            alpha(tint_light(col, 0.4), 0.5),
        );
    }
    ellipse(
        c.x,
        c.y - ry * 1.6,
        1.2,
        1.2,
        Color::new(0.2, 0.18, 0.26, 1.0),
    );
    // drops running off the rim
    for i in 0..2u32 {
        let ph = (t * 1.3 + hash01(seed + i * 5)).fract();
        let x = c.x + if i == 0 { -rx + 1.0 } else { rx - 1.0 };
        ellipse(
            x,
            c.y + 1.0 + ph * 7.0,
            0.7,
            1.0,
            Color::new(0.82, 0.86, 1.0, 0.7 * (1.0 - ph)),
        );
    }
}

/// Snow on a person who just came in out of the snow: on the shoulders and the top of the
/// head (hat or hair), `amount` 0..1 (melts away). `feet`, `facing`, `pose` and `height` as
/// the person is drawn (`render::PersonPose`, `PersonLook::height`); `bob` the walk's bob.
pub fn draw_snow_dusting(
    feet: Vec2,
    facing: Facing,
    pose: Pose,
    height: f32,
    bob: f32,
    amount: f32,
    seed: u32,
) {
    if amount <= 0.02 {
        return;
    }
    let side = matches!(facing, Facing::Left | Facing::Right);
    let s = if facing == Facing::Left { -1.0 } else { 1.0 };
    let k = height;
    let p = |x: f32, y: f32| feet + vec2(x * s, -y) * k;
    // the person's rig (see `person.rs`): hips, shoulders, head
    let hip = match (pose == Pose::Sit, facing) {
        (true, Facing::Up) => 18.0,
        (true, Facing::Down) => 30.0,
        (true, _) => 22.0,
        _ => 24.0,
    } + bob;
    let sh = hip + 25.0;
    let head = sh + 15.0;
    let snow = Color::new(0.95, 0.96, 1.0, 0.92 * amount);
    let shade_c = Color::new(0.7, 0.72, 0.9, 0.7 * amount);
    // shoulders: soft caps at each end of the shoulder line
    let half = if side { 6.5 } else { 10.0 };
    for (i, x) in [-half, half].into_iter().enumerate() {
        if side && i == 0 {
            continue;
        }
        let c = p(x * 0.85, sh + 1.0);
        let w = (4.2 + 1.4 * hash01(seed + i as u32)) * k * amount.sqrt();
        ellipse(c.x, c.y + 0.6, w, 1.8 * k, shade_c);
        ellipse(c.x, c.y, w * 0.9, 1.6 * k, snow);
    }
    // the top of the head
    let top = p(0.0, head + 12.5);
    let w = (6.5 + 1.5 * hash01(seed + 7)) * k * amount.sqrt();
    ellipse(top.x, top.y + 0.8, w, 2.2 * k, shade_c);
    ellipse(top.x, top.y, w * 0.85, 1.9 * k, snow);
    // a few flakes still caught on the coat
    for i in 0..3u32 {
        let x = (hash01(seed + 11 + i) - 0.5) * if side { 10.0 } else { 18.0 };
        let y = sh - 4.0 - hash01(seed + 17 + i) * 14.0;
        let c = p(x, y);
        ellipse(c.x, c.y, 0.9 * k, 0.9 * k, alpha(snow, 0.8 * amount));
    }
}

/// Condensation on a pane (`glass` — `window_glass_rect`), `k` 0..1: a soft mist rising from
/// the bottom, beads gathering under it and a couple of runs down the glass.
pub fn draw_window_mist(glass: Rect, k: f32, t: f32) {
    let t = still(t);
    if k <= 0.01 {
        return;
    }
    let g = glass;
    let seed = (g.x as i32 as u32).wrapping_mul(2_246_822_519) ^ (g.y as i32 as u32);
    let h = g.h * (0.45 + 0.45 * k);
    let mist = Color::new(0.86, 0.85, 0.96, 1.0);
    rect_v(
        g.x,
        g.y + g.h - h,
        g.w,
        h,
        alpha(mist, 0.0),
        alpha(mist, 0.32 * k),
    );
    // beads
    let n = (8.0 * k) as u32;
    for i in 0..n {
        let x = g.x + 1.5 + hash01(seed.wrapping_add(i * 3)) * (g.w - 3.0);
        let y = g.y + g.h - 1.0 - hash01(seed.wrapping_add(i * 3 + 1)) * h * 0.8;
        ellipse(x, y, 0.7, 0.8, alpha(WHITE, 0.45 * k));
    }
    // a slow run now and then (it only starts once the glass is properly misted)
    if k > 0.4 {
        let i = hash(seed) % 2;
        let x = g.x + 2.0 + hash01(seed.wrapping_add(31 + i)) * (g.w - 4.0);
        let ph = ((t * 0.05) + hash01(seed.wrapping_add(41))).fract();
        let y0 = g.y + g.h - h;
        let y = y0 + ph * h;
        line(
            x,
            y0,
            x,
            y,
            0.9,
            alpha(Color::new(0.35, 0.35, 0.6, 1.0), 0.35 * k),
        );
        ellipse(x, y, 0.9, 1.1, alpha(WHITE, 0.55 * k));
    }
}

/// The panes lit up by lightning (`flash` from [`lightning`]).
pub fn draw_window_flash(glass: Rect, flash: f32) {
    if flash <= 0.01 {
        return;
    }
    let g = glass;
    rect_v(
        g.x,
        g.y,
        g.w,
        g.h,
        Color::new(0.88, 0.9, 1.0, 0.85 * flash),
        Color::new(0.7, 0.74, 1.0, 0.55 * flash),
    );
}

/// Fog against the glass: the panes go milky (`k` 0..1).
pub fn draw_window_fog(glass: Rect, k: f32) {
    if k <= 0.01 {
        return;
    }
    let g = glass;
    let c = Color::new(0.62, 0.58, 0.82, 1.0);
    rect_v(g.x, g.y, g.w, g.h, alpha(c, 0.45 * k), alpha(c, 0.28 * k));
}

/// The fog on the platform side (`street` — the outside band's world rect), `k` 0..1: soft
/// banks drifting slowly along the street and the platform, and a halo round every lamp.
pub fn draw_fog_haze(street: Rect, k: f32, t: f32) {
    let t = still(t);
    if k <= 0.01 {
        return;
    }
    let r = street;
    let b = bands(r);
    let haze = Color::new(0.62, 0.57, 0.84, 1.0);
    // a low bank over the far side and the tracks, thinning upwards
    rect_v(
        r.x,
        b.far.1 - 1.6 * TILE,
        r.w,
        b.tracks.1 - b.far.1 + 1.6 * TILE,
        alpha(haze, 0.0),
        alpha(haze, 0.4 * k),
    );
    rect_v(
        r.x,
        b.platform.0,
        r.w,
        b.sidewalk.1 - b.platform.0,
        alpha(haze, 0.36 * k),
        alpha(haze, 0.22 * k),
    );
    // drifting banks (big soft ellipses, slow)
    let n = (r.w / (6.0 * TILE)).ceil() as u32 + 1;
    for i in 0..n {
        let speed = 6.0 + 4.0 * hash01(i * 3 + 1);
        let span = r.w + 8.0 * TILE;
        let x = r.x - 4.0 * TILE + (hash01(i * 3) * span + t * speed).rem_euclid(span);
        let lane = [b.tracks.0, b.platform.0, b.street.0 + 0.4 * TILE][(i % 3) as usize];
        let rx = (2.6 + 1.4 * hash01(i * 3 + 2)) * TILE;
        radial(
            x,
            lane,
            rx,
            0.8 * TILE,
            alpha(haze, 0.3 * k),
            alpha(haze, 0.0),
        );
    }
    // halos round the streetlamps (amber) and the platform lights (cool)
    let amber = Color::new(1.0, 0.77, 0.42, 1.0);
    for x in lamp_xs(r) {
        let head = vec2(x, b.sidewalk.0 + 0.5 * TILE - 2.0 * TILE);
        radial(
            head.x,
            head.y,
            1.5 * TILE,
            1.2 * TILE,
            alpha(amber, 0.36 * k),
            alpha(amber, 0.0),
        );
        // the lamp's cone made visible in the fog
        quad(
            [
                head + vec2(-3.0, 4.0),
                head + vec2(3.0, 4.0),
                head + vec2(0.9 * TILE, 2.0 * TILE),
                head + vec2(-0.9 * TILE, 2.0 * TILE),
            ],
            [
                alpha(amber, 0.24 * k),
                alpha(amber, 0.24 * k),
                alpha(amber, 0.0),
                alpha(amber, 0.0),
            ],
        );
    }
    let cool = Color::new(0.62, 0.66, 1.0, 1.0);
    let mut x = r.x + 3.0 * TILE;
    while x < r.x + r.w {
        radial(
            x,
            b.platform.0 + 0.1 * TILE,
            0.9 * TILE,
            0.55 * TILE,
            alpha(cool, 0.24 * k),
            alpha(cool, 0.0),
        );
        x += 5.0 * TILE;
    }
}

/// A lightning flash over the platform side: the sky and the wet street go cold white for
/// an instant (`flash` from [`lightning`]).
pub fn draw_street_flash(street: Rect, flash: f32) {
    if flash <= 0.01 {
        return;
    }
    let r = street;
    let b = bands(r);
    rect_v(
        r.x,
        r.y,
        r.w,
        b.far.1 - r.y,
        Color::new(0.8, 0.82, 1.0, 0.55 * flash),
        Color::new(0.7, 0.72, 1.0, 0.25 * flash),
    );
    rect_v(
        r.x,
        b.far.1,
        r.w,
        r.y + r.h - b.far.1,
        Color::new(0.72, 0.75, 1.0, 0.18 * flash),
        Color::new(0.72, 0.75, 1.0, 0.1 * flash),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lightning_is_rare_soft_and_deterministic() {
        let dt = 1.0 / 60.0;
        let (mut lit, mut flashes, mut peak) = (0u32, 0u32, 0.0f32);
        let mut was = false;
        let n = (600.0 / dt) as u32;
        for i in 0..n {
            let v = lightning(i as f32 * dt, 1.0);
            assert_eq!(v, lightning(i as f32 * dt, 1.0));
            peak = peak.max(v);
            let on = v > 0.05;
            if on {
                lit += 1;
            }
            if on && !was {
                flashes += 1;
            }
            was = on;
        }
        // ten minutes of storm: a flash every 15–40 s (each with an echo), lit < 4 % of frames
        assert!((15..=100).contains(&flashes), "{flashes} flickers");
        assert!((lit as f32) < n as f32 * 0.04, "{lit} of {n} frames lit");
        assert!(peak <= FLASH_PEAK + 1e-6 && peak > 0.3, "peak {peak}");
        // no storm, no flash
        assert!((0..1000).all(|i| lightning(i as f32 * 0.37, 0.0) == 0.0));
    }

    #[test]
    fn calm_motion_holds_the_drops_still() {
        crate::ui::motion::set_calm(true);
        let calm = (
            still(12.5),
            crate::ui::motion::amount() * lightning(12.5, 1.0),
        );
        crate::ui::motion::set_calm(false);
        assert_eq!(calm, (0.0, 0.0));
        assert_eq!(still(12.5), 12.5);
    }

    #[test]
    fn the_windows_mist_late_in_a_full_house() {
        // early, or a half-empty café: clear glass
        assert_eq!(window_mist(0.2, 1.0, true, false), 0.0);
        assert_eq!(window_mist(0.9, 0.3, true, false), 0.0);
        // late and full: misted, more on a cold night than a clear one
        let cold = window_mist(0.8, 1.0, true, false);
        let clear = window_mist(0.8, 1.0, false, false);
        assert!(cold > 0.9 && clear < cold && clear > 0.4);
        // it grows with the night and the crowd
        assert!(window_mist(0.55, 0.9, true, false) < window_mist(0.7, 0.9, true, false));
        assert!(window_mist(0.8, 0.7, true, false) < window_mist(0.8, 0.9, true, false));
    }
}
