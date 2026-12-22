//! People in a 3/4 front view, dialogue portraits, emotes and selection.
//!
//! A figure is built from soft gradient shapes without outlines. Height ≈ 1.3 tiles
//! at `height = 1.0`. Volume comes from a lavender "rim light" from the top-left
//! (light from the windows) — the silhouette reads without a black outline.

use std::f32::consts::PI;

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::look::*;
use crate::map::TILE;
use crate::ui::motion;

const SHOE: Color = Color::new(0.16, 0.13, 0.2, 1.0);
const EYE: Color = Color::new(0.17, 0.13, 0.22, 1.0);
/// The eyes / mouth on a small face: a deeper ink, so a 2 px dot still reads on dark skin and
/// under the amber lamps.
const EYE_SMALL: Color = Color::new(0.08, 0.05, 0.11, 1.0);
const BLUSH: Color = Color::new(0.94, 0.45, 0.52, 0.3);

// ───────────────────────── legibility ─────────────────────────
//
// At the café's overview a head is only ~11 px across at 1280×720 (~17 px at 1920×1080), and
// strokes drawn in world units (a 0.9-unit mouth) fall below half a pixel and vanish. So
// people drawn small get help, eased in by the on-screen size (never in a close-up, never in
// a baked avatar or a snapshot): a slightly larger head, features no thinner / smaller than a
// floor in screen pixels, a deeper ink, and the eyes snapped to the pixel grid.

/// Physical screen px per world px at / below which a figure gets the full help (the
/// overview at 1280×720 is ≈ 0.4), and at / above which none (≈ 0.63 at 1920×1080: a little).
const LEGIBLE_FULL: f32 = 0.42;
const LEGIBLE_NONE: f32 = 0.85;
/// How much bigger the head gets with the full help (the chin stays on the neck).
const HEAD_BOOST: f32 = 0.14;
/// Below this head size (physical px across) the mouth is drawn as whole pixels: an arc
/// only a few pixels wide smears into a blob, a pixel smile stays a smile.
pub(crate) const TINY_HEAD_PX: f32 = 15.0;
/// Floors in physical px: the radius of an open eye's dot (a 2 px dot), a mouth / lid stroke,
/// a brow, a mouth's half width and a smile's / frown's depth.
pub(crate) const EYE_MIN_R: f32 = 1.0;
pub(crate) const STROKE_MIN: f32 = 1.15;
pub(crate) const BROW_MIN: f32 = 0.9;
pub(crate) const MOUTH_MIN_HALF_W: f32 = 1.9;
pub(crate) const MOUTH_MIN_DEPTH: f32 = 1.1;

/// The current camera's mapping from world px to physical screen px (an axis-aligned 2D
/// camera: a scale and an offset per axis).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ViewPx {
    sx: f32,
    sy: f32,
    ox: f32,
    oy: f32,
}

impl ViewPx {
    /// The camera being drawn with now, straight on the screen. `None` inside a render target
    /// (baked avatars, polaroids: drawn at their own fixed size, as designed) or with a
    /// rotated camera.
    fn current() -> Option<ViewPx> {
        // SAFETY: reads the state of macroquad's own batcher (the active pass, the projection).
        let gl = unsafe { get_internal_gl() };
        if gl.quad_gl.get_active_render_pass().is_some() {
            return None;
        }
        let m = gl.quad_gl.get_projection_matrix();
        let dpi = screen_dpi_scale();
        ViewPx::from_projection(m, screen_width() * dpi, screen_height() * dpi)
    }

    /// From a projection (world → clip space) and the viewport in physical px.
    pub(crate) fn from_projection(m: Mat4, w: f32, h: f32) -> Option<ViewPx> {
        if m.x_axis.y != 0.0 || m.y_axis.x != 0.0 || m.x_axis.x == 0.0 || m.y_axis.y == 0.0 {
            return None;
        }
        Some(ViewPx {
            sx: m.x_axis.x * w / 2.0,
            sy: m.y_axis.y * h / 2.0,
            ox: (m.w_axis.x + 1.0) * w / 2.0,
            oy: (m.w_axis.y + 1.0) * h / 2.0,
        })
    }

    /// Physical px per world px.
    pub(crate) fn px_per_world(&self) -> f32 {
        self.sx.abs()
    }

    /// `p` (world px) moved onto the nearest pixel corner, so a 2 px dot covers whole pixels
    /// instead of smearing over three.
    fn snap(&self, p: Vec2) -> Vec2 {
        let x = (p.x * self.sx + self.ox).round();
        let y = (p.y * self.sy + self.oy).round();
        vec2((x - self.ox) / self.sx, (y - self.oy) / self.sy)
    }
}

/// How much legibility help a figure drawn at `px_per_world` physical px per world px gets:
/// 0 (as designed) … 1 (full). `None` (a render target) = none.
pub(crate) fn legibility(px_per_world: Option<f32>) -> f32 {
    px_per_world.map_or(0.0, |p| {
        smooth01((LEGIBLE_NONE - p) / (LEGIBLE_NONE - LEGIBLE_FULL))
    })
}

/// The head's scale for that help (1.0 = as designed).
pub(crate) fn head_scale(help: f32) -> f32 {
    1.0 + HEAD_BOOST * help
}

/// A tiny face in profile (the overview at 1280×720, a head ~11 px across): the live moods'
/// mouths as whole pixels, (dx, dy, w, h) from the mouth's pixel corner, x towards the nose.
/// Half a front-facing mouth (2 px) read as a dot, so each keeps a front-facing shape, a pixel
/// narrower: a smile's corners up, a frown's down, impatience a pressed line, calm a dash.
pub(crate) fn profile_mouth_px(expr: Expression) -> &'static [(f32, f32, f32, f32)] {
    match expr {
        Expression::Smile => &[(-2.0, -1.0, 1.0, 1.0), (-1.0, 0.0, 2.0, 1.0), (1.0, -1.0, 1.0, 1.0)],
        Expression::Sad => &[(-2.0, 0.0, 1.0, 1.0), (-1.0, -1.0, 2.0, 1.0), (1.0, 0.0, 1.0, 1.0)],
        Expression::Impatient => &[(-2.0, 0.0, 3.0, 1.0)],
        _ => &[(-1.0, 0.0, 2.0, 1.0)],
    }
}

/// The brow of a tiny face in profile, from the eye dot's pixel corner (the dot covers rows
/// −1 and 0; a row of air over it): level when calm or smiling, its front end drawn down over
/// the eye when impatient, raised when sad. `None`: the other moods keep their stroke.
pub(crate) fn profile_brow_px(expr: Expression) -> Option<&'static [(f32, f32, f32, f32)]> {
    match expr {
        Expression::Neutral | Expression::Smile => Some(&[(-1.0, -3.0, 2.0, 1.0)]),
        Expression::Impatient => Some(&[(-1.0, -3.0, 1.0, 1.0), (0.0, -2.0, 2.0, 1.0)]),
        Expression::Sad => Some(&[(-1.0, -3.0, 1.0, 1.0), (0.0, -4.0, 2.0, 1.0)]),
        _ => None,
    }
}

// ───────────────────────── tone ─────────────────────────

fn tone_color(tone: Tone, col: Color) -> Color {
    match tone {
        Tone::Normal => col,
        Tone::Memory => mix(
            desaturate(col, 0.35),
            Color::new(0.86, 0.7, 0.6, col.a),
            0.22,
        ),
        Tone::Faded => mix(
            desaturate(col, 0.42),
            Color::new(0.62, 0.66, 0.8, col.a),
            0.12,
        ),
    }
}

/// Paint stains on Kseniia's blazer: (x, y from the shoulders — up is positive, radius, colour).
const PAINT_STAINS: [(f32, f32, f32, u32); 4] = [
    (-7.5, -6.0, 1.3, 0xe0a53a),
    (6.5, -11.0, 1.1, 0x3f9494),
    (-4.0, -15.0, 0.9, 0xd77fa6),
    (8.0, -4.5, 0.8, 0xe8dcc6),
];

/// A copy of the look with the tone applied (memory sepia, the faded 3:33 guest).
fn toned(l: &PersonLook) -> PersonLook {
    let f = |col| tone_color(l.tone, col);
    PersonLook {
        skin: f(l.skin),
        hair: f(l.hair),
        top: f(l.top),
        bottom: f(l.bottom),
        accent: f(l.accent),
        ..*l
    }
}

/// Apron and badge colour (they follow the tone too).
fn apron_colors(l: &PersonLook) -> (Color, Color) {
    (
        tone_color(l.tone, c::INDIGO_600),
        tone_color(l.tone, Color::from_hex(0x372fa0)),
    )
}

// ───────────────────────── head ─────────────────────────

/// The head: centre and radius in pixels. Offsets inside are in "units" u = r/14,
/// y axis down, x mirrored by `s` (for a profile: +1 looks right).
struct Head<'a> {
    c: Vec2,
    u: f32,
    s: f32,
    facing: Facing,
    l: &'a PersonLook,
    /// The camera on screen (the features' pixel floors), `None` in a render target.
    view: Option<ViewPx>,
    /// The legibility help, 0..1 (see [`legibility`]).
    help: f32,
}

