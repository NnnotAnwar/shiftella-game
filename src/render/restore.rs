//! «Lida's café, restored» (`sim::restore`) in the café's art: each project shows while the
//! craftsman works (a step-ladder, masking tape, a dust sheet, a floor sander) and changes the
//! café once done — the 1979 station photos framed on the back wall, the platform clock, warm
//! painted window frames, the espresso machine's brass, the jukebox's veneer and chrome, the
//! waxed parquet. Pure drawing in world pixels (the scene decides where).

use std::f32::consts::{PI, TAU};

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::furniture::COUNTER_H;
use crate::map::TILE;

/// Where a project stands in the art.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// Not started: the café as grandma left it.
    #[default]
    Off,
    /// The craftsman is at work.
    Work,
    /// Restored.
    Done,
}

/// Every project's stage (the scene reads it from the sim each frame).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RestoreArt {
    pub photos: Stage,
    pub clock: Stage,
    pub windows: Stage,
    pub parquet: Stage,
    pub brass: Stage,
    pub jukebox: Stage,
    /// «A gift to the town», out on the sidewalk by the door.
    pub bench: Stage,
    pub awning: Stage,
    pub book_box: Stage,
}

impl RestoreArt {
    pub fn any(&self) -> bool {
        *self != RestoreArt::default()
    }
    /// Any stage of the town's gift started.
    pub fn town(&self) -> bool {
        self.bench != Stage::Off || self.awning != Stage::Off || self.book_box != Stage::Off
    }
}

const BRASS_HI: Color = Color::new(1.0, 0.86, 0.52, 1.0);
const BRASS: Color = Color::new(0.86, 0.66, 0.30, 1.0);
const BRASS_LO: Color = Color::new(0.55, 0.38, 0.16, 1.0);
const SEPIA_HI: Color = Color::new(0.86, 0.76, 0.58, 1.0);
const SEPIA_LO: Color = Color::new(0.52, 0.40, 0.28, 1.0);
const FRAME_WOOD: Color = Color::new(0.30, 0.19, 0.13, 1.0);
const PAINT: Color = Color::new(0.97, 0.90, 0.76, 1.0);

// ───────────────────────── the back wall ─────────────────────────

/// The three station photos, centred at `at` on the back wall's face (world px).
/// `Work`: the paler squares where they hung, waiting.
pub fn draw_station_photos(at: Vec2, stage: Stage) {
    let (fw, fh, gap) = (22.0, 27.0, 8.0);
    for i in 0..3 {
        let k = i as f32 - 1.0;
        // a little uneven, as hung by hand
        let x = at.x + k * (fw + gap) - fw / 2.0;
        let y = at.y - fh / 2.0 + if i == 1 { -3.0 } else { 0.0 };
        match stage {
            Stage::Off => {}
            Stage::Work => {
                // unfaded paint where a frame hung for decades, and its nail
                rrect(x, y, fw, fh, 1.5, Color::new(1.0, 0.96, 0.9, 0.16));
                ellipse(x + fw / 2.0, y - 2.0, 1.2, 1.2, c::STEEL_DARK);
            }
            Stage::Done => photo(x, y, fw, fh, i),
        }
    }
}

fn photo(x: f32, y: f32, w: f32, h: f32, i: usize) {
    // the cord and the nail
    let top = vec2(x + w / 2.0, y - 6.0);
    line(top.x, top.y, x + 3.0, y + 1.0, 0.8, alpha(c::INK, 0.7));
    line(top.x, top.y, x + w - 3.0, y + 1.0, 0.8, alpha(c::INK, 0.7));
    ellipse(top.x, top.y, 1.3, 1.3, BRASS);
    soft_shadow(x + w / 2.0 + 1.5, y + h + 1.5, w * 0.55, 3.0, 0.35);
    rrect_v(
        x,
        y,
        w,
        h,
        1.5,
        tint_light(FRAME_WOOD, 0.2),
        shade(FRAME_WOOD, 0.7),
    );
    // the mat and the print
    rect_v(
        x + 2.5,
        y + 2.5,
        w - 5.0,
        h - 5.0,
        c::CREAM,
        shade(c::CREAM, 0.85),
    );
    let p = Rect::new(x + 4.5, y + 4.5, w - 9.0, h - 9.0);
    rect_v(p.x, p.y, p.w, p.h, SEPIA_HI, SEPIA_LO);
    let ink = Color::new(0.28, 0.2, 0.14, 0.85);
    match i {
        // the night train's nose and its lamp
        0 => {
            rrect(p.x + 1.5, p.y + p.h * 0.35, p.w - 3.0, p.h * 0.55, 2.5, ink);
            rect_v(
                p.x + 3.0,
                p.y + p.h * 0.42,
                p.w - 6.0,
                p.h * 0.16,
                alpha(SEPIA_HI, 0.8),
                alpha(SEPIA_HI, 0.5),
            );
            glow(p.x + p.w / 2.0, p.y + p.h * 0.78, 2.5, alpha(WHITE, 0.8));
        }
        // the platform roof, a lantern, two small figures
        1 => {
            line(p.x, p.y + 3.0, p.x + p.w, p.y + 5.0, 1.2, ink);
            line(p.x + 2.0, p.y + 4.0, p.x + 2.0, p.y + p.h, 0.8, ink);
            line(p.x, p.y + p.h - 2.0, p.x + p.w, p.y + p.h - 2.0, 1.0, ink);
            for (fx, s) in [(0.38, 1.0), (0.68, 0.7)] {
                let bx = p.x + p.w * fx;
                let by = p.y + p.h - 2.0;
                rrect(bx - 1.4 * s, by - 8.0 * s, 2.8 * s, 8.0 * s, 1.0, ink);
                ellipse(bx, by - 9.5 * s, 1.4 * s, 1.4 * s, ink);
            }
            glow(p.x + p.w * 0.55, p.y + p.h * 0.55, 1.8, alpha(WHITE, 0.7));
        }
        // a young woman in a big coat, laughing (grandma Lida)
        _ => {
            let bx = p.x + p.w / 2.0;
            let by = p.y + p.h;
            poly(
                &[
                    vec2(bx - 4.0, by),
                    vec2(bx - 2.5, by - 8.5),
                    vec2(bx + 2.5, by - 8.5),
                    vec2(bx + 4.0, by),
                ],
                ink,
            );
            ellipse(bx, by - 10.5, 2.0, 2.2, ink);
            ellipse(bx + 1.5, by - 11.5, 1.6, 1.0, ink);
        }
    }
    // the glass
    quad(
        [
            vec2(p.x, p.y),
            vec2(p.x + 4.0, p.y),
            vec2(p.x + 1.0, p.y + p.h),
            vec2(p.x, p.y + p.h),
        ],
        [
            alpha(WHITE, 0.18),
            alpha(WHITE, 0.1),
            alpha(WHITE, 0.0),
            alpha(WHITE, 0.0),
        ],
    );
}

