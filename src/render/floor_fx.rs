//! Floor dressing: the life a floor gets from years of nights. Graphics only — nothing here
//! is furniture, nothing is clickable or blocks a path, and the static parts are baked into
//! the [`super::StaticLayer`] under everything else.
//!
//! - [`draw_floor_wear`] — a worn, lighter, matte path across the boards (door → counter,
//!   along the guests' side of the bar, up the aisle), from [`cafe_wear_paths`].
//! - [`draw_floor_marks`] — a few scuffs, heel marks and a ghost of a coffee ring.
//! - The sidewalk in front of the café: [`draw_sidewalk_static`] (kerb, the wall's shadow,
//!   the doorstep slab, snow drifts and a trodden track) in the static layer, and every frame
//!   [`draw_sidewalk_live`] (wet reflections of the door and the streetlamps, sky in the
//!   puddles, rain ripples, snow glitter) with [`sidewalk_lights`] for the light map.
//!
//! Static parts must be drawn after every floor tile (so no later tile paints over them)
//! and before the walls.

use std::f32::consts::TAU;

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::light::Light;
use super::season::SeasonLook;
use super::tiles::pavement_puddle;
use crate::map::TILE;

/// One worn path: a polyline in world px, its half width and how worn it is (0..1).
#[derive(Debug, Clone, PartialEq)]
pub struct WearPath {
    pub points: Vec<Vec2>,
    pub width: f32,
    pub strength: f32,
}

/// The café's worn paths: from the door to the guests' side of the counter and along it,
/// and a fainter one up the hall. `door` — the door's centre on its tile row (world px) and
/// which way is in from it (`-1.0` up, from a door in the front wall; `1.0` down, from the
/// door in the back wall facing the station), `counter` — `(x0, x1, front)` as
/// `scene_fx::counter_span` gives it (front = bottom of the counter row − 8 px).
pub fn cafe_wear_paths(
    door: Option<(Vec2, f32)>,
    counter: Option<(f32, f32, f32)>,
) -> Vec<WearPath> {
    let Some((d, inward)) = door else {
        return Vec::new();
    };
    let mut v = Vec::new();
    // towards the counter's end (or on into the hall)
    let reach = counter.map(|(x0, _, front)| {
        let lane = front + 8.0 - TILE - 0.45 * TILE;
        vec2(x0 - 0.8 * TILE, lane + 0.1 * TILE)
    });
    let side = reach.map_or(1.0, |r| if r.x < d.x { -1.0 } else { 1.0 });
    // in from the door: straight in out of the doorway, then bending towards the hall
    let step_in = d + vec2(0.15 * TILE * side, 1.5 * TILE * inward);
    let turn = d + vec2(2.4 * TILE * side, 3.6 * TILE * inward);
    let threshold = d - vec2(0.0, 0.4 * TILE * inward);
    match counter.zip(reach) {
        Some(((x0, x1, front), reach)) => {
            // the guests' lane along the counter (the row in front of it)
            let lane = front + 8.0 - TILE - 0.45 * TILE;
            v.push(WearPath {
                points: vec![threshold, step_in, turn, reach],
                width: 0.62 * TILE,
                strength: 1.0,
            });
            v.push(WearPath {
                points: vec![
                    reach,
                    vec2(x0 + 0.4 * TILE, lane),
                    vec2(x1 - 0.6 * TILE, lane),
                ],
                width: 0.5 * TILE,
                strength: 0.85,
            });
            // up the aisle between the tables (fainter)
            let aisle = vec2((turn.x + reach.x) * 0.5, lane - 0.2 * TILE);
            v.push(WearPath {
                points: vec![
                    aisle,
                    aisle + vec2(-0.6 * TILE, -3.0 * TILE),
                    aisle + vec2(-0.4 * TILE, -6.5 * TILE),
                ],
                width: 0.55 * TILE,
                strength: 0.45,
            });
        }
        None => v.push(WearPath {
            points: vec![
                threshold,
                step_in,
                turn,
                turn + vec2(4.0 * TILE * side, 2.0 * TILE * inward),
            ],
            width: 0.6 * TILE,
            strength: 0.9,
        }),
    }
    v
}

fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_squared();
    if l2 < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// How worn the floor is at world point `p` (0..1), with a little blotchy variation.
fn wear_at(p: Vec2, paths: &[WearPath]) -> f32 {
    let mut w: f32 = 0.0;
    for path in paths {
        let d = path
            .points
            .windows(2)
            .map(|s| dist_to_segment(p, s[0], s[1]))
            .fold(f32::MAX, f32::min);
        let k = d / path.width;
        w = w.max(path.strength * (-k * k).exp());
    }
    if w < 0.01 {
        return 0.0;
    }
    // blotches on a 16 px lattice: shared vertices get the same value, so it is seamless
    let (gx, gy) = ((p.x / 16.0).round() as i32, (p.y / 16.0).round() as i32);
    w * (0.72 + 0.28 * hash2(gx * 3 + 11, gy * 5 + 7))
}

/// The worn path on wooden floor tile `tile` (static layer, after every floor tile).
/// Lighter and duller where feet go: the varnish is gone, the wood greys a little.
pub fn draw_floor_wear(tile: Vec2, paths: &[WearPath]) {
    if paths.is_empty() {
        return;
    }
    const N: usize = 4;
    let p = tile * TILE;
    let s = TILE / N as f32;
    let worn = Color::from_hex(0xe2c7ab);
    let mut w = [[0.0f32; N + 1]; N + 1];
    let mut any = false;
    for (j, row) in w.iter_mut().enumerate() {
        for (i, v) in row.iter_mut().enumerate() {
            *v = wear_at(p + vec2(i as f32, j as f32) * s, paths);
            any |= *v > 0.01;
        }
    }
    if !any {
        return;
    }
    let col = |v: f32| alpha(worn, 0.3 * v);
    for j in 0..N {
        for i in 0..N {
            let (a, b, cc, d) = (w[j][i], w[j][i + 1], w[j + 1][i + 1], w[j + 1][i]);
            if a.max(b).max(cc).max(d) < 0.01 {
                continue;
            }
            let (x, y) = (p.x + i as f32 * s, p.y + j as f32 * s);
            quad(
                [
                    vec2(x, y),
                    vec2(x + s, y),
                    vec2(x + s, y + s),
                    vec2(x, y + s),
                ],
                [col(a), col(b), col(cc), col(d)],
            );
        }
    }
    // fine scratches along the walking direction where it is most worn
    let peak = w.iter().flatten().fold(0.0f32, |m, v| m.max(*v));
    if peak > 0.5 {
        let (tx, ty) = (tile.x as i32, tile.y as i32);
        for k in 0..3 {
            let x = p.x + 8.0 + hash2(tx * 7 + k, ty * 3) * (TILE - 24.0);
            let y = p.y + 6.0 + hash2(tx * 5, ty * 11 + k) * (TILE - 12.0);
            let len = 6.0 + hash2(tx + k, ty - k) * 8.0;
            let tilt = (hash2(k, tx + ty) - 0.5) * 3.0;
            draw_line(x, y, x + len, y + tilt, 0.6, alpha(worn, 0.16 * peak));
        }
    }
}