impl Head<'_> {
    fn p(&self, x: f32, y: f32) -> Vec2 {
        self.c + vec2(x * self.s, y) * self.u
    }
    /// `units`, but no less than `px` physical pixels on screen.
    fn at_least(&self, units: f32, px: f32) -> f32 {
        match self.view {
            Some(v) => units.max(px / (v.px_per_world() * self.u).max(1e-4)),
            None => units,
        }
    }
    /// An open eye's radii (units): as designed, but never below a 2 px dot.
    fn eye_radii(&self, rx: f32, ry: f32) -> (f32, f32) {
        (
            self.at_least(rx, EYE_MIN_R * 0.9),
            self.at_least(ry, EYE_MIN_R * 1.05),
        )
    }
    /// How far a small face's mouth moves down (units), clear of the eyes' dots.
    fn mouth_drop(&self) -> f32 {
        1.2 * self.help
    }
    /// The smile: centre y, half width, depth and stroke (units).
    fn smile(&self) -> (f32, f32, f32, f32) {
        let lw = if self.l.accessory == Accessory::Piercings {
            1.3
        } else {
            1.0
        };
        (
            5.2 + self.mouth_drop(),
            self.at_least(3.0, MOUTH_MIN_HALF_W),
            self.at_least(2.0, MOUTH_MIN_DEPTH),
            self.at_least(lw, STROKE_MIN),
        )
    }
    /// Physical px per head unit on screen (`None` in a render target).
    fn px_per_unit(&self) -> Option<f32> {
        self.view.map(|v| v.px_per_world() * self.u)
    }
    /// A tiny face: the head under ~15 px across (the café's overview at 1280×720). Its
    /// mouth and the dark-skin catchlight are drawn as whole pixels.
    fn tiny(&self) -> bool {
        self.px_per_unit().is_some_and(|p| p * 28.0 < TINY_HEAD_PX)
    }
    /// A dark skin tone: the tiny face's mouth goes light (a dark ink would vanish on it).
    fn dark_skin(&self) -> bool {
        let k = self.l.skin;
        0.299 * k.r + 0.587 * k.g + 0.114 * k.b < 0.4
    }
    /// Whole screen pixels at the pixel corner nearest `(x, y)` (units): `cells` are
    /// (dx, dy, w, h) in pixels, x mirrored with the head.
    fn pixels(&self, x: f32, y: f32, cells: &[(f32, f32, f32, f32)], col: Color) {
        let Some(v) = self.view else {
            return;
        };
        let c = v.snap(self.p(x, y));
        let d = 1.0 / v.px_per_world();
        for &(dx, dy, w, h) in cells {
            let x0 = if self.s < 0.0 { -(dx + w) } else { dx };
            draw_rectangle(c.x + x0 * d, c.y + dy * d, w * d, h * d, col);
        }
    }
    /// A point in units, snapped to the pixel grid while the face is small.
    fn p_snap(&self, x: f32, y: f32) -> Vec2 {
        let p = self.p(x, y);
        match self.view {
            Some(v) if self.help > 0.0 => v.snap(p),
            _ => p,
        }
    }
    fn ell(&self, x: f32, y: f32, rx: f32, ry: f32, col: Color) {
        let p = self.p(x, y);
        ellipse(p.x, p.y, rx * self.u, ry * self.u, col);
    }
    fn ell_v(&self, x: f32, y: f32, rx: f32, ry: f32, top: Color, bottom: Color) {
        let p = self.p(x, y);
        ellipse_v(p.x, p.y, rx * self.u, ry * self.u, top, bottom);
    }
    /// A rect in units (x0 = left edge before mirroring).
    fn rr(&self, x0: f32, y0: f32, w: f32, h: f32, r: f32, top: Color, bottom: Color) {
        let a = self.p(x0, y0);
        let b = self.p(x0 + w, y0 + h);
        let x = a.x.min(b.x);
        rrect_v(
            x,
            a.y,
            (b.x - a.x).abs(),
            b.y - a.y,
            r * self.u,
            top,
            bottom,
        );
    }
    fn cap(&self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, col: Color) {
        capsule(self.p(x0, y0), self.p(x1, y1), r * self.u, col);
    }
    fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, col: Color) {
        let (a, b) = (self.p(x0, y0), self.p(x1, y1));
        draw_line(a.x, a.y, b.x, b.y, w * self.u, col);
    }
    fn arc(&self, x: f32, y: f32, rx: f32, ry: f32, a0: f32, a1: f32, w: f32, col: Color) {
        // mirror the arc: angles reflect about the vertical
        let (a0, a1) = if self.s < 0.0 {
            (PI - a1, PI - a0)
        } else {
            (a0, a1)
        };
        arc(
            self.p(x, y),
            rx * self.u,
            ry * self.u,
            a0,
            a1,
            w * self.u,
            col,
        );
    }

    fn hair_top(&self) -> Color {
        tint_light(self.l.hair, 0.12)
    }
    fn hair_bot(&self) -> Color {
        shade(self.l.hair, 0.82)
    }

    /// Hair dome: the top of a circle cut by the horizontal `cut` (a convex shape).
    fn dome(&self, cx: f32, cy: f32, r: f32, cut: f32, top: Color, bottom: Color) {
        let sin0 = ((cut - cy) / r).clamp(-0.99, 0.99);
        let a0 = sin0.asin(); // cut angle on the right (y down)
        let a_left = PI - a0;
        let a_right = 2.0 * PI + a0;
        let mut pts = [Vec2::ZERO; 26];
        for (i, p) in pts.iter_mut().enumerate() {
            let a = a_left + (a_right - a_left) * i as f32 / 25.0;
            *p = self.p(cx + a.cos() * r, cy + a.sin() * r);
        }
        poly_v(&pts, top, bottom);
    }

    /// A dome with a natural hairline: lower at the sides (`cut_side`),
    /// higher in the middle (`cut_mid`). A star shape — a fan from a point above the line.
    fn dome_arched(&self, cy: f32, r: f32, cut_side: f32, cut_mid: f32, top: Color, bottom: Color) {
        let sin0 = ((cut_side - cy) / r).clamp(-0.99, 0.99);
        let a0 = sin0.asin();
        let xw = a0.cos() * r;
        let mut pts = [Vec2::ZERO; 36];
        let a_left = PI - a0;
        let a_right = 2.0 * PI + a0;
        for (i, p) in pts.iter_mut().enumerate().take(24) {
            let a = a_left + (a_right - a_left) * i as f32 / 23.0;
            *p = self.p(a.cos() * r, cy + a.sin() * r);
        }
        for i in 0..12 {
            let x = xw - 2.0 * xw * (i as f32 + 0.5) / 12.0;
            let k = (x / xw).powi(2);
            pts[24 + i] = self.p(x, cut_mid + (cut_side - cut_mid) * k);
        }
        let center = self.p(0.0, cy - r * 0.55);
        let (y0, y1) = (self.c.y + (cy - r) * self.u, self.c.y + cut_side * self.u);
        super::draw::fan_pub(center, &pts, y0, y1, top, bottom);
    }

    /// The hair layer BEHIND the head (volume, a bun, a side ponytail).
    fn hair_back(&self) {
        let (t, b) = (self.hair_top(), self.hair_bot());
        let l = self.l;
        let up = self.facing == Facing::Up;
        let side = matches!(self.facing, Facing::Left | Facing::Right);
        match l.hair_style {
            HairStyle::Bob => {
                if !up {
                    self.rr(-15.8, -12.0, 31.6, 23.0, 8.0, t, b);
                }
            }
            HairStyle::Long => {
                if !up {
                    self.rr(-16.0, -12.0, 32.0, 28.0, 9.0, t, b);
                }
            }
            HairStyle::LongBob => {
                if !up {
                    self.rr(-16.4, -12.0, 32.8, 26.5, 8.5, t, b);
                }
            }
            HairStyle::Bun => {
                if !up {
                    let (x, y) = if side { (-9.0, -12.0) } else { (0.0, -15.5) };
                    self.ell_v(x, y, 6.8, 6.2, t, b);
                }
            }
            HairStyle::Ponytail => {
                if self.facing == Facing::Down {
                    self.ell_v(13.5, 5.0, 4.2, 8.0, t, b);
                } else if side {
                    self.ell_v(-15.0, 6.0, 4.4, 9.5, t, b);
                }
            }
            HairStyle::Curly if !up => {
                for i in 0..11 {
                    let a = PI * (0.9 + i as f32 * 0.12);
                    let (x, y) = (a.cos() * 13.5, a.sin() * 13.0 - 1.0);
                    self.ell_v(x, y, 6.0, 6.0, t, b);
                }
            }
            _ => {}
        }
    }

    fn head_shape(&self) {
        let l = self.l;
        // rim light from the top-left: a light crescent behind the head
        let rim = mix(l.skin, c::LAVENDER_RIM, 0.55);
        let pr = self.c + vec2(-0.9, -1.1) * self.u;
        ellipse(pr.x, pr.y, 14.0 * self.u, 13.8 * self.u, rim);
        // ears
        match self.facing {
            Facing::Down => {
                self.ell(-13.4, 2.0, 2.6, 3.4, shade(l.skin, 0.92));
                self.ell(13.4, 2.0, 2.6, 3.4, shade(l.skin, 0.92));
            }
            Facing::Up => {
                self.ell(-13.6, 1.0, 2.4, 3.2, shade(l.skin, 0.9));
                self.ell(13.6, 1.0, 2.4, 3.2, shade(l.skin, 0.9));
            }
            _ => {}
        }
        self.ell_v(
            0.0,
            0.0,
            14.0,
            13.8,
            tint_light(l.skin, 0.08),
            shade(l.skin, 0.88),
        );
        // a soft shadow under the chin / cheeks
        self.ell(0.0, 10.5, 9.0, 2.6, alpha(shade(l.skin, 0.75), 0.25));
    }

    fn face(&self, expr: Expression, blink: f32, gaze: Vec2) {
        let l = self.l;
        let side = matches!(self.facing, Facing::Left | Facing::Right);
        let skin_d = shade(l.skin, 0.6);
        // Kseniia's dark lipstick (worn with her piercings): a deeper colour, a fuller stroke
        let lipstick = l.accessory == Accessory::Piercings;
        let mouth_col = if lipstick {
            Color::from_hex(0x4a1630)
        } else {
            mix(Color::from_hex(0x8a3d4f), skin_d, 0.25)
        };
        let lw = if lipstick { 1.3 } else { 1.0 };
        let brow_col = mix(shade(l.hair, 0.8), skin_d, 0.25);
        // a small face: a deeper ink for the eyes and the mouth, the mouth a touch lower
        // (clear of the eyes' 2 px dots)
        let h = self.help;
        let eye_col = mix(EYE, EYE_SMALL, h);
        let mouth_col = mix(mouth_col, EYE_SMALL, 0.45 * h);
        let my = self.mouth_drop();
        // every stroke stays at least ~1 px on screen
        let stroke = |w: f32, px: f32| self.at_least(w, px);

        // blush
        let blush_a = match expr {
            Expression::Smile | Expression::Laugh => 0.45,
            Expression::Tired | Expression::Sad => 0.16,
            _ => 0.28,
        };
        let blush = alpha(BLUSH, blush_a);
        // beard / stubble — before the mouth
        match l.facial_hair {
            FacialHair::Stubble => {
                let x = if side { 4.0 } else { 0.0 };
                // light stubble: only the chin and the jaw line
                self.ell(x, 9.4, 8.4, 3.8, alpha(shade(l.hair, 0.8), 0.14));
                self.ell(x, 10.6, 6.0, 2.6, alpha(shade(l.hair, 0.8), 0.1));
            }
            FacialHair::Beard => {
                let x = if side { 3.0 } else { 0.0 };
                // a neat beard along the jaw line
                self.ell_v(x, 9.4, 9.4, 4.4, l.hair, shade(l.hair, 0.8));
                self.ell(x, 6.4, 7.5, 2.2, alpha(l.hair, 0.55));
            }
            _ => {}
        }

        let eye_ys = match expr {
            Expression::Sad => 2.3,
            _ => 1.6,
        };
        let lid_w = stroke(1.0, STROKE_MIN * 0.9);
        let eyes: &[f32] = if side { &[6.6] } else { &[-5.2, 5.2] };
        for &ex in eyes {
            let ey = eye_ys;
            let (mut rx, mut ry) = if side { (1.6, 2.4) } else { (1.9, 2.5) };
            if expr == Expression::Surprised {
                rx *= 1.2;
                ry *= 1.25;
            }
            if expr == Expression::Smile {
                ry *= 0.85;
            }
            if expr == Expression::Impatient {
                // narrowed
                ry *= 0.8;
            }
            let closed = blink > 0.5;
            if expr == Expression::Laugh || (expr == Expression::Smile && closed) {
                // arc eyes ^ ^
                let w = stroke(1.1, STROKE_MIN * 0.9);
                let rx = self.at_least(2.3, EYE_MIN_R * 1.3);
                self.arc(ex, ey + 1.2, rx, 2.0, PI * 1.1, PI * 1.9, w, eye_col);
                continue;
            }
            if closed && side && self.tiny() {
                // a tiny profile: the lid as a 2 px line (a curve this small smears into a dot
                // and the dozer seems to stare)
                self.pixels(ex, ey, &[(-1.0, 0.0, 2.0, 1.0)], mix(eye_col, l.skin, 0.2));
                continue;
            }
            if closed {
                // lids down: a soft curve (a dozing guest's eyes stay like this)
                let rx = self.at_least(2.1, EYE_MIN_R * 1.3);
                let ry = self.at_least(1.0, 0.6);
                self.arc(ex, ey - 0.2, rx, ry, PI * 0.1, PI * 0.9, lid_w, eye_col);
                continue;
            }
            let g = vec2(gaze.x * 0.7, gaze.y * 0.6);
            // an eye never shrinks below a 2 px dot, centred on the pixel grid
            let (rx, ry) = self.eye_radii(rx, ry);
            let c = self.p_snap(ex + g.x, ey + g.y);
            ellipse(c.x, c.y, rx * self.u, ry * self.u, eye_col);
            // (the catchlight would only grey a 2 px dot: it fades out on a small face — but
            // a tiny dark-skinned face keeps one whole light pixel, or the dot vanishes)
            if h < 1.0 {
                let w = alpha(WHITE, 1.0 - h);
                self.ell(ex + g.x - 0.6, ey + g.y - 0.9, 0.75, 0.75, w);
            }
            if self.tiny() && self.dark_skin() {
                let outer = if ex * self.s > 0.0 || side { 0.0 } else { -1.0 };
                let light = Color::from_hex(0xf3ece4);
                self.pixels(ex + g.x, ey + g.y, &[(outer, -1.0, 1.0, 1.0)], light);
            }
            if l.tired && expr != Expression::Tired {
                // slightly tired eyes: a light upper lid and soft shadows below
                self.rr(
                    ex - 2.4,
                    ey - 3.1,
                    4.8,
                    1.3,
                    0.6,
                    l.skin,
                    shade(l.skin, 0.95),
                );
                self.arc(
                    ex,
                    ey + 1.6,
                    2.1,
                    1.0,
                    PI * 0.2,
                    PI * 0.8,
                    0.55,
                    alpha(shade(l.skin, 0.55), 0.3),
                );
            }
            if expr == Expression::Tired {
                // heavy lids + bags
                self.rr(
                    ex - 2.6,
                    ey - 3.2,
                    5.2,
                    3.0,
                    1.0,
                    l.skin,
                    shade(l.skin, 0.93),
                );
                self.arc(
                    ex,
                    ey + 1.4,
                    2.2,
                    1.1,
                    PI * 0.15,
                    PI * 0.85,
                    0.6,
                    alpha(skin_d, 0.35),
                );
            }
            if l.elder {
                let ox = if ex > 0.0 { ex + 3.2 } else { ex - 3.2 };
                self.line(
                    ox,
                    ey,
                    ox + ex.signum() * 1.4,
                    ey - 0.6,
                    0.45,
                    alpha(skin_d, 0.35),
                );
                self.line(
                    ox,
                    ey + 0.8,
                    ox + ex.signum() * 1.4,
                    ey + 1.2,
                    0.45,
                    alpha(skin_d, 0.3),
                );
            }
        }

        // eyebrows (on a small face a little higher: a gap between them and the eyes)
        let brow_w = stroke(0.85, BROW_MIN);
        // a tiny face in profile: the live moods' brow as whole pixels over the eye's dot
        let pixel_brow = side && self.tiny() && profile_brow_px(expr).is_some();
        if let Some(cells) = profile_brow_px(expr).filter(|_| pixel_brow) {
            self.pixels(eyes[0], eye_ys, cells, mix(brow_col, EYE_SMALL, 0.35));
        }
        for &ex in eyes.iter().filter(|_| !pixel_brow) {
            let sx = ex.signum();
            let (inner, outer) = match expr {
                Expression::Sad => (-4.2, -2.6),
                Expression::Surprised => (-5.2, -5.0),
                Expression::Tired => (-2.6, -2.6),
                Expression::Thinking if ex > 0.0 || side => (-4.4, -5.0),
                // drawn in: the inner ends low
                Expression::Impatient => (-2.4, -4.0),
                _ => (-3.4, -3.2),
            };
            let (inner, outer) = (inner - h, outer - h);
            if side {
                self.line(ex - 2.2, outer, ex + 2.0, inner, brow_w, brow_col);
            } else {
                self.line(ex - sx * 1.4, inner, ex + sx * 2.4, outer, brow_w, brow_col);
            }
        }

        // blush
        if side {
            self.ell(6.0, 5.6, 2.3, 1.4, blush);
        } else {
            self.ell(-8.2, 5.4, 2.4, 1.4, blush);
            self.ell(8.2, 5.4, 2.4, 1.4, blush);
        }

        // nose
        if side {
            self.ell(13.4, 3.4, 1.8, 1.6, shade(l.skin, 0.97));
            self.ell(13.0, 4.4, 1.0, 0.5, alpha(skin_d, 0.25));
        } else {
            self.ell(0.0, 4.2, 1.0, 0.6, alpha(skin_d, 0.3));
        }

        // mouth: a smile curves up, a frown down, a neutral mouth stays nearly flat — on a
        // small face each still at least ~4 px wide, its curve ~1 px deep, its stroke ~1 px
        let mx = if side { 9.2 } else { 0.0 };
        let mw = |w: f32| stroke(w * lw, STROKE_MIN);
        let half_w = |rx: f32| self.at_least(rx, MOUTH_MIN_HALF_W);
        let depth = |ry: f32| self.at_least(ry, MOUTH_MIN_DEPTH);
        let open = Color::from_hex(0x5a2238);
        // a tiny face: the four live moods as whole pixels — a smile's corners up, a frown's
        // down, impatience a long pressed line, calm a short dash
        let pixel = self.tiny()
            && matches!(
                expr,
                Expression::Neutral | Expression::Smile | Expression::Sad | Expression::Impatient
            );
        if pixel {
            let cells: &[(f32, f32, f32, f32)] = match (expr, side) {
                (Expression::Smile, false) => &[
                    (-2.0, -1.0, 1.0, 1.0),
                    (1.0, -1.0, 1.0, 1.0),
                    (-1.0, 0.0, 2.0, 1.0),
                ],
                (Expression::Sad, false) => &[
                    (-1.0, -1.0, 2.0, 1.0),
                    (-2.0, 0.0, 1.0, 1.0),
                    (1.0, 0.0, 1.0, 1.0),
                ],
                (Expression::Impatient, false) => &[(-2.0, 0.0, 4.0, 1.0)],
                (_, true) => profile_mouth_px(expr),
                _ => &[(-1.0, 0.0, 2.0, 1.0)],
            };
            let col = if self.dark_skin() && !lipstick {
                mix(l.skin, Color::from_hex(0xf0a7b2), 0.8)
            } else {
                mix(mouth_col, EYE_SMALL, 0.4)
            };
            // (in profile a step back from the nose: the whole shape stays on the cheek)
            let px = if side { mx - 1.2 } else { mx };
            self.pixels(px, 6.8 + my, cells, col);
        } else {
            match expr {
                Expression::Neutral => {
                    let rx = self.at_least(2.1, MOUTH_MIN_HALF_W * 0.8);
                    self.arc(
                        mx,
                        5.6 + my,
                        rx,
                        1.1,
                        PI * 0.25,
                        PI * 0.75,
                        mw(0.9),
                        mouth_col,
                    )
                }
                Expression::Smile => {
                    let (y, rx, ry, w) = self.smile();
                    self.arc(mx, y, rx, ry, PI * 0.15, PI * 0.85, w, mouth_col)
                }
                Expression::Laugh => {
                    let w = if side { 2.0 } else { 3.2 };
                    let (rx, ry) = (half_w(w), self.at_least(2.4, MOUTH_MIN_DEPTH * 1.2));
                    self.ell(mx, 7.2 + my, rx, ry, open);
                    self.ell(mx, 8.3 + my, rx * 0.6, ry * 0.42, Color::from_hex(0xd8667a));
                }
                Expression::Sad => self.arc(
                    mx,
                    8.4 + my,
                    half_w(2.4),
                    depth(1.3),
                    PI * 1.2,
                    PI * 1.8,
                    mw(0.9),
                    mouth_col,
                ),
                Expression::Surprised => {
                    let (rx, ry) = (self.at_least(1.4, 0.9), self.at_least(1.8, 1.1));
                    self.ell(mx, 7.2 + my, rx, ry, open);
                }
                Expression::Thinking => {
                    self.line(mx - 0.5, 7.0 + my, mx + 2.8, 6.4 + my, mw(0.9), mouth_col)
                }
                Expression::Tired => {
                    let rx = self.at_least(1.8, MOUTH_MIN_HALF_W * 0.8);
                    self.line(mx - rx, 7.0 + my, mx + rx, 7.0 + my, mw(0.8), mouth_col)
                }
                Expression::Impatient => self.arc(
                    mx,
                    8.2 + my,
                    half_w(2.5),
                    self.at_least(0.8, MOUTH_MIN_DEPTH * 0.6),
                    PI * 1.15,
                    PI * 1.85,
                    mw(1.0),
                    mouth_col,
                ),
            }
        }
        if lipstick && !pixel && matches!(expr, Expression::Neutral | Expression::Smile) {
            // a second pass a hair lower: full lips, no gaps between the arc's segments
            let (y, rx, ry, a0, a1) = if expr == Expression::Smile {
                let (_, rx, ry, _) = self.smile();
                (5.45, rx - 0.1, ry - 0.1, PI * 0.17, PI * 0.83)
            } else {
                let rx = self.at_least(2.1, MOUTH_MIN_HALF_W * 0.8);
                (5.85, rx - 0.1, 1.0, PI * 0.27, PI * 0.73)
            };
            self.arc(
                mx,
                y + my,
                rx,
                ry,
                a0,
                a1,
                stroke(1.0, STROKE_MIN),
                mouth_col,
            );
        }
        if lipstick && matches!(expr, Expression::Laugh | Expression::Surprised) {
            // the lips around an open mouth
            let w = if side { 2.0 } else { 3.2 };
            let (y, rx, ry) = if expr == Expression::Laugh {
                (7.2 + my, w + 0.5, 2.9)
            } else {
                (7.2 + my, 1.9, 2.3)
            };
            let p = self.p(mx, y);
            draw_ellipse_lines(
                p.x,
                p.y,
                rx * self.u,
                ry * self.u,
                0.0,
                0.9 * self.u,
                mouth_col,
            );
        }
        if l.facial_hair == FacialHair::Mustache {
            if side {
                self.ell(9.6, 5.2, 2.8, 1.2, l.hair);
            } else {
                self.ell(-2.0, 5.0, 2.6, 1.2, l.hair);
                self.ell(2.0, 5.0, 2.6, 1.2, l.hair);
            }
        }
    }

    /// Hair OVER the head (dome, fringe, side locks).
    fn hair_front(&self) {
        let l = self.l;
        let (t, b) = (self.hair_top(), self.hair_bot());
        let side = matches!(self.facing, Facing::Left | Facing::Right);
        let up = self.facing == Facing::Up;

        if l.hair_style == HairStyle::Bald {
            if !up && !side {
                self.ell_v(-12.6, -1.0, 2.8, 4.6, t, b);
                self.ell_v(12.6, -1.0, 2.8, 4.6, t, b);
            } else {
                self.ell_v(-6.0, 1.0, 8.0, 5.5, t, b);
            }
            return;
        }
        let buzz = l.hair_style == HairStyle::Buzz;
        let (t, b) = if buzz {
            (mix(t, l.skin, 0.3), mix(b, l.skin, 0.3))
        } else {
            (t, b)
        };

        if up {
            // from behind the hair covers almost the whole head
            self.ell_v(0.0, -1.0, 15.0, 14.6, t, b);
            match l.hair_style {
                HairStyle::Bob => self.rr(-15.8, -4.0, 31.6, 15.0, 7.0, b, shade(b, 0.92)),
                HairStyle::LongBob => self.rr(-16.2, -4.0, 32.4, 19.0, 7.5, b, shade(b, 0.9)),
                HairStyle::Long => self.rr(-15.5, -4.0, 31.0, 30.0, 8.0, b, shade(b, 0.88)),
                HairStyle::Ponytail => {
                    self.ell_v(0.0, 15.0, 4.4, 9.0, b, shade(b, 0.85));
                    self.ell(0.0, 6.5, 3.0, 1.4, self.l.accent);
                }
                HairStyle::Bun => {
                    self.ell_v(0.0, -10.0, 6.8, 6.2, t, b);
                    self.ell(0.0, -5.6, 4.0, 1.2, shade(b, 0.8));
                }
                HairStyle::Curly => {
                    for i in 0..9 {
                        let a = PI * (0.85 + i as f32 * 0.163);
                        self.ell_v(a.cos() * 13.0, a.sin() * 12.0, 6.2, 6.0, t, b);
                    }
                }
                _ => {}
            }
            return;
        }

        if side {
            // dome + mass at the back, forehead and face open
            let cut = if buzz { -5.5 } else { -4.4 };
            self.dome(-0.5, -0.8, if buzz { 14.6 } else { 15.3 }, cut, t, b);
            let back_r = match l.hair_style {
                HairStyle::Long | HairStyle::Bob | HairStyle::LongBob => (11.0, 15.5),
                HairStyle::Curly => (11.0, 14.0),
                _ => (9.0, 11.5),
            };
            self.ell_v(-5.5, 0.5, back_r.0, back_r.1, t, b);
            match l.hair_style {
                HairStyle::Long => self.rr(-14.0, 2.0, 14.0, 22.0, 7.0, b, shade(b, 0.85)),
                HairStyle::Bob => self.rr(-14.0, 2.0, 15.0, 10.0, 5.0, b, shade(b, 0.9)),
                HairStyle::LongBob => {
                    self.rr(-14.5, 2.0, 15.5, 13.0, 5.5, b, shade(b, 0.88));
                    // the fringe swept forward over the brow
                    self.ell_v(6.5, -5.0, 6.0, 3.0, t, b);
                }
                HairStyle::Side | HairStyle::Short => self.ell_v(6.0, -5.4, 6.5, 3.2, t, b),
                HairStyle::Curly => {
                    // curls only on top and at the back — the face in profile stays open
                    for i in 0..7 {
                        let a = PI * (0.55 + i as f32 * 0.14);
                        self.ell_v(a.cos() * 11.0 - 3.0, a.sin() * 11.0 - 1.0, 5.2, 5.2, t, b);
                    }
                }
                _ => {}
            }
            // the ear over short hair
            if !matches!(
                l.hair_style,
                HairStyle::Long | HairStyle::Bob | HairStyle::LongBob
            ) {
                self.ell(-0.5, 2.0, 2.4, 3.2, shade(l.skin, 0.9));
                self.ell(-0.3, 2.0, 1.1, 1.8, shade(l.skin, 0.8));
            }
            return;
        }

        // facing the camera
        match l.hair_style {
            HairStyle::Buzz => self.dome_arched(-0.6, 14.7, -3.5, -7.5, t, b),
            HairStyle::Short => {
                self.dome(0.0, -0.8, 15.3, -4.6, t, b);
                for (x, w) in [(-7.0, 3.6), (-1.5, 3.8), (4.5, 3.4)] {
                    self.ell_v(x, -4.6, w, 2.2, b, shade(b, 0.95));
                }
                self.rr(-14.4, -5.0, 2.8, 7.0, 1.4, b, b);
                self.rr(11.6, -5.0, 2.8, 7.0, 1.4, b, b);
            }
            HairStyle::Side => {
                self.dome(0.0, -0.8, 15.3, -5.2, t, b);
                self.cap(-10.0, -3.6, 8.0, -6.8, 3.2, b);
                self.rr(-14.4, -5.0, 2.8, 7.0, 1.4, b, b);
                self.rr(11.6, -5.0, 2.8, 6.0, 1.4, b, b);
            }
            HairStyle::Bob => {
                self.dome(0.0, -0.6, 15.6, -3.4, t, b);
                self.rr(-15.8, -6.0, 5.0, 16.5, 2.5, b, shade(b, 0.9));
                self.rr(10.8, -6.0, 5.0, 16.5, 2.5, b, shade(b, 0.9));
            }
            HairStyle::LongBob => {
                self.dome(0.0, -0.6, 15.6, -3.6, t, b);
                // a side-swept fringe, the parting on her right
                self.cap(-11.0, -6.0, 6.0, -9.0, 2.4, b);
                self.rr(-16.2, -6.0, 5.4, 20.0, 3.6, b, shade(b, 0.86));
                self.rr(10.8, -6.0, 5.4, 20.0, 3.6, b, shade(b, 0.86));
            }
            HairStyle::Long => {
                self.dome_arched(-0.8, 15.6, -2.5, -7.0, t, b);
                // centre parting
                self.line(0.0, -14.5, 0.0, -9.0, 0.6, alpha(shade(b, 0.7), 0.6));
                self.rr(-16.0, -6.0, 5.0, 24.0, 2.5, b, shade(b, 0.88));
                self.rr(11.0, -6.0, 5.0, 24.0, 2.5, b, shade(b, 0.88));
            }
            HairStyle::Ponytail => {
                self.dome_arched(-0.8, 15.2, -2.8, -7.6, t, b);
                self.line(
                    -7.0,
                    -11.0,
                    -1.0,
                    -14.0,
                    0.5,
                    alpha(tint_light(t, 0.2), 0.5),
                );
            }
            HairStyle::Bun => {
                self.dome_arched(-0.8, 15.0, -3.0, -7.8, t, b);
                self.line(
                    -6.0,
                    -11.5,
                    6.0,
                    -11.5,
                    0.5,
                    alpha(tint_light(t, 0.25), 0.4),
                );
            }
            HairStyle::Curly => {
                self.dome(0.0, -1.0, 15.6, -5.0, t, b);
                for i in 0..6 {
                    let x = -10.0 + i as f32 * 4.0;
                    self.ell_v(x, -5.0 + (i % 2) as f32 * 0.8, 3.0, 2.8, t, b);
                }
            }
            HairStyle::Bald => {}
        }
    }

    fn accessory(&self) {
        let l = self.l;
        let side = matches!(self.facing, Facing::Left | Facing::Right);
        let up = self.facing == Facing::Up;
        let a = l.accent;
        match l.accessory {
            Accessory::Glasses if !up => {
                let frame = alpha(mix(Color::from_hex(0x3a2f45), a, 0.25), 0.95);
                let lens = Color::new(0.85, 0.88, 1.0, 0.18);
                let eyes: &[f32] = if side { &[6.8] } else { &[-5.3, 5.3] };
                for &ex in eyes {
                    self.ell(ex, 1.8, 3.8, 3.3, lens);
                    let p = self.p(ex, 1.8);
                    draw_ellipse_lines(
                        p.x,
                        p.y,
                        3.8 * self.u,
                        3.3 * self.u,
                        0.0,
                        0.8 * self.u,
                        frame,
                    );
                }
                if side {
                    self.line(3.0, 1.6, -0.5, 1.0, 0.8, frame);
                } else {
                    self.line(-1.5, 1.4, 1.5, 1.4, 0.8, frame);
                }
            }
            Accessory::Beanie => {
                let (t, b) = (tint_light(a, 0.1), shade(a, 0.85));
                self.dome(0.0, -1.5, 15.6, -6.0, t, b);
                self.rr(-15.4, -8.5, 30.8, 4.6, 2.2, shade(a, 0.78), shade(a, 0.7));
                for i in 0..6 {
                    let x = -11.0 + i as f32 * 4.4;
                    self.line(x, -7.8, x, -4.6, 0.5, alpha(shade(a, 0.6), 0.6));
                }
                self.ell(0.0, -16.5, 3.0, 3.0, tint_light(a, 0.25));
            }
            Accessory::Headphones => {
                let band = Color::from_hex(0x2c2f3e);
                self.arc(0.0, -1.0, 15.5, 15.0, PI * 1.05, PI * 1.95, 2.0, band);
                if side {
                    self.ell(-0.5, 2.0, 3.8, 4.6, band);
                    self.ell(-0.5, 2.0, 2.0, 2.6, a);
                } else {
                    self.ell(-14.5, 2.0, 3.0, 4.6, band);
                    self.ell(14.5, 2.0, 3.0, 4.6, band);
                    self.ell(-14.8, 2.0, 1.4, 2.6, a);
                    self.ell(14.8, 2.0, 1.4, 2.6, a);
                }
            }
            Accessory::Earrings if !up => {
                let gold = Color::from_hex(0xf2c46a);
                if side {
                    self.ell(-0.4, 6.2, 1.1, 1.1, gold);
                } else {
                    self.ell(-13.6, 6.0, 1.1, 1.1, gold);
                    self.ell(13.6, 6.0, 1.1, 1.1, gold);
                }
            }
            Accessory::FlatCap => {
                let (t, b) = (tint_light(a, 0.12), shade(a, 0.85));
                self.dome(0.0, -2.0, 15.4, -5.6, t, b);
                if side {
                    self.ell_v(11.0, -6.0, 7.0, 2.2, b, shade(b, 0.8));
                } else if !up {
                    self.ell_v(0.0, -5.2, 13.0, 2.6, b, shade(b, 0.8));
                }
            }
            Accessory::Hat => {
                let (t, b) = (tint_light(a, 0.1), shade(a, 0.85));
                self.ell_v(0.0, -6.5, 21.0, 4.0, t, b);
                self.rr(-11.0, -19.5, 22.0, 13.5, 4.5, t, b);
                self.rr(-11.0, -10.0, 22.0, 2.6, 0.8, shade(a, 0.6), shade(a, 0.6));
            }
            Accessory::Hairclip if !up => {
                let x = if side { -4.0 } else { 9.0 };
                self.rr(x - 2.2, -8.6, 4.4, 2.0, 1.0, tint_light(a, 0.2), a);
            }
            Accessory::Piercings => self.piercings(),
            _ => {}
        }
    }

    /// Kseniia's piercings (see [`Accessory::Piercings`]): silver beads and rings with a dark
    /// rim so they read on skin at the café's small scale.
    fn piercings(&self) {
        let l = self.l;
        let side = matches!(self.facing, Facing::Left | Facing::Right);
        let up = self.facing == Facing::Up;
        let metal = tint_light(l.accent, 0.3);
        let rim = alpha(Color::from_hex(0x1c1622), 0.55);
        let bead = |x: f32, y: f32, r: f32| {
            self.ell(x, y, r + 0.35, r + 0.35, rim);
            self.ell(x, y, r, r, metal);
        };
        let ring = |x: f32, y: f32, r: f32| {
            self.arc(x, y, r, r, PI * 0.05, PI * 0.95, 1.05, rim);
            self.arc(x, y, r, r, PI * 0.05, PI * 0.95, 0.6, metal);
        };
        if up {
            // from behind only the ear ring shows
            ring(13.6, 4.4, 1.3);
            return;
        }
        if side {
            // the ear ring when the ear shows (a bob or longer hides it in profile), the face
            if !matches!(
                l.hair_style,
                HairStyle::Long | HairStyle::Bob | HairStyle::LongBob
            ) {
                ring(-0.4, 5.2, 1.3);
            }
            bead(12.2, -1.2, 0.5);
            ring(13.0, 5.0, 1.1);
            bead(9.3, 8.9, 0.5);
        } else {
            // one small ring in the left ear (her right), peeking out under the hair
            ring(-13.4, 6.2, 1.4);
            // the bridge piercing between the brows
            bead(-1.5, -1.6, 0.5);
            bead(1.5, -1.6, 0.5);
            // a ring low on the nose (septum-style)
            ring(0.0, 4.0, 1.05);
            // the labret under the lower lip
            bead(0.0, 9.0, 0.55);
        }
    }
}

