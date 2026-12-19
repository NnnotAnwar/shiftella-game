//! Furniture and appliances in 3/4 view: the top face and the front are visible.
//!
//! Oblique projection: a floor point (x, y) at height z is drawn at (x, y − z).
//! So an object's y sort key is the bottom edge of its footprint on the floor
//! (`furniture_sort_key`). All sizes are in world pixels (tile = 64).

use std::f32::consts::PI;

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::light::Light;
use super::look::{Expression, Facing, PersonLook};
use super::person::{draw_cup, draw_portrait, draw_steam};
use super::theme::{LampStyle, decor, draw_doily};
use crate::map::TILE;

/// A piece's state this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FurnitureState {
    /// On / working (the lamp is lit, the coffee machine brews, the candle burns…).
    pub active: bool,
    /// Dirt 0..1 (crumbs on the table, dishes in the sink, a full bucket).
    pub dirty: f32,
    /// Animation time, s.
    pub t: f32,
    /// Where the piece "faces" (a chair: where the sitter looks). Default `Down`.
    /// A `bar_counter`: where its guests are (see `draw_counter`).
    pub facing: Facing,
    /// Counter-height neighbours it joins up with ([`JOIN_N`] | [`JOIN_E`] | [`JOIN_S`] |
    /// [`JOIN_W`], see [`counter_joins`]): a run of `bar_counter`s reads as one counter.
    pub joins: u8,
}

/// [`FurnitureState::joins`] bits.
pub const JOIN_N: u8 = 1;
pub const JOIN_E: u8 = 2;
pub const JOIN_S: u8 = 4;
pub const JOIN_W: u8 = 8;

/// Pieces at counter height that a counter joins up with (they stand on the same worktop).
pub fn joins_counter(sprite: &str) -> bool {
    matches!(
        sprite,
        "bar_counter"
            | "register"
            | "coffee_machine"
            | "espresso_grinder"
            | "sink"
            | "dish_rack"
            | "stove"
            | "oven"
    )
}

/// A piece for [`counter_joins`]: its sprite, top-left tile and size in tiles.
pub type JoinPiece<'a> = (&'a str, (i32, i32), (u8, u8));

/// The join bits of each piece: `(sprite, top-left tile, size in tiles)` → for a counter-height
/// piece, which sides touch another counter-height piece; 0 for everything else.
pub fn counter_joins(pieces: &[JoinPiece]) -> Vec<u8> {
    let mut at = std::collections::HashSet::new();
    for (sprite, (x, y), (w, h)) in pieces {
        if joins_counter(sprite) {
            for dy in 0..(*h).max(1) as i32 {
                for dx in 0..(*w).max(1) as i32 {
                    at.insert((x + dx, y + dy));
                }
            }
        }
    }
    pieces
        .iter()
        .map(|(sprite, (x, y), (w, h))| {
            if !joins_counter(sprite) {
                return 0;
            }
            let (w, h) = ((*w).max(1) as i32, (*h).max(1) as i32);
            let side = |tiles: &mut dyn Iterator<Item = (i32, i32)>| {
                let mut hit = false;
                for t in tiles {
                    hit |= at.contains(&t);
                }
                hit
            };
            let mut j = 0;
            if side(&mut (0..w).map(|dx| (x + dx, y - 1))) {
                j |= JOIN_N;
            }
            if side(&mut (0..h).map(|dy| (x + w, y + dy))) {
                j |= JOIN_E;
            }
            if side(&mut (0..w).map(|dx| (x + dx, y + h))) {
                j |= JOIN_S;
            }
            if side(&mut (0..h).map(|dy| (x - 1, y + dy))) {
                j |= JOIN_W;
            }
            j
        })
        .collect()
}

impl Default for FurnitureState {
    fn default() -> Self {
        Self {
            active: true,
            dirty: 0.0,
            t: 0.0,
            facing: Facing::Down,
            joins: 0,
        }
    }
}

/// Every id `draw_furniture` can draw (the contract with the content data).
pub const FURNITURE_IDS: [&str; 46] = [
    "table_round_2",
    "table_square_4",
    "chair",
    "stool",
    "bar_counter",
    "coffee_machine",
    "espresso_grinder",
    "stove",
    "oven",
    "sink",
    "fridge",
    "dish_rack",
    "register",
    "menu_holo_board",
    "plant_small",
    "plant_tall",
    "floor_lamp",
    "pendant_lamp",
    "sofa",
    "armchair",
    "bookshelf",
    "jukebox",
    "rug",
    "trash_bin",
    "coat_rack",
    "window_seat",
    "drone_dock",
    "grandma_photo",
    "radio",
    "candle",
    "bucket",
    "spruce_tree",
    "garland_box",
    "tip_jar",
    "advent_wreath",
    // decor pieces (0.3.11, `decor_pieces`)
    "umbrella_stand",
    "plant_hanging",
    "czech_poster",
    "newspaper_stand",
    "waiting_bench",
    "station_clock",
    "board_games",
    "radiator_bed",
    "fish_tank",
    "upright_piano",
    "tiny_tree",
];

/// Height of the counter / kitchen units' work surface.
pub const COUNTER_H: f32 = 30.0;

/// A piece's y sort key. A rug is always under everything, a pendant lamp above everything,
/// a photo on the wall right behind the wall.
pub fn furniture_sort_key(sprite: &str, tile_origin: Vec2, size: (u8, u8)) -> f32 {
    let d = size.1.max(1) as f32 * TILE;
    match sprite {
        "rug" => tile_origin.y - 100_000.0,
        "pendant_lamp" | "plant_hanging" => tile_origin.y + 100_000.0,
        "grandma_photo" => tile_origin.y,
        // a seat piece turned along the y axis sorts by its first row, so whoever sits on
        // that row (drawn at their seat's row) is drawn after it, not sunk into it
        "sofa" | "armchair" | "window_seat" => tile_origin.y + TILE,
        // counter-top props: after the counter on the same tile
        "tip_jar" | "advent_wreath" => tile_origin.y + d + 0.5,
        _ => tile_origin.y + d,
    }
}

/// Light sources a piece gives (lamps, screens, the stove, a candle…).
/// Add them to `Lighting` every frame.
pub fn furniture_lights(sprite: &str, o: Vec2, size: (u8, u8), st: &FurnitureState) -> Vec<Light> {
    let (w, d) = dims(size);
    let cx = o.x + w / 2.0;
    let cy = o.y + d / 2.0;
    let mut v = Vec::new();
    if !st.active {
        return v;
    }
    let lamp = decor().lamp_light(c::AMBER);
    match sprite {
        "floor_lamp" => {
            v.push(Light::new(vec2(cx, cy - 10.0), 3.4 * TILE, lamp, 0.85).flicker(0.03));
            v.push(Light::new(vec2(cx, cy - 86.0), 0.9 * TILE, lamp, 0.7));
        }
        "pendant_lamp" => {
            v.push(Light::new(vec2(cx, cy - 18.0), 2.9 * TILE, lamp, 0.95).flicker(0.025));
            v.push(Light::new(vec2(cx, cy - 92.0), 0.8 * TILE, lamp, 0.8));
        }
        "spruce_tree" => {
            v.push(Light::new(vec2(cx, cy - 40.0), 2.2 * TILE, c::AMBER, 0.6).flicker(0.08));
        }
        "tip_jar" => {
            v.push(Light::new(
                vec2(cx, cy - COUNTER_H - 10.0),
                0.7 * TILE,
                c::AMBER,
                0.3,
            ));
        }
        "advent_wreath" => {
            let lit = (st.dirty.clamp(0.0, 1.0) * 4.0).round() as u8;
            v.extend(super::festive::advent_wreath_lights(
                vec2(cx, o.y + d * 0.5 - COUNTER_H),
                lit,
            ));
        }
        "candle" | "table_round_2" | "table_square_4" => {
            let h = if sprite == "candle" { 8.0 } else { 34.0 };
            v.push(Light::new(vec2(cx, cy - h), 1.5 * TILE, c::AMBER_DEEP, 0.55).flicker(0.12));
        }
        "coffee_machine" => {
            v.push(Light::new(
                vec2(cx, o.y + d * 0.4 - COUNTER_H - 22.0),
                1.4 * TILE,
                c::INDIGO_GLOW,
                0.45,
            ));
        }
        "register" => {
            v.push(Light::new(
                vec2(cx, o.y + d * 0.5 - COUNTER_H - 16.0),
                1.1 * TILE,
                c::INDIGO_GLOW,
                0.45,
            ));
        }
        "menu_holo_board" => {
            v.push(Light::new(vec2(cx, cy - 60.0), 2.0 * TILE, c::INDIGO_GLOW, 0.55).flicker(0.08));
        }
        "jukebox" => {
            v.push(Light::new(vec2(cx, cy - 40.0), 2.4 * TILE, c::VIOLET_SOFT, 0.6).flicker(0.05));
        }
        "stove" => {
            v.push(
                Light::new(vec2(cx, cy - COUNTER_H), 1.3 * TILE, c::AMBER_DEEP, 0.45).flicker(0.1),
            );
        }
        "oven" => {
            v.push(Light::new(
                vec2(cx, o.y + d),
                1.3 * TILE,
                c::AMBER_DEEP,
                0.5,
            ));
        }
        "fridge" => {
            v.push(Light::new(
                vec2(cx, o.y + d),
                0.8 * TILE,
                c::INDIGO_SOFT,
                0.2,
            ));
        }
        "radio" => {
            v.push(Light::new(vec2(cx, cy - 30.0), 0.9 * TILE, c::AMBER, 0.4));
        }
        "drone_dock" => {
            v.push(Light::new(vec2(cx, cy), 1.2 * TILE, c::INDIGO_GLOW, 0.4).flicker(0.15));
        }
        "grandma_photo" => {
            v.push(Light::new(vec2(cx, o.y - 30.0), 1.0 * TILE, c::AMBER, 0.35).flicker(0.1));
        }
        _ => v.extend(super::decor_pieces::lights(sprite, o, size, st)),
    }
    v
}

fn dims(size: (u8, u8)) -> (f32, f32) {
    (size.0.max(1) as f32 * TILE, size.1.max(1) as f32 * TILE)
}

// ───────────────────────── 3/4 primitives ─────────────────────────

/// A box: footprint on the floor (x, y0, w, d), height h. Draws the shadow, front, top, edge.
#[allow(clippy::too_many_arguments)]
pub(super) fn box3(x: f32, y0: f32, w: f32, d: f32, h: f32, top: Color, front: Color, r: f32) {
    let y1 = y0 + d;
    soft_shadow(
        x + w / 2.0 + 3.0,
        y1 - d * 0.35,
        w * 0.62,
        d * 0.55 + 4.0,
        0.42,
    );
    rrect_v(x, y1 - h - r, w, h + r, r, front, shade(front, 0.66));
    rrect_v(x, y0 - h, w, d, r, tint_light(top, 0.05), top);
    // a light front edge + a lavender glint along the back edge
    draw_line(
        x + r,
        y1 - h,
        x + w - r,
        y1 - h,
        1.6,
        alpha(tint_light(top, 0.45), 0.7),
    );
    draw_line(
        x + r,
        y0 - h + 0.8,
        x + w - r,
        y0 - h + 0.8,
        1.2,
        alpha(c::LAVENDER_RIM, 0.35),
    );
}

/// A kitchen / bar unit at counter height (the shared base for appliances on the counter).
fn counter_base(o: Vec2, w: f32, d: f32, front: Color, top: Color) {
    let (x, y0) = (o.x, o.y + 6.0);
    let dd = d - 10.0;
    box3(x, y0, w, dd, COUNTER_H, top, front, 2.5);
    // plinth
    rect_v(
        x + 2.0,
        y0 + dd - 5.0,
        w - 4.0,
        5.0,
        shade(front, 0.45),
        shade(front, 0.35),
    );
}

/// A plant leaf — a convex "lens" from `base` at angle `ang`.
pub(super) fn leaf(base: Vec2, ang: f32, len: f32, width: f32, col: Color) {
    let dir = vec2(ang.cos(), ang.sin());
    let n = vec2(-dir.y, dir.x);
    let mut pts = [Vec2::ZERO; 10];
    for (i, p) in pts.iter_mut().enumerate().take(5) {
        let t = i as f32 / 4.0;
        *p = base + dir * len * t + n * width * (t * PI).sin();
    }
    for i in 0..5 {
        let t = 1.0 - i as f32 / 4.0;
        pts[5 + i] = base + dir * len * t - n * width * 0.7 * (t * PI).sin();
    }
    poly_v(&pts, tint_light(col, 0.12), shade(col, 0.8));
    let tip = base + dir * len * 0.85;
    draw_line(
        base.x,
        base.y,
        tip.x,
        tip.y,
        0.8,
        alpha(shade(col, 0.6), 0.6),
    );
}

