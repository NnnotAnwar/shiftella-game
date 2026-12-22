//! Low-level render "brushes": gradient shapes via `draw_mesh`,
//! soft shadows and glows, colour helpers, deterministic noise.
//!
//! Every shape is convex and drawn as a triangle fan from its centre, so
//! a translucent colour lies evenly (no double blending).

use std::cell::RefCell;
use std::f32::consts::TAU;

use macroquad::models::{Mesh, Vertex, draw_mesh};
use macroquad::prelude::*;

// ───────────────────────── colour ─────────────────────────

/// Linear blend of two colours (alpha included).
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Multiply the brightness (alpha unchanged).
pub fn shade(c: Color, k: f32) -> Color {
    Color::new(
        (c.r * k).min(1.0),
        (c.g * k).min(1.0),
        (c.b * k).min(1.0),
        c.a,
    )
}

/// The same colour with another alpha.
pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Lighten towards white by `t`.
pub fn tint_light(c: Color, t: f32) -> Color {
    mix(c, Color::new(1.0, 1.0, 1.0, c.a), t)
}

/// Desaturate by `t` (0 = as is, 1 = grey).
pub fn desaturate(c: Color, t: f32) -> Color {
    let l = c.r * 0.3 + c.g * 0.59 + c.b * 0.11;
    mix(c, Color::new(l, l, l, c.a), t)
}

// ───────────────────────── noise ─────────────────────────

