//! Low-level vector painting for the UI kit.
//!
//! macroquad only gives us flat triangles, so every shape here is built as a small
//! mesh with an **anti-aliasing fringe**: one physical pixel wide ring whose outer
//! vertices are transparent. That makes edges smooth even without MSAA and keeps
//! 1 pt hairlines crisp on Retina. Gradients are per-vertex colours ([`Paint`]).
//!
//! All coordinates are UI units (logical points ÷ `ui_scale`), see [`px`].

use std::cell::{Cell, RefCell};

use macroquad::miniquad;
use macroquad::models::{Mesh, Vertex, draw_mesh};
use macroquad::prelude::*;

thread_local! {
    static PX: Cell<f32> = const { Cell::new(0.5) };
    static ALPHA: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static NOISE: RefCell<Option<Texture2D>> = const { RefCell::new(None) };
}

/// Size of one physical pixel in UI units (`1 / (dpi × ui_scale)`).
pub fn px() -> f32 {
    PX.with(|p| p.get())
}

/// Called by `Ui::begin_frame`. Only needed if you paint without a `Ui`.
pub fn set_px(v: f32) {
    PX.with(|p| p.set(v.max(0.05)));
}

/// Snap a coordinate to the physical pixel grid (crisp text and hairlines).
pub fn snap(v: f32) -> f32 {
    let p = px();
    (v / p).round() * p
}

/// Multiply the alpha of everything painted until [`pop_alpha`] (nests).
pub fn push_alpha(a: f32) {
    ALPHA.with(|s| {
        let mut s = s.borrow_mut();
        let cur = s.last().copied().unwrap_or(1.0);
        s.push(cur * a.clamp(0.0, 1.0));
    });
}

pub fn pop_alpha() {
    ALPHA.with(|s| {
        s.borrow_mut().pop();
    });
}

/// Current global alpha multiplier.
pub fn alpha() -> f32 {
    ALPHA.with(|s| s.borrow().last().copied().unwrap_or(1.0))
}

/// `color` with its alpha multiplied by the global alpha.
pub fn faded(c: Color) -> Color {
    Color {
        a: c.a * alpha(),
        ..c
    }
}

/// Colour with a new alpha.
pub fn with_a(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Linear interpolation between two colours.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// How a shape is filled: a solid colour or a linear gradient between two points.
#[derive(Clone, Copy, Debug)]
pub enum Paint {
    Solid(Color),
    Linear {
        from: Vec2,
        to: Vec2,
        c0: Color,
        c1: Color,
    },
}

impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Paint::Solid(c)
    }
}