fn pot(cx: f32, floor_y: f32, w: f32, h: f32) {
    soft_shadow(cx + 2.0, floor_y - 2.0, w * 0.75, 6.0, 0.4);
    rrect_v(
        cx - w / 2.0,
        floor_y - h,
        w,
        h,
        4.0,
        c::POT,
        shade(c::POT, 0.65),
    );
    ellipse_v(
        cx,
        floor_y - h,
        w / 2.0 + 1.5,
        4.0,
        tint_light(c::POT, 0.15),
        c::POT,
    );
    ellipse(
        cx,
        floor_y - h + 0.5,
        w / 2.0 - 1.5,
        2.6,
        Color::from_hex(0x3a2a24),
    );
}

/// Crumbs, cup rings and a forgotten cup — by how dirty it is.
fn mess(cx: f32, cy: f32, rx: f32, ry: f32, dirty: f32, seed: u32) {
    if dirty <= 0.05 {
        return;
    }
    let n = (dirty * 9.0) as u32;
    for i in 0..n {
        let a = hash01(seed + i * 3) * PI * 2.0;
        let rr = hash01(seed + i * 3 + 1).sqrt() * 0.8;
        let p = vec2(cx + a.cos() * rx * rr, cy + a.sin() * ry * rr);
        ellipse(p.x, p.y, 1.1, 0.8, Color::from_hex(0xd9b48a));
    }
    if dirty > 0.3 {
        arc(
            vec2(cx + rx * 0.3, cy - ry * 0.1),
            4.0,
            3.0,
            0.3,
            5.5,
            1.0,
            alpha(Color::from_hex(0x6b3e26), 0.55),
        );
    }
    if dirty > 0.6 {
        draw_cup(vec2(cx - rx * 0.35, cy + ry * 0.2), 0.9, 0.0, false);
    }
}

// ───────────────────────── the bar counter ─────────────────────────

/// One `bar_counter` tile. Neighbouring counter-height pieces (`state.joins`) make one
/// continuous worktop: no end caps or front faces between them, rounded ends only where the
/// run stops. `state.facing` says where the guests are: `Down` = the front counter (open shelves
/// with cups, glasses and jars towards the camera — the staff side — and the guests' raised
/// ledge along the far edge); `Up` = a back bar against a wall (the same shelves, no ledge);
/// `Left` / `Right` = a return down the side (the ledge on the hall side, a plain end panel).
fn draw_counter(o: Vec2, w: f32, d: f32, state: &FurnitureState, seed: u32, props: bool) {
    let j = state.joins;
    let (jn, je, js, jw) = (
        j & JOIN_N != 0,
        j & JOIN_E != 0,
        j & JOIN_S != 0,
        j & JOIN_W != 0,
    );
    let h = COUNTER_H;
    let brass = Color::from_hex(0xd9a85c);
    // the footprint on the floor: inset where the run ends, flush where it joins
    let x0 = if jw { o.x - 0.5 } else { o.x + 1.0 };
    let x1 = if je { o.x + w + 0.5 } else { o.x + w - 1.0 };
    let y0 = if jn { o.y } else { o.y + 6.0 };
    let y1 = if js { o.y + d } else { o.y + d - 4.0 };
    let fw = x1 - x0;
    if !js {
        soft_shadow((x0 + x1) / 2.0 + 3.0, y1 - 8.0, fw * 0.6, 12.0, 0.38);
    }
    // ── front face (towards the camera) ──
    if !js {
        let fy = y1 - h;
        match state.facing {
            Facing::Down | Facing::Up => {
                // staff side: an open shelf unit
                rect_v(x0, fy, fw, h, c::WOOD_PLUM, shade(c::WOOD_PLUM, 0.62));
                let (ix, iw) = (
                    x0 + if jw { 2.0 } else { 4.0 },
                    fw - if jw || je { 4.0 } else { 8.0 },
                );
                let recess = shade(c::WOOD_PLUM, 0.36);
                rect_v(ix, fy + 3.0, iw, h - 9.0, shade(recess, 1.25), recess);
                // the shelf board
                let sy = fy + 3.0 + (h - 9.0) * 0.5;
                draw_line(ix, sy, ix + iw, sy, 1.6, shade(c::WOOD_LIGHT, 0.8));
                let kind = hash(seed ^ 0x51) % 4;
                for (row, base) in [(0u32, sy - 0.8), (1, fy + h - 6.8)] {
                    let n = 3;
                    for k in 0..n {
                        let px = ix + iw * (k as f32 + 0.5) / n as f32;
                        match (kind + row) % 4 {
                            // cups upside down
                            0 => rrect_v(
                                px - 4.5,
                                base - 6.0,
                                9.0,
                                6.0,
                                2.0,
                                c::CREAM,
                                shade(c::CREAM, 0.78),
                            ),
                            // glasses
                            1 => {
                                rrect_v(
                                    px - 3.0,
                                    base - 8.0,
                                    6.0,
                                    8.0,
                                    1.5,
                                    Color::new(0.82, 0.84, 1.0, 0.55),
                                    Color::new(0.6, 0.62, 0.85, 0.45),
                                );
                                draw_line(
                                    px - 1.5,
                                    base - 7.0,
                                    px - 1.5,
                                    base - 2.0,
                                    0.8,
                                    alpha(WHITE, 0.5),
                                );
                            }
                            // jars of beans / tea
                            2 => {
                                rrect_v(
                                    px - 3.5,
                                    base - 8.0,
                                    7.0,
                                    8.0,
                                    2.0,
                                    Color::new(0.85, 0.88, 1.0, 0.5),
                                    Color::new(0.6, 0.62, 0.8, 0.5),
                                );
                                draw_rectangle(
                                    px - 2.5,
                                    base - 5.0,
                                    5.0,
                                    4.5,
                                    if k % 2 == 0 {
                                        Color::from_hex(0x5a3424)
                                    } else {
                                        Color::from_hex(0x7a8a3a)
                                    },
                                );
                                draw_rectangle(px - 3.5, base - 9.5, 7.0, 2.0, c::WOOD_DARK);
                            }
                            // a stack of saucers
                            _ => {
                                for q in 0..3 {
                                    ellipse_v(
                                        px,
                                        base - 1.5 - q as f32 * 2.0,
                                        4.5,
                                        1.4,
                                        c::CREAM,
                                        shade(c::CREAM, 0.8),
                                    );
                                }
                            }
                        }
                    }
                }
                // plinth
                rect_v(
                    x0,
                    y1 - 5.0,
                    fw,
                    5.0,
                    shade(c::WOOD_PLUM, 0.42),
                    shade(c::WOOD_PLUM, 0.3),
                );
            }
            Facing::Left | Facing::Right => {
                // the end of a return: a plain panel with one inset
                rect_v(x0, fy, fw, h, c::WOOD_PLUM, shade(c::WOOD_PLUM, 0.6));
                rrect_v(
                    x0 + 6.0,
                    fy + 5.0,
                    fw - 12.0,
                    h - 12.0,
                    2.0,
                    shade(c::WOOD_PLUM, 0.85),
                    shade(c::WOOD_PLUM, 0.7),
                );
                rect_v(
                    x0,
                    y1 - 5.0,
                    fw,
                    5.0,
                    shade(c::WOOD_PLUM, 0.42),
                    shade(c::WOOD_PLUM, 0.3),
                );
            }
        }
    }
    // ── the worktop ──
    let top_y = y0 - h - 2.0;
    let top_h = y1 - y0 + 2.0;
    let top = tint_light(c::WOOD_LIGHT, 0.12);
    let rr: f32 = if j == 0 { 5.0 } else { 1.5 };
    rrect_v(x0 - 0.5, top_y, fw + 1.0, top_h, rr, top, c::WOOD_LIGHT);
    if !js {
        // the lit front edge
        draw_line(
            x0 + 1.0,
            y1 - h,
            x1 - 1.0,
            y1 - h,
            2.0,
            alpha(tint_light(c::WOOD_LIGHT, 0.5), 0.8),
        );
    }
    if !jn {
        draw_line(
            x0,
            top_y + 1.0,
            x1,
            top_y + 1.0,
            1.2,
            alpha(c::LAVENDER_RIM, 0.35),
        );
    }
    // the guests' raised ledge along the customer edge
    let ledge = shade(c::WOOD_DARK, 1.15);
    match state.facing {
        Facing::Down if !jn => {
            rect_v(
                x0 - 0.5,
                top_y - 5.0,
                fw + 1.0,
                4.0,
                tint_light(ledge, 0.25),
                ledge,
            );
            rect_v(
                x0 - 0.5,
                top_y - 1.0,
                fw + 1.0,
                4.0,
                shade(ledge, 0.8),
                shade(ledge, 0.6),
            );
            draw_line(x0, top_y - 1.0, x1, top_y - 1.0, 1.1, alpha(brass, 0.75));
        }
        Facing::Right if !jw => {
            rect_v(
                x0 - 0.5,
                top_y - 5.0,
                6.0,
                top_h + 1.0,
                tint_light(ledge, 0.25),
                ledge,
            );
            if !js {
                rect_v(
                    x0 - 0.5,
                    y1 - h - 4.0,
                    6.0,
                    4.0,
                    shade(ledge, 0.8),
                    shade(ledge, 0.6),
                );
            }
        }
        Facing::Left if !je => {
            rect_v(
                x1 - 5.5,
                top_y - 5.0,
                6.0,
                top_h + 1.0,
                tint_light(ledge, 0.25),
                ledge,
            );
            if !js {
                rect_v(
                    x1 - 5.5,
                    y1 - h - 4.0,
                    6.0,
                    4.0,
                    shade(ledge, 0.8),
                    shade(ledge, 0.6),
                );
            }
        }
        _ => {}
    }
    // ── a few things on top (by tile, so it never flickers) ──
    let cx = (x0 + x1) / 2.0;
    let ty = top_y + top_h * 0.55;
    if props && state.dirty <= 0.05 {
        match hash(seed ^ 0xb4) % 6 {
            // a stack of cups
            0 => {
                for q in 0..3 {
                    let y = ty - q as f32 * 5.0;
                    rrect_v(
                        cx - 5.0,
                        y - 5.0,
                        10.0,
                        5.0,
                        2.0,
                        c::CREAM,
                        shade(c::CREAM, 0.78),
                    );
                }
            }
            // a glass cake dome
            1 => {
                ellipse(cx, ty, 11.0, 3.5, shade(c::STEEL_LIGHT, 0.85));
                rrect_v(
                    cx - 7.0,
                    ty - 7.0,
                    14.0,
                    6.0,
                    2.0,
                    Color::from_hex(0xe8b9a0),
                    Color::from_hex(0xb7765a),
                );
                ellipse_v(
                    cx,
                    ty - 7.0,
                    9.5,
                    9.0,
                    Color::new(0.9, 0.92, 1.0, 0.25),
                    Color::new(0.8, 0.82, 1.0, 0.18),
                );
                draw_line(
                    cx - 5.0,
                    ty - 13.0,
                    cx - 6.5,
                    ty - 6.0,
                    1.0,
                    alpha(WHITE, 0.5),
                );
            }
            // a sugar jar and a napkin holder
            2 => {
                rrect_v(
                    cx - 9.0,
                    ty - 9.0,
                    7.0,
                    9.0,
                    2.0,
                    Color::new(0.9, 0.92, 1.0, 0.55),
                    Color::new(0.7, 0.72, 0.9, 0.5),
                );
                draw_rectangle(cx - 9.0, ty - 10.5, 7.0, 2.0, c::STEEL);
                rect_v(cx + 2.0, ty - 8.0, 8.0, 8.0, c::STEEL_LIGHT, c::STEEL);
                draw_rectangle(cx + 3.0, ty - 11.0, 6.0, 4.0, WHITE);
            }
            // two bottles of syrup
            3 => {
                for (k, col) in [
                    (0.0, Color::from_hex(0x8a3a4a)),
                    (8.0, Color::from_hex(0xc88a3a)),
                ] {
                    let bx = cx - 6.0 + k;
                    rrect_v(
                        bx - 3.0,
                        ty - 12.0,
                        6.0,
                        12.0,
                        2.0,
                        tint_light(col, 0.2),
                        col,
                    );
                    draw_rectangle(bx - 1.2, ty - 16.0, 2.4, 4.5, shade(col, 0.8));
                    draw_line(
                        bx - 1.5,
                        ty - 10.0,
                        bx - 1.5,
                        ty - 3.0,
                        0.8,
                        alpha(WHITE, 0.45),
                    );
                }
            }
            _ => {}
        }
    }
    if props {
        mess(cx, ty - 2.0, fw * 0.35, top_h * 0.3, state.dirty, seed);
    }
}