/// Fast integer hash (a splitmix / murmur finaliser variant).
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Hash → a number 0..1.
pub fn hash01(x: u32) -> f32 {
    (hash(x) & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// Hash of two numbers (e.g. tile coordinates) → 0..1.
pub fn hash2(x: i32, y: i32) -> f32 {
    hash01((x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663))
}

/// Smooth 1-D noise 0..1 (value noise with smoothstep).
pub fn noise1(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = hash01(seed.wrapping_add(i as i32 as u32));
    let b = hash01(seed.wrapping_add(i as i32 as u32).wrapping_add(1));
    let s = f * f * (3.0 - 2.0 * f);
    a + (b - a) * s
}

// ─────────────────────── mesh brushes ───────────────────────

thread_local! {
    static SCRATCH: RefCell<Mesh> = RefCell::new(Mesh {
        vertices: Vec::with_capacity(256),
        indices: Vec::with_capacity(512),
        texture: None,
    });
    static POINTS: RefCell<Vec<Vec2>> = RefCell::new(Vec::with_capacity(128));
}

thread_local! {
    /// While [`record`] runs: the brushes' meshes go here instead of to the screen.
    static RECORDING: RefCell<Option<Vec<Mesh>>> = const { RefCell::new(None) };
}

/// Size limits of one recorded mesh: below macroquad's per-draw-call capacities (also its
/// defaults, 10000 vertices / 5000 indices), so a replayed mesh is never clamped.
const REC_VERTICES: usize = 4000;
const REC_INDICES: usize = 4800;

/// Draws a brush mesh, or appends it to the recording.
fn submit(m: &Mesh) {
    let recorded = RECORDING.with(|r| {
        let mut r = r.borrow_mut();
        let Some(chunks) = r.as_mut() else {
            return false;
        };
        let full = chunks.last().is_none_or(|c| {
            c.vertices.len() + m.vertices.len() > REC_VERTICES
                || c.indices.len() + m.indices.len() > REC_INDICES
        });
        if full {
            chunks.push(Mesh {
                vertices: Vec::with_capacity(REC_VERTICES),
                indices: Vec::with_capacity(REC_INDICES),
                texture: None,
            });
        }
        let c = chunks.last_mut().expect("pushed above");
        let base = c.vertices.len() as u16;
        c.vertices.extend_from_slice(&m.vertices);
        c.indices.extend(m.indices.iter().map(|i| i + base));
        true
    });
    if !recorded {
        crate::profile::count(crate::profile::Counter::BrushVerts, m.vertices.len() as u64);
        draw_mesh(m);
    }
}

/// Records what `f` paints with this module's brushes (and [`line`]) as a few big meshes
/// instead of drawing it. Drawing them with `draw_mesh`, in order, gives exactly the same
/// triangles, colours and order as running `f` — for static scenery that is built from
/// thousands of little shapes every frame (the cobbles behind the café). Only for code that
/// uses nothing but these brushes (no textures, no macroquad shapes).
pub fn record(f: impl FnOnce()) -> Vec<Mesh> {
    let outer = RECORDING.with(|r| r.borrow_mut().replace(Vec::new()));
    // (a recording is replayed at any zoom: always in full detail)
    let detail = DETAIL.with(|d| d.replace(f32::INFINITY));
    f();
    DETAIL.with(|d| d.set(detail));
    let out = RECORDING.with(|r| std::mem::replace(&mut *r.borrow_mut(), outer));
    out.unwrap_or_default()
}

/// A line `thickness` wide: the very vertices of macroquad's `draw_line`, but recordable
/// (see [`record`]).
pub fn line(x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let (nx, ny) = (-dy, dx);
    let tlen = (nx * nx + ny * ny).sqrt() / (thickness * 0.5);
    if tlen < f32::EPSILON {
        return;
    }
    let (tx, ty) = (nx / tlen, ny / tlen);
    SCRATCH.with(|m| {
        let mut m = m.borrow_mut();
        m.vertices.clear();
        m.indices.clear();
        m.vertices.extend_from_slice(&[
            Vertex::new(x1 + tx, y1 + ty, 0., 0., 0., color),
            Vertex::new(x1 - tx, y1 - ty, 0., 0., 0., color),
            Vertex::new(x2 + tx, y2 + ty, 0., 0., 0., color),
            Vertex::new(x2 - tx, y2 - ty, 0., 0., 0., color),
        ]);
        m.indices.extend_from_slice(&[0, 1, 2, 2, 1, 3]);
        submit(&m);
    });
}

fn vtx(p: Vec2, c: Color) -> Vertex {
    Vertex::new(p.x, p.y, 0.0, 0.0, 0.0, c)
}

/// A vertex with its colour already in bytes (what [`vtx`] makes of a `Color`).
fn vtx_bytes(p: Vec2, c: [u8; 4]) -> Vertex {
    Vertex {
        position: vec3(p.x, p.y, 0.0),
        uv: Vec2::ZERO,
        color: c,
        normal: Vec4::ZERO,
    }
}

/// The fan's triangles: (centre, rim i, rim i + 1), the last one closing on rim 0.
fn fan_indices(indices: &mut Vec<u16>, n: u16) {
    for i in 1..n {
        indices.extend_from_slice(&[0, i, i + 1]);
    }
    indices.extend_from_slice(&[0, n, 1]);
}

/// Triangle fan: centre `center` + outline `rim`, each point coloured by `color_at`.
fn fan(center: Vec2, rim: &[Vec2], color_at: impl Fn(Vec2, bool) -> Color) {
    if rim.len() < 3 {
        return;
    }
    SCRATCH.with(|m| {
        let mut m = m.borrow_mut();
        m.vertices.clear();
        m.indices.clear();
        m.vertices.push(vtx(center, color_at(center, true)));
        for &p in rim {
            m.vertices.push(vtx(p, color_at(p, false)));
        }
        fan_indices(&mut m.indices, rim.len() as u16);
        submit(&m);
    });
}

/// [`fan`] in one colour: the colour converted once, not per vertex (most shapes — every
/// snowflake, eye and button — are one colour; the same vertices).
fn fan_solid(center: Vec2, rim: &[Vec2], c: Color) {
    if rim.len() < 3 {
        return;
    }
    let c: [u8; 4] = c.into();
    SCRATCH.with(|m| {
        let mut m = m.borrow_mut();
        m.vertices.clear();
        m.indices.clear();
        m.vertices.push(vtx_bytes(center, c));
        m.vertices.extend(rim.iter().map(|&p| vtx_bytes(p, c)));
        fan_indices(&mut m.indices, rim.len() as u16);
        submit(&m);
    });
}

/// [`fan`] with a vertical gradient (`top` at `y0`, `bottom` at `y1`); one colour when
/// both ends are the same.
fn fan_v(center: Vec2, rim: &[Vec2], y0: f32, y1: f32, top: Color, bottom: Color) {
    if top == bottom {
        fan_solid(center, rim, top);
    } else {
        fan(center, rim, vgrad(y0, y1, top, bottom));
    }
}

/// Fan with a vertical gradient for star-shaped (not necessarily convex) shapes.
pub fn fan_pub(center: Vec2, rim: &[Vec2], y0: f32, y1: f32, top: Color, bottom: Color) {
    fan_v(center, rim, y0, y1, top, bottom);
}

thread_local! {
    /// `(cos, sin)` of `i / n × τ` for `i` in `0..n`, by `n` (the brushes' circles and
    /// ellipses: the very values `a.cos()`, `a.sin()` gave, computed once).
    static UNIT: RefCell<Vec<Vec<(f32, f32)>>> = const { RefCell::new(Vec::new()) };
    /// `(cos, sin)` of the rounded-rect corners' points (see [`push_rrect`]), by the
    /// steps per corner (index `steps - 1`).
    static RRECT_CORNERS: [Vec<[(f32, f32); RRECT_STEPS + 1]>; RRECT_STEPS] =
        std::array::from_fn(|k| rrect_corner_table(k + 1));
    /// Screen pixels per world unit while the world is drawn ([`set_detail_scale`]).
    static DETAIL: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::INFINITY) };
}