/// A few signs of life on wooden floor tile `tile` (static layer, after every floor tile):
/// a chair's scuff arc, a heel mark, rarely the ghost of a coffee ring. Deterministic,
/// faint, kept inside the tile.
pub fn draw_floor_marks(tile: Vec2) {
    let p = tile * TILE;
    let (tx, ty) = (tile.x as i32, tile.y as i32);
    let h = hash2(tx * 17 + 3, ty * 29 + 1);
    let scuff = Color::from_hex(0x2c1c1a);
    let at = |k: i32| {
        vec2(
            p.x + 14.0 + hash2(tx * 3 + k, ty * 7) * (TILE - 28.0),
            p.y + 12.0 + hash2(tx * 7, ty * 3 + k) * (TILE - 24.0),
        )
    };
    if h > 0.88 {
        // a chair dragged a little: a short shallow arc, doubled
        let c0 = at(1);
        let a0 = hash2(tx, ty) * TAU;
        arc(c0, 9.0, 4.0, a0, a0 + 1.1, 0.8, alpha(scuff, 0.16));
        arc(
            c0 + vec2(1.5, 2.5),
            9.0,
            4.0,
            a0,
            a0 + 0.9,
            0.7,
            alpha(scuff, 0.12),
        );
    } else if h > 0.8 {
        // a rubber heel mark
        let c0 = at(2);
        let d = vec2(5.0 + hash2(ty, tx) * 4.0, (hash2(tx, ty + 1) - 0.5) * 3.0);
        capsule(c0, c0 + d, 0.9, alpha(scuff, 0.2));
    } else if h < 0.025 {
        // the ghost of a coffee ring, long since mopped
        let c0 = at(3);
        arc(
            c0,
            5.5,
            3.4,
            0.0,
            TAU * 0.85,
            0.9,
            alpha(Color::from_hex(0x4a2c22), 0.2),
        );
    }
}

/// A coir doormat just inside the door (static layer): `door` = the door's x range, `y` =
/// the top of the door's tile row, `inward` which way is in (`-1.0` up: a door in the front
/// wall; `1.0` down: the door in the back wall). Bristly, worn in the middle, a faded plum
/// border.
pub fn draw_doormat(door: (f32, f32), y: f32, inward: f32) {
    let (a, b) = door;
    let (x, w) = (a + 6.0, b - a - 12.0);
    let h = 0.5 * TILE;
    let top = if inward < 0.0 {
        y - 0.62 * TILE
    } else {
        y + 1.12 * TILE
    };
    soft_shadow(x + w * 0.5, top + h * 0.6, w * 0.55, h * 0.6, 0.25);
    rrect_v(
        x,
        top,
        w,
        h,
        4.0,
        Color::from_hex(0x6b3f52),
        Color::from_hex(0x55304a),
    );
    let coir = Color::from_hex(0xb08a5a);
    rrect_v(
        x + 4.0,
        top + 4.0,
        w - 8.0,
        h - 8.0,
        3.0,
        coir,
        shade(coir, 0.82),
    );
    // bristle texture: short strokes in rows
    let mut k = 0;
    let mut yy = top + 7.0;
    while yy < top + h - 6.0 {
        let mut xx = x + 7.0 + if k % 2 == 0 { 0.0 } else { 2.5 };
        while xx < x + w - 7.0 {
            let v = hash2(xx as i32, yy as i32);
            draw_line(
                xx,
                yy,
                xx + 1.2,
                yy + 2.0,
                0.8,
                alpha(shade(coir, 0.6 + 0.3 * v), 0.6),
            );
            xx += 5.0;
        }
        yy += 4.0;
        k += 1;
    }
    // worn where everyone steps
    ellipse(
        x + w * 0.5,
        top + h * 0.55,
        w * 0.3,
        h * 0.25,
        alpha(Color::from_hex(0x7a5a3a), 0.35),
    );
    draw_line(
        x + 6.0,
        top + 1.5,
        x + w - 6.0,
        top + 1.5,
        1.0,
        alpha(c::LAVENDER_RIM, 0.25),
    );
}