/// The base of an appliance that stands on the bar: part of the counter run when it joins
/// one (the same worktop and shelves), else its own unit.
#[allow(clippy::too_many_arguments)]
fn on_counter_base(
    o: Vec2,
    w: f32,
    d: f32,
    state: &FurnitureState,
    seed: u32,
    front: Color,
    top: Color,
) {
    if state.joins != 0 {
        draw_counter(o, w, d, state, seed, false);
    } else {
        counter_base(o, w, d, front, top);
    }
}

// ───────────────────────── drawing ─────────────────────────

/// Draw a piece. `tile_origin` — the top-left of its footprint in world pixels,
/// `size` — the footprint in tiles. An unknown id → a neat placeholder.
pub fn draw_furniture(sprite: &str, tile_origin: Vec2, size: (u8, u8), state: &FurnitureState) {
    let o = tile_origin;
    let (w, d) = dims(size);
    let cx = o.x + w / 2.0;
    let cy = o.y + d / 2.0;
    let t = state.t;
    let seed = (o.x as i32 as u32).wrapping_mul(31) ^ (o.y as i32 as u32).wrapping_mul(17);
    match sprite {
        "table_round_2" => {
            let h = 28.0;
            let (rx, ry) = (w * 0.38, d * 0.32);
            soft_shadow(cx + 3.0, cy + 4.0, rx * 1.05, ry * 1.05, 0.45);
            ellipse_v(
                cx,
                cy + 1.0,
                12.0,
                4.5,
                c::WOOD_DARK,
                shade(c::WOOD_DARK, 0.7),
            );
            rrect_v(
                cx - 3.0,
                cy - h,
                6.0,
                h,
                2.0,
                c::WOOD_DARK,
                shade(c::WOOD_DARK, 0.6),
            );
            ellipse_v(
                cx,
                cy - h + 3.5,
                rx,
                ry,
                shade(c::WOOD, 0.75),
                shade(c::WOOD_DARK, 0.8),
            );
            ellipse_v(cx, cy - h, rx, ry, tint_light(c::WOOD_LIGHT, 0.08), c::WOOD);
            arc(
                vec2(cx, cy - h),
                rx - 1.0,
                ry - 1.0,
                PI * 1.05,
                PI * 1.6,
                1.2,
                alpha(c::LAVENDER_RIM, 0.4),
            );
            if decor().lace {
                draw_doily(cx - rx * 0.12, cy - h + 1.5, rx * 0.4, ry * 0.4);
            }
            mess(cx, cy - h, rx * 0.8, ry * 0.7, state.dirty, seed);
            if state.active {
                draw_candle(vec2(cx + rx * 0.35, cy - h - ry * 0.15), t, seed);
            }
        }
        "table_square_4" => {
            let h = 28.0;
            let (x, y0, tw, td) = (o.x + 7.0, o.y + 8.0, w - 14.0, d - 18.0);
            soft_shadow(cx + 3.0, y0 + td * 0.6, tw * 0.6, td * 0.55, 0.45);
            for (lx, ly) in [(x + 5.0, y0 + 4.0), (x + tw - 9.0, y0 + 4.0)] {
                rect_v(
                    lx,
                    ly - h,
                    4.0,
                    h,
                    shade(c::WOOD_DARK, 0.7),
                    shade(c::WOOD_DARK, 0.5),
                );
            }
            for (lx, ly) in [(x + 4.0, y0 + td), (x + tw - 9.0, y0 + td)] {
                rect_v(lx, ly - h, 5.0, h, c::WOOD_DARK, shade(c::WOOD_DARK, 0.6));
            }
            rrect_v(
                x,
                y0 + td - h - 1.0,
                tw,
                6.0,
                2.0,
                shade(c::WOOD, 0.8),
                shade(c::WOOD_DARK, 0.8),
            );
            rrect_v(
                x,
                y0 - h,
                tw,
                td,
                4.0,
                tint_light(c::WOOD_LIGHT, 0.08),
                c::WOOD,
            );
            draw_line(
                x + 4.0,
                y0 - h + 1.0,
                x + tw - 4.0,
                y0 - h + 1.0,
                1.2,
                alpha(c::LAVENDER_RIM, 0.4),
            );
            if decor().lace {
                draw_doily(cx, y0 + td * 0.45 - h, tw * 0.17, td * 0.2);
            }
            mess(
                cx,
                y0 + td / 2.0 - h,
                tw * 0.35,
                td * 0.3,
                state.dirty,
                seed,
            );
            if state.active {
                draw_candle(vec2(cx, y0 + td * 0.45 - h), t, seed);
            }
        }
        "chair" => draw_chair(o, state.facing),
        "stool" => {
            let h = 26.0;
            soft_shadow(cx + 2.0, cy + 8.0, 13.0, 6.0, 0.4);
            rect_v(cx - 2.0, cy + 6.0 - h, 4.0, h, c::STEEL, c::STEEL_DARK);
            ellipse(cx, cy + 6.0, 9.0, 3.0, c::STEEL_DARK);
            ellipse_v(
                cx,
                cy + 6.0 - h + 3.0,
                12.0,
                6.0,
                shade(decor().textile, 0.7),
                shade(decor().textile, 0.55),
            );
            ellipse_v(
                cx,
                cy + 6.0 - h,
                12.0,
                6.0,
                tint_light(decor().textile, 0.15),
                decor().textile,
            );
        }
        "bar_counter" => draw_counter(o, w, d, state, seed, true),
        "coffee_machine" => {
            on_counter_base(o, w, d, state, seed, c::STEEL_DARK, c::STEEL_LIGHT);
            let top = o.y + 6.0 + (d - 10.0) * 0.45 - COUNTER_H;
            let (mw, mh) = (w * 0.72, 30.0);
            let mx = cx - mw / 2.0;
            soft_shadow(cx, top + 3.0, mw * 0.55, 6.0, 0.4);
            rrect_v(
                mx,
                top - mh,
                mw,
                mh,
                5.0,
                Color::from_hex(0xd8dcec),
                Color::from_hex(0x8a90aa),
            );
            rrect_v(
                mx,
                top - mh - 5.0,
                mw,
                8.0,
                4.0,
                Color::from_hex(0x6d74a0),
                Color::from_hex(0x4a5180),
            );
            // little screen
            let sc = if state.active {
                c::INDIGO_SOFT
            } else {
                c::GRAPHITE
            };
            rrect(cx - 7.0, top - mh + 4.0, 14.0, 5.0, 1.5, sc);
            if state.active {
                glow(cx, top - mh + 6.5, 10.0, alpha(c::INDIGO_GLOW, 0.5));
            }
            // group heads and portafilters
            for gx in [cx - mw * 0.22, cx + mw * 0.22] {
                rrect_v(gx - 4.0, top - 14.0, 8.0, 5.0, 2.0, c::STEEL, c::STEEL_DARK);
                draw_line(
                    gx,
                    top - 11.0,
                    gx + 9.0,
                    top - 9.0,
                    2.5,
                    Color::from_hex(0x2a2433),
                );
            }
            draw_cup(vec2(cx - mw * 0.22, top - 2.0), 0.8, t, state.active);
            rect_v(
                mx + 3.0,
                top - 3.0,
                mw - 6.0,
                3.0,
                c::STEEL_DARK,
                c::GRAPHITE,
            );
            if state.active {
                draw_steam(vec2(mx + mw - 3.0, top - mh - 2.0), t, 0.9);
            }
        }
        "espresso_grinder" => {
            on_counter_base(o, w, d, state, seed, c::STEEL_DARK, c::STEEL_LIGHT);
            let top = o.y + 6.0 + (d - 10.0) * 0.45 - COUNTER_H;
            soft_shadow(cx, top + 2.0, 12.0, 5.0, 0.4);
            rrect_v(
                cx - 9.0,
                top - 24.0,
                18.0,
                24.0,
                4.0,
                Color::from_hex(0x3a3550),
                Color::from_hex(0x1f1c2e),
            );
            // bean hopper
            poly_v(
                &[
                    vec2(cx - 11.0, top - 44.0),
                    vec2(cx + 11.0, top - 44.0),
                    vec2(cx + 5.0, top - 24.0),
                    vec2(cx - 5.0, top - 24.0),
                ],
                Color::new(0.85, 0.88, 1.0, 0.45),
                Color::new(0.6, 0.62, 0.8, 0.5),
            );
            // beans in the hopper only beside a coffee machine (sim::companions)
            if state.active {
                poly(
                    &[
                        vec2(cx - 9.0, top - 36.0),
                        vec2(cx + 9.0, top - 36.0),
                        vec2(cx + 5.0, top - 25.0),
                        vec2(cx - 5.0, top - 25.0),
                    ],
                    Color::from_hex(0x5a3424),
                );
            }
            ellipse(cx, top - 44.0, 11.0, 3.0, Color::from_hex(0x3a3550));
            draw_line(
                cx - 6.0,
                top - 42.0,
                cx - 3.0,
                top - 27.0,
                1.2,
                alpha(WHITE, 0.4),
            );
        }
        "stove" => {
            counter_base(o, w, d, c::STEEL_DARK, Color::from_hex(0x3a3d4e));
            let top_y = o.y + 6.0 - COUNTER_H;
            let dd = d - 10.0;
            for (i, (fx, fy)) in [(0.3, 0.3), (0.7, 0.3), (0.3, 0.72), (0.7, 0.72)]
                .iter()
                .enumerate()
            {
                let p = vec2(o.x + w * fx, top_y + dd * fy);
                ellipse(p.x, p.y, 9.0, 7.0, c::GRAPHITE);
                if state.active && i % 3 == 0 {
                    let fl = 0.75 + noise1(t * 8.0 + i as f32 * 3.0, seed) * 0.25;
                    glow(p.x, p.y, 13.0, alpha(c::AMBER_DEEP, 0.5 * fl));
                    draw_ellipse_lines(
                        p.x,
                        p.y,
                        6.0,
                        4.6,
                        0.0,
                        1.6,
                        alpha(Color::from_hex(0xff8a3d), fl),
                    );
                } else {
                    draw_ellipse_lines(p.x, p.y, 6.0, 4.6, 0.0, 1.2, c::STEEL_DARK);
                }
            }
            // saucepan
            let p = vec2(o.x + w * 0.3, top_y + dd * 0.3);
            rrect_v(
                p.x - 9.0,
                p.y - 12.0,
                18.0,
                12.0,
                3.0,
                c::STEEL_LIGHT,
                c::STEEL,
            );
            ellipse(p.x, p.y - 12.0, 9.0, 3.5, shade(c::STEEL, 0.8));
            draw_line(
                p.x + 9.0,
                p.y - 9.0,
                p.x + 17.0,
                p.y - 10.0,
                2.0,
                c::GRAPHITE,
            );
            if state.active {
                draw_steam(vec2(p.x, p.y - 14.0), t, 0.9);
            }
            // knobs on the front
            for i in 0..4 {
                let kx = o.x + 10.0 + i as f32 * (w - 20.0) / 3.0;
                ellipse(kx, o.y + 6.0 + dd - COUNTER_H + 6.0, 2.4, 2.4, c::GRAPHITE);
            }
        }
        "oven" => {
            counter_base(o, w, d, c::STEEL, c::STEEL_LIGHT);
            let fy = o.y + 6.0 + d - 10.0 - COUNTER_H;
            let win = if state.active {
                (Color::from_hex(0xffb35c), Color::from_hex(0xc2552e))
            } else {
                (Color::from_hex(0x2a2a3a), Color::from_hex(0x15141f))
            };
            rrect_v(
                o.x + 8.0,
                fy + 8.0,
                w - 16.0,
                COUNTER_H - 14.0,
                3.0,
                win.0,
                win.1,
            );
            if state.active {
                glow(cx, fy + 16.0, 22.0, alpha(c::AMBER, 0.35));
            }
            draw_line(
                o.x + 10.0,
                fy + 5.0,
                o.x + w - 10.0,
                fy + 5.0,
                2.0,
                c::STEEL_LIGHT,
            );
        }
        "sink" => {
            counter_base(o, w, d, Color::from_hex(0x6c7aa0), c::STEEL_LIGHT);
            let top_y = o.y + 6.0 - COUNTER_H;
            let dd = d - 10.0;
            rrect_v(
                o.x + 9.0,
                top_y + 7.0,
                w - 18.0,
                dd - 14.0,
                6.0,
                c::STEEL_DARK,
                shade(c::STEEL, 0.9),
            );
            // tap
            let fx = cx;
            capsule(
                vec2(fx, top_y + 6.0),
                vec2(fx, top_y - 8.0),
                1.8,
                c::STEEL_LIGHT,
            );
            capsule(
                vec2(fx, top_y - 8.0),
                vec2(fx, top_y + 2.0 - 6.0 + 10.0),
                1.6,
                c::STEEL_LIGHT,
            );
            // dirty dishes
            let plates = (state.dirty * 5.0).round() as i32;
            for i in 0..plates {
                let p = vec2(
                    o.x + w * 0.35 + (i % 2) as f32 * 14.0,
                    top_y + dd * 0.5 - i as f32 * 2.0,
                );
                ellipse_v(p.x, p.y, 9.0, 4.0, c::CREAM, shade(c::CREAM, 0.8));
                ellipse(
                    p.x + 2.0,
                    p.y,
                    2.0,
                    1.0,
                    alpha(Color::from_hex(0xa0724a), 0.7),
                );
            }
        }
        "fridge" => {
            let (x, y0) = (o.x + 6.0, o.y + 8.0);
            let (fw, fd, h) = (w - 12.0, d - 14.0, 80.0);
            // a mint retro fridge — stands out on any floor
            box3(
                x,
                y0,
                fw,
                fd,
                h,
                Color::from_hex(0xc8eadf),
                Color::from_hex(0x9fd3c4),
                8.0,
            );
            let fy = y0 + fd - h;
            draw_line(
                x + 3.0,
                fy + 28.0,
                x + fw - 3.0,
                fy + 28.0,
                1.2,
                alpha(shade(c::STEEL, 0.7), 0.8),
            );
            rrect_v(
                x + fw - 9.0,
                fy + 8.0,
                3.0,
                14.0,
                1.5,
                c::STEEL_LIGHT,
                c::STEEL,
            );
            rrect_v(
                x + fw - 9.0,
                fy + 34.0,
                3.0,
                20.0,
                1.5,
                c::STEEL_LIGHT,
                c::STEEL,
            );
            // magnets and a note
            rrect(
                x + 8.0,
                fy + 36.0,
                9.0,
                11.0,
                1.0,
                Color::from_hex(0xfff3c9),
            );
            ellipse(x + 12.5, fy + 36.0, 1.6, 1.6, c::ROSE);
            ellipse(x + 22.0, fy + 42.0, 2.0, 2.0, c::INDIGO);
            if state.active {
                rrect(x + 8.0, fy + 12.0, 10.0, 4.0, 1.0, c::INDIGO_SOFT);
            }
        }
        "dish_rack" => {
            counter_base(o, w, d, c::WOOD_PLUM, c::STEEL_LIGHT);
            let top_y = o.y + 6.0 + (d - 10.0) * 0.5 - COUNTER_H;
            // clean plates drying — only beside a sink (sim::companions), else it stands empty
            let n = if state.active { 4 } else { 0 };
            for i in 0..n {
                let px = o.x + 12.0 + i as f32 * (w - 24.0) / (n - 1).max(1) as f32;
                ellipse_v(px, top_y - 9.0, 3.0, 10.0, c::CREAM, shade(c::CREAM, 0.75));
            }
            for k in 0..2 {
                let y = top_y - 2.0 - k as f32 * 6.0;
                draw_line(o.x + 8.0, y, o.x + w - 8.0, y, 1.2, c::STEEL);
            }
        }
        "register" => {
            on_counter_base(
                o,
                w,
                d,
                state,
                seed,
                c::WOOD_PLUM,
                tint_light(c::WOOD_LIGHT, 0.05),
            );
            let top = o.y + 6.0 + (d - 10.0) * 0.5 - COUNTER_H;
            soft_shadow(cx, top + 2.0, 16.0, 5.0, 0.4);
            rrect_v(
                cx - 14.0,
                top - 6.0,
                28.0,
                7.0,
                2.5,
                c::GRAPHITE,
                shade(c::GRAPHITE, 0.7),
            );
            capsule(
                vec2(cx, top - 4.0),
                vec2(cx + 2.0, top - 14.0),
                1.6,
                c::STEEL_DARK,
            );
            // tilted screen
            poly_v(
                &[
                    vec2(cx - 12.0, top - 28.0),
                    vec2(cx + 14.0, top - 26.0),
                    vec2(cx + 13.0, top - 12.0),
                    vec2(cx - 11.0, top - 13.0),
                ],
                c::GRAPHITE,
                shade(c::GRAPHITE, 0.8),
            );
            if state.active {
                poly_v(
                    &[
                        vec2(cx - 10.0, top - 26.0),
                        vec2(cx + 12.0, top - 24.5),
                        vec2(cx + 11.0, top - 14.0),
                        vec2(cx - 9.5, top - 15.0),
                    ],
                    c::INDIGO_GLOW,
                    c::INDIGO_600,
                );
                glow(cx, top - 20.0, 16.0, alpha(c::INDIGO_GLOW, 0.4));
                rrect(cx - 6.0, top - 22.0, 6.0, 5.0, 1.5, alpha(WHITE, 0.8));
                draw_line(
                    cx + 2.0,
                    top - 21.0,
                    cx + 8.0,
                    top - 20.5,
                    1.0,
                    alpha(WHITE, 0.7),
                );
                draw_line(
                    cx + 2.0,
                    top - 18.0,
                    cx + 6.0,
                    top - 17.8,
                    1.0,
                    alpha(WHITE, 0.5),
                );
            }
            // receipt
            rrect(cx + 15.0, top - 9.0, 6.0, 8.0, 1.0, c::CREAM);
        }
        "menu_holo_board" => draw_holo_board(o, w, d, state),
        "plant_small" => {
            let fy = cy + 12.0;
            pot(cx, fy, 20.0, 15.0);
            let sway = (t * 0.9 + seed as f32 * 0.01).sin() * 0.06;
            for i in 0..7 {
                let a = -PI / 2.0 + (i as f32 - 3.0) * 0.42 + sway;
                let len = 15.0 + hash01(seed + i) * 6.0;
                let col = if i % 2 == 0 { c::LEAF } else { c::LEAF_DARK };
                leaf(vec2(cx, fy - 16.0), a, len, 4.5, col);
            }
        }
        "plant_tall" => {
            let fy = cy + 14.0;
            pot(cx, fy, 28.0, 22.0);
            let sway = (t * 0.7 + seed as f32 * 0.013).sin() * 0.04;
            let stem_top = vec2(cx + 2.0, fy - 84.0);
            draw_line(
                cx,
                fy - 22.0,
                stem_top.x,
                stem_top.y + 10.0,
                2.0,
                shade(c::LEAF_DARK, 0.8),
            );
            for i in 0..13 {
                let k = i as f32 / 12.0;
                let base = vec2(cx + (k * 4.0).sin() * 3.0, fy - 26.0 - k * 58.0);
                let side = if i % 2 == 0 { -1.0 } else { 1.0 };
                let a = -PI / 2.0 + side * (0.9 - k * 0.5) + sway * (1.0 + k);
                let col = mix(c::LEAF_DARK, c::LEAF, 0.3 + k * 0.6);
                leaf(base, a, 20.0 - k * 6.0, 7.0 - k * 2.0, col);
            }
        }
        "floor_lamp" => {
            soft_shadow(cx + 2.0, cy + 6.0, 12.0, 5.0, 0.45);
            ellipse_v(
                cx,
                cy + 4.0,
                10.0,
                4.0,
                Color::from_hex(0xd9a85c),
                Color::from_hex(0x8a6234),
            );
            draw_line(cx, cy + 3.0, cx, cy - 78.0, 2.2, Color::from_hex(0xb8894a));
            let sy = cy - 92.0;
            let (lit_t, lit_b) = if state.active {
                (Color::from_hex(0xffe2b0), Color::from_hex(0xffb35c))
            } else {
                (Color::from_hex(0xd8c6b0), Color::from_hex(0x9a8670))
            };
            if state.active {
                glow(cx, sy + 8.0, 34.0, alpha(c::AMBER, 0.35));
            }
            draw_floor_shade(cx, sy, state.active, lit_t, lit_b);
        }
        "pendant_lamp" => {
            let ly = cy - PENDANT_DROP;
            // the cord rises to the "ceiling" and fades — it doesn't cross out the hall
            quad(
                [
                    vec2(cx - 0.6, ly - 46.0),
                    vec2(cx + 0.6, ly - 46.0),
                    vec2(cx + 0.6, ly - 4.0),
                    vec2(cx - 0.6, ly - 4.0),
                ],
                [
                    alpha(Color::from_hex(0x2a2433), 0.0),
                    alpha(Color::from_hex(0x2a2433), 0.0),
                    Color::from_hex(0x2a2433),
                    Color::from_hex(0x2a2433),
                ],
            );
            if state.active {
                glow(cx, ly + 6.0, 40.0, alpha(c::AMBER, 0.3));
                // a soft cone of light downwards
                quad(
                    [
                        vec2(cx - 10.0, ly + 6.0),
                        vec2(cx + 10.0, ly + 6.0),
                        vec2(cx + 34.0, ly + 80.0),
                        vec2(cx - 34.0, ly + 80.0),
                    ],
                    [
                        alpha(c::AMBER, 0.16),
                        alpha(c::AMBER, 0.16),
                        alpha(c::AMBER, 0.0),
                        alpha(c::AMBER, 0.0),
                    ],
                );
            }
            draw_pendant_shade(cx, ly, state.active, t);
        }
        "sofa" | "armchair" | "window_seat" => {
            draw_seat_part(sprite, o, size, state, SeatPart::All);
        }
        "bookshelf" => draw_bookshelf(o, w, d, seed),
        "jukebox" => draw_jukebox(o, w, d, state),
        "rug" => draw_rug(o, w, d),
        "trash_bin" => {
            let fy = cy + 10.0;
            soft_shadow(cx + 2.0, fy, 13.0, 5.0, 0.4);
            rrect_v(
                cx - 11.0,
                fy - 30.0,
                22.0,
                30.0,
                5.0,
                Color::from_hex(0x4f5672),
                Color::from_hex(0x2e3246),
            );
            for i in 0..3 {
                let lx = cx - 6.0 + i as f32 * 6.0;
                draw_line(
                    lx,
                    fy - 26.0,
                    lx,
                    fy - 4.0,
                    1.0,
                    alpha(Color::from_hex(0x23263a), 0.7),
                );
            }
            ellipse_v(
                cx,
                fy - 30.0,
                11.5,
                4.0,
                Color::from_hex(0x6a7294),
                Color::from_hex(0x4f5672),
            );
            if state.dirty > 0.5 {
                for i in 0..4 {
                    let a = hash01(seed + i) * 6.0 - 3.0;
                    ellipse(
                        cx + a * 2.5,
                        fy - 33.0 - (i % 2) as f32 * 2.5,
                        4.0,
                        3.0,
                        mix(c::CREAM, WHITE, 0.4),
                    );
                }
            }
            ellipse(cx, fy - 13.0, 2.5, 2.5, c::EMERALD);
        }
        "coat_rack" => {
            soft_shadow(cx + 2.0, cy + 8.0, 12.0, 5.0, 0.45);
            for a in [-0.5_f32, 0.5, 2.6] {
                draw_line(
                    cx,
                    cy + 6.0,
                    cx + a.cos() * 12.0,
                    cy + 6.0 + a.sin() * 5.0,
                    2.2,
                    c::WOOD_DARK,
                );
            }
            draw_line(cx, cy + 6.0, cx, cy - 86.0, 3.0, c::WOOD);
            ellipse(cx, cy - 87.0, 3.2, 3.2, c::WOOD_LIGHT);
            // coat
            rrect_v(
                cx - 12.0,
                cy - 80.0,
                13.0,
                46.0,
                5.0,
                Color::from_hex(0x5b6f9a),
                Color::from_hex(0x3b4a6b),
            );
            // scarf
            rrect_v(
                cx + 1.0,
                cy - 82.0,
                6.0,
                30.0,
                2.5,
                c::AMBER_DEEP,
                shade(c::AMBER_DEEP, 0.7),
            );
            // umbrella, dripping
            capsule(
                vec2(cx + 8.0, cy - 62.0),
                vec2(cx + 12.0, cy + 2.0),
                3.0,
                Color::from_hex(0x2f2a50),
            );
            let drip = (t * 0.9 + hash01(seed) * 3.0) % 1.0;
            ellipse(
                cx + 12.0,
                cy + 2.0 + drip * 8.0,
                1.0,
                1.6,
                alpha(c::INDIGO_SOFT, 0.7 * (1.0 - drip)),
            );
            radial(
                cx + 12.0,
                cy + 9.0,
                9.0,
                3.0,
                alpha(c::INDIGO_SOFT, 0.25),
                alpha(c::INDIGO_SOFT, 0.0),
            );
        }
        "drone_dock" => draw_drone_dock(o, w, d, state),
        "grandma_photo" => draw_grandma_photo(o, w, t),
        "radio" => {
            // side table + radio
            box3(
                o.x + 14.0,
                o.y + 18.0,
                w - 28.0,
                d - 30.0,
                24.0,
                c::WOOD,
                c::WOOD_DARK,
                3.0,
            );
            let top = o.y + 18.0 + (d - 30.0) * 0.5 - 24.0;
            rrect_v(
                cx - 14.0,
                top - 18.0,
                28.0,
                18.0,
                5.0,
                Color::from_hex(0xa8794f),
                Color::from_hex(0x6e4532),
            );
            rrect(
                cx - 11.0,
                top - 15.0,
                12.0,
                12.0,
                3.0,
                Color::from_hex(0x3a2a24),
            );
            for i in 0..3 {
                let ly = top - 13.0 + i as f32 * 4.0;
                draw_line(
                    cx - 10.0,
                    ly,
                    cx,
                    ly,
                    0.8,
                    alpha(Color::from_hex(0x8a6a4a), 0.8),
                );
            }
            let dial = if state.active {
                c::AMBER
            } else {
                Color::from_hex(0x6b5a4a)
            };
            rrect(cx + 3.0, top - 14.0, 8.0, 4.0, 1.5, dial);
            ellipse(cx + 7.0, top - 6.0, 2.5, 2.5, c::CREAM);
            draw_line(cx + 10.0, top - 18.0, cx + 16.0, top - 30.0, 1.0, c::STEEL);
            if state.active {
                glow(cx + 7.0, top - 12.0, 10.0, alpha(c::AMBER, 0.45));
                floating_notes(vec2(cx + 4.0, top - 22.0), t, seed, c::AMBER);
            }
        }
        s if super::decor_pieces::draws(s) => super::decor_pieces::draw(s, o, size, state, seed),
        "candle" => draw_candle(vec2(cx, cy), t, seed),
        "bucket" => draw_bucket(vec2(cx, cy + 8.0), state, seed),
        // festive and hands-on pieces (`active` = lights on / box open; `dirty` = how much is
        // hung on the tree / coins in the jar / candles lit on the wreath)
        "spruce_tree" => super::festive::draw_spruce(o, w, d, state.active, 1.0 - state.dirty, t),
        "garland_box" => super::festive::draw_garland_box(o, w, d, state.active, t),
        "tip_jar" => {
            super::festive::draw_tip_jar(vec2(cx, o.y + d * 0.55 - COUNTER_H), state.dirty, 0.0, t)
        }
        "advent_wreath" => super::festive::draw_advent_wreath(
            vec2(cx, o.y + d * 0.5 - COUNTER_H),
            (state.dirty.clamp(0.0, 1.0) * 4.0).round() as u8,
            t,
        ),
        _ => {
            // placeholder: a soft lavender box with a "?"
            let (x, y0) = (o.x + 8.0, o.y + 10.0);
            box3(
                x,
                y0,
                w - 16.0,
                d - 20.0,
                26.0,
                c::VIOLET_SOFT,
                c::VIOLET,
                6.0,
            );
            let q = vec2(cx, y0 + (d - 20.0) / 2.0 - 26.0);
            arc(q + vec2(0.0, -3.0), 4.0, 4.0, PI, PI * 2.4, 2.0, WHITE);
            draw_line(q.x, q.y + 1.0, q.x, q.y + 3.5, 2.0, WHITE);
            ellipse(q.x, q.y + 6.5, 1.3, 1.3, WHITE);
        }
    }
}