/// The four corners' `(cos, sin)` in `steps` steps (only the first `steps + 1` entries of
/// each are used).
fn rrect_corner_table(steps: usize) -> Vec<[(f32, f32); RRECT_STEPS + 1]> {
    [-90.0_f32, 0.0, 90.0, 180.0]
        .into_iter()
        .map(|start| {
            let mut t = [(0.0, 0.0); RRECT_STEPS + 1];
            for (i, cs) in t.iter_mut().enumerate().take(steps + 1) {
                let a = (start + 90.0 * i as f32 / steps as f32).to_radians();
                *cs = (a.cos(), a.sin());
            }
            t
        })
        .collect()
}

/// How finely small round shapes are cut while the world is drawn: `px_per_unit` screen
/// pixels per world unit (`f32::INFINITY`, the default, = always the full detail; set it
/// back after the world). A circle a few pixels across gets the segments it needs to stay
/// within a fraction of a pixel of the full one — the same picture, a fraction of the
/// vertices (snowflakes, dust motes, garland bulbs, buttons and eyes at the overview zoom).
/// Shapes that are larger on screen are cut exactly as before.
pub fn set_detail_scale(px_per_unit: f32) {
    DETAIL.with(|d| d.set(px_per_unit));
}

/// Segments for an arc of `sweep` radians and world radius `r`, at most `full`: as few as
/// keep the polygon within `tol` screen pixels of the true arc (see [`set_detail_scale`]),
/// never fewer than `min`.
fn lod_segments(r: f32, sweep: f32, full: usize, min: usize, tol: f32) -> usize {
    let k = DETAIL.with(|d| d.get());
    if !k.is_finite() {
        return full;
    }
    let px = r * k;
    if px <= tol {
        return min.min(full);
    }
    // a chord over angle θ strays r·(1 − cos θ/2) from the arc
    let theta = 2.0 * (1.0 - tol / px).acos();
    let n = (sweep / theta).ceil();
    if !n.is_finite() || n >= full as f32 {
        return full;
    }
    (n as usize).clamp(min.min(full), full)
}

