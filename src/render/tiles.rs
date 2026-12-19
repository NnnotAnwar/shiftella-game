//! Floors (seen from above), walls (3/4 view with height) and the static-layer cache.
//!
//! A wall is a "dollhouse cut": its top (cap) is drawn over the tile,
//! shifted up by the wall height, with the front face below it.
//! A wall with the room behind it (to the south) is tall, with windows and panels.
//! A wall with the room in front of it (to the north) is a low cut so it doesn't hide the hall.

use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::theme::{FloorVariant, decor, draw_curtains, draw_wall_pattern};
use crate::map::TILE;

/// Height of a normal wall (world pixels).
pub const WALL_H: f32 = 1.5 * TILE;
/// Height of the low "cut" of a front wall.
pub const LOW_WALL_H: f32 = 0.3 * TILE;
/// Height of the wainscot panels at the bottom of the wall.
const WAINSCOT_H: f32 = 0.42 * TILE;

/// Kind of wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WallKind {
    #[default]
    Plain,
    Window,
    Door,
}

/// A wall's neighbours: which of the 4 neighbours are walls too (wall/window/door)
/// and where the room floor is (to the south we see its inner face, to the north it is a front).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct WallMask(pub u8);

impl WallMask {
    pub const N: u8 = 1;
    pub const E: u8 = 2;
    pub const S: u8 = 4;
    pub const W: u8 = 8;
    /// Room floor to the north.
    pub const FLOOR_N: u8 = 16;
    /// Room floor to the south.
    pub const FLOOR_S: u8 = 32;

    /// Compute the mask for tile (x, y). `is_wall` — wall/window/door,
    /// `is_floor` — walkable room floor (furniture on the floor included).
    pub fn compute(
        x: i32,
        y: i32,
        is_wall: impl Fn(i32, i32) -> bool,
        is_floor: impl Fn(i32, i32) -> bool,
    ) -> WallMask {
        let mut m = 0;
        if is_wall(x, y - 1) {
            m |= Self::N;
        }
        if is_wall(x + 1, y) {
            m |= Self::E;
        }
        if is_wall(x, y + 1) {
            m |= Self::S;
        }
        if is_wall(x - 1, y) {
            m |= Self::W;
        }
        if is_floor(x, y - 1) {
            m |= Self::FLOOR_N;
        }
        if is_floor(x, y + 1) {
            m |= Self::FLOOR_S;
        }
        WallMask(m)
    }

    pub fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    /// Low cut: a front wall before the hall, or the bottom end of a side wall.
    pub fn is_low(self) -> bool {
        if self.has(Self::FLOOR_S) {
            return false;
        }
        self.has(Self::FLOOR_N) || (self.has(Self::N) && !self.has(Self::S))
    }

    /// Wall height in world pixels.
    pub fn height(self) -> f32 {
        if self.is_low() { LOW_WALL_H } else { WALL_H }
    }
}

/// World pixels of the tile's top-left corner.
pub fn tile_px(tile: Vec2) -> Vec2 {
    tile * TILE
}

/// The window-pane rect on wall `tile` (for rain on the glass and light).
pub fn window_glass_rect(tile: Vec2) -> Rect {
    let p = tile_px(tile);
    let face_top = p.y + TILE - WALL_H;
    let top = face_top + 12.0;
    let bottom = p.y + TILE - WAINSCOT_H - 9.0;
    Rect::new(p.x + 5.0, top, TILE - 10.0, bottom - top)
}

/// A wall's y sort key (for low walls in the shared queue).
pub fn wall_sort_key(tile: Vec2) -> f32 {
    (tile.y + 1.0) * TILE
}

// ───────────────────────── floor ─────────────────────────