/// How far above its tile's middle a pendant lamp's shade hangs (world px).
const PENDANT_DROP: f32 = 96.0;

/// A pendant lamp's shade with its bulb glow (world px) for a 1×1 piece at `tile_origin`:
/// what may hang over something drawn below it in depth (the house-drink board's chalk).
pub fn pendant_shade_rect(tile_origin: Vec2) -> Rect {
    let cx = tile_origin.x + TILE / 2.0;
    let ly = tile_origin.y + TILE / 2.0 - PENDANT_DROP;
    Rect::new(cx - 18.0, ly - 12.0, 36.0, 26.0)
}

/// The shade of a pendant lamp in the current decor style (`ly` — the shade's mouth line).
fn draw_pendant_shade(cx: f32, ly: f32, on: bool, t: f32) {
    let st = decor();
    let bulb = |r: f32| {
        if on {
            ellipse(cx, ly + 6.5, r, r * 0.44, WHITE);
        }
    };
    let mouth_lit = Color::from_hex(0xffe9c2);
    match st.lamp {
        LampStyle::Cone => {
            let shade_top = if st == super::theme::ThemeStyle::DEFAULT {
                Color::from_hex(0x4c45a8)
            } else {
                st.lampshade
            };
            let shade_bot = shade(shade_top, 0.62);
            poly_v(
                &[
                    vec2(cx - 4.0, ly - 6.0),
                    vec2(cx + 4.0, ly - 6.0),
                    vec2(cx + 14.0, ly + 6.0),
                    vec2(cx - 14.0, ly + 6.0),
                ],
                shade_top,
                shade_bot,
            );
            ellipse(
                cx,
                ly + 6.0,
                14.0,
                3.2,
                if on { mouth_lit } else { shade(shade_bot, 0.8) },
            );
            bulb(5.0);
            draw_line(
                cx - 9.0,
                ly - 1.0,
                cx - 3.0,
                ly - 5.0,
                1.0,
                alpha(c::LAVENDER_RIM, 0.6),
            );
        }
        LampStyle::Fringed | LampStyle::Ribbon => {
            // a soft fabric drum with a scalloped fringe (or a red bow)
            let col = st.lampshade;
            let lit = if on { tint_light(col, 0.35) } else { col };
            rrect_v(cx - 13.0, ly - 7.0, 26.0, 13.0, 4.0, lit, shade(col, 0.75));
            ellipse(cx, ly - 7.0, 13.0, 2.4, shade(col, 0.6));
            ellipse(
                cx,
                ly + 6.0,
                13.0,
                3.0,
                if on { mouth_lit } else { shade(col, 0.6) },
            );
            bulb(4.5);
            if st.lamp == LampStyle::Fringed {
                for i in 0..9 {
                    let fx = cx - 12.0 + i as f32 * 3.0;
                    let sway = (t * 1.3 + i as f32 * 0.6).sin() * 0.4;
                    draw_line(
                        fx,
                        ly + 6.0,
                        fx + sway,
                        ly + 10.0,
                        1.0,
                        alpha(Color::from_hex(0xf0d8b8), 0.9),
                    );
                }
            } else {
                let red = Color::from_hex(0xc23a4a);
                rect_v(cx - 13.0, ly - 2.0, 26.0, 3.0, red, shade(red, 0.8));
                poly(
                    &[
                        vec2(cx, ly - 0.5),
                        vec2(cx - 6.0, ly - 4.0),
                        vec2(cx - 6.0, ly + 3.0),
                    ],
                    red,
                );
                poly(
                    &[
                        vec2(cx, ly - 0.5),
                        vec2(cx + 6.0, ly - 4.0),
                        vec2(cx + 6.0, ly + 3.0),
                    ],
                    red,
                );
                draw_line(cx, ly, cx - 2.5, ly + 7.0, 1.4, red);
                draw_line(cx, ly, cx + 2.5, ly + 7.0, 1.4, red);
            }
        }
        LampStyle::Tulip => {
            // a brass gallery and a glass tulip (amber-green when lit)
            let brass = Color::from_hex(0xd9a85c);
            rrect_v(cx - 3.0, ly - 9.0, 6.0, 4.0, 1.5, brass, shade(brass, 0.6));
            let glass = st.lampshade;
            let (top, bot) = if on {
                (tint_light(glass, 0.3), glass)
            } else {
                (shade(glass, 0.75), shade(glass, 0.5))
            };
            let mut pts = [Vec2::ZERO; 12];
            for (i, p) in pts.iter_mut().enumerate() {
                let a = i as f32 / 12.0 * std::f32::consts::TAU;
                let bulge = 1.0 + 0.25 * (a * 3.0).cos().max(0.0) * a.sin().max(0.0);
                *p = vec2(
                    cx + a.cos() * 11.0 * bulge,
                    ly + 1.0 + a.sin() * 7.0 * bulge,
                );
            }
            fan_pub(vec2(cx, ly + 1.0), &pts, ly - 6.0, ly + 8.0, top, bot);
            // the petals' lines
            for k in [-1.0_f32, 0.0, 1.0] {
                draw_line(
                    cx + k * 5.0,
                    ly - 5.0,
                    cx + k * 7.5,
                    ly + 7.0,
                    0.8,
                    alpha(brass, 0.6),
                );
            }
            ellipse(cx, ly + 7.5, 9.0, 2.2, if on { mouth_lit } else { bot });
            bulb(3.5);
        }
        LampStyle::Enamel => {
            // a white enamel dome with a coloured rim
            let white = st.lampshade;
            let rim = st.trim;
            ellipse_v(
                cx,
                ly + 1.0,
                15.0,
                9.0,
                tint_light(white, 0.1),
                shade(white, 0.78),
            );
            rect_v(
                cx - 16.0,
                ly + 1.0,
                32.0,
                6.0,
                shade(white, 0.8),
                shade(white, 0.7),
            );
            ellipse(cx, ly + 6.5, 16.0, 3.0, rim);
            ellipse(
                cx,
                ly + 6.0,
                13.5,
                2.4,
                if on { mouth_lit } else { shade(white, 0.55) },
            );
            rrect(cx - 2.5, ly - 10.0, 5.0, 4.0, 1.5, rim);
            bulb(5.0);
            draw_line(
                cx - 11.0,
                ly - 2.0,
                cx - 5.0,
                ly - 6.0,
                1.2,
                alpha(WHITE, 0.6),
            );
        }
        LampStyle::LedRing => {
            // a slim dark ring with a warm LED inside
            let dark = st.lampshade;
            ellipse(cx, ly + 4.0, 15.0, 4.6, dark);
            ellipse(
                cx,
                ly + 4.0,
                12.5,
                3.2,
                if on {
                    Color::from_hex(0xffe2b0)
                } else {
                    shade(dark, 0.6)
                },
            );
            ellipse(cx, ly + 3.4, 10.0, 2.2, dark);
            if on {
                glow(cx, ly + 4.0, 18.0, alpha(c::INDIGO_GLOW, 0.18));
            }
            draw_line(
                cx - 10.0,
                ly + 2.0,
                cx - 4.0,
                ly + 0.5,
                1.0,
                alpha(c::INDIGO_SOFT, 0.7),
            );
        }
    }
}