// ───────────────────────── body ─────────────────────────

/// The figure's skeleton: offsets in units from the feet, y axis UP.
struct Rig {
    o: Vec2,
    k: f32,
    s: f32,
}

impl Rig {
    fn p(&self, x: f32, y: f32) -> Vec2 {
        self.o + vec2(x * self.s, -y) * self.k
    }
    /// A rect: `x0` = left edge (before mirroring), `y_top` = top (up is positive).
    fn rr(&self, x0: f32, y_top: f32, w: f32, h: f32, r: f32, top: Color, bottom: Color) {
        let a = self.p(x0, y_top);
        let b = self.p(x0 + w, y_top - h);
        rrect_v(
            a.x.min(b.x),
            a.y,
            (b.x - a.x).abs(),
            b.y - a.y,
            r * self.k,
            top,
            bottom,
        );
    }
    fn cap(&self, a: Vec2, b: Vec2, r: f32, col: Color) {
        capsule(self.p(a.x, a.y), self.p(b.x, b.y), r * self.k, col);
    }
    fn ell(&self, x: f32, y: f32, rx: f32, ry: f32, col: Color) {
        let p = self.p(x, y);
        ellipse(p.x, p.y, rx * self.k, ry * self.k, col);
    }
}

/// Blink phase 0 (open) … 1 (closed).
fn blink_amount(t: f32, phase: f32) -> f32 {
    let period = 3.3 + phase * 1.9;
    let x = (t + phase * 11.0).rem_euclid(period);
    if x < 0.13 { 1.0 } else { 0.0 }
}

/// Where to put the "feet" of someone sitting on a chair (`chair_origin` = top-left of the chair tile),
/// so y-sorting with that chair is right. `facing` — where the chair / guest looks.
pub fn sit_anchor(chair_origin: Vec2, facing: Facing) -> Vec2 {
    let c = chair_origin + vec2(TILE / 2.0, TILE / 2.0);
    match facing {
        Facing::Down => c + vec2(0.0, 0.28 * TILE),
        Facing::Up => c + vec2(0.0, 0.0),
        // body over the middle of the seat, legs stretched forward (to the table)
        Facing::Left | Facing::Right => c + vec2(0.0, 0.25 * TILE),
    }
}

/// A person's y sort key. For sitters the chair is taken into account (see `sit_anchor`).
pub fn person_sort_key(pose: &PersonPose) -> f32 {
    match (pose.pose, pose.facing) {
        (Pose::Sit, Facing::Up) => pose.feet.y - 0.3 * TILE,
        (Pose::Sit, _) => pose.feet.y + 0.3 * TILE,
        _ => pose.feet.y,
    }
}

/// The point above the head for `draw_emote` (world pixels).
pub fn emote_anchor(look: &PersonLook, pose: &PersonPose) -> Vec2 {
    let k = look.height;
    let top = match (pose.pose, pose.facing) {
        (Pose::Sit, Facing::Down) => 92.0,
        (Pose::Sit, _) => 80.0,
        _ => 86.0,
    };
    pose.feet - vec2(0.0, top * k)
}

/// Draw a person (a neutral, friendly face).
pub fn draw_person(look: &PersonLook, pose: &PersonPose) {
    draw_person_ex(look, pose, Expression::Neutral);
}

/// A person with a chosen facial expression (for cutscenes).
pub fn draw_person_ex(look: &PersonLook, pose: &PersonPose, expr: Expression) {
    draw_person_life(look, pose, expr, &Life::plain(pose.t));
}

fn smooth01(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A seated guest's small gestures at the action clock `act` (see [`seat_gesture`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SeatGesture {
    /// 0 (the hand rests on the knee) … 1 (it reached the order on the table).
    pub reach: f32,
    /// 0 (the hand at the table) … 1 (at the mouth).
    pub lift: f32,
    /// A drink is in the hand now: the table shows no cup.
    pub in_hand: bool,
    /// -1 … 1: a glance aside — `> 0` to the room (the head turns to us), `< 0` up at the
    /// tablemate; 0 = settled.
    pub glance: f32,
}

/// Seconds of one sip / bite: reach, lift, hold at the mouth, lower, back to the knee.
const SIP: [f32; 5] = [0.45, 0.6, 0.9, 0.6, 0.45];

/// A seated guest's gestures at the action clock `act`, on their own rhythm (`phase` 0..1):
/// every 14–24 s a sip of the drink (or a bite), every 9–15 s a short glance aside, never
/// both at once. Deterministic: the same `act` gives the same frame.
pub fn seat_gesture(act: f32, phase: f32, order: bool, glances: bool) -> SeatGesture {
    let mut g = SeatGesture::default();
    if order {
        let period = 14.0 + phase * 10.0;
        let u = (act + phase * 41.0).rem_euclid(period);
        let [a, b, c, d, e] = SIP;
        let (t1, t2, t3, t4, t5) = (a, a + b, a + b + c, a + b + c + d, a + b + c + d + e);
        if u < t5 {
            g.reach = if u < t1 {
                smooth01(u / a)
            } else if u < t4 {
                1.0
            } else {
                1.0 - smooth01((u - t4) / e)
            };
            g.lift = if u < t1 {
                0.0
            } else if u < t2 {
                smooth01((u - t1) / b)
            } else if u < t3 {
                1.0
            } else if u < t4 {
                1.0 - smooth01((u - t3) / d)
            } else {
                0.0
            };
            g.in_hand = (t1..t4).contains(&u);
        }
    }
    if glances && g.reach == 0.0 {
        let period = 9.0 + phase * 6.0;
        let v = act + phase * 23.0 + 3.0;
        let w = v.rem_euclid(period);
        let dur = 1.9;
        if w < dur {
            let k = smooth01(w / 0.3) * (1.0 - smooth01((w - (dur - 0.3)) / 0.3));
            let to_room = (v / period).floor().rem_euclid(3.0) < 2.0;
            g.glance = if to_room { k } else { -k };
        }
    }
    g
}