/// Rubber mats behind the counter where the staff stand longest (static layer, over the
/// tiles): two short mats along `x0..x1`, `y` = the top of the row behind the counter.
pub fn draw_bar_mat(x0: f32, x1: f32, y: f32) {
    let len = (x1 - x0) * 0.22;
    if len < 0.8 * TILE {
        return;
    }
    let len = len.min(2.4 * TILE);
    let (top, h) = (y + 0.2 * TILE, 0.5 * TILE);
    let rubber = Color::from_hex(0x3a3452);
    for f in [0.3, 0.72] {
        let mx = x0 + (x1 - x0) * f - len * 0.5;
        rrect_v(
            mx,
            top,
            len,
            h,
            5.0,
            alpha(rubber, 0.55),
            alpha(shade(rubber, 0.8), 0.6),
        );
        // the drainage holes: a soft grid
        let mut yy = top + 7.0;
        while yy < top + h - 5.0 {
            let mut xx = mx + 8.0;
            while xx < mx + len - 6.0 {
                ellipse(xx, yy, 2.4, 1.4, alpha(c::NIGHT_0, 0.25));
                xx += 9.0;
            }
            yy += 8.0;
        }
        draw_line(
            mx + 5.0,
            top + 1.5,
            mx + len - 5.0,
            top + 1.5,
            1.0,
            alpha(c::LAVENDER_RIM, 0.2),
        );
    }
}

// ───────────────────────── the sidewalk ─────────────────────────

/// The sidewalk's streetlamps stand just off the bottom edge of the map: their x positions
/// (the door's column is left to the café's own warm light).
fn lamp_xs(r: Rect, door: Option<(f32, f32)>) -> Vec<f32> {
    let mut v = Vec::new();
    let mut x = r.x + 6.5 * TILE;
    while x < r.x + r.w - TILE {
        if !door.is_some_and(|(a, b)| x > a - 2.0 * TILE && x < b + 2.0 * TILE) {
            v.push(x);
        }
        x += 9.0 * TILE;
    }
    v
}

/// Warm pools on the sidewalk `r` (world rect of the pavement rows): the off-frame
/// streetlamps and the light spilling out of the door (`door` = its x range). `town` dims
/// the streetlamps (0 in a city blackout), `cafe` the door (0 = the café is dark).
pub fn sidewalk_lights(r: Rect, door: Option<(f32, f32)>, town: f32, cafe: f32) -> Vec<Light> {
    let mut v = Vec::new();
    if town > 0.01 {
        for x in lamp_xs(r, door) {
            v.push(
                Light::new(
                    vec2(x, r.y + r.h - 0.15 * TILE),
                    2.6 * TILE,
                    c::AMBER,
                    0.8 * town,
                )
                .flicker(0.02),
            );
        }
    }
    if let Some(d) = door {
        v.extend(door_light(d, r.y + 0.25 * TILE, cafe));
    }
    v
}

/// The warm pool the open door throws onto the sidewalk in front of it (`door` = its x range,
/// `y` = the pool's centre row, `cafe` = how lit the café is).
pub fn door_light(door: (f32, f32), y: f32, cafe: f32) -> Option<Light> {
    (cafe > 0.01).then(|| {
        Light::new(
            vec2((door.0 + door.1) * 0.5, y),
            1.9 * TILE,
            c::AMBER,
            0.55 * cafe,
        )
    })
}

/// The door in the back wall, out onto the station side's sidewalk (static layer): the worn
/// stone doorstep on the cobbles just above the wall (`wall_top` = the wall's top edge,
/// `door` = the door's x range) and, in snow, the swept wet patch in front of it. (The
/// sidewalk itself — cobbles, kerb, lamps — is the street's: `outside`.)
pub fn draw_doorstep_above(door: (f32, f32), wall_top: f32, look: &SeasonLook) {
    let (a, b) = door;
    let (x, w, y) = (a - 6.0, b - a + 12.0, wall_top - 13.0);
    // the wall's shadow at its foot, and the step's own
    rect_v(
        x - 10.0,
        wall_top - 10.0,
        w + 20.0,
        10.0,
        alpha(c::NIGHT_0, 0.0),
        alpha(c::NIGHT_0, 0.35),
    );
    rrect_v(
        x,
        y,
        w,
        12.0,
        3.0,
        Color::from_hex(0x6a6288),
        Color::from_hex(0x4e4770),
    );
    draw_line(
        x + 4.0,
        y + 1.5,
        x + w - 4.0,
        y + 1.5,
        1.0,
        alpha(c::LAVENDER_RIM, 0.4),
    );
    ellipse(
        x + w * 0.5,
        y + 6.0,
        w * 0.3,
        3.0,
        alpha(c::LAVENDER_RIM, 0.08),
    );
    let s = look.snow_cover;
    if s > 0.01 {
        ellipse(
            (a + b) * 0.5,
            y - 12.0,
            (b - a) * 0.55,
            9.0,
            alpha(SLUSH, 0.3 * s),
        );
    }
}