/// The floor of tile `tile` (tile coordinates: column, row). `kind`:
/// `floor_wood` | `floor_tile` | `floor_carpet` | `pavement` (anything else → wood).
pub fn draw_floor(kind: &str, tile: Vec2) {
    let p = tile_px(tile);
    let (tx, ty) = (tile.x as i32, tile.y as i32);
    match kind {
        "floor_tile" => {
            let s = TILE / 2.0;
            for j in 0..2 {
                for i in 0..2 {
                    let dark = (tx * 2 + i + ty * 2 + j) % 2 == 0;
                    let base = if dark {
                        Color::from_hex(0x7a6fa0)
                    } else {
                        Color::from_hex(0xbeb4d6)
                    };
                    let v = hash2(tx * 2 + i, ty * 2 + j) * 0.06;
                    let col = shade(base, 0.97 + v);
                    let (x, y) = (p.x + i as f32 * s, p.y + j as f32 * s);
                    draw_rectangle(x, y, s, s, shade(base, 0.72));
                    rrect_v(
                        x + 0.8,
                        y + 0.8,
                        s - 1.6,
                        s - 1.6,
                        2.0,
                        tint_light(col, 0.06),
                        shade(col, 0.94),
                    );
                    draw_line(
                        x + 3.0,
                        y + 3.0,
                        x + s * 0.45,
                        y + 3.0,
                        1.0,
                        alpha(WHITE, 0.18),
                    );
                }
            }
        }
        "pavement" => draw_pavement(p, tx, ty),
        "floor_carpet" => {
            let base = Color::from_hex(0x3e3678);
            draw_rectangle(p.x, p.y, TILE, TILE, base);
            for k in 0..10 {
                let hx = hash01((tx * 131 + ty * 71 + k) as u32);
                let hy = hash01((tx * 37 + ty * 113 + k * 7) as u32);
                ellipse(
                    p.x + hx * TILE,
                    p.y + hy * TILE,
                    3.0,
                    2.0,
                    alpha(Color::from_hex(0x4b428c), 0.7),
                );
            }
            // a small diamond in the middle of every other tile
            if (tx + ty) % 2 == 0 {
                let cpt = p + vec2(TILE / 2.0, TILE / 2.0);
                let s = 7.0;
                poly(
                    &[
                        cpt + vec2(0.0, -s),
                        cpt + vec2(s, 0.0),
                        cpt + vec2(0.0, s),
                        cpt + vec2(-s, 0.0),
                    ],
                    alpha(c::AMBER_DEEP, 0.35),
                );
            }
        }
        _ if decor().floor == FloorVariant::Parquet => draw_parquet(p, tx, ty),
        _ => draw_planks(p, ty),
    }
}

/// Average length of a floor board (world px); real boards run 80..240 px.
const BOARD_CELL: f32 = 2.5 * TILE;

/// The butt joint of row `gy` inside cell `k` (world x): one joint per cell, anywhere in its
/// middle 60 %, so neighbouring rows never line up and boards differ in length.
fn board_joint(gy: i32, k: i32) -> f32 {
    let off = hash01(gy as u32 * 7 + 3) * BOARD_CELL;
    k as f32 * BOARD_CELL + off + BOARD_CELL * (0.2 + 0.6 * hash2(gy * 13 + 5, k))
}

/// The board of row `gy` around world x: (id, start x, end x).
fn board_at(gy: i32, x: f32) -> (i32, f32, f32) {
    let off = hash01(gy as u32 * 7 + 3) * BOARD_CELL;
    let mut k = ((x - off) / BOARD_CELL).floor() as i32;
    if board_joint(gy, k) > x {
        k -= 1;
    }
    (k, board_joint(gy, k), board_joint(gy, k + 1))
}