/// The old platform clock on the back wall, centred at `at`. `Done`: it runs — the hands at
/// `hour:minute`, the red second hand sweeping (`sweep` 0..1 of the minute) except at 3:33,
/// when it stands still for that one minute. `Work`: a paler circle and its empty bracket.
pub fn draw_platform_clock(at: Vec2, stage: Stage, hour: u16, minute: u16, sweep: f32) {
    let r = 15.0;
    match stage {
        Stage::Off => {}
        Stage::Work => {
            ellipse(
                at.x,
                at.y,
                r + 2.0,
                r + 2.0,
                Color::new(1.0, 0.96, 0.9, 0.14),
            );
            rrect(at.x - 3.0, at.y - r - 7.0, 6.0, 5.0, 1.0, c::STEEL_DARK);
        }
        Stage::Done => {
            // the bracket
            rrect_v(
                at.x - 3.5,
                at.y - r - 8.0,
                7.0,
                7.0,
                1.5,
                c::STEEL_LIGHT,
                c::STEEL_DARK,
            );
            soft_shadow(at.x + 2.0, at.y + 3.0, r + 2.0, r * 0.9, 0.35);
            // the rim and the white face
            ellipse_v(
                at.x,
                at.y,
                r + 2.5,
                r + 2.5,
                c::GRAPHITE,
                shade(c::GRAPHITE, 0.5),
            );
            ellipse_v(
                at.x,
                at.y,
                r,
                r,
                Color::from_hex(0xf7f2e6),
                Color::from_hex(0xd9d1c0),
            );
            let ink = Color::from_hex(0x1d1a26);
            for k in 0..12 {
                let a = k as f32 / 12.0 * TAU;
                let (s, co) = a.sin_cos();
                let len = if k % 3 == 0 { 3.5 } else { 2.0 };
                line(
                    at.x + s * (r - 1.5),
                    at.y - co * (r - 1.5),
                    at.x + s * (r - 1.5 - len),
                    at.y - co * (r - 1.5 - len),
                    if k % 3 == 0 { 1.6 } else { 1.0 },
                    ink,
                );
            }
            let hand = |a: f32, len: f32, w: f32, col: Color| {
                let (s, co) = a.sin_cos();
                line(at.x, at.y, at.x + s * len, at.y - co * len, w, col);
            };
            let m = minute as f32 + if stopped(hour, minute) { 0.0 } else { sweep };
            let h = (hour % 12) as f32 + m / 60.0;
            hand(h / 12.0 * TAU, r * 0.52, 2.4, ink);
            hand(m / 60.0 * TAU, r * 0.8, 1.6, ink);
            // the red second hand with its disc (a Czech station clock); at 3:33 it waits
            let sec = if stopped(hour, minute) { 0.0 } else { sweep };
            let (s, co) = (sec * TAU).sin_cos();
            let red = Color::from_hex(0xc8323a);
            line(
                at.x - s * 3.0,
                at.y + co * 3.0,
                at.x + s * (r * 0.62),
                at.y - co * (r * 0.62),
                0.9,
                red,
            );
            ellipse(at.x + s * (r * 0.62), at.y - co * (r * 0.62), 1.8, 1.8, red);
            ellipse(at.x, at.y, 1.4, 1.4, ink);
            // the glass
            arc(
                at,
                r - 2.5,
                r - 2.5,
                PI * 1.1,
                PI * 1.45,
                1.6,
                alpha(WHITE, 0.35),
            );
        }
    }
}