/// The door's light on the wet cobbles of the station side's sidewalk `r` (every frame,
/// before the people out there): a rippling column of warm streaks, brightest by the door at
/// the sidewalk's bottom edge (the wall). `wet` / `rain` / `cafe` as in [`draw_sidewalk_live`].
pub fn draw_door_reflection_above(
    r: Rect,
    door: (f32, f32),
    wet: f32,
    rain: f32,
    cafe: f32,
    look: &SeasonLook,
    t: f32,
) {
    let wet = (wet * (1.0 - look.snow_cover * 0.85)).clamp(0.0, 1.0);
    if wet <= 0.02 || cafe <= 0.01 {
        return;
    }
    let x = (door.0 + door.1) * 0.5;
    let (y0, y1) = (r.y + 0.15 * TILE, r.y + r.h - 0.1 * TILE);
    reflection_column(x, cafe, c::AMBER_DEEP, 977, (y0, y1), wet, rain, t);
}

/// One light's reflection on wet stones: broken horizontal dashes stacked from `ys.0` to
/// `ys.1` that ripple, wider and brighter towards `ys.1` (nearer the light), and the bright
/// smear there.
#[allow(clippy::too_many_arguments)]
fn reflection_column(
    x: f32,
    k: f32,
    col: Color,
    seed: u32,
    ys: (f32, f32),
    wet: f32,
    rain: f32,
    t: f32,
) {
    let ripple = 1.0 + rain.min(2.0);
    let (y0, y1) = ys;
    let n = 22;
    for i in 0..n {
        let f = i as f32 / (n - 1) as f32;
        let y = y0 + (y1 - y0) * f;
        // nearer the light (the bottom) the streak is wider and brighter
        let near = 0.35 + 0.65 * f;
        let wob = noise1(t * 1.6 * ripple + i as f32 * 0.7, seed + i as u32);
        let w = (6.0 + 12.0 * near) * (0.55 + 0.9 * wob);
        let dx = (noise1(t * 0.9 * ripple + i as f32, seed ^ 0x55) - 0.5) * 4.0 * ripple;
        let a = 0.42 * wet * k * near * (0.6 + 0.4 * wob);
        let thick = 0.7 + 0.8 * hash01(seed.wrapping_add(i as u32 * 3));
        capsule(
            vec2(x - w + dx, y),
            vec2(x + w + dx, y),
            thick,
            alpha(col, a),
        );
    }
    // the bright smear nearest the light (kept inside the sidewalk)
    radial(
        x,
        y1 - 0.3 * TILE,
        1.1 * TILE,
        0.26 * TILE,
        alpha(col, 0.14 * wet * k),
        alpha(col, 0.0),
    );
}

const SNOW: Color = Color::from_hex(0xcdc6ec);
const SNOW_BRIGHT: Color = Color::from_hex(0xe6e1fb);
const SLUSH: Color = Color::from_hex(0x6e6698);