impl Paint {
    /// Top → bottom gradient over `r`.
    pub fn vertical(r: Rect, top: Color, bottom: Color) -> Self {
        Paint::Linear {
            from: vec2(r.x, r.y),
            to: vec2(r.x, r.y + r.h),
            c0: top,
            c1: bottom,
        }
    }
    /// Left → right gradient over `r`.
    pub fn horizontal(r: Rect, left: Color, right: Color) -> Self {
        Paint::Linear {
            from: vec2(r.x, r.y),
            to: vec2(r.x + r.w, r.y),
            c0: left,
            c1: right,
        }
    }
    /// Top-left → bottom-right gradient over `r`.
    pub fn diagonal(r: Rect, c0: Color, c1: Color) -> Self {
        Paint::Linear {
            from: vec2(r.x, r.y),
            to: vec2(r.x + r.w, r.y + r.h),
            c0,
            c1,
        }
    }
    pub fn at(&self, p: Vec2) -> Color {
        match *self {
            Paint::Solid(c) => c,
            Paint::Linear { from, to, c0, c1 } => {
                let d = to - from;
                let len2 = d.length_squared().max(1e-6);
                mix(c0, c1, (p - from).dot(d) / len2)
            }
        }
    }
    /// Same paint with every stop's alpha multiplied by `a`.
    pub fn alpha(self, a: f32) -> Self {
        match self {
            Paint::Solid(c) => Paint::Solid(with_a(c, c.a * a)),
            Paint::Linear { from, to, c0, c1 } => Paint::Linear {
                from,
                to,
                c0: with_a(c0, c0.a * a),
                c1: with_a(c1, c1.a * a),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Geometry helpers (pure)
// ---------------------------------------------------------------------------

/// Segments for a corner/arc of radius `r` (UI units) at current pixel density.
fn arc_segments(r: f32, sweep_deg: f32) -> usize {
    let r_px = (r / px()).max(0.0);
    let full = (r_px.sqrt() * 6.5).clamp(10.0, 72.0);
    ((full * sweep_deg / 360.0).ceil() as usize).max(2)
}

/// `(cos, sin)` of one corner point, for each of the four corners.
type CornerTrig = [(f32, f32); 4];

thread_local! {
    /// `(cos, sin)` of a rounded rect's corner points by the segments per corner `n`
    /// (`[corner][i]`, the very values [`rounded_rect_path`] used to compute each time).
    static RRECT_TRIG: RefCell<Vec<Vec<CornerTrig>>> = const { RefCell::new(Vec::new()) };
    /// `(cos, sin)` of `i / n × τ` by `n` ([`circle_path`]).
    static CIRCLE_TRIG: RefCell<Vec<Vec<(f32, f32)>>> = const { RefCell::new(Vec::new()) };
    /// A path buffer lent to the shapes below (taken and given back: no allocation a shape).
    static PATH: RefCell<Vec<Vec2>> = const { RefCell::new(Vec::new()) };
    /// The miter normals' buffer ([`vertex_normals`]), lent the same way.
    static NORMALS: RefCell<Vec<Vec2>> = const { RefCell::new(Vec::new()) };
}

/// Lends a buffer from `cell` to `f` (empty; a nested call gets a fresh one).
fn with_buf<R>(
    cell: &'static std::thread::LocalKey<RefCell<Vec<Vec2>>>,
    f: impl FnOnce(&mut Vec<Vec2>) -> R,
) -> R {
    let mut v = cell.with(|c| std::mem::take(&mut *c.borrow_mut()));
    v.clear();
    let out = f(&mut v);
    cell.with(|c| {
        let mut c = c.borrow_mut();
        if c.capacity() < v.capacity() {
            *c = v;
        }
    });
    out
}

/// Closed clockwise (on screen) outline of a rounded rectangle.
pub fn rounded_rect_path(r: Rect, radius: f32) -> Vec<Vec2> {
    let mut pts = Vec::new();
    push_rounded_rect_path(&mut pts, r, radius);
    pts
}

/// [`rounded_rect_path`] into `pts` (cleared first).
fn push_rounded_rect_path(pts: &mut Vec<Vec2>, r: Rect, radius: f32) {
    pts.clear();
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    if rad <= 0.01 {
        pts.extend_from_slice(&[
            vec2(r.x, r.y),
            vec2(r.x + r.w, r.y),
            vec2(r.x + r.w, r.y + r.h),
            vec2(r.x, r.y + r.h),
        ]);
        return;
    }
    let n = arc_segments(rad, 90.0).min(14);
    let corners = [
        vec2(r.x + rad, r.y + rad),
        vec2(r.x + r.w - rad, r.y + rad),
        vec2(r.x + r.w - rad, r.y + r.h - rad),
        vec2(r.x + rad, r.y + r.h - rad),
    ];
    pts.reserve(4 * (n + 1));
    RRECT_TRIG.with(|t| {
        let mut t = t.borrow_mut();
        if t.len() <= n {
            t.resize_with(n + 1, Vec::new);
        }
        if t[n].is_empty() {
            t[n] = (0..=n)
                .map(|i| {
                    [180.0_f32, 270.0, 0.0, 90.0].map(|start| {
                        let a = (start + 90.0 * i as f32 / n as f32).to_radians();
                        (a.cos(), a.sin())
                    })
                })
                .collect();
        }
        for (k, c) in corners.into_iter().enumerate() {
            for cs in &t[n] {
                let (cos, sin) = cs[k];
                let p = c + vec2(cos, sin) * rad;
                // a capsule (radius = half the side) makes corners meet: skip the duplicate,
                // a zero-length edge would spike the shadow / fringe normals
                if pts.last().is_none_or(|q| q.distance_squared(p) > 1e-6) {
                    pts.push(p);
                }
            }
        }
    });
    if pts.len() > 1 && pts[0].distance_squared(pts[pts.len() - 1]) <= 1e-6 {
        pts.pop();
    }
}

/// Closed circle outline.
pub fn circle_path(c: Vec2, r: f32) -> Vec<Vec2> {
    let mut pts = Vec::new();
    push_circle_path(&mut pts, c, r);
    pts
}

/// [`circle_path`] into `pts` (cleared first).
fn push_circle_path(pts: &mut Vec<Vec2>, c: Vec2, r: f32) {
    pts.clear();
    let n = arc_segments(r, 360.0);
    CIRCLE_TRIG.with(|t| {
        let mut t = t.borrow_mut();
        if t.len() <= n {
            t.resize_with(n + 1, Vec::new);
        }
        if t[n].len() != n {
            t[n] = (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    (a.cos(), a.sin())
                })
                .collect();
        }
        pts.extend(t[n].iter().map(|&(cos, sin)| c + vec2(cos, sin) * r));
    });
}

/// Open arc from `a0` to `a1` (radians, y-down: 0 = right, π/2 = down).
pub fn arc_path(c: Vec2, r: f32, a0: f32, a1: f32) -> Vec<Vec2> {
    let sweep = (a1 - a0).abs().to_degrees();
    let n = arc_segments(r, sweep).max(3);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

fn signed_area(pts: &[Vec2]) -> f32 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let p = pts[i];
        let q = pts[(i + 1) % pts.len()];
        a += p.x * q.y - q.x * p.y;
    }
    a * 0.5
}

/// Outward miter vectors for each vertex (length ≥ 1, clamped).
#[cfg(test)]
fn vertex_normals(pts: &[Vec2], closed: bool) -> Vec<Vec2> {
    let mut out = Vec::new();
    push_vertex_normals(&mut out, pts, closed);
    out
}

/// [`vertex_normals`] into `out` (cleared first).
fn push_vertex_normals(out: &mut Vec<Vec2>, pts: &[Vec2], closed: bool) {
    out.clear();
    let n = pts.len();
    let flip = if closed && signed_area(pts) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let edge_n = |a: Vec2, b: Vec2| {
        let d = (b - a).normalize_or_zero();
        vec2(d.y, -d.x) * flip
    };
    out.extend((0..n).map(|i| {
            let has_prev = closed || i > 0;
            let has_next = closed || i + 1 < n;
            let prev = pts[(i + n - 1) % n];
            let next = pts[(i + 1) % n];
            let p = pts[i];
            let n0 = if has_prev {
                edge_n(prev, p)
            } else {
                Vec2::ZERO
            };
            let n1 = if has_next {
                edge_n(p, next)
            } else {
                Vec2::ZERO
            };
            let (n0, n1) = match (has_prev, has_next) {
                (true, true) => (n0, n1),
                (true, false) => (n0, n0),
                _ => (n1, n1),
            };
            let m = (n0 + n1).normalize_or_zero();
            if m == Vec2::ZERO {
                return n0;
            }
            let cos = m.dot(n0).max(0.34);
            m / cos
        }));
}

/// Clip a convex polygon by the half-plane `dot(p - origin, normal) <= 0`.
pub fn clip_convex(pts: &[Vec2], origin: Vec2, normal: Vec2) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(pts.len() + 2);
    let d = |p: Vec2| (p - origin).dot(normal);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let (da, db) = (d(a), d(b));
        if da <= 0.0 {
            out.push(a);
        }
        if (da <= 0.0) != (db <= 0.0) {
            let t = da / (da - db);
            out.push(a + (b - a) * t);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Mesh building
// ---------------------------------------------------------------------------

struct Buf {
    v: Vec<Vertex>,
    i: Vec<u16>,
    a: f32,
    uv_scale: f32,
}

thread_local! {
    /// Vertex / index buffers of flushed shapes, reused by the next ones (a busy frame
    /// paints a few hundred UI shapes: no allocation each).
    static BUF_POOL: RefCell<Vec<(Vec<Vertex>, Vec<u16>)>> = const { RefCell::new(Vec::new()) };
}

impl Buf {
    fn new(cap: usize, uv_scale: f32) -> Self {
        let (mut v, mut i) = BUF_POOL.with(|p| p.borrow_mut().pop()).unwrap_or_default();
        v.clear();
        i.clear();
        v.reserve(cap);
        i.reserve(cap * 3);
        Buf {
            v,
            i,
            a: alpha(),
            uv_scale,
        }
    }

    fn recycle(v: Vec<Vertex>, i: Vec<u16>) {
        BUF_POOL.with(|p| {
            let mut p = p.borrow_mut();
            if p.len() < 8 {
                p.push((v, i));
            }
        });
    }
    fn push(&mut self, p: Vec2, c: Color) -> u16 {
        let c = Color {
            a: c.a * self.a,
            ..c
        };
        let uv = p * self.uv_scale;
        self.v.push(Vertex::new(p.x, p.y, 0.0, uv.x, uv.y, c));
        (self.v.len() - 1) as u16
    }
    fn tri(&mut self, a: u16, b: u16, c: u16) {
        self.i.extend_from_slice(&[a, b, c]);
    }
    fn quad(&mut self, a: u16, b: u16, c: u16, d: u16) {
        // a-b along one row, c-d along the next row (same direction)
        self.i.extend_from_slice(&[a, b, c, b, d, c]);
    }
    fn flush(self, texture: Option<Texture2D>) {
        if self.v.is_empty() {
            Buf::recycle(self.v, self.i);
            return;
        }
        crate::profile::count(crate::profile::Counter::UiVerts, self.v.len() as u64);
        let mesh = Mesh {
            vertices: self.v,
            indices: self.i,
            texture,
        };
        draw_mesh(&mesh);
        Buf::recycle(mesh.vertices, mesh.indices);
    }
}

/// Fill a convex polygon with an AA fringe.
pub fn fill_convex(pts: &[Vec2], paint: Paint) {
    fill_convex_tex(pts, paint, None, 0.0);
}

fn fill_convex_tex(pts: &[Vec2], paint: Paint, tex: Option<Texture2D>, uv_scale: f32) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    with_buf(&NORMALS, |normals| {
        push_vertex_normals(normals, pts, true);
        fill_convex_with(pts, normals, paint, tex, uv_scale);
    });
}

fn fill_convex_with(
    pts: &[Vec2],
    normals: &[Vec2],
    paint: Paint,
    tex: Option<Texture2D>,
    uv_scale: f32,
) {
    let n = pts.len();
    let f = px();
    let center = pts.iter().copied().sum::<Vec2>() / n as f32;
    let mut b = Buf::new(2 * n + 1, uv_scale);
    let c = b.push(center, paint.at(center));
    // (the centre, then the inner ring, then the outer ring: their indices follow)
    for i in 0..n {
        let p = pts[i] - normals[i] * f * 0.5;
        b.push(p, paint.at(pts[i]));
    }
    for i in 0..n {
        let p = pts[i] + normals[i] * f * 0.5;
        let col = paint.at(pts[i]);
        b.push(p, with_a(col, 0.0));
    }
    let inner = |i: usize| c + 1 + i as u16;
    let outer = |i: usize| c + 1 + (n + i) as u16;
    for i in 0..n {
        let j = (i + 1) % n;
        b.tri(c, inner(i), inner(j));
        b.quad(inner(i), inner(j), outer(i), outer(j));
    }
    b.flush(tex);
}

/// Stroke a path. `closed` joins the last point to the first; open paths get round caps.
pub fn stroke_path(pts: &[Vec2], closed: bool, width: f32, paint: Paint) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let f = px();
    let hw = width * 0.5;
    let core = (hw - f * 0.5).max(0.0);
    let fringe = hw + f * 0.5;
    let k = (width / f).min(1.0);
    with_buf(&NORMALS, |normals| {
        push_vertex_normals(normals, pts, closed);
        stroke_body(pts, normals, closed, core, fringe, k, paint);
    });
    if !closed {
        cap(pts[0], pts[0] - pts[1], hw, paint.at(pts[0]));
        cap(
            pts[n - 1],
            pts[n - 1] - pts[n - 2],
            hw,
            paint.at(pts[n - 1]),
        );
    }
}

/// The stroke's quads (rows: outer fringe, core, core, inner fringe) — see [`stroke_path`].
fn stroke_body(
    pts: &[Vec2],
    normals: &[Vec2],
    closed: bool,
    core: f32,
    fringe: f32,
    k: f32,
    paint: Paint,
) {
    let n = pts.len();
    let mut b = Buf::new(n * 4, 0.0);
    for i in 0..n {
        let p = pts[i];
        let nn = normals[i];
        let col = paint.at(p);
        let col = with_a(col, col.a * k);
        b.push(p + nn * fringe, with_a(col, 0.0));
        b.push(p + nn * core, col);
        b.push(p - nn * core, col);
        b.push(p - nn * fringe, with_a(col, 0.0));
    }
    // (four vertices per point, in row order)
    let row = |r: usize, i: usize| (i * 4 + r) as u16;
    let segs = if closed { n } else { n - 1 };
    for s in 0..segs {
        let (i, j) = (s, (s + 1) % n);
        for r in 0..3 {
            b.quad(row(r, i), row(r, j), row(r + 1, i), row(r + 1, j));
        }
    }
    b.flush(None);
}

/// Half-disc round cap at `p`, bulging towards `dir`.
fn cap(p: Vec2, dir: Vec2, r: f32, color: Color) {
    let d = dir.normalize_or_zero();
    if d == Vec2::ZERO {
        return;
    }
    let base = d.y.atan2(d.x);
    let a0 = base - std::f32::consts::FRAC_PI_2;
    let mut pts = arc_path(p, r, a0, a0 + std::f32::consts::PI);
    pts.push(p);
    fill_convex(&pts, Paint::Solid(color));
}

/// Polyline stroke with round caps **and** round joins (icon style).
pub fn stroke_round(pts: &[Vec2], closed: bool, width: f32, color: Color) {
    stroke_path(pts, closed, width, Paint::Solid(color));
    let n = pts.len();
    if n < 3 {
        return;
    }
    let range = if closed { 0..n } else { 1..n - 1 };
    for i in range {
        let a = pts[(i + n - 1) % n];
        let p = pts[i];
        let c = pts[(i + 1) % n];
        let d0 = (p - a).normalize_or_zero();
        let d1 = (c - p).normalize_or_zero();
        if d0.dot(d1) < 0.9 {
            with_buf(&PATH, |path| {
                push_circle_path(path, p, width * 0.5);
                fill_convex(path, Paint::Solid(color));
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Public shapes
// ---------------------------------------------------------------------------

pub fn fill_rrect(r: Rect, radius: f32, paint: impl Into<Paint>) {
    let paint = paint.into();
    with_buf(&PATH, |path| {
        push_rounded_rect_path(path, r, radius);
        fill_convex(path, paint);
    });
}

/// Stroke drawn **inside** the rect edge.
pub fn stroke_rrect(r: Rect, radius: f32, width: f32, paint: impl Into<Paint>) {
    let h = width * 0.5;
    let inner = Rect::new(r.x + h, r.y + h, r.w - width, r.h - width);
    let paint = paint.into();
    with_buf(&PATH, |path| {
        push_rounded_rect_path(path, inner, (radius - h).max(0.0));
        stroke_path(path, true, width, paint);
    });
}

pub fn fill_circle(c: Vec2, r: f32, paint: impl Into<Paint>) {
    let paint = paint.into();
    with_buf(&PATH, |path| {
        push_circle_path(path, c, r);
        fill_convex(path, paint);
    });
}

pub fn stroke_circle(c: Vec2, r: f32, width: f32, paint: impl Into<Paint>) {
    let paint = paint.into();
    with_buf(&PATH, |path| {
        push_circle_path(path, c, r);
        stroke_path(path, true, width, paint);
    });
}

/// Round-capped line.
pub fn line(a: Vec2, b: Vec2, width: f32, color: Color) {
    stroke_path(&[a, b], false, width, Paint::Solid(color));
}

/// Round-capped arc (radians, y-down).
pub fn arc(c: Vec2, r: f32, a0: f32, a1: f32, width: f32, color: Color) {
    stroke_path(&arc_path(c, r, a0, a1), false, width, Paint::Solid(color));
}

/// Hairline that is exactly one physical pixel (or `w` units) thick, no caps.
pub fn hline(x0: f32, x1: f32, y: f32, color: Color) {
    let t = px().max(0.5);
    let y = snap(y);
    fill_convex(
        &[vec2(x0, y), vec2(x1, y), vec2(x1, y + t), vec2(x0, y + t)],
        Paint::Solid(color),
    );
}

pub fn vline(x: f32, y0: f32, y1: f32, color: Color) {
    let t = px().max(0.5);
    let x = snap(x);
    fill_convex(
        &[vec2(x, y0), vec2(x + t, y0), vec2(x + t, y1), vec2(x, y1)],
        Paint::Solid(color),
    );
}

/// A soft drop shadow / glow description.
#[derive(Clone, Copy, Debug)]
pub struct Shadow {
    pub offset: Vec2,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

impl Shadow {
    pub const fn new(dx: f32, dy: f32, blur: f32, spread: f32, color: Color) -> Self {
        Shadow {
            offset: Vec2::new(dx, dy),
            blur,
            spread,
            color,
        }
    }
}

/// Gaussian-looking soft shadow under a rounded rect (or a coloured glow).
pub fn shadow_rrect(r: Rect, radius: f32, s: Shadow) {
    if s.color.a <= 0.001 {
        return;
    }
    let r = Rect::new(
        r.x + s.offset.x - s.spread,
        r.y + s.offset.y - s.spread,
        r.w + s.spread * 2.0,
        r.h + s.spread * 2.0,
    );
    let blur = s.blur.max(px());
    let inset = (blur * 0.5).min(r.w.min(r.h) * 0.5 - 0.5).max(0.0);
    let base_r = (radius + s.spread).max(inset + 1.0);
    with_buf(&PATH, |path| {
        push_rounded_rect_path(path, r, base_r);
        with_buf(&NORMALS, |normals| {
            push_vertex_normals(normals, path, true);
            shadow_body(r, path, normals, inset, blur, s);
        });
    });
}

/// The shadow's rings — see [`shadow_rrect`].
fn shadow_body(r: Rect, path: &[Vec2], normals: &[Vec2], inset: f32, blur: f32, s: Shadow) {
    let n = path.len();
    const RINGS: [(f32, f32); 6] = [
        (0.0, 1.0),
        (0.18, 0.86),
        (0.38, 0.55),
        (0.6, 0.24),
        (0.8, 0.07),
        (1.0, 0.0),
    ];
    let mut b = Buf::new(n * RINGS.len() + 1, 0.0);
    let center = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let c = b.push(center, s.color);
    for (t, a) in RINGS {
        let d = -inset + t * (inset + blur * 0.5);
        for i in 0..n {
            b.push(path[i] + normals[i] * d, with_a(s.color, s.color.a * a));
        }
    }
    // (ring after ring after the centre)
    let rows = |k: usize, i: usize| c + 1 + (k * n + i) as u16;
    for i in 0..n {
        let j = (i + 1) % n;
        b.tri(c, rows(0, i), rows(0, j));
        for k in 0..RINGS.len() - 1 {
            b.quad(rows(k, i), rows(k, j), rows(k + 1, i), rows(k + 1, j));
        }
    }
    b.flush(None);
}

/// Radial glow (soft circle of light) — e.g. behind a selected icon.
/// Soft radial glow / shade squashed into an ellipse (`rx` × `ry`), solid in the middle.
pub fn glow_ellipse(c: Vec2, rx: f32, ry: f32, color: Color) {
    let sy = ry / rx.max(1e-3);
    let path: Vec<Vec2> = circle_path(Vec2::ZERO, rx)
        .into_iter()
        .map(|p| c + vec2(p.x, p.y * sy))
        .collect();
    let n = path.len();
    let mut b = Buf::new(n * 4 + 1, 0.0);
    let ci = b.push(c, color);
    let stops = [(0.45, 0.92), (0.75, 0.45), (1.0, 0.0)];
    for &(t, a) in &stops {
        for p in &path {
            b.push(c + (*p - c) * t, with_a(color, color.a * a));
        }
    }
    let rows = |k: usize, i: usize| ci + 1 + (k * n + i) as u16;
    for i in 0..n {
        let j = (i + 1) % n;
        b.tri(ci, rows(0, i), rows(0, j));
        for k in 0..stops.len() - 1 {
            b.quad(rows(k, i), rows(k, j), rows(k + 1, i), rows(k + 1, j));
        }
    }
    b.flush(None);
}

pub fn glow_circle(c: Vec2, r: f32, color: Color) {
    let path = circle_path(c, r);
    let n = path.len();
    let mut b = Buf::new(n * 4 + 1, 0.0);
    let ci = b.push(c, color);
    let stops = [(0.35, 0.7), (0.7, 0.25), (1.0, 0.0)];
    for &(t, a) in &stops {
        for p in &path {
            b.push(c + (*p - c) * t, with_a(color, color.a * a));
        }
    }
    let rows = |k: usize, i: usize| ci + 1 + (k * n + i) as u16;
    for i in 0..n {
        let j = (i + 1) % n;
        b.tri(ci, rows(0, i), rows(0, j));
        for k in 0..stops.len() - 1 {
            b.quad(rows(k, i), rows(k, j), rows(k + 1, i), rows(k + 1, j));
        }
    }
    b.flush(None);
}

// ---------------------------------------------------------------------------
// Grain texture for frosted glass
// ---------------------------------------------------------------------------

const NOISE_SIZE: u16 = 128;

fn noise_texture() -> Texture2D {
    NOISE.with(|n| {
        n.borrow_mut()
            .get_or_insert_with(|| {
                let mut bytes = Vec::with_capacity(NOISE_SIZE as usize * NOISE_SIZE as usize * 4);
                let mut seed: u32 = 0x9E37_79B9;
                for _ in 0..(NOISE_SIZE as usize * NOISE_SIZE as usize) {
                    // xorshift32 — deterministic grain
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let v = 255 - (seed % 22) as u8;
                    bytes.extend_from_slice(&[v, v, v, 255]);
                }
                let tex = Texture2D::from_rgba8(NOISE_SIZE, NOISE_SIZE, &bytes);
                tex.set_filter(FilterMode::Nearest);
                let id = tex.raw_miniquad_id();
                // SAFETY: plain state change on a texture we own, on the main thread.
                unsafe {
                    get_internal_gl().quad_context.texture_set_wrap(
                        id,
                        miniquad::TextureWrap::Repeat,
                        miniquad::TextureWrap::Repeat,
                    );
                }
                tex
            })
            .clone()
    })
}

/// Rounded rect fill with a fine grain (1 texel = 1 physical pixel).
pub fn fill_rrect_grain(r: Rect, radius: f32, paint: Paint) {
    let tex = noise_texture();
    let uv = 1.0 / (px() * NOISE_SIZE as f32);
    with_buf(&PATH, |path| {
        push_rounded_rect_path(path, r, radius);
        fill_convex_tex(path, paint, Some(tex), uv);
    });
}

// ---------------------------------------------------------------------------
// Clipping (scissor)
// ---------------------------------------------------------------------------

/// Set the GPU scissor to `r` (UI units) or clear it. Prefer `Ui::push_clip`.
pub fn set_scissor(r: Option<Rect>) {
    let k = 1.0 / px();
    let clip = r.map(|r| {
        let x0 = (r.x * k).floor() as i32;
        let y0 = (r.y * k).floor() as i32;
        let x1 = ((r.x + r.w) * k).ceil() as i32;
        let y1 = ((r.y + r.h) * k).ceil() as i32;
        (x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    });
    // SAFETY: only changes batched draw state of macroquad's own QuadGl.
    unsafe {
        get_internal_gl().quad_gl.scissor(clip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_square_in_half() {
        let sq = [
            vec2(0.0, 0.0),
            vec2(10.0, 0.0),
            vec2(10.0, 10.0),
            vec2(0.0, 10.0),
        ];
        let half = clip_convex(&sq, vec2(5.0, 0.0), vec2(1.0, 0.0));
        assert_eq!(half.len(), 4);
        assert!(half.iter().all(|p| p.x <= 5.0 + 1e-4));
    }

    #[test]
    fn rounded_path_is_clockwise() {
        let p = rounded_rect_path(Rect::new(0.0, 0.0, 100.0, 40.0), 8.0);
        assert!(signed_area(&p) > 0.0);
        // outward normal of the top edge points up (y-down space)
        let n = vertex_normals(&p, true);
        let top = p
            .iter()
            .enumerate()
            .find(|(_, q)| (q.x - 50.0).abs() < 45.0 && q.y.abs() < 1e-3)
            .map(|(i, _)| i)
            .unwrap();
        assert!(n[top].y < -0.5);
    }

    #[test]
    fn capsule_path_has_no_duplicate_points() {
        let p = rounded_rect_path(Rect::new(0.0, 0.0, 120.0, 36.0), 18.0);
        for i in 0..p.len() {
            assert!(p[i].distance(p[(i + 1) % p.len()]) > 1e-4);
        }
    }

    #[test]
    fn paint_gradient_endpoints() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        let p = Paint::vertical(r, WHITE, BLACK);
        assert!((p.at(vec2(3.0, 0.0)).r - 1.0).abs() < 1e-5);
        assert!(p.at(vec2(3.0, 10.0)).r.abs() < 1e-5);
        assert!((p.at(vec2(3.0, 5.0)).r - 0.5).abs() < 1e-5);
    }
}