/// The clock stands still at 3:33 (`sim` story canon: the wall clock stops for a minute).
pub fn stopped(hour: u16, minute: u16) -> bool {
    hour == 3 && minute == 33
}

// ───────────────────────── the windows ─────────────────────────

/// A window's glass (`window_glass_rect`): `Done` — painted warm frames, a brass latch and a
/// honey glow low in the glass; `Work` — masking tape over the glass, the old paint sanded.
pub fn draw_window_restore(g: Rect, stage: Stage) {
    match stage {
        Stage::Off => {}
        Stage::Work => {
            let tape = Color::new(0.93, 0.86, 0.62, 0.8);
            line(
                g.x + 2.0,
                g.y + 2.0,
                g.right() - 2.0,
                g.bottom() - 2.0,
                2.2,
                tape,
            );
            line(
                g.right() - 2.0,
                g.y + 2.0,
                g.x + 2.0,
                g.bottom() - 2.0,
                2.2,
                tape,
            );
            // bare wood where the paint came off
            for (fx, fy) in [(0.0, 0.2), (1.0, 0.6), (0.5, 1.0)] {
                ellipse(
                    g.x + g.w * fx,
                    g.y + g.h * fy,
                    3.0,
                    2.0,
                    alpha(c::WOOD_LIGHT, 0.9),
                );
            }
        }
        Stage::Done => {
            // the honey of the lamps, low in the glass
            rect_v(
                g.x,
                g.y + g.h * 0.35,
                g.w,
                g.h * 0.65,
                alpha(c::AMBER, 0.0),
                alpha(c::AMBER, 0.22),
            );
            let hi = PAINT;
            let lo = shade(PAINT, 0.78);
            // the frame, painted
            rect_v(g.x - 4.0, g.y - 4.0, g.w + 8.0, 4.0, hi, lo);
            rect_v(g.x - 4.0, g.bottom(), g.w + 8.0, 4.0, hi, lo);
            rect_h(g.x - 4.0, g.y, 4.0, g.h, hi, lo);
            rect_h(g.right(), g.y, 4.0, g.h, lo, hi);
            let mx = g.x + g.w / 2.0;
            line(mx, g.y, mx, g.bottom(), 3.0, hi);
            line(mx + 1.0, g.y, mx + 1.0, g.bottom(), 1.0, lo);
            let by = g.y + g.h * 0.38;
            line(g.x, by, g.right(), by, 2.4, hi);
            // the brass latch
            ellipse(mx, g.y + g.h * 0.62, 2.0, 2.0, BRASS);
            ellipse(mx - 0.6, g.y + g.h * 0.62 - 0.6, 0.8, 0.8, BRASS_HI);
            // the sill, freshly varnished
            rrect_v(
                g.x - 7.0,
                g.bottom() + 3.0,
                g.w + 14.0,
                5.0,
                2.0,
                tint_light(c::WOOD_LIGHT, 0.25),
                c::WOOD,
            );
        }
    }
}

// ───────────────────────── the floor ─────────────────────────

/// Waxed parquet over one hall floor tile (the static layer, after the floor's wear).
pub fn draw_parquet_wax(tile: Vec2) {
    let p = tile * TILE;
    rect_v(
        p.x,
        p.y,
        TILE,
        TILE,
        Color::new(1.0, 0.72, 0.36, 0.07),
        Color::new(0.45, 0.22, 0.08, 0.08),
    );
    // a long soft gloss across the boards, the same angle all over the hall
    let k = hash2(tile.x as i32, tile.y as i32);
    let off = ((tile.x + tile.y) * 23.0).rem_euclid(TILE);
    let a = vec2(p.x + off, p.y);
    quad(
        [
            a,
            a + vec2(14.0, 0.0),
            a + vec2(-26.0, TILE),
            a + vec2(-40.0, TILE),
        ],
        [
            alpha(WHITE, 0.05 + 0.03 * k),
            alpha(WHITE, 0.05 + 0.03 * k),
            alpha(WHITE, 0.0),
            alpha(WHITE, 0.0),
        ],
    );
}

/// Sanded patches of bare oak while the floor is being redone (`tile` = top-left px).
pub fn draw_sanded_patch(tile: Vec2, k: u32) {
    let p = tile * TILE;
    let w = 30.0 + (hash(k) % 24) as f32;
    let h = 18.0 + (hash(k + 7) % 18) as f32;
    rrect(
        p.x + (TILE - w) / 2.0,
        p.y + (TILE - h) / 2.0,
        w,
        h,
        3.0,
        Color::new(0.95, 0.82, 0.62, 0.32),
    );
}