/// Wooden planks, 4 rows per tile: boards of mixed length with staggered butt joints, each its
/// own tone (warm, reddish or greyed), a soft sheen along its length, grain, now and then a
/// knot, two nail heads at each joint. Deterministic per board, tinted by the decor theme.
fn draw_planks(p: Vec2, ty: i32) {
    let st = decor();
    let ph = TILE / 4.0;
    let gap = Color::from_hex(0x2c1c1a);
    let dark = Color::from_hex(0x684233);
    let light = Color::from_hex(0x9a6b58);
    let red = Color::from_hex(0x8c5444);
    let grey = Color::from_hex(0x7a5c50);
    for row in 0..4 {
        let gy = ty * 4 + row;
        let y = p.y + row as f32 * ph;
        let (x_end, mut x) = (p.x + TILE, p.x);
        while x < x_end - 0.01 {
            let (id, b0, b1) = board_at(gy, x + 0.01);
            let x1 = b1.min(x_end);
            let seed = (gy * 31 + id * 17) as u32;
            let h = hash01(seed);
            let mut base = mix(dark, light, hash01(seed ^ 0x5bd1));
            if h > 0.82 {
                base = mix(base, red, 0.45);
            } else if h < 0.14 {
                base = mix(base, grey, 0.5);
            }
            let base = mix(base, st.floor_tint, st.floor_mix);
            // sheen: a slow brightness wave along the board (continuous across tiles)
            let len = (b1 - b0).max(1.0);
            let phase = hash01(seed ^ 0x9e37) * std::f32::consts::TAU;
            let sheen = |xx: f32| 0.95 + 0.07 * ((xx - b0) / len * 3.1 + phase).sin();
            let (cl, cr) = (shade(base, sheen(x)), shade(base, sheen(x1)));
            quad(
                [vec2(x, y), vec2(x1, y), vec2(x1, y + ph), vec2(x, y + ph)],
                [
                    tint_light(cl, 0.05),
                    tint_light(cr, 0.05),
                    shade(cr, 0.88),
                    shade(cl, 0.88),
                ],
            );
            // grain: two or three long fibres at a board-fixed height
            let fibres = 2 + (hash(seed ^ 0x77) % 2) as i32;
            for g in 0..fibres {
                let fy = y + 3.0 + hash2(gy * 5 + g, id) * (ph - 6.0);
                let a = 0.18 + 0.2 * hash2(id + g, gy);
                draw_line(x, fy, x1, fy, 0.7, alpha(shade(base, 0.72), a));
            }
            // a knot (only fully inside this tile, so the next tile can't cut it)
            if hash01(seed ^ 0x4c1) > 0.7 {
                let kx = b0 + len * (0.2 + 0.6 * hash01(seed ^ 0x2f));
                if kx > p.x + 6.0 && kx < x_end - 6.0 && kx > x + 4.0 && kx < x1 - 4.0 {
                    let ky = y + ph * (0.35 + 0.3 * hash01(seed ^ 0x13));
                    ellipse(kx, ky, 5.0, 2.6, alpha(shade(base, 0.86), 0.8));
                    ellipse(kx, ky, 3.2, 1.6, alpha(shade(base, 0.7), 0.85));
                    ellipse(kx - 0.6, ky - 0.4, 1.4, 0.8, alpha(shade(base, 0.5), 0.9));
                }
            }
            // the joint at the board's start: a dark gap, a lit bevel, two nail heads
            if (b0 - x).abs() < 0.02 && b0 > p.x + 0.01 {
                draw_line(b0, y + 0.5, b0, y + ph - 0.5, 1.0, alpha(gap, 0.6));
                draw_line(
                    b0 + 1.0,
                    y + 1.0,
                    b0 + 1.0,
                    y + ph - 1.5,
                    0.8,
                    alpha(tint_light(base, 0.3), 0.25),
                );
                for (nx, ny) in [(b0 - 3.0, y + 4.0), (b0 + 3.5, y + ph - 4.5)] {
                    if nx > p.x + 1.5 && nx < x_end - 1.5 {
                        draw_circle(nx, ny, 0.8, alpha(shade(base, 0.55), 0.5));
                    }
                }
            }
            x = x1;
        }
        // the long gaps between rows, and the lit top edge of each row
        draw_line(
            p.x,
            y + ph - 0.5,
            p.x + TILE,
            y + ph - 0.5,
            1.0,
            alpha(gap, 0.5),
        );
        draw_line(
            p.x,
            y + 0.6,
            p.x + TILE,
            y + 0.6,
            0.8,
            alpha(tint_light(light, 0.3), 0.2),
        );
    }
}