/// Pixels a small shape's outline may stray from the full one (sub-pixel: the MSAA
/// coverage of an edge barely moves).
const LOD_TOL: f32 = 0.1;
/// Radial gradients fade to nothing at the rim: their outline may stray a little more.
const LOD_TOL_RADIAL: f32 = 0.3;
/// Radial gradients at least this large on screen (px) keep every segment: their colour
/// is interpolated across the triangles, and the lamp pools must not shift a shade.
const LOD_RADIAL_MAX_PX: f32 = 24.0;

/// Runs `f` with the unit circle in `n` steps (see `UNIT`).
fn with_unit<R>(n: usize, f: impl FnOnce(&[(f32, f32)]) -> R) -> R {
    UNIT.with(|u| {
        let mut u = u.borrow_mut();
        if u.len() <= n {
            u.resize_with(n + 1, Vec::new);
        }
        if u[n].len() != n {
            u[n] = (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * TAU;
                    (a.cos(), a.sin())
                })
                .collect();
        }
        f(&u[n])
    })
}

const RRECT_STEPS: usize = 5;

fn with_points<R>(f: impl FnOnce(&mut Vec<Vec2>) -> R) -> R {
    POINTS.with(|p| {
        let mut p = p.borrow_mut();
        p.clear();
        f(&mut p)
    })
}

fn push_rrect(pts: &mut Vec<Vec2>, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let corners = [
        vec2(x + w - r, y + r),
        vec2(x + w - r, y + h - r),
        vec2(x + r, y + h - r),
        vec2(x + r, y + r),
    ];
    let steps = lod_segments(r, std::f32::consts::FRAC_PI_2, RRECT_STEPS, 1, LOD_TOL);
    RRECT_CORNERS.with(|t| {
        for (c, unit) in corners.into_iter().zip(&t[steps - 1]) {
            if r <= 0.01 {
                pts.push(c);
                continue;
            }
            for &(cos, sin) in &unit[..=steps] {
                pts.push(c + vec2(cos, sin) * r);
            }
        }
    });
}

fn push_ellipse(pts: &mut Vec<Vec2>, c: Vec2, rx: f32, ry: f32, segs: usize) {
    with_unit(segs, |unit| {
        for &(cos, sin) in unit {
            pts.push(c + vec2(cos * rx, sin * ry));
        }
    });
}

fn segs_for(r: f32) -> usize {
    ((r * 0.9) as usize).clamp(14, 40)
}

/// Vertical gradient over y: `top` at `y0`, `bottom` at `y1`.
fn vgrad(y0: f32, y1: f32, top: Color, bottom: Color) -> impl Fn(Vec2, bool) -> Color {
    let span = (y1 - y0).max(0.001);
    move |p: Vec2, _| mix(top, bottom, (p.y - y0) / span)
}

/// Rounded rectangle in one colour.
pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
    rrect_v(x, y, w, h, r, c, c);
}

/// Rounded rectangle with a vertical gradient.
pub fn rrect_v(x: f32, y: f32, w: f32, h: f32, r: f32, top: Color, bottom: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    with_points(|pts| {
        push_rrect(pts, x, y, w, h, r);
        fan_v(vec2(x + w / 2.0, y + h / 2.0), pts, y, y + h, top, bottom);
    });
}

/// Rectangle with only the TOP corners rounded (bust shoulders, signs).
pub fn rrect_top(x: f32, y: f32, w: f32, h: f32, r: f32, top: Color, bottom: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = r.min(w / 2.0).min(h).max(0.0);
    with_points(|pts| {
        const STEPS: usize = 8;
        for i in 0..=STEPS {
            let a = (180.0 + 90.0 * i as f32 / STEPS as f32).to_radians();
            pts.push(vec2(x + r, y + r) + vec2(a.cos(), a.sin()) * r);
        }
        for i in 0..=STEPS {
            let a = (270.0 + 90.0 * i as f32 / STEPS as f32).to_radians();
            pts.push(vec2(x + w - r, y + r) + vec2(a.cos(), a.sin()) * r);
        }
        pts.push(vec2(x + w, y + h));
        pts.push(vec2(x, y + h));
        fan_v(vec2(x + w / 2.0, y + h * 0.5), pts, y, y + h, top, bottom);
    });
}