/// A floor sander standing at `feet` (world px), with its cord.
pub fn draw_floor_sander(feet: Vec2, t: f32) {
    soft_shadow(feet.x, feet.y, 22.0, 6.0, 0.45);
    // the drum housing
    rrect_v(
        feet.x - 18.0,
        feet.y - 16.0,
        36.0,
        16.0,
        5.0,
        Color::from_hex(0xd6a23c),
        Color::from_hex(0x8a5f1e),
    );
    rrect(feet.x - 16.0, feet.y - 3.0, 32.0, 4.0, 2.0, c::GRAPHITE);
    // the dust bag and the handle
    ellipse_v(
        feet.x + 6.0,
        feet.y - 28.0,
        9.0,
        11.0,
        Color::from_hex(0xc9c1b1),
        Color::from_hex(0x8f8676),
    );
    line(
        feet.x - 4.0,
        feet.y - 14.0,
        feet.x - 10.0,
        feet.y - 52.0,
        3.0,
        c::STEEL_DARK,
    );
    line(
        feet.x - 16.0,
        feet.y - 52.0,
        feet.x - 4.0,
        feet.y - 52.0,
        3.5,
        c::GRAPHITE,
    );
    // the cord, coiled on the floor
    arc(
        vec2(feet.x + 24.0, feet.y - 2.0),
        9.0,
        4.0,
        0.0,
        TAU,
        1.4,
        Color::from_hex(0x2a2433),
    );
    // a little sawdust in the air
    for i in 0..4 {
        let f = (t * 0.4 + i as f32 * 0.25).fract();
        glow(
            feet.x - 12.0 + i as f32 * 7.0,
            feet.y - 6.0 - f * 20.0,
            2.0,
            alpha(Color::from_hex(0xf2dcb0), 0.35 * (1.0 - f)),
        );
    }
}

// ───────────────────────── props of the work ─────────────────────────

/// A wooden step-ladder standing at `feet` against the back wall, a rag over a step.
pub fn draw_ladder(feet: Vec2) {
    soft_shadow(feet.x, feet.y, 16.0, 5.0, 0.4);
    let wood = c::WOOD_LIGHT;
    let dark = shade(c::WOOD_LIGHT, 0.65);
    let h = 92.0;
    // the back legs, then the front rails
    line(
        feet.x + 6.0,
        feet.y - 2.0,
        feet.x + 3.0,
        feet.y - h,
        3.0,
        dark,
    );
    line(
        feet.x + 14.0,
        feet.y - 4.0,
        feet.x + 7.0,
        feet.y - h,
        3.0,
        dark,
    );
    line(feet.x - 14.0, feet.y, feet.x - 6.0, feet.y - h, 3.5, wood);
    line(feet.x + 2.0, feet.y, feet.x + 4.0, feet.y - h, 3.5, wood);
    for k in 1..5 {
        let f = k as f32 / 5.0;
        let y = feet.y - h * f;
        let x0 = feet.x - 14.0 + 8.0 * f;
        let x1 = feet.x + 2.0 + 2.0 * f;
        line(x0, y, x1, y, 3.0, tint_light(wood, 0.1));
    }
    rrect_v(
        feet.x - 8.0,
        feet.y - h - 3.0,
        16.0,
        5.0,
        1.5,
        tint_light(wood, 0.2),
        dark,
    );
    // a rag and a paint tin
    poly(
        &[
            vec2(feet.x - 8.0, feet.y - h * 0.6),
            vec2(feet.x + 3.0, feet.y - h * 0.6),
            vec2(feet.x + 1.0, feet.y - h * 0.6 + 10.0),
            vec2(feet.x - 6.0, feet.y - h * 0.6 + 8.0),
        ],
        Color::from_hex(0xbfd2e8),
    );
    rrect_v(
        feet.x + 14.0,
        feet.y - 11.0,
        10.0,
        11.0,
        2.0,
        c::STEEL_LIGHT,
        c::STEEL_DARK,
    );
}

/// A dust sheet over a piece (the jukebox while its cabinet is redone): `o` = its tile's
/// top-left px, `w` / `d` its footprint in px, `h` how tall the sheet stands.
pub fn draw_dust_sheet(o: Vec2, w: f32, d: f32, h: f32) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d - 8.0;
    let sw = w.min(TILE) - 8.0;
    soft_shadow(cx + 3.0, fy - 2.0, sw * 0.6, 8.0, 0.4);
    let top = Color::from_hex(0xeee6f4);
    let bot = Color::from_hex(0xb4a9c6);
    poly_v(
        &[
            vec2(cx - sw / 2.0 + 4.0, fy - h + 10.0),
            vec2(cx, fy - h),
            vec2(cx + sw / 2.0 - 4.0, fy - h + 10.0),
            vec2(cx + sw / 2.0 + 3.0, fy),
            vec2(cx - sw / 2.0 - 3.0, fy),
        ],
        top,
        bot,
    );
    for k in [-0.28f32, 0.05, 0.3] {
        line(
            cx + k * sw * 0.5,
            fy - h + 12.0,
            cx + k * sw,
            fy,
            1.2,
            alpha(shade(bot, 0.8), 0.6),
        );
    }
}