/// The floor lamp's shade in the current decor style (`sy` — the shade's top).
fn draw_floor_shade(cx: f32, sy: f32, on: bool, lit_t: Color, lit_b: Color) {
    let st = decor();
    let mouth = if on { Color::from_hex(0xfff0d0) } else { lit_b };
    match st.lamp {
        LampStyle::Cone | LampStyle::LedRing => {
            poly_v(
                &[
                    vec2(cx - 9.0, sy),
                    vec2(cx + 9.0, sy),
                    vec2(cx + 15.0, sy + 18.0),
                    vec2(cx - 15.0, sy + 18.0),
                ],
                lit_t,
                lit_b,
            );
            ellipse(cx, sy + 18.0, 15.0, 3.0, mouth);
        }
        LampStyle::Fringed | LampStyle::Ribbon | LampStyle::Enamel => {
            let col = mix(lit_t, st.lampshade, 0.55);
            rrect_v(
                cx - 14.0,
                sy,
                28.0,
                18.0,
                4.0,
                col,
                mix(lit_b, shade(st.lampshade, 0.7), 0.55),
            );
            ellipse(cx, sy + 18.0, 14.0, 3.0, mouth);
            if st.lamp == LampStyle::Fringed {
                for i in 0..10 {
                    let fx = cx - 13.0 + i as f32 * 2.9;
                    draw_line(
                        fx,
                        sy + 18.0,
                        fx,
                        sy + 22.0,
                        1.0,
                        alpha(Color::from_hex(0xf0d8b8), 0.9),
                    );
                }
            } else if st.lamp == LampStyle::Ribbon {
                let red = Color::from_hex(0xc23a4a);
                rect_v(cx - 14.0, sy + 6.0, 28.0, 3.0, red, shade(red, 0.8));
                ellipse(cx + 8.0, sy + 7.5, 3.0, 2.0, red);
            }
        }
        LampStyle::Tulip => {
            // three small glass tulips on brass arms
            let brass = Color::from_hex(0xd9a85c);
            for k in [-1.0_f32, 0.0, 1.0] {
                let tx = cx + k * 10.0;
                let ty = sy + 6.0 + k.abs() * 4.0;
                draw_line(cx, sy + 14.0, tx, ty, 1.4, brass);
                ellipse_v(tx, ty + 4.0, 6.0, 6.0, lit_t, mix(lit_b, st.lampshade, 0.5));
                ellipse(tx, ty + 8.0, 5.0, 1.6, mouth);
            }
        }
    }
}