/// A person with an expression and their café life: the action clock, a seated guest's
/// sips, bites and glances ([`Life`]).
pub fn draw_person_life(look: &PersonLook, pose: &PersonPose, expr: Expression, life: &Life) {
    let l = toned(look);
    if l.bot {
        draw_bot_world(&l, pose);
        return;
    }
    let s = if pose.facing == Facing::Left {
        -1.0
    } else {
        1.0
    };
    let r = Rig {
        o: pose.feet,
        k: l.height,
        s,
    };
    let t = pose.t;
    let act = life.act;
    let side = matches!(pose.facing, Facing::Left | Facing::Right);
    let up = pose.facing == Facing::Up;
    let moving = matches!(pose.pose, Pose::Walk | Pose::Carry);
    let ph = (act + l.phase * 3.0) * PI * 2.0 * 1.7;
    let bob = if moving { ph.sin().abs() * 1.6 } else { 0.0 };
    // (held still with calm motion, like every other idle sway)
    let breath = motion::wave((t + l.phase * 7.0) * 2.1) * 0.55;
    let sitting = pose.pose == Pose::Sit;
    // a seated guest's sip / bite / glance (profile sitters reach their order on the table)
    let dish = life.order.filter(|_| sitting && side);
    // what a seated guest does between sips (a dozing one neither sips nor glances)
    let pastime = if sitting {
        life.pastime
    } else {
        SeatPastime::None
    };
    let dozing = pastime == SeatPastime::Doze;
    // asleep, the face rests (closed lids, a quiet mouth) whatever the mood
    let expr = if dozing { Expression::Neutral } else { expr };
    let gest = if sitting && !dozing {
        seat_gesture(act, l.phase, dish.is_some(), life.glances)
    } else {
        SeatGesture::default()
    };
    let gesturing = dish.is_some() && gest.reach > 0.0;
    // the pastime's pose eases out while the hand goes for the order (and back after)
    let busy = 1.0 - gest.reach;

    // Sitting towards us the thighs point at the camera: the hips are above the feet by the
    // seat height + the thigh depth (oblique projection), the knees below the hips.
    let hip_y = match (sitting, pose.facing) {
        (true, Facing::Up) => 18.0,
        (true, Facing::Down) => 30.0,
        (true, _) => 22.0,
        _ => 24.0,
    } + bob;
    let sh_y = hip_y + 25.0 + breath * 0.5 - if l.elder { 1.0 } else { 0.0 };
    let head_y = sh_y + 15.0 + breath * 0.3;
    // carrying a tray in profile: the head a touch forward (minding the cups); a guest facing
    // us leans the head a little the way she glances
    let head_x = if side && l.elder { 1.5 } else { 0.0 }
        + if side && pose.pose == Pose::Carry {
            1.2
        } else {
            0.0
        }
        + if !side && !up { gest.glance * 1.2 } else { 0.0 }
        // a walker in profile leans a little into the step
        + if side && pose.pose == Pose::Walk { 0.8 } else { 0.0 };
    // a pastime bends the head: down to the phone / the book, forward onto the hand, and a
    // doze lets it sink (with a slow nod — held still with calm motion)
    let (pdx, pdy) = match pastime {
        SeatPastime::Phone | SeatPastime::Book => (if side { 1.0 } else { 0.0 }, -1.2),
        SeatPastime::ChinOnHand if side => (1.4, -1.0),
        SeatPastime::Doze => {
            let nod = motion::wave((t + l.phase * 5.0) * 0.9) * 0.5;
            (1.7, -2.8 + nod)
        }
        _ => (0.0, 0.0),
    };
    let head_x = head_x + pdx * busy;
    let head_y = head_y + pdy * busy;
    // drawn small, the head grows a little (see `legibility`): its centre rises so the chin
    // stays on the neck; `head_y` stays the body's reference (hands under the chin, the hair)
    let view = ViewPx::current();
    let help = legibility(view.map(|v| v.px_per_world() * l.height));
    let hk = head_scale(help);
    let head_cy = head_y + 14.0 * (hk - 1.0);

    // shadow
    let sp = pose.feet;
    let (srx, sry) = if sitting { (17.0, 6.0) } else { (14.0, 5.0) };
    soft_shadow(sp.x, sp.y - 1.0, srx * r.k, sry * r.k, 0.38);
    // a tight contact shadow right under the feet (it shrinks a touch as a walker's step
    // lifts the body) — grounds the figure on the bright, lamp-lit floor
    if !sitting {
        let lift = 1.0 - bob * 0.08;
        soft_shadow(sp.x, sp.y - 0.5, 9.0 * r.k * lift, 3.0 * r.k * lift, 0.5);
    }

    let top_t = tint_light(l.top, 0.06);
    let top_b = shade(l.top, 0.8);
    let rim_top = mix(l.top, c::LAVENDER_RIM, 0.45);
    let (apron_a, apron_b) = apron_colors(&l);

    let head = Head {
        c: r.p(head_x, head_cy),
        u: r.k * hk,
        s,
        facing: pose.facing,
        l: &l,
        view,
        help,
    };

    // ── long hair behind the back (facing us / profile)
    if !up && l.hair_style == HairStyle::Long {
        let hp = r.p(head_x - if side { 4.0 * hk } else { 0.0 }, head_cy);
        let w = if side { 22.0 } else { 30.0 } * hk;
        rrect_v(
            hp.x - w * r.k / 2.0,
            hp.y,
            w * r.k,
            30.0 * hk * r.k,
            9.0 * hk * r.k,
            l.hair,
            shade(l.hair, 0.8),
        );
    }

    // ── arms: hand positions
    let walk_sw = if moving { ph.sin() } else { 0.0 };
    let work = pose.pose == Pose::Work;
    let carry = pose.pose == Pose::Carry;
    // taking an order (profile only): pad up at the chest, the pen writing on it
    let order = pose.pose == Pose::Order && side;
    let pen = (act * 5.0).sin() * 1.6;
    let wk = (act * 6.0 + l.phase * 5.0).sin();
    let wk2 = (act * 6.0 + l.phase * 5.0).cos();

    // tray (behind the body when seen from behind)
    let tray_y = hip_y + 12.0;
    if carry && up {
        draw_tray(r.p(0.0, tray_y + 3.0), r.k, t, 15.0);
    }

    // the far arm in profile / arms behind the body from behind while working
    let sleeve_long = !matches!(l.top_style, TopStyle::Tee | TopStyle::Scrubs);
    // an arm from the shoulder `a` over the elbow `mid` to the hand `h`
    let arm_bent = |a: Vec2, mid: Vec2, h: Vec2, dark: f32| {
        let sleeve = shade(l.top, dark);
        r.cap(a, mid, 3.7, sleeve);
        let fore = if sleeve_long {
            sleeve
        } else {
            shade(l.skin, dark)
        };
        r.cap(mid, h, 3.3, fore);
        if l.top_style == TopStyle::Blazer {
            // paint on the cuff
            let cuff = mid + (h - mid) * 0.78;
            r.ell(cuff.x, cuff.y, 1.6, 1.3, shade(Color::from_hex(0xe0a53a), dark));
        }
        r.ell(h.x, h.y, 3.0, 3.0, shade(l.skin, dark));
    };
    let arm = |a: Vec2, h: Vec2, dark: f32| arm_bent(a, a + (h - a) * 0.55, h, dark);

    if side {
        let a = vec2(-0.5, sh_y - 2.5);
        let h = if order {
            vec2(12.0 + pen, sh_y - 9.0 + pen.abs() * 0.4)
        } else if carry || work {
            vec2(9.0, hip_y + 10.0)
        } else if sitting {
            match pastime {
                // the phone held up in front of the chest, the book at the lap
                SeatPastime::Phone => vec2(11.5, sh_y - 11.0),
                SeatPastime::Book => vec2(11.0, hip_y + 9.0),
                _ => vec2(7.0, hip_y + 5.0),
            }
        } else {
            vec2(-walk_sw * 6.0, hip_y + 1.0)
        };
        if sitting && pastime == SeatPastime::Phone {
            arm_bent(a, vec2(5.0, hip_y + 7.0), h, 0.72);
        } else {
            arm(a, h, 0.72);
        }
    }
    if up && (carry || work) {
        arm(vec2(-12.0, sh_y - 2.0), vec2(-8.0, hip_y + 12.0), 0.9);
        arm(vec2(12.0, sh_y - 2.0), vec2(8.0, hip_y + 12.0), 0.9);
    }

    // ── legs
    let leg_c = l.bottom;
    let leg_d = shade(l.bottom, 0.78);
    if sitting {
        if side {
            // thigh horizontal forward, shin down
            let hip = vec2(-1.0, hip_y - 2.0);
            let knee = vec2(12.0, hip_y - 3.0);
            let foot = vec2(13.0, 2.5);
            r.cap(hip, knee, 5.0, leg_d);
            r.cap(knee, foot, 4.2, leg_d);
            r.ell(foot.x + 2.0, 1.5, 4.6, 2.3, SHOE);
            r.cap(hip + vec2(0.0, 1.5), knee + vec2(1.0, 1.0), 5.0, leg_c);
            r.cap(knee + vec2(1.0, 1.0), foot + vec2(-1.0, 0.0), 4.2, leg_c);
            r.ell(foot.x + 1.0, 1.2, 4.8, 2.4, SHOE);
        } else if !up {
            for x in [-5.2_f32, 5.2] {
                r.cap(
                    vec2(x * 1.05, 18.0),
                    vec2(x * 1.05, 3.0),
                    4.1,
                    shade(l.bottom, 0.62),
                );
                r.ell(x * 1.05, 1.6, 4.6, 2.6, SHOE);
            }
        }
    } else if side {
        for (i, sgn) in [(0, -1.0_f32), (1, 1.0)] {
            let sw = walk_sw * sgn;
            let lift = if moving {
                (ph.cos() * sgn).max(0.0) * 2.5
            } else {
                0.0
            };
            let foot = vec2(sw * 7.0, 2.0 + lift);
            let col = if i == 0 { leg_d } else { leg_c };
            r.cap(vec2(0.0, hip_y - 2.0), foot, 4.3, col);
            r.ell(foot.x + 2.2, foot.y - 0.8, 4.8, 2.3, SHOE);
        }
    } else {
        for (x, sgn) in [(-5.0_f32, 1.0_f32), (5.0, -1.0)] {
            let lift = if moving {
                (ph.sin() * sgn).max(0.0) * 3.0
            } else {
                0.0
            };
            let foot = vec2(x, 2.5 + lift);
            r.cap(vec2(x, hip_y - 2.0), foot, 4.3, leg_c);
            r.cap(
                vec2(x + x.signum() * 1.6, hip_y - 4.0),
                foot + vec2(x.signum() * 1.6, 0.0),
                1.2,
                leg_d,
            );
            if !up {
                r.ell(x, foot.y - 1.0, 4.7, 2.7, SHOE);
                r.ell(
                    x - 1.2,
                    foot.y - 0.2,
                    1.6,
                    0.9,
                    alpha(c::LAVENDER_RIM, 0.35),
                );
            } else {
                r.ell(x, foot.y - 0.5, 4.5, 2.2, SHOE);
            }
        }
    }

    // ── hood behind the neck
    if l.top_style == TopStyle::Hoodie && !up {
        let p = r.p(if side { -6.0 } else { 0.0 }, sh_y + 1.0);
        ellipse_v(
            p.x,
            p.y,
            10.0 * r.k,
            4.6 * r.k,
            shade(l.top, 0.75),
            shade(l.top, 0.6),
        );
    }

    // ── torso
    let blazer = l.top_style == TopStyle::Blazer;
    // an oversized blazer: a little wider, the hem over the hips
    let tw = if side { 17.0 } else { 25.0 } + if blazer { 2.0 } else { 0.0 };
    let tx0 = if side { -8.0 } else { -12.5 } - if blazer { 1.0 } else { 0.0 };
    let coat_ext = match l.top_style {
        TopStyle::Coat if !sitting => 12.0,
        TopStyle::Blazer if !sitting => 5.0,
        _ => 0.0,
    };
    let t_top = sh_y + 1.5;
    let t_h = t_top - hip_y + 3.0 + coat_ext;
    // rim light
    let rp = r.p(tx0 - 1.0, t_top + 1.0);
    let rb = r.p(tx0 + tw - 1.0, t_top + 1.0 - t_h);
    rrect(
        rp.x.min(rb.x),
        rp.y,
        (rb.x - rp.x).abs(),
        rb.y - rp.y,
        7.0 * r.k,
        rim_top,
    );
    r.rr(tx0, t_top, tw, t_h, 7.0, top_t, top_b);
    // waist / bottom
    if !side && coat_ext == 0.0 {
        r.rr(
            tx0 + 1.0,
            hip_y + 4.0,
            tw - 2.0,
            6.0,
            3.0,
            shade(l.bottom, 0.95),
            shade(l.bottom, 0.85),
        );
    }

    // details of the cut (facing the camera)
    if !up && !side {
        match l.top_style {
            TopStyle::Shirt => {
                let col = tint_light(l.top, 0.35);
                poly(
                    &[
                        r.p(-5.0, sh_y + 1.5),
                        r.p(0.0, sh_y - 3.0),
                        r.p(-1.0, sh_y + 1.5),
                    ],
                    col,
                );
                poly(
                    &[
                        r.p(5.0, sh_y + 1.5),
                        r.p(1.0, sh_y + 1.5),
                        r.p(0.0, sh_y - 3.0),
                    ],
                    col,
                );
            }
            TopStyle::Cardigan => {
                r.rr(
                    -3.5,
                    sh_y,
                    7.0,
                    sh_y - hip_y - 2.0,
                    2.0,
                    c::CREAM,
                    shade(c::CREAM, 0.85),
                );
                for i in 0..3 {
                    r.ell(
                        4.6,
                        sh_y - 7.0 - i as f32 * 5.0,
                        0.9,
                        0.9,
                        shade(l.top, 0.55),
                    );
                }
            }
            TopStyle::Jacket | TopStyle::Coat | TopStyle::Blazer => {
                let d = shade(l.top, 0.7);
                poly(
                    &[
                        r.p(-6.0, sh_y + 1.0),
                        r.p(-1.0, sh_y - 9.0),
                        r.p(-2.5, sh_y + 1.0),
                    ],
                    d,
                );
                poly(
                    &[
                        r.p(6.0, sh_y + 1.0),
                        r.p(2.5, sh_y + 1.0),
                        r.p(1.0, sh_y - 9.0),
                    ],
                    d,
                );
                r.rr(
                    -0.5,
                    sh_y - 2.0,
                    1.0,
                    t_h - 4.0,
                    0.5,
                    shade(l.top, 0.65),
                    shade(l.top, 0.6),
                );
                if blazer {
                    for (x, y, rad, col) in PAINT_STAINS {
                        r.ell(x, sh_y + y, rad, rad * 0.8, Color::from_hex(col));
                    }
                }
            }
            TopStyle::Scrubs => {
                poly(
                    &[
                        r.p(-4.0, sh_y + 1.5),
                        r.p(4.0, sh_y + 1.5),
                        r.p(0.0, sh_y - 5.0),
                    ],
                    shade(l.skin, 0.92),
                );
                r.rr(
                    4.0,
                    sh_y - 9.0,
                    5.0,
                    4.0,
                    1.0,
                    shade(l.top, 0.85),
                    shade(l.top, 0.8),
                );
            }
            TopStyle::Sweater => {
                r.rr(
                    tx0 + 0.5,
                    hip_y + 4.0,
                    tw - 1.0,
                    3.0,
                    1.5,
                    shade(l.top, 0.78),
                    shade(l.top, 0.72),
                );
            }
            TopStyle::Hoodie => {
                if l.accessory == Accessory::ShiftellaLogo {
                    draw_shiftella_logo(r.p(-5.5, sh_y - 9.0), 4.2 * r.k);
                }
                r.cap(
                    vec2(-2.0, sh_y - 1.0),
                    vec2(-2.5, sh_y - 8.0),
                    0.6,
                    tint_light(l.top, 0.4),
                );
                r.cap(
                    vec2(2.0, sh_y - 1.0),
                    vec2(2.5, sh_y - 8.0),
                    0.6,
                    tint_light(l.top, 0.4),
                );
                r.rr(
                    -6.0,
                    hip_y + 9.0,
                    12.0,
                    5.0,
                    2.0,
                    shade(l.top, 0.85),
                    shade(l.top, 0.78),
                );
            }
            TopStyle::Tee => {}
        }
    }

    if blazer && side {
        r.ell(2.0, sh_y - 12.0, 1.7, 1.3, Color::from_hex(PAINT_STAINS[0].3));
    }

    // ── staff apron
    if l.apron {
        if up {
            // crossed straps and a bow at the back
            r.cap(vec2(-8.0, sh_y), vec2(6.0, hip_y + 6.0), 1.2, apron_a);
            r.cap(vec2(8.0, sh_y), vec2(-6.0, hip_y + 6.0), 1.2, apron_a);
            r.rr(tx0, hip_y + 6.0, tw, 2.4, 1.0, apron_a, apron_b);
            r.ell(-2.6, hip_y + 5.0, 2.6, 1.8, apron_a);
            r.ell(2.6, hip_y + 5.0, 2.6, 1.8, apron_a);
        } else {
            let (ax, aw) = if side { (1.0, 9.0) } else { (-9.5, 19.0) };
            let a_top = sh_y - 6.0;
            let a_bot = if sitting { hip_y - 2.0 } else { 9.0 + bob };
            r.rr(ax, a_top, aw, a_top - a_bot, 3.5, apron_a, apron_b);
            r.rr(
                ax - 0.5,
                hip_y + 7.0,
                aw + 1.0,
                1.6,
                0.8,
                tint_light(apron_a, 0.2),
                apron_a,
            );
            if !side {
                r.cap(vec2(-8.0, a_top), vec2(-10.5, sh_y), 1.1, apron_a);
                r.cap(vec2(8.0, a_top), vec2(10.5, sh_y), 1.1, apron_a);
                // Shiftella badge
                let b = r.p(-5.0, a_top - 4.0);
                glow(b.x, b.y, 3.2 * r.k, alpha(c::INDIGO_SOFT, 0.5));
                rrect(
                    b.x - 1.6 * r.k,
                    b.y - 1.6 * r.k,
                    3.2 * r.k,
                    3.2 * r.k,
                    1.0 * r.k,
                    c::INDIGO_SOFT,
                );
                ellipse(b.x, b.y, 0.7 * r.k, 0.7 * r.k, WHITE);
                // little pocket
                r.rr(
                    -4.5,
                    hip_y + 2.0,
                    9.0,
                    4.0,
                    1.5,
                    shade(apron_a, 0.9),
                    shade(apron_b, 0.9),
                );
            } else {
                r.cap(vec2(3.0, a_top), vec2(1.0, sh_y), 1.0, apron_a);
            }
        }
    }

    // ── scarf
    if l.accessory == Accessory::Scarf {
        let a = l.accent;
        let (x0, w) = if side { (-7.0, 15.0) } else { (-9.5, 19.0) };
        r.rr(
            x0,
            sh_y + 3.5,
            w,
            5.5,
            2.5,
            tint_light(a, 0.1),
            shade(a, 0.85),
        );
        if !up {
            let tx = if side { 3.0 } else { 4.0 };
            r.rr(tx, sh_y - 1.0, 4.0, 10.0, 1.6, a, shade(a, 0.75));
        }
    }

    // ── tray held in front
    if carry && !up {
        let tp = if side {
            r.p(13.0, tray_y + 1.0)
        } else {
            r.p(0.0, tray_y)
        };
        draw_tray(tp, r.k, t, if side { 10.0 } else { 13.0 });
    }

    // ── a seated pastime's prop: the phone in the far hand, the book on the lap
    if side && !dozing {
        match pastime {
            SeatPastime::Phone => draw_phone_side(&r, vec2(12.6, sh_y - 9.6), act, l.phase),
            SeatPastime::Book => draw_book_side(&r, hip_y, l.accent),
            _ => {}
        }
    }

    // ── thighs of a sitter facing us: towards the camera, over the bottom of the torso
    if sitting && pose.facing == Facing::Down {
        for x in [-5.2_f32, 5.2] {
            // a shadow under the knee, then the thigh: its top lit (a horizontal surface)
            r.ell(
                x * 1.05,
                15.5,
                5.2,
                2.2,
                alpha(Color::new(0.05, 0.03, 0.1, 1.0), 0.35),
            );
            r.cap(
                vec2(x, hip_y - 1.0),
                vec2(x * 1.05, 19.0),
                5.4,
                tint_light(leg_c, 0.12),
            );
            r.ell(x * 1.05, 18.0, 5.0, 2.6, shade(leg_c, 0.85));
            r.ell(
                x * 1.05 - 1.4,
                hip_y - 4.0,
                2.0,
                3.5,
                alpha(c::LAVENDER_RIM, 0.3),
            );
        }
    }

    // ── near arms
    if !side && !(up && (carry || work)) {
        for (x, sgn) in [(-12.5_f32, 1.0_f32), (12.5, -1.0)] {
            let a = vec2(x, sh_y - 2.0);
            let sx = x.signum();
            let h = if carry {
                vec2(sx * 9.0, tray_y - 1.0)
            } else if work {
                let w = if sx < 0.0 { wk } else { -wk };
                let w2 = if sx < 0.0 { wk2 } else { -wk2 };
                vec2(sx * 6.5 + w * 3.0, hip_y + 7.0 + w2 * 1.5)
            } else if sitting {
                match pastime {
                    // both hands round the phone / the book in the lap
                    SeatPastime::Phone if !up => vec2(sx * 3.4, hip_y + 2.0),
                    SeatPastime::Book if !up => vec2(sx * 7.6, hip_y + 3.0),
                    SeatPastime::ChinOnHand | SeatPastime::Doze if !up => {
                        vec2(sx * 3.2, hip_y - 4.0)
                    }
                    // hands on the knees
                    _ => vec2(sx * 7.5, hip_y - 6.0),
                }
            } else {
                // the arms swing with the step (forward = towards us, a touch inwards)
                vec2(
                    sx * (14.0 - (walk_sw * sgn).max(0.0) * 1.5),
                    hip_y + 1.0 + walk_sw * sgn * 3.2,
                )
            };
            arm(a, h, 1.0);
        }
        if sitting && !up {
            match pastime {
                SeatPastime::Phone => draw_phone_front(&r, vec2(0.0, hip_y + 4.0), act, l.phase),
                SeatPastime::Book => draw_book_front(&r, hip_y, l.accent),
                _ => {}
            }
        }
    } else if side {
        let a = vec2(1.0, sh_y - 2.5);
        let h = if order {
            vec2(11.0, sh_y - 13.0)
        } else if carry {
            vec2(12.0, tray_y - 1.0)
        } else if work {
            vec2(11.0 + wk * 2.0, hip_y + 9.0 + wk2 * 1.5)
        } else if sitting {
            seat_rest_hand(pastime, sh_y, hip_y, head_x, head_y)
        } else {
            vec2(walk_sw * 7.0, hip_y + 1.0)
        };
        if order {
            // the pad, tilted up towards her, held in the near hand
            let pc = r.p(14.5, sh_y - 9.0);
            let (pw, ph) = (9.0 * r.k, 12.0 * r.k);
            rrect(
                pc.x - pw / 2.0,
                pc.y - ph / 2.0,
                pw,
                ph,
                1.2 * r.k,
                c::CREAM,
            );
            draw_rectangle(
                pc.x - pw / 2.0,
                pc.y - ph / 2.0,
                pw,
                2.4 * r.k,
                c::INDIGO_600,
            );
            for k in 0..3 {
                let y = pc.y - ph / 2.0 + (4.5 + k as f32 * 2.4) * r.k;
                draw_line(
                    pc.x - pw / 2.0 + 1.5 * r.k,
                    y,
                    pc.x + pw / 2.0 - (1.5 + k as f32) * r.k,
                    y,
                    0.8,
                    c::INK,
                );
            }
            // the pen in the far hand, writing
            let tip = r.p(13.0 + pen, sh_y - 9.5);
            let end = r.p(10.0 + pen, sh_y - 4.0);
            draw_line(tip.x, tip.y, end.x, end.y, 1.6 * r.k, Color::from_hex(0x2c2a3e));
        }
        // (a sipping arm is drawn after the head: the cup goes in front of the face; so is
        // a hand under the chin)
        if !gesturing && !(sitting && pastime == SeatPastime::ChinOnHand) {
            if sitting && pastime == SeatPastime::Phone {
                arm_bent(a, vec2(6.0, hip_y + 6.0), h, 1.0);
            } else {
                arm(a, h, 1.0);
            }
        }
    }

    // ── neck and head
    let np = r.p(head_x, sh_y + 4.0);
    rrect_v(
        np.x - 3.6 * r.k,
        np.y - 3.0 * r.k,
        7.2 * r.k,
        6.0 * r.k,
        2.5 * r.k,
        shade(l.skin, 0.8),
        shade(l.skin, 0.88),
    );
    // a seated profile glancing to the room turns the head to us for a moment
    let turned = side && gest.glance > 0.5;
    let head = if turned {
        Head {
            facing: Facing::Down,
            s: 1.0,
            ..head
        }
    } else {
        head
    };
    head.hair_back();
    head.head_shape();
    if !up {
        let gaze = match pose.facing {
            Facing::Down if sitting => vec2(gest.glance, 0.4 - gest.glance.abs() * 0.4),
            // up at the tablemate across the table
            Facing::Left | Facing::Right if gest.glance < 0.0 => vec2(0.0, gest.glance * 0.9),
            _ if turned => vec2(0.6 * s, 0.1),
            _ if gesturing && gest.lift > 0.5 => vec2(0.0, 0.5),
            _ if !gesturing && matches!(pastime, SeatPastime::Phone | SeatPastime::Book) => {
                vec2(0.0, 0.8)
            }
            _ => Vec2::ZERO,
        };
        let blink = if dozing { 1.0 } else { blink_amount(t, l.phase) };
        head.face(expr, blink, gaze);
    }
    head.hair_front();
    head.accessory();

    // the phone's cool light on the face (hidden while the hand is away for a sip)
    if !up && !turned && pastime == SeatPastime::Phone && !gesturing {
        let fp = r.p(
            head_x + if side { 6.0 * hk } else { 0.0 },
            head_cy - 6.0 * hk,
        );
        glow(fp.x, fp.y, 9.0 * r.k, alpha(PHONE_LIGHT, 0.22));
    }
    // chin on hand: the near arm from the table edge up under the chin
    if side && sitting && pastime == SeatPastime::ChinOnHand && !gesturing {
        let a = vec2(1.0, sh_y - 2.5);
        let h = seat_rest_hand(pastime, sh_y, hip_y, head_x, head_y);
        arm_bent(a, vec2(14.0, hip_y + 11.0), h, 1.0);
    }

    // ── the sip / bite: the near arm takes the order from the table up to the mouth
    if let Some(d) = dish.filter(|_| gesturing) {
        let a = vec2(1.0, sh_y - 2.5);
        let rest = seat_rest_hand(pastime, sh_y, hip_y, head_x, head_y);
        // the order in rig units (forward = +x, up = +y)
        let to_rig = |w: Vec2| {
            let v = (w - pose.feet) / r.k;
            vec2(v.x * s, -v.y)
        };
        let dish_at = to_rig(d.at);
        // the arm stretches towards it (it can't reach across the whole table)
        let reach_pt = a + (dish_at + vec2(0.0, 4.0) - a).clamp_length_max(18.0);
        let mouth = vec2(head_x + 9.5 * hk, head_cy - 7.5 * hk);
        let h = if gest.lift > 0.0 {
            reach_pt.lerp(mouth + vec2(1.5, -2.0), gest.lift)
        } else {
            rest.lerp(reach_pt, gest.reach)
        };
        // the elbow drops below the shoulder as the hand comes up
        let straight = a + (h - a) * 0.55;
        let mid = straight.lerp(a + vec2(5.0, -12.0), gest.lift);
        let held = gest.lift.max(0.0);
        match d.kind {
            OrderKind::Drink { heat, glyph } if gest.in_hand => {
                // the cup slides from its spot on the table into the hand, then rides with it
                let grip = h + vec2(3.0, -2.5);
                let k_in = smooth01(held / 0.35);
                let at = r.p(dish_at.x, dish_at.y).lerp(r.p(grip.x, grip.y), k_in);
                match glyph {
                    Some(g) => {
                        let size = 10.0 * r.k;
                        super::handson::draw_cup_glyph(at - vec2(0.0, size * 0.36), size, g, None);
                        if g.steams() && heat > 0.02 {
                            draw_steam_ex(at - vec2(0.0, size * 0.9), t, 0.45 * r.k, heat);
                        }
                    }
                    None => draw_cup_ex(at, 0.8 * r.k, t, heat),
                }
            }
            OrderKind::Food { spoon } if gest.lift > 0.0 => {
                // a little fork / spoon with a bite on it, up from the plate
                let tip = r.p(h.x + 4.5, h.y + 2.5);
                let end = r.p(h.x - 1.0, h.y - 1.5);
                draw_line(tip.x, tip.y, end.x, end.y, 1.0 * r.k, c::STEEL_LIGHT);
                if spoon {
                    ellipse(tip.x, tip.y, 1.8 * r.k, 1.1 * r.k, c::STEEL_LIGHT);
                } else {
                    let bite = Color::from_hex(0xd9a35f);
                    ellipse(tip.x, tip.y - 0.6 * r.k, 1.7 * r.k, 1.3 * r.k, bite);
                }
            }
            _ => {}
        }
        arm_bent(a, mid, h, 1.0);
    }
}