/// A polishing tin and a cloth beside the espresso machine while its brass is done.
pub fn draw_polish_kit(o: Vec2, w: f32, d: f32) {
    let top = o.y + 6.0 + (d - 10.0) * 0.45 - COUNTER_H;
    let x = o.x + w * 0.86;
    rrect_v(
        x - 4.0,
        top - 8.0,
        8.0,
        8.0,
        2.0,
        Color::from_hex(0xc8323a),
        shade(Color::from_hex(0xc8323a), 0.6),
    );
    ellipse(x, top - 8.0, 4.0, 1.5, BRASS_HI);
    poly(
        &[
            vec2(o.x + w * 0.2, top - 31.0),
            vec2(o.x + w * 0.5, top - 33.0),
            vec2(o.x + w * 0.45, top - 22.0),
            vec2(o.x + w * 0.22, top - 24.0),
        ],
        Color::from_hex(0xf3ead8),
    );
}

// ───────────────────────── restored pieces ─────────────────────────

/// The espresso machine's brass, polished (over `draw_furniture("coffee_machine")`).
pub fn draw_brass(o: Vec2, w: f32, d: f32, t: f32) {
    let cx = o.x + w / 2.0;
    let top = o.y + 6.0 + (d - 10.0) * 0.45 - COUNTER_H;
    let (mw, mh) = (w * 0.72, 30.0);
    let mx = cx - mw / 2.0;
    // the crown band, a dome and its finial
    rrect_v(mx, top - mh - 5.0, mw, 8.0, 4.0, BRASS_HI, BRASS_LO);
    ellipse_v(cx, top - mh - 6.0, mw * 0.3, 6.0, BRASS_HI, BRASS);
    ellipse(cx, top - mh - 13.0, 2.6, 2.6, BRASS);
    ellipse(cx - 0.8, top - mh - 13.8, 1.0, 1.0, WHITE);
    // the trim along the body and the group heads
    rect_v(mx + 2.0, top - 7.0, mw - 4.0, 3.0, BRASS_HI, BRASS_LO);
    for gx in [cx - mw * 0.22, cx + mw * 0.22] {
        rrect_v(gx - 4.0, top - 14.0, 8.0, 5.0, 2.0, BRASS_HI, BRASS_LO);
    }
    // a glint that travels across the brass now and then
    let f = (t * 0.25).fract();
    if f < 0.35 {
        let k = f / 0.35;
        let gx = mx + mw * k;
        let a = (k * PI).sin() * 0.9;
        glow(gx, top - mh - 2.0, 4.0, alpha(WHITE, 0.5 * a));
        line(
            gx - 3.5,
            top - mh - 2.0,
            gx + 3.5,
            top - mh - 2.0,
            0.8,
            alpha(WHITE, a),
        );
        line(gx, top - mh - 5.5, gx, top - mh + 1.5, 0.8, alpha(WHITE, a));
    }
}

/// Grandma's jukebox, its cabinet restored (over `draw_furniture("jukebox")`): walnut
/// veneer down the sides, a chrome arch, a warm light inside.
pub fn draw_jukebox_restored(o: Vec2, w: f32, d: f32, t: f32, on: bool) {
    let cx = o.x + w / 2.0;
    let (jw, jd, h) = (w.min(TILE) - 14.0, 22.0, 76.0);
    let x = cx - jw / 2.0;
    let fy = o.y + d - jd - 10.0 + jd;
    let walnut = Color::from_hex(0x7a4a2a);
    for side in [x, x + jw - 6.0] {
        rrect_v(
            side,
            fy - h + 22.0,
            6.0,
            h - 24.0,
            2.0,
            tint_light(walnut, 0.25),
            shade(walnut, 0.6),
        );
        // the grain
        line(
            side + 3.0,
            fy - h + 26.0,
            side + 3.0,
            fy - 6.0,
            0.6,
            alpha(shade(walnut, 0.5), 0.7),
        );
    }
    let chrome = Color::from_hex(0xeef0f8);
    arc(
        vec2(cx, fy - h + 16.0),
        jw / 2.0 + 0.5,
        16.5,
        PI,
        PI * 2.0,
        1.6,
        alpha(chrome, 0.9),
    );
    line(
        x + 6.0,
        fy - 3.0,
        x + jw - 6.0,
        fy - 3.0,
        1.6,
        alpha(chrome, 0.85),
    );
    if on {
        let s = (t * 1.1).sin() * 0.5 + 0.5;
        glow(cx, fy - h + 20.0, 16.0, alpha(c::AMBER, 0.25 + 0.1 * s));
    }
}

// ───────────────────────── «A gift to the town» ─────────────────────────

/// Where the town's gift stands, from the door in the back wall (`door` = its x range, world
/// px): the bench left of the doorway against the wall, the book box right of it, the
/// awning over the bench and the door. `y` = the wall's street-side edge (the sidewalk's
/// bottom), feet stand a little above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TownSpots {
    /// The bench's feet (its middle).
    pub bench: Vec2,
    /// The book box's feet (its middle).
    pub book_box: Vec2,
    /// The awning's span (x) and the wall line it hangs from (y).
    pub awning: (f32, f32, f32),
}

impl TownSpots {
    pub fn new(door: (f32, f32)) -> TownSpots {
        let y = -TILE;
        TownSpots {
            bench: vec2(door.0 - 1.25 * TILE, y - 22.0),
            book_box: vec2(door.1 + 0.72 * TILE, y - 20.0),
            awning: (door.0 - 2.35 * TILE, door.1 + 0.2 * TILE, y),
        }
    }
}