/// A metal bucket under a roof leak. `p` — the bottom point on the floor.
/// `active` — dripping (a drop falls from the ceiling, a ring spreads on the water),
/// `dirty` — water level 0..1.
fn draw_bucket(p: Vec2, st: &FurnitureState, seed: u32) {
    let (w_top, w_bot, h) = (13.0, 10.5, 20.0);
    soft_shadow(p.x + 2.0, p.y, 15.0, 5.0, 0.4);
    // body: a truncated cone with a vertical gradient and hoops
    poly_v(
        &[
            vec2(p.x - w_top, p.y - h),
            vec2(p.x + w_top, p.y - h),
            vec2(p.x + w_bot, p.y),
            vec2(p.x - w_bot, p.y),
        ],
        c::STEEL_LIGHT,
        c::STEEL_DARK,
    );
    ellipse_v(p.x, p.y, w_bot, 3.0, c::STEEL, c::STEEL_DARK);
    for k in [0.3_f32, 0.75] {
        let y = p.y - h + h * k;
        let hw = w_top + (w_bot - w_top) * k;
        draw_line(p.x - hw, y, p.x + hw, y, 1.2, alpha(c::STEEL_DARK, 0.8));
    }
    draw_line(
        p.x - w_top + 2.0,
        p.y - h + 3.0,
        p.x - w_bot + 2.0,
        p.y - 3.0,
        1.2,
        alpha(WHITE, 0.35),
    );
    // rim and the water inside
    let rim = vec2(p.x, p.y - h);
    ellipse(rim.x, rim.y, w_top, 4.4, c::STEEL_DARK);
    let level = st.dirty.clamp(0.0, 1.0);
    let (wx, wy) = (w_top - 1.5, 3.4);
    ellipse_v(
        rim.x,
        rim.y + 0.6 - level * 0.8,
        wx,
        wy,
        Color::from_hex(0x3b3f8a),
        Color::from_hex(0x23265a),
    );
    draw_line(
        rim.x - wx * 0.6,
        rim.y - 0.6,
        rim.x + wx * 0.1,
        rim.y - 1.2,
        0.9,
        alpha(c::LAVENDER_RIM, 0.55),
    );
    // handle
    arc(
        rim + vec2(0.0, 1.0),
        w_top + 0.5,
        9.0,
        PI * 1.05,
        PI * 1.95,
        1.0,
        c::STEEL,
    );
    if !st.active {
        return;
    }
    // the drop: falls from the "ceiling", rings at the water
    let period = 1.6 + hash01(seed) * 0.6;
    let a = ((st.t + hash01(seed + 1) * period) % period) / period;
    let fall = 0.55;
    let top = rim.y - 88.0;
    if a < fall {
        let k = a / fall;
        let y = top + (rim.y - top) * k * k;
        let fade = (k * 4.0).min(1.0);
        draw_line(
            rim.x,
            y - 6.0 * k,
            rim.x,
            y,
            0.9,
            alpha(c::INDIGO_SOFT, 0.35 * fade),
        );
        ellipse(
            rim.x,
            y,
            1.3,
            1.8,
            alpha(Color::new(0.85, 0.9, 1.0, 1.0), 0.85 * fade),
        );
    } else {
        let k = (a - fall) / (1.0 - fall);
        for (i, delay) in [0.0_f32, 0.25].iter().enumerate() {
            let kk = ((k - delay) / (1.0 - delay)).clamp(0.0, 1.0);
            if kk <= 0.0 {
                continue;
            }
            let rx = 1.5 + kk * (wx - 2.5);
            draw_ellipse_lines(
                rim.x,
                rim.y + 0.4,
                rx,
                rx * 0.3,
                0.0,
                0.9,
                alpha(c::LAVENDER_RIM, 0.7 * (1.0 - kk) / (1.0 + i as f32)),
            );
        }
        // splashes in the first moments
        if k < 0.25 {
            let up = (k / 0.25) * PI;
            for sx in [-1.0_f32, 1.0] {
                ellipse(
                    rim.x + sx * 2.5 * (k / 0.25),
                    rim.y - up.sin() * 4.0,
                    0.7,
                    0.9,
                    alpha(WHITE, 0.7),
                );
            }
        }
    }
}

fn draw_candle(p: Vec2, t: f32, seed: u32) {
    let fl = noise1(t * 7.0, seed) * 0.4 + 0.6;
    rrect_v(
        p.x - 3.2,
        p.y - 7.0,
        6.4,
        8.0,
        2.0,
        Color::new(0.85, 0.85, 1.0, 0.35),
        Color::new(0.6, 0.6, 0.85, 0.4),
    );
    rrect_v(
        p.x - 2.0,
        p.y - 6.0,
        4.0,
        6.5,
        1.0,
        c::CREAM,
        shade(c::CREAM, 0.85),
    );
    glow(p.x, p.y - 9.0, 9.0 * fl, alpha(c::AMBER, 0.6));
    let sway = (t * 5.0 + seed as f32).sin() * 0.6;
    ellipse(
        p.x + sway * 0.5,
        p.y - 9.0,
        1.4,
        2.6 * fl,
        Color::from_hex(0xffd27a),
    );
    ellipse(p.x + sway * 0.3, p.y - 8.4, 0.7, 1.2, WHITE);
}

fn floating_notes(base: Vec2, t: f32, seed: u32, col: Color) {
    for i in 0..2 {
        let life = 2.2;
        let a = ((t + i as f32 * 1.1 + hash01(seed) * 2.0) % life) / life;
        let p = base + vec2((a * 5.0 + i as f32).sin() * 5.0 + i as f32 * 6.0, -a * 26.0);
        let fade = (a * (1.0 - a) * 4.0).min(1.0);
        let cc = alpha(col, fade * 0.9);
        ellipse(p.x, p.y, 2.0, 1.5, cc);
        draw_line(p.x + 1.7, p.y, p.x + 1.7, p.y - 6.0, 0.9, cc);
        draw_line(p.x + 1.7, p.y - 6.0, p.x + 4.0, p.y - 4.5, 0.9, cc);
    }
}

fn draw_chair(o: Vec2, facing: Facing) {
    let cx = o.x + TILE / 2.0;
    let cy = o.y + TILE / 2.0;
    let seat_h = 17.0;
    let (sw, sd) = (28.0, 24.0);
    let (sx, sy0) = (cx - sw / 2.0, cy - sd / 2.0 + 2.0);
    soft_shadow(cx + 2.0, cy + 6.0, 17.0, 11.0, 0.42);
    let leg = |x: f32, y: f32, col: Color| rect_v(x, y - seat_h, 3.0, seat_h, col, shade(col, 0.6));
    let wood = c::WOOD;
    let back_col = c::WOOD_DARK;
    let back_h = 24.0;
    // the backrest behind the seat is drawn before it
    let back = |x: f32, y: f32, bw: f32, bd: f32| {
        rrect_v(
            x,
            y - seat_h - back_h,
            bw,
            back_h + 2.0,
            3.0,
            tint_light(back_col, 0.1),
            shade(back_col, 0.8),
        );
        rrect(
            x,
            y - seat_h - back_h - 1.0,
            bw,
            bd,
            2.0,
            tint_light(c::WOOD, 0.1),
        );
        draw_line(
            x + 2.0,
            y - seat_h - back_h - 0.5,
            x + bw - 2.0,
            y - seat_h - back_h - 0.5,
            1.0,
            alpha(c::LAVENDER_RIM, 0.45),
        );
    };
    leg(sx + 2.0, sy0 + 3.0, shade(back_col, 0.8));
    leg(sx + sw - 5.0, sy0 + 3.0, shade(back_col, 0.8));
    if facing == Facing::Down {
        back(sx + 1.0, sy0 + 3.0, sw - 2.0, 4.0);
    }
    leg(sx + 2.0, sy0 + sd, back_col);
    leg(sx + sw - 5.0, sy0 + sd, back_col);
    // seat: the cushion
    rrect_v(
        sx,
        sy0 + sd - seat_h - 4.0,
        sw,
        5.0,
        2.0,
        shade(wood, 0.85),
        shade(wood, 0.6),
    );
    rrect_v(
        sx,
        sy0 - seat_h,
        sw,
        sd,
        5.0,
        tint_light(decor().textile, 0.15),
        decor().textile,
    );
    match facing {
        Facing::Up => back(sx + 1.0, sy0 + sd + 1.0, sw - 2.0, 4.0),
        Facing::Left | Facing::Right => {
            // side backrest: a narrow slat along the seat, rising above it
            let bx = if facing == Facing::Right {
                sx - 1.0
            } else {
                sx + sw - 6.0
            };
            let top = sy0 - seat_h - back_h;
            rrect_v(
                bx,
                top,
                7.0,
                back_h + sd - 2.0,
                3.0,
                tint_light(back_col, 0.12),
                shade(back_col, 0.75),
            );
            rrect(bx, top, 7.0, 5.0, 2.5, tint_light(c::WOOD, 0.15));
            draw_line(
                bx + 1.5,
                top + 4.0,
                bx + 1.5,
                top + back_h + sd - 6.0,
                1.0,
                alpha(c::LAVENDER_RIM, 0.4),
            );
        }
        Facing::Down => {}
    }
}

/// Which part of a seat piece to draw: a sofa or an armchair whose sitter faces away from the
/// camera has its backrest in front of them, so that backrest is drawn after the sitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeatPart {
    All,
    /// Everything but a front backrest (`Facing::Up`).
    Base,
    /// Only the front backrest (`Facing::Up`).
    FrontBack,
}