/// Basket-weave parquet: 16 px blocks of two slats, alternating direction.
fn draw_parquet(p: Vec2, tx: i32, ty: i32) {
    let st = decor();
    let s = TILE / 4.0;
    let tones = [0x8a5e48, 0x7a5242, 0x936a50, 0x80583f];
    for j in 0..4 {
        for i in 0..4 {
            let (gx, gy) = (tx * 4 + i, ty * 4 + j);
            let (x, y) = (p.x + i as f32 * s, p.y + j as f32 * s);
            let horiz = (gx + gy) % 2 == 0;
            for k in 0..2 {
                let tone = tones[(hash((gx * 7 + gy * 13 + k) as u32) % 4) as usize];
                let base = mix(Color::from_hex(tone), st.floor_tint, st.floor_mix);
                let (rx, ry, rw, rh) = if horiz {
                    (x, y + k as f32 * s / 2.0, s, s / 2.0)
                } else {
                    (x + k as f32 * s / 2.0, y, s / 2.0, s)
                };
                if horiz {
                    rect_v(rx, ry, rw, rh, tint_light(base, 0.05), shade(base, 0.88));
                } else {
                    rect_h(rx, ry, rw, rh, tint_light(base, 0.05), shade(base, 0.88));
                }
                draw_rectangle_lines(rx, ry, rw, rh, 0.8, alpha(Color::from_hex(0x2c1c1a), 0.45));
            }
        }
    }
    draw_line(
        p.x,
        p.y + 0.6,
        p.x + TILE,
        p.y + 0.6,
        0.8,
        alpha(tint_light(Color::from_hex(tones[2]), 0.3), 0.2),
    );
}

/// The puddle on pavement tile (tx, ty), if it has one: (centre in world px, half width).
/// Shared with the live wet reflections (`floor_fx::draw_sidewalk_live`).
pub(super) fn pavement_puddle(tx: i32, ty: i32) -> Option<(Vec2, f32)> {
    if hash2(tx * 3 + 1, ty * 7 + 5) <= 0.74 {
        return None;
    }
    let p = vec2(tx as f32, ty as f32) * TILE;
    let cx = p.x + TILE * (0.3 + hash2(tx, ty + 9) * 0.4);
    let cy = p.y + TILE * (0.35 + hash2(tx + 4, ty) * 0.3);
    Some((vec2(cx, cy), 16.0 + hash2(tx + 2, ty + 2) * 10.0))
}