/// How far behind their feet the bench and the book box sort (world px): people on the
/// walking row by the wall (feet level with theirs or a little behind) are drawn in front.
pub const TOWN_SORT_BACK: f32 = 14.0;

/// Where the awning's posts stand on the sidewalk (world y) from the wall line `ground`: the
/// awning's sort key, so people between the posts and the wall are drawn over the posts.
pub fn awning_post_y(ground: f32) -> f32 {
    ground - 0.62 * TILE
}

const BENCH_GREEN: Color = Color::new(0.26, 0.50, 0.42, 1.0);
const IRON: Color = Color::new(0.16, 0.14, 0.20, 1.0);
const BULB: Color = Color::new(1.0, 0.82, 0.50, 1.0);

/// Lida's platform bench (seen from behind: its back to the café, facing the platform).
/// `Work`: still under the tarp, a paint tin beside it.
pub fn draw_town_bench(feet: Vec2, stage: Stage) {
    let w = 1.7 * TILE;
    let x0 = feet.x - w / 2.0;
    match stage {
        Stage::Off => {}
        Stage::Work => {
            soft_shadow(feet.x, feet.y, w * 0.5, 6.0, 0.4);
            let top = Color::from_hex(0x8f97a6);
            let bot = Color::from_hex(0x5d6474);
            poly_v(
                &[
                    vec2(x0 + 4.0, feet.y - 30.0),
                    vec2(feet.x - 10.0, feet.y - 36.0),
                    vec2(x0 + w - 6.0, feet.y - 31.0),
                    vec2(x0 + w + 2.0, feet.y),
                    vec2(x0 - 2.0, feet.y),
                ],
                top,
                bot,
            );
            for k in [0.25f32, 0.55, 0.8] {
                line(
                    x0 + w * k,
                    feet.y - 33.0,
                    x0 + w * k + 4.0,
                    feet.y,
                    1.2,
                    alpha(shade(bot, 0.75), 0.6),
                );
            }
            // the paint tin with a brush in it
            let tx = x0 + w + 10.0;
            rrect_v(
                tx - 5.0,
                feet.y - 11.0,
                10.0,
                11.0,
                2.0,
                BENCH_GREEN,
                shade(BENCH_GREEN, 0.6),
            );
            ellipse(tx, feet.y - 11.0, 5.0, 1.6, shade(BENCH_GREEN, 1.3));
            line(
                tx + 1.0,
                feet.y - 11.0,
                tx + 5.0,
                feet.y - 22.0,
                2.0,
                c::WOOD_LIGHT,
            );
        }
        Stage::Done => {
            soft_shadow(feet.x, feet.y, w * 0.55, 6.0, 0.45);
            // the cast-iron ends (legs and armrests)
            for ex in [x0 + 6.0, x0 + w - 6.0] {
                line(ex, feet.y, ex - 1.0, feet.y - 30.0, 3.0, IRON);
                line(ex - 4.0, feet.y - 17.0, ex + 4.0, feet.y - 17.0, 2.5, IRON);
                ellipse(ex - 1.0, feet.y - 31.0, 2.6, 2.6, IRON);
            }
            // the seat's edge behind the back
            rrect_v(
                x0 + 2.0,
                feet.y - 21.0,
                w - 4.0,
                5.0,
                1.5,
                shade(BENCH_GREEN, 1.25),
                shade(BENCH_GREEN, 0.8),
            );
            // the back: three green slats
            for i in 0..3 {
                let y = feet.y - 40.0 + i as f32 * 6.5;
                rrect_v(
                    x0,
                    y,
                    w,
                    5.0,
                    1.5,
                    shade(BENCH_GREEN, 1.2),
                    shade(BENCH_GREEN, 0.75),
                );
            }
            // a small brass plate in the middle (Lida's name, too small to read)
            rrect_v(
                feet.x - 6.0,
                feet.y - 34.0,
                12.0,
                4.0,
                1.0,
                BRASS_HI,
                BRASS_LO,
            );
        }
    }
}