/// The static part of the sidewalk `r` (static layer, after the pavement tiles): the café
/// wall's shadow along the top, a stone kerb along the bottom, the doorstep slab under
/// `door` (x range), and in snow: drifts against the wall and the kerb, a trodden slushy
/// track with footprints where the cobbles show through.
pub fn draw_sidewalk_static(r: Rect, door: Option<(f32, f32)>, look: &SeasonLook) {
    // the wall's shadow on the cobbles
    rect_v(
        r.x,
        r.y,
        r.w,
        0.32 * TILE,
        alpha(c::NIGHT_0, 0.55),
        alpha(c::NIGHT_0, 0.0),
    );
    // the doorstep: a worn stone slab
    if let Some((a, b)) = door {
        let (x, w, y) = (a - 6.0, b - a + 12.0, r.y + 2.0);
        rrect_v(
            x + 1.0,
            y + 3.0,
            w,
            14.0,
            3.0,
            alpha(c::NIGHT_0, 0.4),
            alpha(c::NIGHT_0, 0.0),
        );
        rrect_v(
            x,
            y,
            w,
            12.0,
            3.0,
            Color::from_hex(0x6a6288),
            Color::from_hex(0x4e4770),
        );
        draw_line(
            x + 4.0,
            y + 1.5,
            x + w - 4.0,
            y + 1.5,
            1.0,
            alpha(c::LAVENDER_RIM, 0.4),
        );
        ellipse(
            x + w * 0.5,
            y + 6.0,
            w * 0.3,
            3.0,
            alpha(c::LAVENDER_RIM, 0.08),
        );
    }
    // the kerb: a row of long stones with a lit edge, the gutter below
    let ky = r.y + r.h - 9.0;
    rect_v(
        r.x,
        ky + 7.0,
        r.w,
        4.0,
        Color::from_hex(0x1c1830),
        Color::from_hex(0x15121f),
    );
    let mut x = r.x;
    let mut k = 0;
    while x < r.x + r.w {
        let len = 40.0 + hash2(k, 77) * 30.0;
        let w = len.min(r.x + r.w - x);
        let col = mix(
            Color::from_hex(0x625a80),
            Color::from_hex(0x766d96),
            hash2(k, 5),
        );
        rrect_v(x + 0.8, ky, w - 1.6, 8.0, 2.0, col, shade(col, 0.7));
        draw_line(
            x + 3.0,
            ky + 1.2,
            x + w - 3.0,
            ky + 1.2,
            1.0,
            alpha(c::LAVENDER_RIM, 0.45),
        );
        x += len;
        k += 1;
    }
    let s = look.snow_cover;
    if s < 0.01 {
        return;
    }
    // the trodden track: slush along the middle, cobbles showing through, footprints
    let mid = r.y + r.h * 0.52;
    let mut x = r.x;
    let mut k = 0;
    while x < r.x + r.w {
        let wob = (hash2(k, 31) - 0.5) * 8.0;
        let rx = 22.0 + hash2(k, 13) * 12.0;
        ellipse(
            x.clamp(r.x + rx, r.x + r.w - rx),
            mid + wob,
            rx,
            11.0 + hash2(k, 3) * 4.0,
            alpha(SLUSH, 0.32 * s),
        );
        x += 18.0;
        k += 1;
    }
    let mut x = r.x + 10.0;
    let mut k = 0;
    while x < r.x + r.w - 10.0 {
        let y = mid + if k % 2 == 0 { -5.0 } else { 5.0 } + (hash2(k, 9) - 0.5) * 3.0;
        ellipse(x, y, 3.4, 2.0, alpha(Color::from_hex(0x4e4770), 0.35 * s));
        ellipse(
            x + 4.5,
            y,
            1.8,
            1.6,
            alpha(Color::from_hex(0x4e4770), 0.3 * s),
        );
        x += 15.0 + hash2(k, 21) * 5.0;
        k += 1;
    }
    // drifts: a soft bright bank against the wall and along the kerb
    for (y, up) in [(r.y + 3.0, false), (ky - 2.0, true)] {
        let mut x = r.x;
        let mut k = 0;
        while x < r.x + r.w {
            let rx = 14.0 + hash2(k, if up { 41 } else { 43 }) * 16.0;
            let ry = 5.0 + hash2(k, 47) * 4.0;
            ellipse_v(
                x.clamp(r.x + rx, r.x + r.w - rx),
                y + if up { -ry * 0.3 } else { ry * 0.3 },
                rx,
                ry,
                alpha(SNOW_BRIGHT, 0.85 * s),
                alpha(SNOW, 0.7 * s),
            );
            x += rx * 1.1;
            k += 1;
        }
    }
    // the doorstep was swept: a darker wet patch
    if let Some((a, b)) = door {
        ellipse(
            (a + b) * 0.5,
            r.y + 18.0,
            (b - a) * 0.55,
            9.0,
            alpha(SLUSH, 0.3 * s),
        );
    }
}