/// Rounded rectangle with a horizontal gradient (left → right).
pub fn rrect_h(x: f32, y: f32, w: f32, h: f32, r: f32, left: Color, right: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    with_points(|pts| {
        push_rrect(pts, x, y, w, h, r);
        let span = w.max(0.001);
        fan(vec2(x + w / 2.0, y + h / 2.0), pts, |p, _| {
            mix(left, right, (p.x - x) / span)
        });
    });
}

/// Ellipse in one colour.
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32, c: Color) {
    ellipse_v(cx, cy, rx, ry, c, c);
}

/// Ellipse with a vertical gradient.
pub fn ellipse_v(cx: f32, cy: f32, rx: f32, ry: f32, top: Color, bottom: Color) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    with_points(|pts| {
        let segs = lod_segments(rx.max(ry), TAU, segs_for(rx.max(ry)), 6, LOD_TOL);
        push_ellipse(pts, vec2(cx, cy), rx, ry, segs);
        fan_v(vec2(cx, cy), pts, cy - ry, cy + ry, top, bottom);
    });
}

/// Radial gradient: `inner` in the centre → `outer` at the ellipse's edge.
/// Three rings with a smoothstep falloff — looks like a soft pool, not a cone.
pub fn radial(cx: f32, cy: f32, rx: f32, ry: f32, inner: Color, outer: Color) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    let full = segs_for(rx.max(ry)).max(24);
    let r = rx.max(ry);
    let segs = if r * DETAIL.with(|d| d.get()) < LOD_RADIAL_MAX_PX {
        lod_segments(r, TAU, full, 8, LOD_TOL_RADIAL)
    } else {
        full
    };
    let rings = [0.0_f32, 0.35, 0.7, 1.0];
    SCRATCH.with(|m| {
        let mut m = m.borrow_mut();
        m.vertices.clear();
        m.indices.clear();
        m.vertices.push(vtx(vec2(cx, cy), inner));
        with_unit(segs, |unit| {
            for &k in &rings[1..] {
                // smoothstep(1→0): a soft falloff to the edge
                let s = 1.0 - k;
                let w = s * s * (3.0 - 2.0 * s);
                // (one colour a ring: converted once)
                let col: [u8; 4] = mix(outer, inner, w).into();
                m.vertices.extend(unit.iter().map(|&(cos, sin)| {
                    vtx_bytes(vec2(cx + cos * rx * k, cy + sin * ry * k), col)
                }));
            }
        });
        let s = segs as u16;
        fan_indices(&mut m.indices, s);
        for ring in 0..2u16 {
            let a0 = 1 + ring * s;
            let b0 = a0 + s;
            for i in 0..s {
                let j = if i + 1 == s { 0 } else { i + 1 };
                m.indices
                    .extend_from_slice(&[a0 + i, b0 + i, b0 + j, a0 + i, b0 + j, a0 + j]);
            }
        }
        submit(&m);
    });
}

/// A soft glow of the given colour (centre `c`, transparent edge).
pub fn glow(cx: f32, cy: f32, r: f32, c: Color) {
    radial(cx, cy, r, r, c, alpha(c, 0.0));
}

/// A soft elliptical shadow on the floor.
pub fn soft_shadow(cx: f32, cy: f32, rx: f32, ry: f32, strength: f32) {
    radial(
        cx,
        cy,
        rx,
        ry,
        Color::new(0.03, 0.02, 0.08, strength),
        Color::new(0.03, 0.02, 0.08, 0.0),
    );
}