/// The glass awning over the bench and the door: two slim posts out at the sidewalk, a
/// brass-framed glass roof sloping from the wall, warm bulbs along its edge (`lit` 0..1).
/// `Work`: the posts stand, a ladder and a plank wait. `ground` = the wall line (world y).
pub fn draw_town_awning(x0: f32, x1: f32, ground: f32, stage: Stage, lit: f32, t: f32) {
    // the posts' feet out on the sidewalk, the roof's edges (heights in screen px)
    let post_y = awning_post_y(ground);
    let (wall_h, edge_h) = (1.75 * TILE, 1.5 * TILE);
    let back = ground - wall_h;
    let front = post_y - edge_h;
    match stage {
        Stage::Off => {}
        Stage::Work => {
            for x in [x0 + 6.0, x1 - 6.0] {
                soft_shadow(x, post_y, 6.0, 2.5, 0.4);
                line(x, post_y, x, front + 6.0, 3.0, IRON);
            }
            // a plank across the post tops and the ladder up to it
            rrect_v(
                x0,
                front + 2.0,
                x1 - x0,
                5.0,
                1.0,
                c::WOOD_LIGHT,
                shade(c::WOOD_LIGHT, 0.7),
            );
            draw_ladder(vec2(x1 - 16.0, post_y + 4.0));
        }
        Stage::Done => {
            for x in [x0 + 6.0, x1 - 6.0] {
                soft_shadow(x, post_y, 6.0, 2.5, 0.4);
                line(x, post_y, x, front + 4.0, 3.0, IRON);
                ellipse(x, post_y - 1.0, 3.0, 1.4, shade(IRON, 1.4));
            }
            // the glass: the wall side darker, the edge catching the bulbs' light
            let glass_back = Color::new(0.55, 0.52, 0.72, 0.30);
            let glass_front = Color::new(0.80, 0.74, 0.86, 0.42);
            quad(
                [
                    vec2(x0 - 4.0, back),
                    vec2(x1 + 4.0, back),
                    vec2(x1 + 4.0, front),
                    vec2(x0 - 4.0, front),
                ],
                [glass_back, glass_back, glass_front, glass_front],
            );
            // the frame: ribs from the wall out to the edge, the brass edge
            let ribs = 5;
            for i in 0..=ribs {
                let x = x0 - 4.0 + (x1 - x0 + 8.0) * i as f32 / ribs as f32;
                line(x, back, x, front, 1.4, alpha(IRON, 0.85));
            }
            line(x0 - 4.0, back, x1 + 4.0, back, 2.0, IRON);
            rrect_v(
                x0 - 6.0,
                front - 2.0,
                x1 - x0 + 12.0,
                4.0,
                1.5,
                BRASS_HI,
                BRASS_LO,
            );
            // rain on the glass: a few drops running to the edge
            for i in 0..7u32 {
                let x = x0 + (x1 - x0) * hash01(i * 13 + 5);
                let k = (t * 0.35 + hash01(i * 7 + 1)).fract();
                let y = back + (front - back) * k;
                ellipse(x, y, 1.0, 1.6, alpha(WHITE, 0.35 * (1.0 - k)));
            }
            // the bulbs hang from the brass edge on a gentle sag (their light: `draw_town_glow`)
            let bulbs = awning_bulbs(x0, x1, ground);
            for w in bulbs.windows(2) {
                line(w[0].x, w[0].y, w[1].x, w[1].y, 0.8, alpha(IRON, 0.9));
            }
            for (i, p) in bulbs.iter().enumerate() {
                let a = lit * twinkle(i, t);
                ellipse(p.x, p.y + 3.0, 2.4, 2.8, mix(shade(BULB, 0.45), BULB, a));
            }
        }
    }
}

/// Where the awning's bulbs hang (world px): along its brass edge on a gentle sag.
fn awning_bulbs(x0: f32, x1: f32, ground: f32) -> Vec<Vec2> {
    let front = awning_post_y(ground) - 1.5 * TILE;
    let n = ((x1 - x0) / 15.0).round().max(4.0) as usize;
    (0..=n)
        .map(|i| {
            let k = i as f32 / n as f32;
            let sag = (k * PI * (n as f32 / 3.0)).sin().abs() * 4.0;
            vec2(x0 + (x1 - x0) * k, front + 3.0 + sag)
        })
        .collect()
}

fn twinkle(i: usize, t: f32) -> f32 {
    0.85 + 0.15 * (t * 1.7 + i as f32 * 2.1).sin()
}

/// After the light: the awning's bulbs and the book box's lamp shine through the night
/// (like the garlands' glow), so they read as lit from the far side of the café.
pub fn draw_town_glow(sp: TownSpots, art: RestoreArt, lit: f32, t: f32) {
    if lit <= 0.01 {
        return;
    }
    if art.awning == Stage::Done {
        let (x0, x1, y) = sp.awning;
        for (i, p) in awning_bulbs(x0, x1, y).iter().enumerate() {
            let a = lit * twinkle(i, t);
            let b = *p + vec2(0.0, 3.0);
            glow(b.x, b.y, 9.0, alpha(BULB, 0.42 * a));
            ellipse(b.x, b.y, 1.7, 2.1, alpha(tint_light(BULB, 0.5), a));
        }
    }
    if art.book_box == Stage::Done {
        let (w, h) = (0.78 * TILE, 1.45 * TILE);
        let g = Rect::new(
            sp.book_box.x - w / 2.0 + 5.0,
            sp.book_box.y - h + 13.0,
            w - 10.0,
            h - 22.0,
        );
        let flick = 0.92 + 0.08 * (t * 3.1).sin();
        rrect(g.x, g.y, g.w, g.h, 1.5, alpha(BULB, 0.16 * lit * flick));
        glow(
            g.center().x,
            g.y + 6.0,
            14.0,
            alpha(BULB, 0.3 * lit * flick),
        );
    }
}