/// The cool light of a phone screen (on the screen and on the face over it).
const PHONE_LIGHT: Color = Color::new(0.72, 0.8, 1.0, 1.0);

/// Where a seated guest in profile rests the near hand (rig units) for their pastime — and
/// where it comes back to after a sip.
fn seat_rest_hand(p: SeatPastime, sh_y: f32, hip_y: f32, head_x: f32, head_y: f32) -> Vec2 {
    match p {
        SeatPastime::Phone => vec2(10.5, sh_y - 13.0),
        SeatPastime::Book => vec2(8.0, hip_y + 5.5),
        SeatPastime::ChinOnHand => vec2(head_x + 7.0, head_y - 10.5),
        _ => vec2(9.0, hip_y + 4.0),
    }
}

/// A phone in profile held up at the chest (`at` = its centre, rig units): the case and the
/// lit screen turned to the face; a line of text drifts up (held still with calm motion).
fn draw_phone_side(r: &Rig, at: Vec2, act: f32, phase: f32) {
    let c0 = r.p(at.x, at.y);
    let (w, h) = (3.8 * r.k, 6.6 * r.k);
    // the screen faces the reader (the back of the figure): a lit side towards the face
    let sw = 2.2 * r.k;
    let sx = if r.s > 0.0 { c0.x - w / 2.0 } else { c0.x + w / 2.0 - sw };
    glow(sx + sw / 2.0, c0.y, 6.0 * r.k, alpha(PHONE_LIGHT, 0.4));
    rrect(c0.x - w / 2.0, c0.y - h / 2.0, w, h, 1.0 * r.k, c::INK);
    rrect(sx, c0.y - h / 2.0 + 0.5 * r.k, sw, h - r.k, 0.6 * r.k, PHONE_LIGHT);
    // a line of the feed drifts up the screen
    let scroll = ((act * 0.35 + phase * 3.0).fract()) * motion::amount();
    let ly = c0.y + h / 2.0 - 1.4 * r.k - scroll * (h - 2.8 * r.k);
    draw_rectangle(sx + 0.3 * r.k, ly, sw - 0.6 * r.k, 0.7 * r.k, alpha(c::INDIGO_600, 0.55));
}

/// A phone held in both hands in the lap, seen from the front: its dark back, the camera
/// dot, and the screen's glow spilling over the top edge.
fn draw_phone_front(r: &Rig, at: Vec2, act: f32, phase: f32) {
    let c0 = r.p(at.x, at.y);
    let (w, h) = (5.0 * r.k, 7.0 * r.k);
    glow(c0.x, c0.y - h * 0.55, 6.0 * r.k, alpha(PHONE_LIGHT, 0.3));
    rrect(c0.x - w / 2.0, c0.y - h / 2.0, w, h, 1.1 * r.k, c::INK);
    rrect(
        c0.x - w / 2.0 + 0.5 * r.k,
        c0.y - h / 2.0 - 0.3 * r.k,
        w - r.k,
        0.9 * r.k,
        0.4 * r.k,
        alpha(PHONE_LIGHT, 0.9),
    );
    ellipse(c0.x - 1.1 * r.k, c0.y - h / 2.0 + 1.5 * r.k, 0.6 * r.k, 0.6 * r.k, c::STEEL);
    // the screen's light breathes a little as the feed scrolls (steady with calm motion)
    let k = 0.25 + 0.1 * motion::pulse((act + phase * 9.0) * 1.3);
    glow(c0.x, c0.y - h * 0.7, 4.0 * r.k, alpha(PHONE_LIGHT, k));
}