/// A sofa / armchair / window seat, turned so its sitters face `facing` (0.2.7: it was always
/// drawn facing the camera, and guests sitting the other way or on a turned sofa sank into it).
#[allow(clippy::too_many_arguments)]
fn draw_seat(
    o: Vec2,
    w: f32,
    d: f32,
    fabric: Color,
    window_seat: bool,
    seed: u32,
    facing: Facing,
    part: SeatPart,
) {
    let seat_h = 18.0;
    let arm = if window_seat { 0.0 } else { 9.0 };
    let throw = |px: f32, py: f32, pw: f32, ph: f32| {
        rrect_v(
            px,
            py,
            pw,
            ph,
            5.0,
            tint_light(decor().accent, 0.2),
            decor().accent,
        )
    };
    match facing {
        Facing::Left | Facing::Right if !window_seat => {
            // the backrest runs along the side behind the sitters, the arms close the ends
            if part == SeatPart::FrontBack {
                return;
            }
            let (x, y0) = (o.x + 4.0, o.y + 4.0);
            let (sw, sd) = (w - 8.0, d - 8.0);
            let back_h = 34.0;
            let left = facing == Facing::Left;
            let bx = if left { x + sw - 12.0 } else { x };
            let sx = if left { x } else { x + 12.0 };
            soft_shadow(x + sw / 2.0 + 3.0, y0 + sd * 0.6, sw * 0.6, sd * 0.55, 0.45);
            box3(
                bx,
                y0,
                12.0,
                sd,
                seat_h + back_h,
                tint_light(fabric, 0.1),
                shade(fabric, 0.85),
                6.0,
            );
            let arm_box = |ay: f32| {
                box3(
                    sx,
                    ay,
                    sw - 12.0,
                    arm,
                    seat_h + 6.0,
                    tint_light(fabric, 0.12),
                    shade(fabric, 0.8),
                    4.0,
                )
            };
            arm_box(y0);
            box3(
                sx,
                y0 + arm,
                sw - 12.0,
                sd - 2.0 * arm,
                seat_h - 4.0,
                shade(fabric, 0.9),
                shade(fabric, 0.7),
                5.0,
            );
            let n = ((sd - 2.0 * arm) / 50.0).round().max(1.0) as i32;
            let ch = (sd - 2.0 * arm) / n as f32;
            for i in 0..n {
                let py = y0 + arm + i as f32 * ch;
                rrect_v(
                    sx + 1.0,
                    py + 1.0 - seat_h,
                    sw - 14.0,
                    ch - 2.0,
                    6.0,
                    tint_light(fabric, 0.18),
                    fabric,
                );
            }
            // a throw cushion against the backrest
            let tx = if left { sx + sw - 24.0 } else { sx };
            throw(
                tx,
                y0 + arm + 6.0 + hash01(seed) * 8.0 - seat_h - 6.0,
                10.0,
                16.0,
            );
            arm_box(y0 + sd - arm);
        }
        Facing::Up if !window_seat => {
            // seen from behind: the seat, then the sitter, then the backrest in front of them
            // (as low as a chair's, so their shoulders and head stay in view)
            let (x, y0) = (o.x + 4.0, o.y + 8.0);
            let (sw, sd) = (w - 8.0, d - 12.0);
            if part != SeatPart::FrontBack {
                soft_shadow(x + sw / 2.0 + 3.0, y0 + sd * 0.6, sw * 0.6, sd * 0.6, 0.45);
                box3(
                    x,
                    y0,
                    sw,
                    sd - 10.0,
                    seat_h - 4.0,
                    shade(fabric, 0.9),
                    shade(fabric, 0.7),
                    5.0,
                );
                let n = ((sw - 2.0 * arm) / 50.0).round().max(1.0) as i32;
                let cw = (sw - 2.0 * arm) / n as f32;
                for i in 0..n {
                    let px = x + arm + i as f32 * cw;
                    rrect_v(
                        px + 1.0,
                        y0 + 2.0 - seat_h,
                        cw - 2.0,
                        sd - 16.0,
                        6.0,
                        tint_light(fabric, 0.18),
                        fabric,
                    );
                }
                for ax in [x, x + sw - arm] {
                    box3(
                        ax,
                        y0,
                        arm,
                        sd - 2.0,
                        seat_h + 6.0,
                        tint_light(fabric, 0.12),
                        shade(fabric, 0.8),
                        4.0,
                    );
                }
            }
            if part != SeatPart::Base {
                box3(
                    x,
                    y0 + sd - 12.0,
                    sw,
                    12.0,
                    seat_h + 22.0,
                    tint_light(fabric, 0.1),
                    shade(fabric, 0.85),
                    7.0,
                );
            }
        }
        _ => {
            if part == SeatPart::FrontBack {
                return;
            }
            // (a window seat turned another way keeps its bare bench: no back in its sitters' way)
            let back = facing == Facing::Down;
            draw_seat_down(o, w, d, fabric, window_seat, back, seed, arm, throw);
        }
    }
}

/// How far a window seat's padded back rises over its seat (a sofa's: 34).
pub(crate) const WINDOW_SEAT_BACK_H: f32 = 22.0;

/// The seat facing the camera (and every window seat): the backrest behind the sitters.
#[allow(clippy::too_many_arguments)]
fn draw_seat_down(
    o: Vec2,
    w: f32,
    d: f32,
    fabric: Color,
    window_seat: bool,
    back: bool,
    seed: u32,
    arm: f32,
    throw: impl Fn(f32, f32, f32, f32),
) {
    let (x, y0) = (o.x + 4.0, o.y + 10.0);
    let (sw, sd) = (w - 8.0, d - 16.0);
    let seat_h = 18.0;
    // a window seat has a low padded back (QA 2026-12-17: with none, its sitters stood out
    // against the bare floor and read as people standing in front of a bench)
    let back_h = if window_seat {
        WINDOW_SEAT_BACK_H
    } else {
        34.0
    };
    soft_shadow(x + sw / 2.0 + 3.0, y0 + sd * 0.7, sw * 0.6, sd * 0.6, 0.45);
    // backrest
    if back {
        box3(
            x,
            y0,
            sw,
            12.0,
            seat_h + back_h,
            tint_light(fabric, 0.1),
            shade(fabric, 0.85),
            7.0,
        );
    }
    // seat base
    box3(
        x,
        y0 + 8.0,
        sw,
        sd - 8.0,
        seat_h - 4.0,
        shade(fabric, 0.9),
        shade(fabric, 0.7),
        5.0,
    );
    // cushions
    let n = ((sw - 2.0 * arm) / 50.0).round().max(1.0) as i32;
    let cw = (sw - 2.0 * arm) / n as f32;
    for i in 0..n {
        let px = x + arm + i as f32 * cw;
        rrect_v(
            px + 1.0,
            y0 + 10.0 - seat_h,
            cw - 2.0,
            sd - 12.0,
            6.0,
            tint_light(fabric, 0.18),
            fabric,
        );
    }
    // armrests
    if arm > 0.0 {
        for ax in [x, x + sw - arm] {
            box3(
                ax,
                y0 + 2.0,
                arm,
                sd - 2.0,
                seat_h + 6.0,
                tint_light(fabric, 0.12),
                shade(fabric, 0.8),
                4.0,
            );
        }
    }
    // throw cushion
    let px = x + arm + 12.0 + hash01(seed) * 8.0;
    throw(px, y0 + 2.0 - seat_h - 8.0, 16.0, 14.0);
    if window_seat {
        let px2 = x + sw - 30.0;
        rrect_v(
            px2,
            y0 + 2.0 - seat_h - 6.0,
            15.0,
            12.0,
            5.0,
            c::INDIGO_SOFT,
            c::INDIGO,
        );
    }
}

/// Seat pieces with a backrest that turns with the piece (a sitter facing away from the camera
/// has it in front of them: the render queue draws it after the sitter).
pub fn is_backed_seat(sprite: &str) -> bool {
    matches!(sprite, "sofa" | "armchair")
}

/// Where the seat (without its front backrest) of a piece facing away from the camera sorts:
/// before its sitters (`person_sort_key` of a sitter facing up is 0.2 tile into the piece),
/// after everything on the row above.
pub fn seat_base_sort_key(tile_origin: Vec2) -> f32 {
    tile_origin.y + 0.1 * TILE
}

pub(crate) fn draw_seat_part(
    sprite: &str,
    o: Vec2,
    size: (u8, u8),
    state: &FurnitureState,
    part: SeatPart,
) {
    let (w, d) = dims(size);
    let seed = (o.x as i32 as u32).wrapping_mul(31) ^ (o.y as i32 as u32).wrapping_mul(17);
    let st = decor();
    let fabric = match sprite {
        "sofa" => st.textile,
        "armchair" => st.textile_alt,
        _ if st == super::theme::ThemeStyle::DEFAULT => c::FABRIC_ROSE,
        _ => mix(st.textile, st.accent, 0.35),
    };
    draw_seat(
        o,
        w,
        d,
        fabric,
        sprite == "window_seat",
        seed,
        state.facing,
        part,
    );
}

fn draw_bookshelf(o: Vec2, w: f32, d: f32, seed: u32) {
    let (x, y0) = (o.x + 3.0, o.y + d - 24.0);
    let (bw, bd, h) = (w - 6.0, 18.0, 104.0);
    box3(x, y0, bw, bd, h, c::WOOD, c::WOOD_DARK, 3.0);
    let fy = y0 + bd - h;
    rrect_v(
        x + 4.0,
        fy + 4.0,
        bw - 8.0,
        h - 8.0,
        2.0,
        Color::from_hex(0x2c1e22),
        Color::from_hex(0x3a2826),
    );
    let shelves = 4;
    let sh = (h - 8.0) / shelves as f32;
    let colors = [
        0x7b4f8e, 0x3f8a8c, 0xc79a3e, 0xb5603f, 0x5b6f9a, 0xe8dcc6, 0x9a5a6e, 0x4d6b57,
    ];
    for s in 0..shelves {
        let base = fy + 4.0 + (s + 1) as f32 * sh;
        let mut bx = x + 6.0;
        let mut i = 0u32;
        while bx < x + bw - 10.0 {
            let r = hash01(seed + s as u32 * 97 + i);
            let bwid = 3.5 + r * 4.0;
            let bh = sh * (0.62 + hash01(seed + i * 7 + s as u32) * 0.3);
            let col = Color::from_hex(colors[(hash(seed + i * 13 + s as u32) % 8) as usize]);
            if r > 0.9 && s % 2 == 1 {
                // a small plant on the shelf
                ellipse(bx + 5.0, base - 4.0, 4.5, 4.0, c::POT);
                leaf(
                    vec2(bx + 5.0, base - 7.0),
                    -PI / 2.0 - 0.5,
                    9.0,
                    3.0,
                    c::LEAF,
                );
                leaf(
                    vec2(bx + 5.0, base - 7.0),
                    -PI / 2.0 + 0.5,
                    9.0,
                    3.0,
                    c::LEAF_DARK,
                );
                bx += 12.0;
            } else {
                rect_v(
                    bx,
                    base - bh,
                    bwid,
                    bh,
                    tint_light(col, 0.1),
                    shade(col, 0.75),
                );
                draw_line(
                    bx + 0.5,
                    base - bh + 3.0,
                    bx + bwid - 0.5,
                    base - bh + 3.0,
                    0.7,
                    alpha(c::CREAM, 0.5),
                );
                bx += bwid + 0.8;
            }
            i += 1;
        }
        rect_v(x + 4.0, base - 1.0, bw - 8.0, 3.0, c::WOOD_LIGHT, c::WOOD);
    }
}

fn draw_jukebox(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let cx = o.x + w / 2.0;
    let (jw, jd, h) = (w.min(TILE) - 14.0, 22.0, 76.0);
    let x = cx - jw / 2.0;
    let y0 = o.y + d - jd - 10.0;
    let fy = y0 + jd;
    soft_shadow(cx + 3.0, fy - 4.0, jw * 0.65, 10.0, 0.45);
    // arched cabinet
    rrect_v(
        x,
        fy - h + 14.0,
        jw,
        h - 14.0,
        6.0,
        c::WOOD_PLUM,
        shade(c::WOOD_PLUM, 0.6),
    );
    ellipse_v(
        cx,
        fy - h + 16.0,
        jw / 2.0,
        16.0,
        tint_light(c::WOOD_PLUM, 0.15),
        c::WOOD_PLUM,
    );
    // glowing tubes
    let t = st.t;
    let hue = |k: f32| -> Color {
        if !st.active {
            return Color::from_hex(0x3a2f55);
        }
        let s = (t * 1.3 + k).sin() * 0.5 + 0.5;
        mix(
            mix(c::VIOLET_SOFT, c::AMBER, s),
            c::INDIGO_GLOW,
            ((t * 0.7 + k * 2.0).sin() * 0.5 + 0.5) * 0.5,
        )
    };
    for (i, inset) in [3.0_f32, 7.5].iter().enumerate() {
        let col = hue(i as f32 * 1.7);
        arc(
            vec2(cx, fy - h + 16.0),
            jw / 2.0 - inset,
            16.0 - inset * 0.8,
            PI,
            PI * 2.0,
            2.4,
            col,
        );
        draw_line(x + inset, fy - h + 16.0, x + inset, fy - 12.0, 2.4, col);
        draw_line(
            x + jw - inset,
            fy - h + 16.0,
            x + jw - inset,
            fy - 12.0,
            2.4,
            col,
        );
    }
    if st.active {
        glow(cx, fy - h + 26.0, 30.0, alpha(c::VIOLET_SOFT, 0.35));
    }
    // window with the record
    rrect_v(
        cx - 10.0,
        fy - h + 14.0,
        20.0,
        14.0,
        4.0,
        Color::from_hex(0x2a2140),
        Color::from_hex(0x1b1530),
    );
    ellipse(cx, fy - h + 22.0, 7.0, 3.0, Color::from_hex(0x111018));
    ellipse(cx, fy - h + 22.0, 2.0, 1.0, c::AMBER_DEEP);
    // speaker grille
    rrect(
        cx - 11.0,
        fy - 34.0,
        22.0,
        18.0,
        4.0,
        Color::from_hex(0x2a2140),
    );
    for i in 0..4 {
        let ly = fy - 31.0 + i as f32 * 4.0;
        draw_line(cx - 9.0, ly, cx + 9.0, ly, 1.0, Color::from_hex(0xb8894a));
    }
    if st.active {
        floating_notes(vec2(cx - 4.0, fy - h), t, 7, c::VIOLET_SOFT);
    }
}