/// The book box: the station's last phone booth, painted, with shelves of books and a small
/// lamp inside (`lit` 0..1). `Work`: a booth-shaped bundle under a tarp, tied with string.
pub fn draw_town_book_box(feet: Vec2, stage: Stage, lit: f32, t: f32) {
    let (w, h) = (0.78 * TILE, 1.45 * TILE);
    let x = feet.x - w / 2.0;
    let top = feet.y - h;
    match stage {
        Stage::Off => {}
        Stage::Work => {
            draw_dust_sheet(vec2(x - 2.0, feet.y - TILE + 8.0), w + 4.0, TILE, h);
            line(
                x + 2.0,
                feet.y - h * 0.55,
                x + w - 2.0,
                feet.y - h * 0.5,
                1.2,
                c::WOOD_LIGHT,
            );
        }
        Stage::Done => {
            soft_shadow(feet.x, feet.y, w * 0.6, 5.0, 0.5);
            let body = Color::from_hex(0x2f6f6a);
            // the booth: body, a little roof with its sign
            rrect_v(
                x,
                top + 8.0,
                w,
                h - 8.0,
                3.0,
                shade(body, 1.15),
                shade(body, 0.7),
            );
            rrect_v(
                x - 3.0,
                top,
                w + 6.0,
                10.0,
                3.0,
                shade(body, 1.3),
                shade(body, 0.85),
            );
            rrect(
                x + 5.0,
                top + 2.5,
                w - 10.0,
                5.0,
                1.5,
                Color::from_hex(0xf3ead8),
            );
            super::outside::world_text(
                "KNIHY",
                vec2(feet.x, top + 6.6),
                4.6,
                Color::from_hex(0x2a3f3c),
                true,
            );
            // the glass door: warm light, shelves and books
            let g = Rect::new(x + 5.0, top + 13.0, w - 10.0, h - 22.0);
            let warm = mix(
                Color::from_hex(0x3a3550),
                Color::from_hex(0xf6c77c),
                0.25 + 0.6 * lit,
            );
            rect_v(g.x, g.y, g.w, g.h, warm, shade(warm, 0.75));
            for row in 0..4 {
                let sy = g.y + 6.0 + row as f32 * (g.h - 8.0) / 4.0;
                line(
                    g.x,
                    sy + 9.0,
                    g.x + g.w,
                    sy + 9.0,
                    1.4,
                    shade(c::WOOD_LIGHT, 0.7),
                );
                let mut bx = g.x + 2.0;
                let mut i = row * 11;
                while bx < g.x + g.w - 4.0 {
                    let bw = 2.5 + hash01(i as u32 * 7 + 3) * 2.5;
                    let bh = 6.0 + hash01(i as u32 * 5 + 1) * 3.0;
                    let col = [
                        Color::from_hex(0xb5523f),
                        Color::from_hex(0x3f5d8a),
                        Color::from_hex(0xe0c27a),
                        Color::from_hex(0x5b7f4e),
                        Color::from_hex(0x7a4f7f),
                    ][i % 5];
                    if hash01(i as u32 * 31 + 9) > 0.12 {
                        rect_v(bx, sy + 9.0 - bh, bw, bh, col, shade(col, 0.75));
                    }
                    bx += bw + 0.6;
                    i += 1;
                }
            }
            // the middle frame bar and the lamp's glow
            let mid = g.x + g.w * 0.5;
            line(mid, g.y, mid, g.bottom(), 1.2, alpha(shade(body, 0.6), 0.8));
            let flick = 0.92 + 0.08 * (t * 3.1).sin();
            glow(feet.x, g.y + 4.0, 10.0, alpha(BULB, 0.4 * lit * flick));
            // the glass's sheen
            line(
                g.x + 2.0,
                g.y + 3.0,
                g.x + 6.0,
                g.y + 20.0,
                1.2,
                alpha(WHITE, 0.25),
            );
        }
    }
}

/// The warm pools on the wet cobbles under the awning's bulbs and before the book box
/// (drawn under everything out there; `lit` 0..1).
pub fn draw_town_pools(sp: TownSpots, art: RestoreArt, lit: f32) {
    if lit <= 0.01 {
        return;
    }
    if art.awning == Stage::Done {
        let (x0, x1, y) = sp.awning;
        radial(
            (x0 + x1) / 2.0,
            y - 0.42 * TILE,
            (x1 - x0) * 0.62,
            0.55 * TILE,
            alpha(BULB, 0.30 * lit),
            alpha(BULB, 0.0),
        );
    }
    if art.book_box == Stage::Done {
        radial(
            sp.book_box.x,
            sp.book_box.y - 4.0,
            0.7 * TILE,
            0.32 * TILE,
            alpha(BULB, 0.26 * lit),
            alpha(BULB, 0.0),
        );
    }
}

/// The town's gift's warm light on the sidewalk: under the awning, in the book box.
pub fn town_lights(sp: TownSpots, art: RestoreArt) -> Vec<super::light::Light> {
    use super::light::Light;
    let mut v = Vec::new();
    if art.awning == Stage::Done {
        let (x0, x1, y) = sp.awning;
        v.push(
            Light::new(vec2((x0 + x1) / 2.0, y - 0.6 * TILE), 2.8 * TILE, BULB, 0.9).flicker(0.03),
        );
    }
    if art.book_box == Stage::Done {
        v.push(
            Light::new(sp.book_box - vec2(0.0, 0.6 * TILE), 1.4 * TILE, BULB, 0.7).flicker(0.04),
        );
    }
    v
}