/// An open book on the lap of a reader in profile, tilted up to the face: the cover under,
/// the pages on top with a few lines.
fn draw_book_side(r: &Rig, hip_y: f32, cover: Color) {
    // the book's long edge runs from the lap up and forward; `n` points up-and-back, to
    // the face, so the open pages show as a cream band above the cover's edge
    let (a, b) = (vec2(6.0, hip_y + 4.0), vec2(18.5, hip_y + 15.0));
    let d = (b - a).normalize();
    let n = vec2(-d.y, d.x);
    let cv = |p: Vec2| r.p(p.x, p.y);
    poly(&[cv(a), cv(b), cv(b - n * 1.4), cv(a - n * 1.4)], shade(cover, 0.62));
    poly(&[cv(a), cv(b), cv(b + n * 4.6), cv(a + n * 4.6)], c::CREAM);
    // the fold across the middle and a couple of lines of print on each page
    let mid = a.lerp(b, 0.5);
    let (m0, m1) = (cv(mid), cv(mid + n * 4.6));
    draw_line(m0.x, m0.y, m1.x, m1.y, 0.8 * r.k, shade(c::CREAM, 0.62));
    for (u, w) in [(0.15, 0.3), (0.6, 0.28)] {
        for k in [1.4_f32, 2.6, 3.7] {
            let p0 = cv(a.lerp(b, u) + n * k);
            let p1 = cv(a.lerp(b, u + w) + n * k);
            draw_line(p0.x, p0.y, p1.x, p1.y, 0.5 * r.k, alpha(c::INK, 0.35));
        }
    }
}

/// An open book held up in the lap, seen from the front: its two cover halves, the spine,
/// the pages' cream edge at the top.
fn draw_book_front(r: &Rig, hip_y: f32, cover: Color) {
    let top = r.p(-7.5, hip_y + 9.0);
    let (w, h) = (15.0 * r.k, 9.0 * r.k);
    rrect(top.x, top.y - 0.8 * r.k, w, 1.6 * r.k, 0.6 * r.k, c::CREAM);
    rrect_v(top.x, top.y, w, h, 1.0 * r.k, tint_light(cover, 0.1), shade(cover, 0.75));
    let sp = r.p(0.0, hip_y + 9.0);
    draw_rectangle(sp.x - 0.5 * r.k, sp.y, 1.0 * r.k, h, shade(cover, 0.55));
}

/// A tray with a cup (and steam) in a waiter's hands.
fn draw_tray(p: Vec2, k: f32, t: f32, rx: f32) {
    soft_shadow(p.x, p.y + 3.0 * k, rx * k, 3.0 * k, 0.25);
    ellipse_v(
        p.x,
        p.y + 1.2 * k,
        rx * k,
        3.8 * k,
        shade(c::STEEL, 0.8),
        shade(c::STEEL_DARK, 0.9),
    );
    ellipse_v(p.x, p.y, rx * k, 3.6 * k, c::STEEL_LIGHT, c::STEEL);
    draw_cup(p + vec2(-2.0 * k, -k), k * 0.9, t, true);
}

/// A cup on a surface (`p` = the bottom point), optionally steaming.
pub fn draw_cup(p: Vec2, k: f32, t: f32, steaming: bool) {
    draw_cup_ex(p, k, t, if steaming { 1.0 } else { 0.0 });
}

/// A cup whose steam thins out as it cools: `heat` 0 (cold, none) … 1 (just served).
pub fn draw_cup_ex(p: Vec2, k: f32, t: f32, heat: f32) {
    let w = 6.0 * k;
    let h = 5.0 * k;
    // handle
    draw_circle_lines(
        p.x + w * 0.62,
        p.y - h * 0.55,
        1.6 * k,
        0.9 * k,
        shade(c::CREAM, 0.85),
    );
    rrect_v(
        p.x - w / 2.0,
        p.y - h,
        w,
        h,
        1.8 * k,
        c::CREAM,
        shade(c::CREAM, 0.78),
    );
    ellipse(p.x, p.y - h, w / 2.0, 1.3 * k, shade(c::CREAM, 0.92));
    ellipse(
        p.x,
        p.y - h + 0.2 * k,
        w / 2.0 - 0.8 * k,
        0.9 * k,
        Color::from_hex(0x6b3e26),
    );
    if heat > 0.02 {
        draw_steam_ex(p - vec2(0.0, h + 1.0 * k), t, 0.6 * k, heat);
    }
}

/// A paper cup to go (`p` = the bottom point): a tapered white cup, a kraft sleeve, a dark
/// lid with its sip slot — what a guest who found no seat walks out with.
pub fn draw_paper_cup(p: Vec2, k: f32) {
    let h = 9.0 * k;
    let (bot, top) = (2.6 * k, 3.4 * k);
    let paper = Color::from_hex(0xfbf7ef);
    let paper_dark = shade(paper, 0.8);
    // the tapered body (a trapezoid: wider at the top)
    let (a, b) = (vec2(p.x - bot, p.y), vec2(p.x + bot, p.y));
    let (c2, d) = (vec2(p.x + top, p.y - h), vec2(p.x - top, p.y - h));
    draw_triangle(a, b, c2, paper_dark);
    draw_triangle(a, c2, d, paper);
    // the kraft sleeve
    let (s0, s1) = (0.3, 0.68);
    let w_at = |f: f32| bot + (top - bot) * f;
    let sleeve = Color::from_hex(0xb07a4c);
    let (sa, sb) = (
        vec2(p.x - w_at(s0), p.y - h * s0),
        vec2(p.x + w_at(s0), p.y - h * s0),
    );
    let (sc, sd) = (
        vec2(p.x + w_at(s1), p.y - h * s1),
        vec2(p.x - w_at(s1), p.y - h * s1),
    );
    draw_triangle(sa, sb, sc, shade(sleeve, 0.85));
    draw_triangle(sa, sc, sd, sleeve);
    // the lid
    draw_rectangle(
        p.x - top - 0.6 * k,
        p.y - h - 1.6 * k,
        2.0 * top + 1.2 * k,
        1.8 * k,
        c::WOOD_DARK,
    );
    ellipse(
        p.x,
        p.y - h - 1.6 * k,
        top * 0.7,
        0.8 * k,
        shade(c::WOOD_DARK, 1.25),
    );
}

/// Steam: a few wavy wisps rising and fading. Stateless.
pub fn draw_steam(base: Vec2, t: f32, strength: f32) {
    draw_steam_ex(base, t, strength, 1.0);
}

/// Steam of a cooling drink: `heat` 0..1 thins the wisps (fainter, one fewer when lukewarm).
pub fn draw_steam_ex(base: Vec2, t: f32, strength: f32, heat: f32) {
    let heat = heat.clamp(0.0, 1.0);
    let seed = (base.x * 13.0 + base.y * 7.0) as i32 as u32;
    let wisps = if heat < 0.45 { 2 } else { 3 };
    for i in 0..wisps {
        let life = 1.8;
        let off = i as f32 / 3.0 * life + hash01(seed + i) * 0.3;
        let a = ((t + off) % life) / life; // 0..1 age
        let rise = a * 16.0 * strength.max(0.3) * 1.6;
        let wob =
            ((t * 2.3 + i as f32 * 2.1).sin() * 2.2 + (a * 6.0).sin() * 1.2) * strength.max(0.5);
        let x = base.x + (i as f32 - 1.0) * 2.0 * strength + wob;
        let y = base.y - rise;
        let fade = (a * (1.0 - a) * 4.0).clamp(0.0, 1.0);
        let r = (2.2 + a * 3.5) * strength.max(0.4) * 1.3;
        let a = 0.33 * fade * (0.25 + 0.75 * heat);
        glow(x, y, r, Color::new(0.93, 0.92, 1.0, a));
    }
}

// ───────────────────────── bot ─────────────────────────

fn bot_face(c0: Vec2, u: f32, expr: Expression, t: f32, phase: f32) {
    let body_t = tint_light(c::INDIGO, 0.15);
    let body_b = c::INDIGO_600;
    // antenna
    let tip = c0 + vec2(0.0, -17.0 * u + (t * 3.0).sin() * 0.6 * u);
    draw_line(
        c0.x,
        c0.y - 10.0 * u,
        tip.x,
        tip.y,
        1.4 * u,
        shade(c::INDIGO_600, 0.8),
    );
    glow(tip.x, tip.y, 5.0 * u, alpha(c::INDIGO_SOFT, 0.6));
    ellipse(
        tip.x,
        tip.y,
        2.0 * u,
        2.0 * u,
        tint_light(c::INDIGO_SOFT, 0.4),
    );
    // speaker ears
    ellipse_v(
        c0.x - 13.0 * u,
        c0.y,
        2.8 * u,
        4.5 * u,
        c::VIOLET_SOFT,
        c::VIOLET,
    );
    ellipse_v(
        c0.x + 13.0 * u,
        c0.y,
        2.8 * u,
        4.5 * u,
        c::VIOLET_SOFT,
        c::VIOLET,
    );
    // rim
    rrect(
        c0.x - 12.6 * u,
        c0.y - 11.4 * u,
        24.0 * u,
        22.0 * u,
        7.5 * u,
        c::LAVENDER_RIM,
    );
    rrect_v(
        c0.x - 12.0 * u,
        c0.y - 11.0 * u,
        24.0 * u,
        22.0 * u,
        7.5 * u,
        body_t,
        body_b,
    );
    // screen face
    rrect_v(
        c0.x - 9.0 * u,
        c0.y - 7.0 * u,
        18.0 * u,
        13.5 * u,
        5.0 * u,
        Color::from_hex(0x1b1a2e),
        Color::from_hex(0x24203f),
    );
    let eye = tint_light(c::INDIGO_SOFT, 0.35);
    let blink = blink_amount(t, phase) > 0.5;
    for ex in [-4.2_f32, 4.2] {
        let p = c0 + vec2(ex * u, -1.2 * u);
        glow(p.x, p.y, 4.0 * u, alpha(c::INDIGO_GLOW, 0.45));
        match expr {
            Expression::Smile | Expression::Laugh => arc(
                p + vec2(0.0, 1.0 * u),
                2.4 * u,
                2.2 * u,
                PI * 1.1,
                PI * 1.9,
                1.3 * u,
                eye,
            ),
            Expression::Surprised => {
                draw_circle_lines(p.x, p.y, 2.4 * u, 1.1 * u, eye);
            }
            Expression::Sad => {
                draw_line(
                    p.x - 2.0 * u,
                    p.y - (ex.signum() * 0.8) * u,
                    p.x + 2.0 * u,
                    p.y + (ex.signum() * 0.8) * u,
                    1.3 * u,
                    eye,
                );
            }
            Expression::Tired => draw_line(
                p.x - 2.2 * u,
                p.y + 0.5 * u,
                p.x + 2.2 * u,
                p.y + 0.5 * u,
                1.3 * u,
                eye,
            ),
            _ if blink => draw_line(p.x - 2.0 * u, p.y, p.x + 2.0 * u, p.y, 1.2 * u, eye),
            _ => ellipse(p.x, p.y, 1.7 * u, 2.3 * u, eye),
        }
    }
    let m = c0 + vec2(0.0, 3.4 * u);
    match expr {
        Expression::Laugh => ellipse(m.x, m.y, 2.0 * u, 1.4 * u, eye),
        Expression::Surprised => draw_circle_lines(m.x, m.y, 1.1 * u, 0.8 * u, eye),
        Expression::Sad => arc(
            m + vec2(0.0, 1.0 * u),
            2.0 * u,
            1.0 * u,
            PI * 1.2,
            PI * 1.8,
            0.9 * u,
            eye,
        ),
        Expression::Thinking => draw_line(
            m.x - 1.0 * u,
            m.y,
            m.x + 2.2 * u,
            m.y - 0.6 * u,
            0.9 * u,
            eye,
        ),
        _ => arc(m, 2.0 * u, 1.2 * u, PI * 0.2, PI * 0.8, 0.9 * u, eye),
    }
    // cheeks
    ellipse(
        c0.x - 8.0 * u,
        c0.y + 3.0 * u,
        1.6 * u,
        1.0 * u,
        alpha(BLUSH, 0.5),
    );
    ellipse(
        c0.x + 8.0 * u,
        c0.y + 3.0 * u,
        1.6 * u,
        1.0 * u,
        alpha(BLUSH, 0.5),
    );
    // highlight
    rrect(
        c0.x - 10.0 * u,
        c0.y - 10.0 * u,
        7.0 * u,
        2.0 * u,
        1.0 * u,
        alpha(WHITE, 0.35),
    );
}

fn draw_bot_world(l: &PersonLook, pose: &PersonPose) {
    let k = l.height * 1.25;
    let hover = (pose.t * 2.0 + l.phase * 6.0).sin() * 2.0;
    soft_shadow(
        pose.feet.x,
        pose.feet.y,
        10.0 * k,
        4.0 * k,
        0.3 - hover * 0.03,
    );
    let c0 = pose.feet + vec2(0.0, (-34.0 + hover) * k);
    glow(c0.x, c0.y + 14.0 * k, 9.0 * k, alpha(c::INDIGO_GLOW, 0.35));
    bot_face(c0, k * 0.9, Expression::Smile, pose.t, l.phase);
}

// ───────────────────────── portrait ─────────────────────────

/// A portrait (head + shoulders) for dialogues. `rect` is in the current camera (usually UI),
/// transparent background: the UI draws the frame. Breathing and blinking follow `t`.
pub fn draw_portrait(look: &PersonLook, expression: Expression, rect: Rect, t: f32) {
    let l = toned(look);
    let breath = ((t + l.phase * 7.0) * 1.9).sin();
    let hh = rect.h;
    if l.bot {
        let u = hh / 46.0;
        let c0 = vec2(rect.center().x, rect.y + hh * 0.52 + breath * 0.008 * hh);
        glow(c0.x, c0.y + 16.0 * u, 12.0 * u, alpha(c::INDIGO_GLOW, 0.35));
        bot_face(c0, u, expression, t, l.phase);
        return;
    }
    let r = hh * 0.25;
    let u = r / 14.0;
    let cx = rect.center().x;
    let head_c = vec2(cx, rect.y + hh * 0.41 + breath * 0.006 * hh);
    let sh_top = rect.y + hh * 0.72 + breath * 0.01 * hh;
    let bottom = rect.y + hh;

    // long hair behind the shoulders
    if l.hair_style == HairStyle::Long {
        rrect_v(
            head_c.x - 16.0 * u,
            head_c.y - 6.0 * u,
            32.0 * u,
            34.0 * u,
            9.0 * u,
            l.hair,
            shade(l.hair, 0.78),
        );
    }

    // shoulders (bust) with rim light from the top-right
    let bw = 3.7 * r;
    let rim_top = mix(l.top, c::LAVENDER_RIM, 0.5);
    // shoulders: only the top is rounded, the bottom is cut straight by the portrait edge
    let rad = r * 0.9;
    let (ct, cb) = (tint_light(l.top, 0.06), shade(l.top, 0.72));
    rrect_top(
        cx - bw / 2.0 + 1.2 * u,
        sh_top - 1.2 * u,
        bw,
        bottom - sh_top + 1.2 * u,
        rad,
        rim_top,
        alpha(rim_top, 0.3),
    );
    rrect_top(cx - bw / 2.0, sh_top, bw, bottom - sh_top, rad, ct, cb);
    if l.top_style == TopStyle::Hoodie {
        ellipse_v(
            cx,
            sh_top + 1.0 * u,
            13.0 * u,
            4.6 * u,
            shade(l.top, 0.7),
            shade(l.top, 0.6),
        );
    }
    // neck
    rrect_v(
        cx - 4.2 * u,
        head_c.y + 8.0 * u,
        8.4 * u,
        sh_top - head_c.y - 6.0 * u,
        3.0 * u,
        shade(l.skin, 0.78),
        shade(l.skin, 0.86),
    );
    // neckline / collar
    let neck_y = sh_top + 0.5 * u;
    match l.top_style {
        TopStyle::Shirt => {
            let col = tint_light(l.top, 0.35);
            poly(
                &[
                    vec2(cx - 7.0 * u, neck_y - 1.0 * u),
                    vec2(cx, neck_y + 5.0 * u),
                    vec2(cx - 1.0 * u, neck_y - 1.0 * u),
                ],
                col,
            );
            poly(
                &[
                    vec2(cx + 7.0 * u, neck_y - 1.0 * u),
                    vec2(cx + 1.0 * u, neck_y - 1.0 * u),
                    vec2(cx, neck_y + 5.0 * u),
                ],
                col,
            );
        }
        TopStyle::Scrubs => {
            poly(
                &[
                    vec2(cx - 5.0 * u, neck_y - 0.5 * u),
                    vec2(cx + 5.0 * u, neck_y - 0.5 * u),
                    vec2(cx, neck_y + 7.0 * u),
                ],
                shade(l.skin, 0.9),
            );
        }
        TopStyle::Cardigan => {
            rrect_v(
                cx - 4.5 * u,
                neck_y,
                9.0 * u,
                bottom - neck_y,
                2.0 * u,
                c::CREAM,
                shade(c::CREAM, 0.8),
            );
            for i in 0..2 {
                ellipse(
                    cx + 6.0 * u,
                    neck_y + (5.0 + i as f32 * 6.0) * u,
                    1.0 * u,
                    1.0 * u,
                    shade(l.top, 0.5),
                );
            }
        }
        TopStyle::Jacket | TopStyle::Coat | TopStyle::Blazer => {
            let d = shade(l.top, 0.68);
            poly(
                &[
                    vec2(cx - 9.0 * u, neck_y - 0.5 * u),
                    vec2(cx - 1.5 * u, bottom),
                    vec2(cx - 4.0 * u, bottom),
                    vec2(cx - 11.0 * u, neck_y + 4.0 * u),
                ],
                d,
            );
            poly(
                &[
                    vec2(cx + 9.0 * u, neck_y - 0.5 * u),
                    vec2(cx + 11.0 * u, neck_y + 4.0 * u),
                    vec2(cx + 4.0 * u, bottom),
                    vec2(cx + 1.5 * u, bottom),
                ],
                d,
            );
            ellipse(cx, neck_y + 1.5 * u, 4.5 * u, 2.2 * u, shade(l.skin, 0.85));
            if l.top_style == TopStyle::Blazer {
                for (x, y, rad, col) in PAINT_STAINS {
                    ellipse(
                        cx + x * 1.6 * u,
                        sh_top - y * 0.8 * u,
                        rad * 1.2 * u,
                        rad * 0.95 * u,
                        Color::from_hex(col),
                    );
                }
            }
        }
        _ => {
            ellipse(cx, neck_y + 0.6 * u, 5.0 * u, 2.4 * u, shade(l.skin, 0.84));
        }
    }
    if l.accessory == Accessory::ShiftellaLogo {
        draw_shiftella_logo(vec2(cx - 9.0 * u, sh_top + 11.0 * u), 5.5 * u);
    }
    // apron
    if l.apron {
        let (aa, ab) = apron_colors(&l);
        let top = sh_top + 9.0 * u;
        rrect_v(cx - 10.0 * u, top, 20.0 * u, bottom - top, 3.0 * u, aa, ab);
        capsule(
            vec2(cx - 9.0 * u, top + 1.0 * u),
            vec2(cx - 12.0 * u, sh_top + 0.5 * u),
            1.4 * u,
            aa,
        );
        capsule(
            vec2(cx + 9.0 * u, top + 1.0 * u),
            vec2(cx + 12.0 * u, sh_top + 0.5 * u),
            1.4 * u,
            aa,
        );
        let b = vec2(cx - 5.0 * u, top + 4.5 * u);
        glow(b.x, b.y, 4.0 * u, alpha(c::INDIGO_SOFT, 0.5));
        rrect(
            b.x - 2.0 * u,
            b.y - 2.0 * u,
            4.0 * u,
            4.0 * u,
            1.2 * u,
            c::INDIGO_SOFT,
        );
        ellipse(b.x, b.y, 0.9 * u, 0.9 * u, WHITE);
    }
    if l.accessory == Accessory::Scarf {
        let a = l.accent;
        rrect_v(
            cx - 12.0 * u,
            sh_top - 3.0 * u,
            24.0 * u,
            7.0 * u,
            3.0 * u,
            tint_light(a, 0.1),
            shade(a, 0.8),
        );
        rrect_v(
            cx + 3.0 * u,
            sh_top + 2.0 * u,
            5.0 * u,
            13.0 * u,
            2.0 * u,
            a,
            shade(a, 0.7),
        );
    }

    let head = Head {
        c: head_c,
        u,
        s: 1.0,
        facing: Facing::Down,
        l: &l,
        // (a portrait is drawn at its own size: only the pixel floors, never a bigger head)
        view: ViewPx::current(),
        help: 0.0,
    };
    head.hair_back();
    // rim light from the top-right for the portrait
    let pr = head_c + vec2(1.0, -1.0) * u;
    ellipse(
        pr.x,
        pr.y,
        14.0 * u,
        13.8 * u,
        mix(l.skin, c::LAVENDER_RIM, 0.6),
    );
    head.head_shape();
    let gaze = match expression {
        Expression::Thinking => vec2(1.4, -1.0),
        Expression::Sad | Expression::Tired => vec2(0.0, 0.6),
        _ => vec2(((t * 0.4 + l.phase * 9.0).sin() * 0.6).round() * 0.5, 0.0),
    };
    head.face(expression, blink_amount(t, l.phase), gaze);
    head.hair_front();
    head.accessory();
}