fn draw_rug(o: Vec2, w: f32, d: f32) {
    let st = decor();
    let (x, y, rw, rh) = (o.x + 6.0, o.y + 6.0, w - 12.0, d - 12.0);
    rrect(
        x + 1.0,
        y + 2.0,
        rw,
        rh,
        6.0,
        Color::new(0.03, 0.02, 0.08, 0.3),
    );
    rrect_v(x, y, rw, rh, 6.0, st.rug_base, shade(st.rug_base, 0.75));
    rrect(x + 5.0, y + 5.0, rw - 10.0, rh - 10.0, 4.0, st.rug_border);
    rrect_v(
        x + 8.0,
        y + 8.0,
        rw - 16.0,
        rh - 16.0,
        3.0,
        st.rug_field,
        shade(st.rug_field, 0.82),
    );
    // diamonds along the middle
    let n = ((rw - 16.0) / 40.0).floor().max(1.0) as i32;
    let cy = y + rh / 2.0;
    for i in 0..n {
        let cx = x + 8.0 + (i as f32 + 0.5) * (rw - 16.0) / n as f32;
        let s = ((rh - 16.0) * 0.32).min(16.0);
        poly(
            &[
                vec2(cx, cy - s),
                vec2(cx + s, cy),
                vec2(cx, cy + s),
                vec2(cx - s, cy),
            ],
            st.rug_border,
        );
        poly(
            &[
                vec2(cx, cy - s * 0.5),
                vec2(cx + s * 0.5, cy),
                vec2(cx, cy + s * 0.5),
                vec2(cx - s * 0.5, cy),
            ],
            st.rug_motif,
        );
    }
    // fringe
    let mut fx = x + 4.0;
    while fx < x + rw - 3.0 {
        draw_line(fx, y, fx, y - 3.5, 1.0, Color::from_hex(0xe8dcc6));
        draw_line(fx, y + rh, fx, y + rh + 3.5, 1.0, Color::from_hex(0xe8dcc6));
        fx += 4.0;
    }
}

fn draw_holo_board(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d / 2.0 + 10.0;
    let t = st.t;
    soft_shadow(cx + 2.0, fy, 14.0, 5.0, 0.4);
    ellipse_v(
        cx,
        fy - 1.0,
        11.0,
        4.0,
        c::GRAPHITE,
        shade(c::GRAPHITE, 0.7),
    );
    rect_v(cx - 1.5, fy - 40.0, 3.0, 40.0, c::STEEL, c::STEEL_DARK);
    // projector
    ellipse(cx, fy - 40.0, 6.0, 2.5, c::STEEL_DARK);
    let (bw, bh) = ((w - 10.0).min(58.0), 46.0);
    let (bx, by) = (cx - bw / 2.0, fy - 44.0 - bh);
    if !st.active {
        rrect(bx, by, bw, bh, 5.0, Color::new(0.2, 0.2, 0.35, 0.25));
        return;
    }
    // flicker: rare brightness dips + a running scan line
    let fl = holo_flicker(t, 3);
    let a = 0.62 * fl;
    // projector beam
    quad(
        [
            vec2(cx - 3.0, fy - 41.0),
            vec2(cx + 3.0, fy - 41.0),
            vec2(bx + bw, by + bh),
            vec2(bx, by + bh),
        ],
        [
            alpha(c::INDIGO_GLOW, 0.4 * fl),
            alpha(c::INDIGO_GLOW, 0.4 * fl),
            alpha(c::INDIGO_GLOW, 0.05),
            alpha(c::INDIGO_GLOW, 0.05),
        ],
    );
    glow(
        cx,
        by + bh / 2.0,
        bw * 0.9,
        alpha(c::INDIGO_GLOW, 0.22 * fl),
    );
    rrect_v(
        bx,
        by,
        bw,
        bh,
        5.0,
        alpha(Color::from_hex(0x3b3ea8), a * 0.8),
        alpha(Color::from_hex(0x22206a), a * 0.7),
    );
    let edge = alpha(c::INDIGO_SOFT, 0.9 * fl);
    draw_rectangle_lines(bx, by, bw, bh, 1.2, edge);
    // "menu lines": a cup icon + bars for names and prices
    for i in 0..4 {
        let ly = by + 9.0 + i as f32 * 9.5;
        let lw = bw * (0.38 + hash01(i * 11 + 3) * 0.2);
        ellipse(bx + 7.0, ly, 2.2, 2.2, alpha(c::AMBER, 0.9 * fl));
        rrect(bx + 12.0, ly - 1.4, lw, 2.8, 1.4, alpha(WHITE, 0.75 * fl));
        rrect(
            bx + bw - 13.0,
            ly - 1.4,
            8.0,
            2.8,
            1.4,
            alpha(c::INDIGO_SOFT, 0.9 * fl),
        );
    }
    let scan = (t * 0.6).fract();
    let sy = by + scan * bh;
    draw_line(
        bx + 1.0,
        sy,
        bx + bw - 1.0,
        sy,
        1.0,
        alpha(WHITE, 0.25 * fl),
    );
}

/// Hologram flicker 0.55..1: mostly steady, now and then a short "dip".
pub fn holo_flicker(t: f32, seed: u32) -> f32 {
    // calm motion (Settings → Accessibility): a steady sign
    if crate::ui::motion::calm() {
        return 0.92;
    }
    let base = 0.92 + noise1(t * 3.0, seed) * 0.08;
    let glitch = noise1(t * 13.0, seed + 99);
    if glitch > 0.86 { base * 0.6 } else { base }
}

fn draw_drone_dock(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let cx = o.x + w / 2.0;
    let cy = o.y + d / 2.0;
    let t = st.t;
    soft_shadow(cx + 2.0, cy + 4.0, 24.0, 10.0, 0.4);
    // pad
    ellipse_v(cx, cy + 3.0, 22.0, 9.0, c::STEEL_DARK, c::GRAPHITE);
    ellipse_v(cx, cy, 22.0, 9.0, c::STEEL, c::STEEL_DARK);
    let pulse = (t * 2.0).sin() * 0.5 + 0.5;
    draw_ellipse_lines(
        cx,
        cy,
        15.0,
        6.0,
        0.0,
        1.4,
        alpha(c::INDIGO_GLOW, 0.5 + 0.5 * pulse),
    );
    // charging post
    rrect_v(
        cx + 18.0,
        cy - 26.0,
        6.0,
        26.0,
        2.0,
        c::STEEL_LIGHT,
        c::STEEL_DARK,
    );
    ellipse(
        cx + 21.0,
        cy - 22.0,
        1.6,
        1.6,
        if pulse > 0.5 {
            c::EMERALD
        } else {
            shade(c::EMERALD, 0.4)
        },
    );
    if st.active {
        // the drone hovers and lands
        let hover = 14.0 + (t * 1.8).sin() * 3.0;
        let p = vec2(cx, cy - hover);
        soft_shadow(cx, cy, 10.0, 4.0, 0.25);
        for sx in [-1.0_f32, 1.0] {
            draw_line(p.x, p.y, p.x + sx * 11.0, p.y - 2.0, 1.6, c::GRAPHITE);
            let blur = alpha(c::STEEL_LIGHT, 0.35);
            ellipse(p.x + sx * 11.0, p.y - 3.5, 6.0, 1.4, blur);
        }
        rrect_v(
            p.x - 6.0,
            p.y - 4.0,
            12.0,
            7.0,
            3.0,
            c::INDIGO,
            c::INDIGO_600,
        );
        let blink = (t * 3.0).fract() < 0.15;
        ellipse(
            p.x,
            p.y + 3.5,
            1.4,
            1.4,
            if blink { WHITE } else { c::ROSE },
        );
        // parcel
        rrect_v(
            p.x - 4.0,
            p.y + 3.0,
            8.0,
            6.0,
            1.0,
            Color::from_hex(0xc8a070),
            Color::from_hex(0x9a7448),
        );
    }
}

fn draw_grandma_photo(o: Vec2, w: f32, t: f32) {
    let cx = o.x + w / 2.0;
    // hangs on the wall above its footprint: the frame
    let (fw, fh) = (30.0, 36.0);
    let (fx, fy) = (cx - fw / 2.0, o.y - 66.0);
    rrect(
        fx + 2.0,
        fy + 3.0,
        fw,
        fh,
        3.0,
        Color::new(0.03, 0.02, 0.08, 0.35),
    );
    rrect_v(
        fx,
        fy,
        fw,
        fh,
        3.0,
        Color::from_hex(0xd9a85c),
        Color::from_hex(0x8a6234),
    );
    rrect_v(
        fx + 3.5,
        fy + 3.5,
        fw - 7.0,
        fh - 7.0,
        1.5,
        Color::from_hex(0xe9d4b4),
        Color::from_hex(0xc7a985),
    );
    let lida = PersonLook::preset("grandma_lida");
    draw_portrait(
        &lida,
        Expression::Smile,
        Rect::new(fx + 3.5, fy + 5.0, fw - 7.0, fh - 8.5),
        0.0,
    );
    draw_line(
        fx + 5.0,
        fy + 5.0,
        fx + 12.0,
        fy + 5.0,
        1.0,
        alpha(WHITE, 0.4),
    );
    // a little shelf with a candle and a sprig of lavender
    rrect_v(
        cx - 20.0,
        fy + fh + 6.0,
        40.0,
        4.0,
        1.5,
        c::WOOD_LIGHT,
        c::WOOD_DARK,
    );
    draw_candle(vec2(cx + 10.0, fy + fh + 6.0), t, 5);
    for i in 0..3 {
        let a = -PI / 2.0 - 0.35 + i as f32 * 0.3;
        let b = vec2(cx - 10.0, fy + fh + 6.0);
        let tip = b + vec2(a.cos(), a.sin()) * 12.0;
        draw_line(b.x, b.y, tip.x, tip.y, 0.8, c::LEAF_DARK);
        ellipse(tip.x, tip.y, 1.6, 2.6, c::VIOLET_SOFT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_keys_respect_layers() {
        let o = vec2(128.0, 256.0);
        let rug = furniture_sort_key("rug", o, (3, 2));
        let table = furniture_sort_key("table_round_2", o, (1, 1));
        let lamp = furniture_sort_key("pendant_lamp", o, (1, 1));
        assert!(rug < table && table < lamp);
        assert_eq!(table, o.y + TILE);
        assert_eq!(furniture_sort_key("sofa", o, (2, 1)), o.y + TILE);
        assert_eq!(furniture_sort_key("bookshelf", o, (1, 2)), o.y + 2.0 * TILE);
        assert!(FURNITURE_IDS.contains(&"bucket"));
    }

    #[test]
    fn only_active_lamps_shine() {
        let on = FurnitureState::default();
        let off = FurnitureState {
            active: false,
            ..on
        };
        assert!(!furniture_lights("floor_lamp", Vec2::ZERO, (1, 1), &on).is_empty());
        assert!(furniture_lights("floor_lamp", Vec2::ZERO, (1, 1), &off).is_empty());
        assert!(furniture_lights("sofa", Vec2::ZERO, (2, 1), &on).is_empty());
    }

    #[test]
    fn holo_flicker_bounded() {
        for i in 0..500 {
            let f = holo_flicker(i as f32 * 0.037, 3);
            assert!((0.5..=1.0).contains(&f));
        }
    }
}