/// The live part of the sidewalk `r` (every frame, after the static layer, before the
/// people): wet reflections — long rippling streaks of the streetlamps and the door's
/// light on the cobbles, the night sky in the puddles with a warm glint, rain rings —
/// and in snow a glitter in the lamp pools. `wet` 0..1 (rain or a wet season), `rain` =
/// `Weather::intensity`, `town` = the streetlamps (0 = the town is dark), `cafe` = how lit
/// the café is (its door spill).
pub fn draw_sidewalk_live(
    r: Rect,
    door: Option<(f32, f32)>,
    wet: f32,
    rain: f32,
    town: f32,
    cafe: f32,
    look: &SeasonLook,
    t: f32,
) {
    let snow = look.snow_cover;
    let wet = (wet * (1.0 - snow * 0.85)).clamp(0.0, 1.0);
    let lamps = lamp_xs(r, door);
    if wet > 0.02 {
        // a faint sheen of the night sky over the wet stones
        rect_v(
            r.x,
            r.y + 0.3 * TILE,
            r.w,
            r.h - 0.45 * TILE,
            alpha(c::INDIGO_GLOW, 0.0),
            alpha(c::INDIGO_GLOW, 0.05 * wet),
        );
        // reflection streaks: broken horizontal dashes stacked into a column that ripples
        let mut sources: Vec<(f32, f32, Color, u32)> = lamps
            .iter()
            .enumerate()
            .filter(|_| town > 0.01)
            .map(|(i, x)| (*x, town, c::AMBER, i as u32 * 31 + 5))
            .collect();
        if let Some((a, b)) = door.filter(|_| cafe > 0.01) {
            sources.push(((a + b) * 0.5, cafe, c::AMBER_DEEP, 977));
        }
        let ys = (r.y + 0.3 * TILE, r.y + r.h - 0.15 * TILE);
        for (x, k, col, seed) in sources {
            reflection_column(x, k, col, seed, ys, wet, rain, t);
        }
    }
    // the puddles: sky, a glint, rings in the rain
    let (tx0, tx1) = (
        (r.x / TILE).floor() as i32,
        ((r.x + r.w) / TILE).ceil() as i32,
    );
    let (ty0, ty1) = (
        (r.y / TILE).floor() as i32,
        ((r.y + r.h) / TILE).ceil() as i32,
    );
    for ty in ty0..ty1 {
        for tx in tx0..tx1 {
            let Some((pc, w)) = pavement_puddle(tx, ty) else {
                continue;
            };
            if !r.contains(pc) {
                continue;
            }
            if snow > 0.5 {
                continue; // frozen over, under the snow
            }
            let lit = lamps
                .iter()
                .map(|x| (1.0 - (pc.x - x).abs() / (2.5 * TILE)).max(0.0))
                .fold(0.0f32, f32::max)
                * town;
            let sky = 0.35 + 0.65 * wet;
            ellipse_v(
                pc.x,
                pc.y,
                w * 0.85,
                5.0,
                alpha(c::INDIGO_SOFT, 0.1 * sky),
                alpha(c::VIOLET_SOFT, 0.04 * sky),
            );
            if lit > 0.01 {
                let wob = noise1(t * 2.0 + pc.x * 0.1, (tx * 7 + ty) as u32);
                capsule(
                    vec2(pc.x - w * 0.35, pc.y + 0.5),
                    vec2(pc.x + w * 0.35 * (0.6 + 0.4 * wob), pc.y + 0.5),
                    1.6,
                    alpha(c::AMBER, 0.35 * lit),
                );
            }
            if rain > 0.05 {
                let rings = if rain > 1.2 { 3 } else { 2 };
                for k in 0..rings {
                    let seed = (tx * 131 + ty * 17 + k * 7) as u32;
                    let period = 0.9 + 0.5 * hash01(seed);
                    let ph = (t / period + hash01(seed ^ 3)).fract();
                    let at =
                        pc + vec2((hash01(seed ^ 5) - 0.5) * w, (hash01(seed ^ 9) - 0.5) * 4.0);
                    let rad = 1.0 + ph * 7.0;
                    arc(
                        at,
                        rad,
                        rad * 0.45,
                        0.0,
                        TAU,
                        0.7,
                        alpha(c::LAVENDER_RIM, 0.35 * (1.0 - ph) * rain.min(1.0)),
                    );
                }
            }
        }
    }
    // snow: a slow glitter where the lamps fall
    if snow > 0.05 && town > 0.01 {
        for x in lamps {
            for k in 0..10u32 {
                let seed = (x as u32).wrapping_mul(13) + k;
                let p = vec2(
                    x + (hash01(seed) - 0.5) * 3.0 * TILE,
                    r.y + 0.4 * TILE + hash01(seed ^ 7) * (r.h - 0.7 * TILE),
                );
                let tw = (t * (0.7 + hash01(seed ^ 11)) + hash01(seed ^ 13) * TAU).sin();
                if tw > 0.6 {
                    let a = (tw - 0.6) / 0.4 * snow;
                    draw_circle(p.x, p.y, 0.9, alpha(WHITE, 0.8 * a));
                    glow(p.x, p.y, 3.0, alpha(c::AMBER, 0.25 * a));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wear_paths_follow_the_door_and_the_counter() {
        let door = vec2(2.0 * TILE, 15.5 * TILE);
        let paths = cafe_wear_paths(
            Some((door, -1.0)),
            Some((16.0 * TILE, 29.0 * TILE, 11.0 * TILE - 8.0)),
        );
        assert_eq!(paths.len(), 3);
        // worn right inside the door and in front of the counter, not in the far corner
        assert!(wear_at(door + vec2(0.0, -TILE), &paths) > 0.5);
        assert!(wear_at(vec2(20.0 * TILE, 9.5 * TILE), &paths) > 0.4);
        assert!(wear_at(vec2(27.0 * TILE, 1.5 * TILE), &paths) < 0.01);
        assert!(cafe_wear_paths(None, None).is_empty());
        // the door in the back wall (0.3.11): worn right inside it (below), on to the counter
        let door = vec2(23.0 * TILE, 0.5 * TILE);
        let paths = cafe_wear_paths(
            Some((door, 1.0)),
            Some((16.0 * TILE, 28.0 * TILE, 13.0 * TILE - 8.0)),
        );
        assert!(wear_at(door + vec2(0.0, TILE), &paths) > 0.5);
        assert!(wear_at(vec2(20.0 * TILE, 11.5 * TILE), &paths) > 0.4);
        assert!(wear_at(vec2(2.0 * TILE, 14.5 * TILE), &paths) < 0.01);
    }

    #[test]
    fn sidewalk_lamps_keep_clear_of_the_door() {
        let r = Rect::new(0.0, 16.0 * TILE, 30.0 * TILE, 2.0 * TILE);
        let door = Some((TILE, 3.0 * TILE));
        let xs = lamp_xs(r, door);
        assert!(!xs.is_empty());
        assert!(xs.iter().all(|x| *x > 5.0 * TILE));
        assert_eq!(sidewalk_lights(r, door, 0.0, 0.0).len(), 0);
        assert_eq!(sidewalk_lights(r, door, 1.0, 1.0).len(), xs.len() + 1);
    }
}