// ───────────────────────── Shiftella logo and laptop ─────────────────────────

/// The Shiftella logo: an indigo rounded square with a white "S".
/// `c` = centre, `size` = side. For the hoodie patch, the laptop sticker, signs.
pub fn draw_shiftella_logo(c0: Vec2, size: f32) {
    let h = size / 2.0;
    glow(c0.x, c0.y, size * 1.1, alpha(c::INDIGO_GLOW, 0.35));
    // the crisp pre-rasterised logo (Inter "S"); the strokes below are the headless fallback
    if super::brand::draw_app_logo(c0, size) {
        return;
    }
    rrect_v(
        c0.x - h,
        c0.y - h,
        size,
        size,
        size * 0.28,
        c::INDIGO_GLOW,
        c::INDIGO_600,
    );
    let w = (size * 0.11).max(0.6);
    let r = size * 0.2;
    arc(
        c0 + vec2(0.0, -r * 0.95),
        r,
        r * 0.95,
        PI * 0.45,
        PI * 1.95,
        w,
        WHITE,
    );
    arc(
        c0 + vec2(0.0, r * 0.95),
        r,
        r * 0.95,
        PI * 1.45,
        PI * 2.95,
        w,
        WHITE,
    );
}

/// A neutral sticker: a cream crescent on a dark disc (radius `r`).
fn draw_moon_sticker(c0: Vec2, r: f32) {
    ellipse(c0.x, c0.y, r, r, Color::from_hex(0x2a2550));
    ellipse(c0.x, c0.y, r * 0.7, r * 0.7, c::CREAM);
    ellipse(
        c0.x + r * 0.32,
        c0.y - r * 0.22,
        r * 0.58,
        r * 0.58,
        Color::from_hex(0x2a2550),
    );
}

/// A laptop on a table. `p` — the point on the table top under the laptop's centre (world px),
/// `user_facing` — where its owner looks (the screen faces them). From behind the lid shows
/// a small moon sticker, from the front a glowing screen. For light add `Light::phone(p)`.
pub fn draw_laptop(p: Vec2, user_facing: Facing, t: f32) {
    let shell = Color::from_hex(0x3a3d52);
    let shell_l = Color::from_hex(0x5a5f7a);
    let glow_on = 0.85 + (t * 0.7).sin() * 0.05;
    soft_shadow(p.x + 1.0, p.y + 1.0, 13.0, 5.0, 0.35);
    match user_facing {
        Facing::Up | Facing::Down => {
            // base
            rrect_v(p.x - 12.0, p.y - 4.0, 24.0, 7.0, 2.0, shell_l, shell);
            let (lx, ly, lw, lh) = (p.x - 11.0, p.y - 20.0, 22.0, 16.0);
            if user_facing == Facing::Up {
                // owner has their back to us → we see the screen
                rrect_v(lx, ly, lw, lh, 2.0, shell, shade(shell, 0.8));
                rrect_v(
                    lx + 1.5,
                    ly + 1.5,
                    lw - 3.0,
                    lh - 3.0,
                    1.0,
                    alpha(c::INDIGO_SOFT, glow_on),
                    alpha(c::INDIGO_600, glow_on),
                );
                for i in 0..3 {
                    let y = ly + 4.5 + i as f32 * 3.2;
                    draw_line(
                        lx + 4.0,
                        y,
                        lx + 4.0 + 6.0 + (i % 2) as f32 * 6.0,
                        y,
                        0.9,
                        alpha(WHITE, 0.7),
                    );
                }
                glow(p.x, ly + lh / 2.0, 18.0, alpha(c::INDIGO_GLOW, 0.35));
            } else {
                // owner faces us → the back of the lid with its sticker
                rrect_v(lx, ly, lw, lh, 2.0, shell_l, shell);
                draw_moon_sticker(vec2(p.x + 4.0, ly + lh / 2.0 - 2.0), 4.0);
                glow(p.x, p.y - 2.0, 14.0, alpha(c::INDIGO_GLOW, 0.25));
            }
        }
        Facing::Left | Facing::Right => {
            // in profile: the base and the tilted lid, the screen faces its owner
            // hinge and lid on the side away from the owner
            let s = if user_facing == Facing::Right {
                1.0
            } else {
                -1.0
            };
            rrect_v(p.x - 11.0, p.y - 4.0, 22.0, 6.0, 2.0, shell_l, shell);
            let hinge = vec2(p.x + s * 9.0, p.y - 3.0);
            let top = hinge + vec2(s * 4.0, -16.0);
            // screen light on the base and towards the owner
            glow(
                p.x - s * 4.0,
                p.y - 8.0,
                16.0,
                alpha(c::INDIGO_GLOW, 0.35 * glow_on),
            );
            quad(
                [
                    hinge + vec2(0.0, 4.0),
                    top + vec2(0.0, 3.0),
                    top + vec2(-s * 3.0, 4.0),
                    hinge + vec2(-s * 3.0, 4.5),
                ],
                [shell, shell_l, shell_l, shell],
            );
            draw_line(hinge.x, hinge.y, top.x, top.y, 3.0, shell_l);
            draw_line(
                hinge.x - s * 1.6,
                hinge.y,
                top.x - s * 1.6,
                top.y + 0.5,
                1.2,
                alpha(c::INDIGO_SOFT, 0.9 * glow_on),
            );
            draw_moon_sticker(hinge.lerp(top, 0.55) + vec2(s * 1.4, 0.0), 2.6);
        }
    }
}

// ───────────────────────── emotes and selection ─────────────────────────

/// An emote bubble over the head. `anchor` — see `emote_anchor`.
pub fn draw_emote(anchor: Vec2, emote: Emote) {
    draw_emote_ex(anchor, emote, 1.0, 0.0);
}

/// An emote with a pop-in animation: `age` — seconds since shown, `t` — global time.
pub fn draw_emote_ex(anchor: Vec2, emote: Emote, age: f32, t: f32) {
    let a = (age / 0.28).clamp(0.0, 1.0);
    // easeOutBack — it "pops"
    let c1 = 1.70158;
    let pop = 1.0 + (c1 + 1.0) * (a - 1.0).powi(3) + c1 * (a - 1.0).powi(2);
    let k = pop.max(0.0) * super::handson::world_icon_scale();
    if k <= 0.01 {
        return;
    }
    let bob = (t * 2.4).sin() * 1.2;
    let c0 = anchor + vec2(0.0, -12.0 * k + bob);
    let (w, h) = (22.0 * k, 19.0 * k);
    soft_shadow(c0.x, c0.y + 3.0 * k, 14.0 * k, 11.0 * k, 0.35);
    let bg = Color::from_hex(0xf6f3ff);
    // tail
    poly(
        &[
            c0 + vec2(-3.5 * k, h * 0.4),
            c0 + vec2(3.5 * k, h * 0.4),
            c0 + vec2(0.0, h * 0.5 + 5.0 * k),
        ],
        shade(bg, 0.93),
    );
    rrect_v(
        c0.x - w / 2.0,
        c0.y - h / 2.0,
        w,
        h,
        7.0 * k,
        bg,
        Color::from_hex(0xe3defa),
    );
    let u = k;
    match emote {
        Emote::Coffee => {
            draw_cup(c0 + vec2(-u, 5.0 * u), 1.25 * u, t, false);
            for i in 0..2 {
                let x = c0.x + (-3.0 + i as f32 * 3.0) * u;
                let w = ((t * 3.0 + i as f32).sin()) * 1.0 * u;
                draw_line(
                    x,
                    c0.y - 2.5 * u,
                    x + w,
                    c0.y - 6.5 * u,
                    1.1 * u,
                    alpha(c::INDIGO_GLOW, 0.8),
                );
            }
        }
        Emote::Heart => {
            let beat = 1.0 + ((t * 5.0).sin().max(0.0)).powi(4) * 0.12;
            let v = u * beat;
            ellipse(c0.x - 2.7 * v, c0.y - 1.5 * v, 3.4 * v, 3.4 * v, c::ROSE);
            ellipse(c0.x + 2.7 * v, c0.y - 1.5 * v, 3.4 * v, 3.4 * v, c::ROSE);
            poly(
                &[
                    c0 + vec2(-5.9 * v, -0.4 * v),
                    c0 + vec2(5.9 * v, -0.4 * v),
                    c0 + vec2(0.0, 6.0 * v),
                ],
                c::ROSE,
            );
            ellipse(
                c0.x - 3.4 * v,
                c0.y - 2.6 * v,
                1.2 * v,
                0.9 * v,
                alpha(WHITE, 0.6),
            );
        }
        Emote::Zzz => {
            let col = c::INDIGO_600;
            for (i, (dx, dy, s)) in [(-4.5, 3.0, 3.2), (1.0, -1.0, 2.5), (5.0, -4.5, 1.8)]
                .iter()
                .enumerate()
            {
                let f = ((t * 1.5 - i as f32 * 0.3).sin() * 0.5 + 0.5) * 0.4 + 0.6;
                let p = c0 + vec2(*dx, *dy) * u;
                let s = s * u;
                let col = alpha(col, f);
                draw_line(p.x - s, p.y - s, p.x + s, p.y - s, 1.2 * u, col);
                draw_line(p.x + s, p.y - s, p.x - s, p.y + s, 1.2 * u, col);
                draw_line(p.x - s, p.y + s, p.x + s, p.y + s, 1.2 * u, col);
            }
        }
        Emote::Angry => {
            let col = Color::from_hex(0xe04a5f);
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let p = c0 + vec2(sx * 2.6, sy * 2.6) * u;
                // the corners of the "vein" bend outwards
                let a0 = (sy).atan2(sx) + PI - 0.9;
                arc(
                    p + vec2(sx, sy) * 2.4 * u,
                    2.6 * u,
                    2.6 * u,
                    a0,
                    a0 + 1.8,
                    1.4 * u,
                    col,
                );
            }
        }
        Emote::Note => {
            let p = c0 + vec2(-5.0, -6.0) * u;
            rrect(
                p.x,
                p.y,
                10.0 * u,
                12.0 * u,
                1.2 * u,
                Color::from_hex(0xfff3c9),
            );
            poly(
                &[
                    p + vec2(7.0, 0.0) * u,
                    p + vec2(10.0, 0.0) * u,
                    p + vec2(10.0, 3.0) * u,
                ],
                Color::from_hex(0xe5d39a),
            );
            for i in 0..3 {
                let y = p.y + (4.0 + i as f32 * 2.6) * u;
                draw_line(
                    p.x + 2.0 * u,
                    y,
                    p.x + (8.0 - i as f32 * 1.5) * u,
                    y,
                    0.8 * u,
                    c::INDIGO,
                );
            }
        }
        Emote::Music => {
            let col = c::VIOLET;
            let sway = (t * 3.0).sin() * 0.8 * u;
            let a = c0 + vec2(-3.5 * u + sway, 4.0 * u);
            let b = c0 + vec2(3.5 * u + sway, 2.5 * u);
            ellipse(a.x, a.y, 2.4 * u, 1.8 * u, col);
            ellipse(b.x, b.y, 2.4 * u, 1.8 * u, col);
            draw_line(
                a.x + 2.0 * u,
                a.y,
                a.x + 2.0 * u,
                a.y - 9.0 * u,
                1.1 * u,
                col,
            );
            draw_line(
                b.x + 2.0 * u,
                b.y,
                b.x + 2.0 * u,
                b.y - 9.0 * u,
                1.1 * u,
                col,
            );
            draw_line(
                a.x + 2.0 * u,
                a.y - 9.0 * u,
                b.x + 2.0 * u,
                b.y - 9.0 * u,
                2.2 * u,
                col,
            );
        }
        Emote::Exclamation => {
            let col = c::AMBER_DEEP;
            capsule(
                c0 + vec2(0.0, -6.0 * u),
                c0 + vec2(0.0, 1.5 * u),
                1.9 * u,
                col,
            );
            ellipse(c0.x, c0.y + 5.5 * u, 2.0 * u, 2.0 * u, col);
        }
        Emote::Sparkle => {
            let gold = Color::from_hex(0xf2b84b);
            let tw = 0.85 + 0.15 * (t * 6.0).sin();
            glow(c0.x, c0.y, 9.0 * u, alpha(c::AMBER, 0.45));
            super::handson::sparkle(c0 + vec2(-1.0, 0.5) * u, 6.4 * u * tw, gold);
            super::handson::sparkle(
                c0 + vec2(-1.0, 0.5) * u,
                2.6 * u * tw,
                Color::from_hex(0xfff6d8),
            );
            super::handson::sparkle(
                c0 + vec2(5.6, -4.6) * u,
                2.4 * u * (1.9 - tw),
                c::VIOLET_SOFT,
            );
            super::handson::sparkle(c0 + vec2(5.0, 4.4) * u, 1.6 * u * tw, gold);
        }
        Emote::Smile => {
            let face = Color::from_hex(0xf2c860);
            ellipse_v(
                c0.x,
                c0.y,
                6.4 * u,
                6.4 * u,
                tint_light(face, 0.2),
                shade(face, 0.88),
            );
            let ink = Color::from_hex(0x5a3a1a);
            arc(
                c0 + vec2(-2.3, -1.2) * u,
                1.3 * u,
                1.0 * u,
                PI * 1.1,
                PI * 1.9,
                0.9 * u,
                ink,
            );
            arc(
                c0 + vec2(2.3, -1.2) * u,
                1.3 * u,
                1.0 * u,
                PI * 1.1,
                PI * 1.9,
                0.9 * u,
                ink,
            );
            arc(
                c0 + vec2(0.0, 0.6) * u,
                3.2 * u,
                2.4 * u,
                0.25,
                PI - 0.25,
                1.0 * u,
                ink,
            );
            ellipse(
                c0.x - 4.0 * u,
                c0.y + 1.4 * u,
                1.2 * u,
                0.7 * u,
                alpha(c::ROSE, 0.5),
            );
            ellipse(
                c0.x + 4.0 * u,
                c0.y + 1.4 * u,
                1.2 * u,
                0.7 * u,
                alpha(c::ROSE, 0.5),
            );
        }
        Emote::WarmHeart => {
            let beat = 1.0 + ((t * 3.0).sin().max(0.0)).powi(3) * 0.1;
            glow(c0.x, c0.y, 10.0 * u, alpha(c::AMBER, 0.55));
            super::handson::heart(
                c0 + vec2(0.0, 0.3 * u),
                6.2 * u * beat,
                Color::from_hex(0xf08a5a),
            );
            super::handson::heart(
                c0 + vec2(-0.6, -0.4) * u,
                3.0 * u * beat,
                alpha(Color::from_hex(0xffd8a0), 0.7),
            );
        }
        Emote::Sleepy => {
            let moon = Color::from_hex(0xf2d78a);
            ellipse(c0.x - 0.5 * u, c0.y + 0.5 * u, 5.6 * u, 5.6 * u, moon);
            ellipse(
                c0.x + 2.2 * u,
                c0.y - 1.2 * u,
                4.8 * u,
                4.8 * u,
                Color::from_hex(0xeeeafc),
            );
            let tw = ((t * 2.0).sin() * 0.5 + 0.5) * 0.5 + 0.5;
            super::season::star(
                c0 + vec2(5.0, 4.2) * u,
                2.2 * u * tw,
                0.9 * u * tw,
                0.0,
                c::INDIGO_GLOW,
            );
            ellipse(
                c0.x - 3.2 * u,
                c0.y + 1.4 * u,
                0.7 * u,
                0.5 * u,
                alpha(shade(moon, 0.7), 0.9),
            );
        }
        Emote::LikedRecord => {
            let spin = t * 2.5;
            ellipse(
                c0.x - 1.5 * u,
                c0.y + 1.0 * u,
                6.0 * u,
                6.0 * u,
                Color::from_hex(0x1f1d2e),
            );
            draw_circle_lines(
                c0.x - 1.5 * u,
                c0.y + 1.0 * u,
                4.2 * u,
                0.5 * u,
                alpha(c::LAVENDER_RIM, 0.5),
            );
            ellipse(c0.x - 1.5 * u, c0.y + 1.0 * u, 2.0 * u, 2.0 * u, c::ROSE);
            ellipse(
                c0.x - 1.5 * u + spin.cos() * 3.2 * u,
                c0.y + 1.0 * u + spin.sin() * 3.2 * u,
                0.9 * u,
                0.5 * u,
                alpha(WHITE, 0.6),
            );
            let n = c0 + vec2(5.0, -3.0 + (t * 3.0).sin() * 0.8) * u;
            ellipse(n.x, n.y, 1.8 * u, 1.3 * u, c::VIOLET);
            draw_line(
                n.x + 1.6 * u,
                n.y,
                n.x + 1.6 * u,
                n.y - 5.0 * u,
                1.0 * u,
                c::VIOLET,
            );
            draw_line(
                n.x + 1.6 * u,
                n.y - 5.0 * u,
                n.x + 3.6 * u,
                n.y - 3.6 * u,
                1.0 * u,
                c::VIOLET,
            );
        }
        Emote::Money => {
            let gold = Color::from_hex(0xf2b84b);
            let p = c0 + vec2(1.5 * u, 0.5 * u);
            ellipse(
                p.x - 3.0 * u,
                p.y + 2.0 * u,
                5.0 * u,
                5.0 * u,
                shade(gold, 0.8),
            );
            ellipse_v(
                p.x,
                p.y,
                5.5 * u,
                5.5 * u,
                tint_light(gold, 0.2),
                shade(gold, 0.85),
            );
            draw_circle_lines(p.x, p.y, 3.8 * u, 0.8 * u, shade(gold, 0.7));
            draw_line(
                p.x,
                p.y - 2.4 * u,
                p.x,
                p.y + 2.4 * u,
                1.0 * u,
                shade(gold, 0.6),
            );
            ellipse(
                p.x - 2.0 * u,
                p.y - 2.5 * u,
                1.2 * u,
                0.8 * u,
                alpha(WHITE, 0.7),
            );
        }
    }
}