/// A quad with a colour per vertex (clockwise or counter-clockwise).
pub fn quad(p: [Vec2; 4], c: [Color; 4]) {
    SCRATCH.with(|m| {
        let mut m = m.borrow_mut();
        m.vertices.clear();
        m.indices.clear();
        for i in 0..4 {
            m.vertices.push(vtx(p[i], c[i]));
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        submit(&m);
    });
}

/// Rectangle with a vertical gradient (no rounding, cheap).
pub fn rect_v(x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
    quad(
        [
            vec2(x, y),
            vec2(x + w, y),
            vec2(x + w, y + h),
            vec2(x, y + h),
        ],
        [top, top, bottom, bottom],
    );
}

/// Rectangle with a horizontal gradient.
pub fn rect_h(x: f32, y: f32, w: f32, h: f32, left: Color, right: Color) {
    quad(
        [
            vec2(x, y),
            vec2(x + w, y),
            vec2(x + w, y + h),
            vec2(x, y + h),
        ],
        [left, right, right, left],
    );
}

/// A "capsule" — a segment with round ends (arms, legs, handles).
pub fn capsule(a: Vec2, b: Vec2, r: f32, c: Color) {
    let d = b - a;
    let len = d.length();
    if len < 0.01 {
        draw_circle(a.x, a.y, r, c);
        return;
    }
    let n = vec2(-d.y, d.x) / len * r;
    // Drawn as one convex shape so the transparency doesn't double.
    with_points(|pts| {
        let ang = n.y.atan2(n.x);
        let half = lod_segments(r, std::f32::consts::PI, 8, 2, LOD_TOL);
        for i in 0..=half {
            let t = ang + std::f32::consts::PI * i as f32 / half as f32;
            pts.push(a + vec2(t.cos(), t.sin()) * r);
        }
        for i in 0..=half {
            let t = ang + std::f32::consts::PI + std::f32::consts::PI * i as f32 / half as f32;
            pts.push(b + vec2(t.cos(), t.sin()) * r);
        }
        fan_solid((a + b) / 2.0, pts, c);
    });
}

/// Convex polygon in one colour.
pub fn poly(points: &[Vec2], c: Color) {
    if points.len() < 3 {
        return;
    }
    let center = points.iter().copied().sum::<Vec2>() / points.len() as f32;
    fan_solid(center, points, c);
}

/// Convex polygon with a vertical gradient.
pub fn poly_v(points: &[Vec2], top: Color, bottom: Color) {
    if points.len() < 3 {
        return;
    }
    let (mut y0, mut y1) = (f32::MAX, f32::MIN);
    for p in points {
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
    }
    let center = points.iter().copied().sum::<Vec2>() / points.len() as f32;
    fan_v(center, points, y0, y1, top, bottom);
}

/// An arc stroke (smiles, eyebrows, selection rings).
pub fn arc(c: Vec2, rx: f32, ry: f32, a0: f32, a1: f32, thick: f32, col: Color) {
    let steps = (((a1 - a0).abs() * rx.max(ry) / 3.0) as usize).clamp(4, 40);
    let mut prev = c + vec2(a0.cos() * rx, a0.sin() * ry);
    for i in 1..=steps {
        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
        let p = c + vec2(a.cos() * rx, a.sin() * ry);
        draw_line(prev.x, prev.y, p.x, p.y, thick, col);
        prev = p;
    }
}

/// A soft line: a wide translucent stroke + a thin core (neon glow).
pub fn glow_line(a: Vec2, b: Vec2, thick: f32, c: Color) {
    draw_line(a.x, a.y, b.x, b.y, thick * 3.0, alpha(c, c.a * 0.18));
    draw_line(a.x, a.y, b.x, b.y, thick * 1.8, alpha(c, c.a * 0.35));
    draw_line(a.x, a.y, b.x, b.y, thick, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_keeps_every_triangle_in_order_within_the_chunk_limits() {
        // 600 little stones and lines: more than one chunk
        let meshes = record(|| {
            for i in 0..600 {
                let x = i as f32 * 16.0;
                rrect_v(x, 0.0, 14.0, 9.2, 3.0, WHITE, BLACK);
                line(x, 2.0, x + 10.0, 2.0, 1.0, WHITE);
            }
        });
        assert!(meshes.len() > 1, "split into chunks");
        let (mut v, mut i) = (0, 0);
        for m in &meshes {
            assert!(m.vertices.len() <= REC_VERTICES && m.indices.len() <= REC_INDICES);
            assert!(m.indices.iter().all(|&k| (k as usize) < m.vertices.len()));
            assert!(m.texture.is_none());
            v += m.vertices.len();
            i += m.indices.len();
        }
        // a stone: centre + 24 rim points, 24 triangles; a line: a quad
        assert_eq!(v, 600 * (25 + 4));
        assert_eq!(i, 600 * (24 * 3 + 6));
        // the first stone's centre is the first vertex, the first line follows the stone
        let first = &meshes[0];
        assert_eq!(first.vertices[0].position.x, 7.0);
        assert_eq!(first.indices[72..78], [25, 26, 27, 27, 26, 28]);
        // recording is over: nothing is left switched on
        assert!(RECORDING.with(|r| r.borrow().is_none()));
    }

    #[test]
    fn small_shapes_lose_segments_only_below_a_few_pixels() {
        // full detail by default (static layers, recordings, menus, faces)
        assert_eq!(lod_segments(1.0, TAU, 14, 6, LOD_TOL), 14);
        set_detail_scale(0.6);
        // a snowflake (1 unit ≈ 0.6 px) and a dust mote's glow: a handful of segments
        assert_eq!(lod_segments(1.0, TAU, 14, 6, LOD_TOL), 6);
        assert!(lod_segments(4.0, TAU, 24, 8, LOD_TOL_RADIAL) < 24);
        // within `tol` of the true circle at every size it cuts
        for r in [2.0_f32, 5.0, 9.0, 15.0] {
            let n = lod_segments(r, TAU, 40, 6, LOD_TOL);
            let stray = r * 0.6 * (1.0 - (std::f32::consts::PI / n as f32).cos());
            assert!(stray <= LOD_TOL + 1e-4, "r {r}: {n} segments stray {stray}");
        }
        // large shapes keep every segment
        assert_eq!(lod_segments(200.0, TAU, 40, 6, LOD_TOL), 40);
        set_detail_scale(f32::INFINITY);
        assert_eq!(lod_segments(1.0, TAU, 14, 6, LOD_TOL), 14);
    }

    #[test]
    fn the_tables_give_the_very_points_the_formulas_gave() {
        let mut pts = Vec::new();
        push_rrect(&mut pts, 3.0, 4.0, 40.0, 20.0, 6.0);
        let mut want = Vec::new();
        for (c, start) in [
            (vec2(37.0, 10.0), -90.0_f32),
            (vec2(37.0, 18.0), 0.0),
            (vec2(9.0, 18.0), 90.0),
            (vec2(9.0, 10.0), 180.0),
        ] {
            for i in 0..=5 {
                let a = (start + 90.0 * i as f32 / 5.0).to_radians();
                want.push(c + vec2(a.cos(), a.sin()) * 6.0);
            }
        }
        assert_eq!(pts, want);
        let mut e = Vec::new();
        push_ellipse(&mut e, vec2(1.0, 2.0), 7.0, 3.0, 17);
        for (i, p) in e.iter().enumerate() {
            let a = i as f32 / 17.0 * TAU;
            assert_eq!(*p, vec2(1.0, 2.0) + vec2(a.cos() * 7.0, a.sin() * 3.0));
        }
    }

    #[test]
    fn mix_endpoints() {
        let a = Color::new(0.0, 0.0, 0.0, 1.0);
        let b = Color::new(1.0, 0.5, 0.2, 0.0);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 7.0), b, "t is clamped");
    }

    #[test]
    fn noise_is_bounded_and_deterministic() {
        for i in 0..200 {
            let x = i as f32 * 0.37;
            let n = noise1(x, 7);
            assert!((0.0..=1.0).contains(&n));
            assert_eq!(n, noise1(x, 7));
        }
        assert!((0.0..=1.0).contains(&hash2(-5, 9)));
    }
}