/// Wet street cobbles (as in `draw_outside`): stones in staggered rows,
/// highlights, now and then a puddle reflecting a streetlamp. Static — fine for the cache.
fn draw_pavement(p: Vec2, tx: i32, ty: i32) {
    draw_rectangle(p.x, p.y, TILE, TILE, Color::from_hex(0x2e2842));
    let (sw, sh) = (16.0, 11.2);
    let rows = (TILE / sh).ceil() as i32;
    for r in 0..rows {
        let gy = ty * 6 + r;
        let y = p.y + r as f32 * sh;
        let off = if gy % 2 == 0 { 0.0 } else { sw / 2.0 };
        let mut x = p.x - off;
        let mut k = 0;
        while x < p.x + TILE {
            let x0 = x.max(p.x);
            let x1 = (x + sw).min(p.x + TILE);
            let h = (sh - 2.0).min(p.y + TILE - y - 1.0);
            if x1 - x0 > 2.0 && h > 1.0 {
                let v = hash2(tx * 8 + k, gy);
                let col = mix(Color::from_hex(0x4a4266), Color::from_hex(0x5a5078), v);
                rrect_v(
                    x0 + 1.0,
                    y + 1.0,
                    x1 - x0 - 2.0,
                    h,
                    3.0,
                    col,
                    shade(col, 0.8),
                );
                if v > 0.6 {
                    draw_line(
                        x0 + 3.0,
                        y + 2.5,
                        x1 - 4.0,
                        y + 2.5,
                        1.0,
                        alpha(c::LAVENDER_RIM, 0.35),
                    );
                }
            }
            x += sw;
            k += 1;
        }
    }
    // a puddle on roughly every fourth tile
    if let Some((pc, w)) = pavement_puddle(tx, ty) {
        let (cx, cy) = (pc.x, pc.y);
        ellipse_v(
            cx,
            cy,
            w,
            7.0,
            Color::from_hex(0x1f1a38),
            Color::from_hex(0x2a2250),
        );
        glow(cx + w * 0.25, cy, 6.0, alpha(c::AMBER, 0.28));
        draw_line(
            cx - w * 0.5,
            cy - 2.5,
            cx + w * 0.05,
            cy - 3.2,
            1.0,
            alpha(c::LAVENDER_RIM, 0.4),
        );
    }
}

// ───────────────────────── walls ─────────────────────────