/// A selection ring on the floor. Draw it UNDER the person: in the queue with the key
/// `person_sort_key(pose) - 0.01` (or before `flush` if the person stands on open floor).
pub fn draw_selection(feet: Vec2) {
    let t = get_time() as f32;
    let (rx, ry) = (24.0, 10.0);
    radial(
        feet.x,
        feet.y,
        rx,
        ry,
        alpha(c::INDIGO_GLOW, 0.32),
        alpha(c::INDIGO_GLOW, 0.0),
    );
    let n = 18;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * PI * 2.0 + t * 0.6;
        arc(
            feet,
            rx,
            ry,
            a0,
            a0 + PI * 2.0 / n as f32 * 0.55,
            2.0,
            c::INDIGO_SOFT,
        );
    }
}

/// Karolina's mark on the floor in the café: a soft lavender pool with a thin ring, so the
/// one you walk stands out from the crew in the same apron (steady: nothing pulses). Draw it
/// under her like `draw_selection`; the selection ring replaces it.
pub fn draw_owner_mark(feet: Vec2) {
    let (rx, ry) = (21.0, 8.5);
    radial(
        feet.x,
        feet.y,
        rx,
        ry,
        alpha(c::LAVENDER_RIM, 0.42),
        alpha(c::LAVENDER_RIM, 0.0),
    );
    // (a solid violet ring — the selection's ring is dashed)
    arc(feet, rx * 0.86, ry * 0.86, 0.0, PI * 2.0, 2.0, alpha(c::INDIGO_GLOW, 0.8));
}

/// A soft cutscene "spotlight" on an actor: a floor glow + a column of light.
/// Draw it under the person (like `draw_selection`); for light at night add
/// `Light::actor_spot(feet)` to `Lighting`.
pub fn draw_actor_highlight(feet: Vec2, t: f32) {
    let pulse = 0.85 + (t * 1.6).sin() * 0.15;
    radial(
        feet.x,
        feet.y,
        46.0,
        18.0,
        alpha(c::LAVENDER_RIM, 0.38 * pulse),
        alpha(c::LAVENDER_RIM, 0.0),
    );
    // a column of light from above (very translucent)
    quad(
        [
            feet + vec2(-18.0, -110.0),
            feet + vec2(18.0, -110.0),
            feet + vec2(30.0, 0.0),
            feet + vec2(-30.0, 0.0),
        ],
        [
            alpha(c::LAVENDER_RIM, 0.0),
            alpha(c::LAVENDER_RIM, 0.0),
            alpha(c::LAVENDER_RIM, 0.12 * pulse),
            alpha(c::LAVENDER_RIM, 0.12 * pulse),
        ],
    );
    arc(
        feet,
        30.0,
        12.0,
        0.0,
        PI * 2.0,
        1.2,
        alpha(c::LAVENDER_RIM, 0.5 * pulse),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sitting_sorts_against_chair() {
        let chair = vec2(3.0 * TILE, 2.0 * TILE);
        let chair_key = chair.y + TILE;
        for f in [Facing::Down, Facing::Left, Facing::Right] {
            let p = PersonPose {
                feet: sit_anchor(chair, f),
                facing: f,
                pose: Pose::Sit,
                t: 0.0,
            };
            assert!(person_sort_key(&p) > chair_key, "{f:?} draws after chair");
        }
        let p = PersonPose {
            feet: sit_anchor(chair, Facing::Up),
            facing: Facing::Up,
            pose: Pose::Sit,
            t: 0.0,
        };
        assert!(
            person_sort_key(&p) < chair_key,
            "backrest covers a guest seen from behind"
        );
        assert!(
            person_sort_key(&p) > chair.y,
            "but the guest is in front of the table above"
        );
    }

    #[test]
    fn seated_gestures_are_occasional_and_smooth() {
        for phase in [0.0, 0.37, 0.81] {
            let frames: Vec<SeatGesture> = (0..6000)
                .map(|i| seat_gesture(i as f32 / 60.0, phase, true, true))
                .collect();
            let sipping = frames.iter().filter(|g| g.reach > 0.0).count();
            let glancing = frames.iter().filter(|g| g.glance != 0.0).count();
            // 100 s: a few sips (each ~3 s) and glances, mostly sitting still
            assert!((300..2000).contains(&sipping), "{phase}: sipping {sipping}");
            assert!(
                (150..2000).contains(&glancing),
                "{phase}: glancing {glancing}"
            );
            assert!(
                frames.iter().all(|g| !(g.reach > 0.0 && g.glance != 0.0)),
                "never both at once"
            );
            assert!(
                frames.iter().all(|g| g.lift == 0.0 || g.in_hand),
                "lifted = in hand"
            );
            for w in frames.windows(2) {
                let (a, b) = (w[0], w[1]);
                assert!((a.reach - b.reach).abs() < 0.1, "{phase}: reach jumps");
                assert!((a.lift - b.lift).abs() < 0.1, "{phase}: lift jumps");
            }
        }
        // no order: no sips
        assert!((0..3000).all(|i| seat_gesture(i as f32 / 30.0, 0.5, false, true).reach == 0.0));
        // deterministic
        assert_eq!(
            seat_gesture(12.3, 0.4, true, true),
            seat_gesture(12.3, 0.4, true, true)
        );
    }

    /// The world camera's projection at `zoom` in a `w`×`h` px window (as `to_camera2d`).
    fn view_at(zoom: f32, w: f32, h: f32) -> ViewPx {
        let cam = Camera2D {
            target: vec2(700.0, 400.0),
            zoom: vec2(2.0 * zoom / w, 2.0 * zoom / h),
            ..Default::default()
        };
        ViewPx::from_projection(cam.matrix(), w, h).expect("an axis-aligned camera")
    }

    /// A seated guest's head as `draw_person_life` builds it under that camera.
    fn head_at<'a>(look: &'a PersonLook, view: Option<ViewPx>) -> Head<'a> {
        let help = legibility(view.map(|v| v.px_per_world() * look.height));
        Head {
            c: vec2(700.0, 400.0),
            u: look.height * head_scale(help),
            s: 1.0,
            facing: Facing::Down,
            l: look,
            view,
            help,
        }
    }

    #[test]
    fn the_view_reads_the_cameras_scale_and_snaps_to_pixels() {
        let v = view_at(0.4, 1280.0, 720.0);
        assert!((v.px_per_world() - 0.4).abs() < 1e-5);
        // a snapped point lands on a whole pixel and moves less than a pixel
        let p = vec2(713.37, 391.81);
        let q = v.snap(p);
        assert!((q - p).length() * 0.4 <= 0.71);
        let sx = q.x * v.sx + v.ox;
        assert!((sx - sx.round()).abs() < 1e-3, "{sx}");
    }

    #[test]
    fn small_faces_get_help_close_ups_stay_as_designed() {
        // ≈ the café's overview at 1280×720 / 1920×1080, a close-up, a render target
        assert_eq!(legibility(Some(0.4)), 1.0);
        let fhd = legibility(Some(0.63));
        assert!(fhd > 0.2 && fhd < 0.6, "1080p gets a little: {fhd}");
        assert_eq!(legibility(Some(1.2)), 0.0);
        assert_eq!(legibility(None), 0.0);
        // the head never grows cartoonish
        assert!(head_scale(1.0) <= 1.15);
        assert_eq!(head_scale(0.0), 1.0);
        // up close every feature keeps its designed size
        let look = PersonLook::random(7, false);
        let h = head_at(&look, Some(view_at(2.0, 1280.0, 720.0)));
        assert_eq!(h.eye_radii(1.9, 2.5), (1.9, 2.5));
        assert_eq!(h.smile(), (5.2, 3.0, 2.0, 1.0));
        assert_eq!(h.u, look.height);
    }

    #[test]
    fn faces_stay_readable_at_720p() {
        // the café's overview at 1280×720 is ≈ 0.4 screen px per world px; the shortest
        // and the tallest guests
        for (seed, height) in [(3, 0.9), (11, 1.0), (24, 1.08)] {
            let look = PersonLook {
                height,
                ..PersonLook::random(seed, false)
            };
            let view = view_at(0.4, 1280.0, 720.0);
            let h = head_at(&look, Some(view));
            let px = |units: f32| units * h.u * view.px_per_world();
            // the head itself: at least ~11 px across
            assert!(px(28.0) >= 10.5, "head {}", px(28.0));
            // the eyes: 2 px dots with a clear gap between them
            let (rx, ry) = h.eye_radii(1.9, 2.5);
            assert!(
                px(rx) >= 0.89 && px(ry) >= 1.04,
                "eye {} × {}",
                px(rx),
                px(ry)
            );
            assert!(px(2.0 * (5.2 - rx)) >= 1.5, "gap {}", px(2.0 * (5.2 - rx)));
            // the smile: ≥ 3.8 px wide, a ≥ 1.1 px curve, a ≥ 1.15 px stroke…
            let (my, srx, sry, w) = h.smile();
            assert!(px(2.0 * srx) >= 3.79, "smile width {}", px(2.0 * srx));
            assert!(px(sry) >= 1.09, "smile depth {}", px(sry));
            assert!(px(w) >= 1.14, "stroke {}", px(w));
            // …and its corners clear of the eyes' dots
            let corner_top = my + sry * (0.15 * PI).sin() - w / 2.0;
            let eye_bottom = 1.6 + ry;
            assert!(
                px(corner_top - eye_bottom) >= 0.5,
                "mouth {} px under the eyes",
                px(corner_top - eye_bottom)
            );
            // and the mouth stays on the face (above the chin)
            assert!(my + sry + w / 2.0 < 13.0);
            // this small, the live moods' mouths are drawn as whole pixels
            assert!(h.tiny(), "{seed}: a tiny face at 720p");
        }
        // at 1920×1080 the head is ~18 px: smooth arcs again
        let look = PersonLook::random(11, false);
        assert!(!head_at(&look, Some(view_at(0.63, 1920.0, 1080.0))).tiny());
        // a render target: never
        assert!(!head_at(&look, None).tiny());
    }

    #[test]
    fn tiny_profile_faces_keep_their_moods_shapes() {
        // (x, top row) of a shape's leftmost / rightmost cell, and its lowest row
        let ends = |cells: &[(f32, f32, f32, f32)]| {
            let l = cells.iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            let r = cells
                .iter()
                .max_by(|a, b| (a.0 + a.2).total_cmp(&(b.0 + b.2)))
                .unwrap();
            let low = cells.iter().map(|c| c.1).fold(f32::MIN, f32::max);
            (l.1, r.1, low)
        };
        // a smile's corners rise over its middle, a frown's fall under it
        let (l, r, low) = ends(profile_mouth_px(Expression::Smile));
        assert!(l < low && r < low, "smile");
        let sad = profile_mouth_px(Expression::Sad);
        let (l, r, _) = ends(sad);
        let top = sad.iter().map(|c| c.1).fold(f32::MAX, f32::min);
        assert!(l > top && r > top, "frown");
        // impatience: a pressed line wider than calm's dash, both flat
        let width = |c: &[(f32, f32, f32, f32)]| c.iter().map(|c| c.2).sum::<f32>();
        assert!(
            width(profile_mouth_px(Expression::Impatient))
                > width(profile_mouth_px(Expression::Neutral))
        );
        // every mouth at least 2 px wide (half a front-facing mouth read as a dot)
        for e in [Expression::Neutral, Expression::Smile, Expression::Sad, Expression::Impatient] {
            assert!(width(profile_mouth_px(e)) >= 2.0, "{e:?}");
            // the brow sits over the eye's 2 px dot (rows −1 and 0), never on it
            let brow = profile_brow_px(e).expect("a pixel brow");
            assert!(brow.iter().all(|c| c.1 + c.3 <= -1.0), "{e:?} brow on the eye");
        }
        // the brow's front end (towards the nose): down when impatient, up when sad
        let (back, front, _) = ends(profile_brow_px(Expression::Impatient).unwrap());
        assert!(front > back, "impatient brow");
        let (back, front, _) = ends(profile_brow_px(Expression::Sad).unwrap());
        assert!(front < back, "sad brow");
        // the other moods keep their smooth strokes
        assert!(profile_brow_px(Expression::Laugh).is_none());
    }

    #[test]
    fn blink_is_brief() {
        let closed = (0..1000)
            .filter(|i| blink_amount(*i as f32 * 0.01, 0.3) > 0.5)
            .count();
        assert!(closed > 0 && closed < 80, "closed frames: {closed}");
    }
}