/// The wall on tile `tile` (column, row). Its height comes from the mask (see `WallMask::is_low`).
/// Draw walls row by row from top to bottom (or through the queue with `wall_sort_key`).
pub fn draw_wall(tile: Vec2, neighbours: WallMask, kind: WallKind) {
    let p = tile_px(tile);
    let m = neighbours;
    let h = m.height();
    let low = m.is_low();
    let (x, y) = (p.x, p.y);
    let face_top = y + TILE - h;
    let face_bot = y + TILE;

    // ── front face
    if m.has(WallMask::FLOOR_S) {
        // inner wall of the hall: plaster + panels (colours and pattern from the decor theme)
        let st = decor();
        rect_v(
            x,
            face_top,
            TILE,
            h - WAINSCOT_H,
            st.wall_top,
            st.wall_bottom,
        );
        draw_wall_pattern(&st, tile, x, face_top + 6.0, face_bot - WAINSCOT_H - 2.0);
        // a light plaster texture
        for k in 0..3 {
            let hx = hash2(tile.x as i32 * 3 + k, tile.y as i32);
            ellipse(
                x + hx * TILE,
                face_top + 14.0 + k as f32 * 17.0,
                9.0,
                4.0,
                alpha(WHITE, 0.03),
            );
        }
        let wy = face_bot - WAINSCOT_H;
        rect_v(x, wy, TILE, WAINSCOT_H, st.wainscot_top, st.wainscot_bottom);
        for i in 0..2 {
            let px = x + 4.0 + i as f32 * TILE / 2.0;
            rrect_v(
                px,
                wy + 5.0,
                TILE / 2.0 - 8.0,
                WAINSCOT_H - 12.0,
                2.0,
                shade(st.wainscot_top, 1.12),
                shade(st.wainscot_bottom, 1.05),
            );
        }
        // moulding and skirting
        rect_v(x, wy - 2.0, TILE, 4.0, st.trim, shade(st.trim, 0.7));
        rect_v(
            x,
            face_bot - 5.0,
            TILE,
            5.0,
            shade(st.wainscot_bottom, 0.8),
            shade(st.wainscot_bottom, 0.6),
        );
        // AO under the ceiling (below the top of the wall)
        rect_v(
            x,
            face_top,
            TILE,
            8.0,
            alpha(Color::from_hex(0x1a1430), 0.45),
            alpha(Color::from_hex(0x1a1430), 0.0),
        );

        match kind {
            WallKind::Window => draw_window(tile),
            WallKind::Door => {
                let (dx, dw) = (x + 8.0, TILE - 16.0);
                rect_v(
                    dx - 3.0,
                    face_top + 10.0,
                    dw + 6.0,
                    h - 10.0,
                    c::WOOD_LIGHT,
                    c::WOOD,
                );
                rect_v(
                    dx,
                    face_top + 14.0,
                    dw,
                    h - 14.0,
                    Color::from_hex(0x2a1f3c),
                    Color::from_hex(0x3b2a40),
                );
                glow(x + TILE / 2.0, face_bot - 10.0, 22.0, alpha(c::AMBER, 0.25));
            }
            WallKind::Plain => {}
        }
    } else if !low || !m.has(WallMask::FLOOR_N) || kind != WallKind::Door {
        // outer / end face — darker, brickwork
        let top = Color::from_hex(0x4a3c6e);
        let bot = Color::from_hex(0x2e2546);
        rect_v(x, face_top, TILE, h, top, bot);
        let rows = (h / 9.0).ceil() as i32;
        for r in 0..rows {
            let ry = face_top + r as f32 * 9.0;
            draw_line(
                x,
                ry,
                x + TILE,
                ry,
                0.8,
                alpha(Color::from_hex(0x221a36), 0.55),
            );
            let off = if r % 2 == 0 { 0.0 } else { 10.0 };
            let mut bx = x + off;
            while bx < x + TILE {
                draw_line(
                    bx,
                    ry,
                    bx,
                    (ry + 9.0).min(face_bot),
                    0.8,
                    alpha(Color::from_hex(0x221a36), 0.45),
                );
                bx += 20.0;
            }
        }
        rect_v(
            x,
            face_bot - 3.0,
            TILE,
            3.0,
            alpha(BLACK, 0.0),
            alpha(BLACK, 0.3),
        );
    }

    // ── top (the cut of the wall)
    let cap_y = y - h;
    if low && kind == WallKind::Door {
        // door opening in the low front: a brass threshold and warm light from the porch
        rect_v(
            x,
            y + TILE - 12.0,
            TILE,
            12.0,
            Color::from_hex(0x4a3c5e),
            Color::from_hex(0x2e2546),
        );
        rect_v(
            x,
            y + TILE - 14.0,
            TILE,
            3.0,
            Color::from_hex(0xe0b26a),
            Color::from_hex(0x9a7040),
        );
        rect_v(
            x,
            y + 8.0,
            TILE,
            TILE - 22.0,
            alpha(c::AMBER, 0.0),
            alpha(c::AMBER, 0.12),
        );
        return;
    }
    rect_v(x, cap_y, TILE, TILE, c::WALL_CAP, shade(c::WALL_CAP, 0.85));
    let edge = alpha(c::WALL_CAP_EDGE, 0.95);
    let lit = alpha(c::LAVENDER_RIM, 0.55);
    if !m.has(WallMask::N) {
        draw_line(x, cap_y + 1.0, x + TILE, cap_y + 1.0, 2.0, lit);
    }
    if !m.has(WallMask::S) {
        draw_line(
            x,
            cap_y + TILE - 1.0,
            x + TILE,
            cap_y + TILE - 1.0,
            2.0,
            edge,
        );
    }
    if !m.has(WallMask::W) {
        draw_line(x + 1.0, cap_y, x + 1.0, cap_y + TILE, 2.0, edge);
    }
    if !m.has(WallMask::E) {
        draw_line(
            x + TILE - 1.0,
            cap_y,
            x + TILE - 1.0,
            cap_y + TILE,
            2.0,
            edge,
        );
    }
}

fn draw_window(tile: Vec2) {
    let g = window_glass_rect(tile);
    let frame = Color::from_hex(0xd9cdf2);
    // frame
    rrect_v(
        g.x - 4.0,
        g.y - 4.0,
        g.w + 8.0,
        g.h + 8.0,
        3.0,
        frame,
        shade(frame, 0.75),
    );
    // glass: the night outside, city lights in the bokeh
    rect_v(
        g.x,
        g.y,
        g.w,
        g.h,
        Color::from_hex(0x1b1a48),
        Color::from_hex(0x3a2d6a),
    );
    let (tx, ty) = (tile.x as i32, tile.y as i32);
    for k in 0..4 {
        let hx = hash2(tx * 5 + k, ty * 3);
        let hy = hash2(tx * 7, ty + k * 11);
        let col = if k % 2 == 0 { c::AMBER } else { c::INDIGO_SOFT };
        glow(
            g.x + 4.0 + hx * (g.w - 8.0),
            g.y + g.h * (0.45 + hy * 0.45),
            5.0 + hx * 4.0,
            alpha(col, 0.35),
        );
    }
    // reflection highlight
    quad(
        [
            vec2(g.x + 6.0, g.y),
            vec2(g.x + 16.0, g.y),
            vec2(g.x + 4.0, g.y + g.h),
            vec2(g.x - 6.0 + 6.0, g.y + g.h),
        ],
        [
            alpha(WHITE, 0.1),
            alpha(WHITE, 0.1),
            alpha(WHITE, 0.0),
            alpha(WHITE, 0.0),
        ],
    );
    // glazing bars
    let mx = g.x + g.w / 2.0;
    draw_line(mx, g.y, mx, g.y + g.h, 2.5, frame);
    draw_line(
        g.x,
        g.y + g.h * 0.38,
        g.x + g.w,
        g.y + g.h * 0.38,
        2.0,
        frame,
    );
    draw_curtains(&decor(), g, tile);
    // sill
    rrect_v(
        g.x - 7.0,
        g.y + g.h + 3.0,
        g.w + 14.0,
        5.0,
        2.0,
        tint_light(frame, 0.2),
        shade(frame, 0.7),
    );
}

// ───────────────────────── cache ─────────────────────────

pub(super) const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    uv = texcoord;
    color = color0 / 255.0;
}"#;
pub(super) const FRAGMENT: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}"#;

/// A cache of the static layers (floor, tall walls) in a render target. Rebuild it
/// when the map changes (`build`), draw it every frame (`draw`) with the world camera.
pub struct StaticLayer {
    rt: Option<RenderTarget>,
    rect: Rect,
    mat: Material,
    key: Option<u64>,
}

impl Default for StaticLayer {
    fn default() -> Self {
        Self::new()
    }
}

impl StaticLayer {
    pub fn new() -> StaticLayer {
        // A proper alpha "over": otherwise translucent shadows would punch holes into the cache.
        let mat = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX,
                fragment: FRAGMENT,
            },
            MaterialParams {
                pipeline_params: PipelineParams {
                    color_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::Value(BlendValue::SourceAlpha),
                        BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                    )),
                    alpha_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::One,
                        BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
                    )),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .expect("static layer shader");
        StaticLayer {
            rt: None,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            mat,
            key: None,
        }
    }

    /// Redraw the cache: everything `draw` paints in world coordinates inside
    /// `world_rect` lands in the texture at `scale` pixels per world pixel.
    /// Afterwards the default camera is active — set your own camera again.
    pub fn build(&mut self, world_rect: Rect, scale: f32, draw: impl FnOnce()) {
        let max = 8192.0;
        let scale = scale.min(max / world_rect.w).min(max / world_rect.h);
        let (w, h) = ((world_rect.w * scale) as u32, (world_rect.h * scale) as u32);
        let rt = render_target(w.max(1), h.max(1));
        crate::profile::count(crate::profile::Counter::RenderTargets, 1);
        rt.texture.set_filter(FilterMode::Linear);
        let mut cam = Camera2D::from_display_rect(world_rect);
        cam.render_target = Some(rt.clone());
        set_camera(&cam);
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        gl_use_material(&self.mat);
        draw();
        gl_use_default_material();
        set_default_camera();
        self.rt = Some(rt);
        self.rect = world_rect;
        self.key = None;
    }

    pub fn is_built(&self) -> bool {
        self.rt.is_some()
    }

    /// Rebuild only when `key` changed (mix the map hash with `ThemeStyle::key()` and
    /// `SeasonLook::static_key()`, see [`static_key`]). Returns whether it rebuilt.
    pub fn build_keyed(
        &mut self,
        key: u64,
        world_rect: Rect,
        scale: f32,
        draw: impl FnOnce(),
    ) -> bool {
        if self.key == Some(key) && self.rt.is_some() && self.rect == world_rect {
            return false;
        }
        self.build(world_rect, scale, draw);
        self.key = Some(key);
        true
    }

    /// The key of the last `build_keyed` (`None` after a plain `build`).
    pub fn key(&self) -> Option<u64> {
        self.key
    }

    /// The cached texture (written upside down: draw it with `flip_y`).
    pub fn texture(&self) -> Option<Texture2D> {
        self.rt.as_ref().map(|rt| rt.texture.clone())
    }

    /// Draw the cache (the current camera is the world camera).
    pub fn draw(&self) {
        if let Some(rt) = &self.rt {
            draw_texture_ex(
                &rt.texture,
                self.rect.x,
                self.rect.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(self.rect.size()),
                    // from_display_rect writes into the RT "upside down" relative to the world
                    flip_y: true,
                    ..Default::default()
                },
            );
        }
    }
}

/// A static-layer cache key: the map's own hash mixed with the theme and the season.
pub fn static_key(
    map_hash: u64,
    theme: &super::theme::ThemeStyle,
    season: &super::season::SeasonLook,
) -> u64 {
    let mut h = map_hash ^ 0x9e37_79b9_7f4a_7c15;
    for v in [theme.key(), season.static_key()] {
        h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
        h ^= h >> 29;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: [&str; 4] = ["#WW#", "#..#", "#..#", "#D##"];

    fn mask(x: i32, y: i32) -> WallMask {
        let at = |x: i32, y: i32| -> char {
            if x < 0 || y < 0 || y >= LAYOUT.len() as i32 || x >= 4 {
                return ' ';
            }
            LAYOUT[y as usize].chars().nth(x as usize).unwrap()
        };
        WallMask::compute(
            x,
            y,
            |x, y| matches!(at(x, y), '#' | 'W' | 'D'),
            |x, y| at(x, y) == '.',
        )
    }

    #[test]
    fn back_wall_is_tall_and_faces_room() {
        let m = mask(1, 0);
        assert!(m.has(WallMask::FLOOR_S));
        assert!(m.has(WallMask::E) && m.has(WallMask::W));
        assert!(!m.is_low());
        assert_eq!(m.height(), WALL_H);
    }

    #[test]
    fn front_wall_is_a_low_cutaway() {
        let m = mask(2, 3);
        assert!(m.has(WallMask::FLOOR_N));
        assert!(m.is_low());
        // the bottom corner of a side wall is low too
        assert!(mask(0, 3).is_low());
        // and the side wall above it is tall
        assert!(!mask(0, 2).is_low());
        assert!(mask(0, 2).has(WallMask::N) && mask(0, 2).has(WallMask::S));
    }

    #[test]
    fn corners_know_their_neighbours() {
        let m = mask(0, 0);
        assert_eq!(m.0 & (WallMask::N | WallMask::W), 0);
        assert!(m.has(WallMask::E) && m.has(WallMask::S));
        assert!(!m.is_low());
    }

    #[test]
    fn window_glass_is_inside_the_wall_face() {
        let g = window_glass_rect(vec2(2.0, 0.0));
        assert!(g.x > 2.0 * TILE && g.right() < 3.0 * TILE);
        assert!(g.y > TILE - WALL_H && g.bottom() < TILE - WAINSCOT_H);
        assert!(g.h > 20.0);
    }
}
