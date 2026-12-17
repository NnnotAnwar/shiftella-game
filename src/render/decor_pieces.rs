//! Decor pieces of 0.3.11 (`furniture.ron`, `sim::decor`), in the violet-dollhouse 3/4 view
//! of `furniture.rs`: an umbrella stand, hanging plants, a newspaper stand, a waiting-room
//! bench, a station clock on its post, a radiator with a cat bed, a board-game shelf, a
//! vintage railway poster, a fish tank, an upright piano and a little Christmas tree.
//!
//! `FurnitureState::active` = the piece's perk works right now (`World::furniture_views`):
//! the umbrellas drip by the door on a wet night, the radiator steams in the cold, the little
//! tree's lights are on in Advent. Pieces without such a perk are always `active`.
//! `facing` turns them: `Down` shows the front, `Up` the back, `Left` / `Right` the side
//! (a 2×1 piece arrives with its rotated size). Calm motion freezes them in one pose.

use std::f32::consts::PI;

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::furniture::{FurnitureState, box3, leaf};
use super::light::Light;
use super::look::Facing;
use super::person::draw_steam_ex;
use crate::map::TILE;

/// How far above its feet on the floor the cat lies on the radiator's bed (world px): the
/// scene lifts the cat by this much (`perch == "radiator_bed"`).
pub const RADIATOR_BED_TOP: f32 = 46.0;

const SPRITES: [&str; 11] = [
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

/// One of the pieces drawn here.
pub(super) fn draws(sprite: &str) -> bool {
    SPRITES.contains(&sprite)
}

/// Cast iron, a little green, as on the platform.
const IRON: Color = Color::from_hex(0x2f3b3a);
const IRON_LIGHT: Color = Color::from_hex(0x4f6260);
const PAPER: Color = Color::from_hex(0xefe6d4);
const RED_CSD: Color = Color::from_hex(0xb8443e);
const WATER_TOP: Color = Color::from_hex(0x3f8fa0);
const WATER_DEEP: Color = Color::from_hex(0x1d3f63);

fn side(f: Facing) -> bool {
    matches!(f, Facing::Left | Facing::Right)
}

/// A mirror for the pieces that turn by flipping (−1 facing left).
fn flip(f: Facing) -> f32 {
    if f == Facing::Left { -1.0 } else { 1.0 }
}

/// With calm motion on (Settings → Accessibility) the pieces hold one pose: the fish, the
/// bubbles, the swaying vines, the drips, the steam and the tree's twinkle stand still (the
/// steam and the lights still show — they carry the "it's warm / it's Advent" meaning).
const CALM_T: f32 = 7.3;

pub(super) fn draw(sprite: &str, o: Vec2, size: (u8, u8), st: &FurnitureState, seed: u32) {
    let (w, d) = (size.0.max(1) as f32 * TILE, size.1.max(1) as f32 * TILE);
    let still;
    let st = if crate::ui::motion::calm() {
        still = FurnitureState { t: CALM_T, ..*st };
        &still
    } else {
        st
    };
    match sprite {
        "umbrella_stand" => umbrella_stand(o, w, d, st, seed),
        "plant_hanging" => hanging_plants(o, w, d, st, seed),
        "czech_poster" => poster(o, w, d, st),
        "newspaper_stand" => newspaper_stand(o, w, d, st, seed),
        "waiting_bench" => bench(o, w, d, st),
        "station_clock" => station_clock(o, w, d, st),
        "board_games" => board_games(o, w, d, st, seed),
        "radiator_bed" => radiator(o, w, d, st),
        "fish_tank" => fish_tank(o, w, d, st, seed),
        "upright_piano" => piano(o, w, d, st),
        "tiny_tree" => tiny_tree(o, w, d, st, seed),
        _ => {}
    }
}

/// Render-only light of these pieces (they don't light the seats in the sim).
pub(super) fn lights(sprite: &str, o: Vec2, size: (u8, u8), st: &FurnitureState) -> Vec<Light> {
    let (w, d) = (size.0.max(1) as f32 * TILE, size.1.max(1) as f32 * TILE);
    let (cx, cy) = (o.x + w / 2.0, o.y + d / 2.0);
    let mut v = Vec::new();
    if !st.active {
        return v;
    }
    match sprite {
        "fish_tank" => v.push(
            Light::new(
                vec2(cx, cy - 50.0),
                1.4 * TILE,
                Color::from_hex(0x5fc7d6),
                0.4,
            )
            .flicker(0.04),
        ),
        "tiny_tree" => {
            v.push(Light::new(vec2(cx, cy - 56.0), 1.6 * TILE, c::AMBER, 0.5).flicker(0.1))
        }
        "radiator_bed" => v.push(Light::new(
            vec2(cx, cy - 10.0),
            1.0 * TILE,
            c::AMBER_DEEP,
            0.25,
        )),
        _ => {}
    }
    v
}

// ───────────────────────── umbrella stand ─────────────────────────

fn umbrella_stand(o: Vec2, w: f32, d: f32, st: &FurnitureState, seed: u32) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d * 0.5 + 12.0;
    let k = flip(st.facing);
    let wet = st.active;
    soft_shadow(cx + 2.0, fy, 14.0, 5.5, 0.45);
    if wet {
        // a little puddle round its foot, catching the lamp light
        radial(
            cx + 3.0,
            fy + 2.0,
            19.0,
            6.0,
            alpha(c::INDIGO_SOFT, 0.28),
            alpha(c::INDIGO_SOFT, 0.0),
        );
    }
    // the umbrellas behind the rim first: three folded canopies, handles up
    let umbrellas = [
        (-6.0, Color::from_hex(0x3b3f7a), 0.18),
        (5.0, RED_CSD, -0.12),
        (0.5, Color::from_hex(0x2f6a5a), 0.04),
    ];
    for (i, (dx, col, lean)) in umbrellas.iter().enumerate() {
        let base = vec2(cx + dx * k, fy - 12.0);
        let top = vec2(cx + (dx + lean * 60.0) * k, fy - 62.0 + i as f32 * 5.0);
        // the canopy: a long soft spindle
        let dir = (top - base).normalize();
        let n = vec2(-dir.y, dir.x);
        let mid = base + (top - base) * 0.55;
        poly_v(
            &[base, mid + n * 7.5, top - dir * 6.0, mid - n * 6.5],
            tint_light(*col, 0.15),
            shade(*col, 0.7),
        );
        // the shaft and a crook handle
        draw_line(
            top.x - dir.x * 8.0,
            top.y - dir.y * 8.0,
            top.x,
            top.y - 2.0,
            1.6,
            c::WOOD_DARK,
        );
        arc(
            vec2(top.x + 3.5 * k, top.y - 2.0),
            3.5,
            3.5,
            if k > 0.0 { PI } else { 0.0 },
            if k > 0.0 { PI * 2.0 } else { PI },
            2.2,
            c::WOOD,
        );
        if wet && i != 1 {
            // a bead of rain sliding down the canopy
            let p = ((st.t * 0.45 + hash01(seed + i as u32) * 3.0) % 1.0).powf(1.6);
            let b = top + (base - top) * (0.2 + p * 0.7);
            ellipse(b.x, b.y, 1.0, 1.4, alpha(c::LAVENDER_RIM, 0.75));
        }
    }
    // the tin tube, enamel green with a brass band
    let (tw, th) = (22.0, 30.0);
    rrect_v(
        cx - tw / 2.0,
        fy - th,
        tw,
        th,
        4.0,
        Color::from_hex(0x3f7a66),
        Color::from_hex(0x1f4a40),
    );
    rect_v(
        cx - tw / 2.0,
        fy - th + 5.0,
        tw,
        3.0,
        Color::from_hex(0xe0b45c),
        Color::from_hex(0xa87a34),
    );
    // a lavender rim of window light down one side
    draw_line(
        cx - tw / 2.0 + 1.5,
        fy - th + 4.0,
        cx - tw / 2.0 + 1.5,
        fy - 3.0,
        1.2,
        alpha(c::LAVENDER_RIM, 0.35),
    );
    ellipse_v(
        cx,
        fy - th,
        tw / 2.0,
        4.0,
        Color::from_hex(0x5a9a82),
        Color::from_hex(0x3f7a66),
    );
    ellipse(
        cx,
        fy - th + 0.6,
        tw / 2.0 - 2.0,
        2.6,
        Color::from_hex(0x142a26),
    );
    if wet {
        // drips from the rim
        for i in 0..2u32 {
            let ph = (st.t * 0.8 + hash01(seed + 7 + i) * 2.0) % 1.0;
            let x = cx + (i as f32 * 2.0 - 1.0) * 9.0 * k;
            ellipse(
                x,
                fy - th + 8.0 + ph * 22.0,
                1.0,
                1.7,
                alpha(c::INDIGO_SOFT, 0.75 * (1.0 - ph)),
            );
        }
    }
}

// ───────────────────────── hanging plants ─────────────────────────

fn hanging_plants(o: Vec2, w: f32, d: f32, st: &FurnitureState, seed: u32) {
    let cx = o.x + w / 2.0;
    let cy = o.y + d / 2.0;
    let k = flip(st.facing);
    // a soft round shadow on the floor under it
    soft_shadow(cx + 2.0, cy + 6.0, 20.0, 7.0, 0.22);
    let pots = [(-15.0, -86.0, 0.0), (13.0, -100.0, 1.0), (0.0, -72.0, 2.0)];
    for (dx, dy, i) in pots {
        let x = cx + dx * k;
        let py = cy + dy;
        let sway = (st.t * 0.6 + i * 1.7 + seed as f32 * 0.01).sin() * 1.2;
        // the macramé cords rise to the ceiling and fade, like the pendant lamp's cord
        for s in [-1.0_f32, 1.0] {
            quad(
                [
                    vec2(x + s * 5.0 - 0.5 + sway, py - 4.0),
                    vec2(x + s * 5.0 + 0.5 + sway, py - 4.0),
                    vec2(x + 0.5, py - 52.0),
                    vec2(x - 0.5, py - 52.0),
                ],
                [
                    Color::from_hex(0xd8c4a0),
                    Color::from_hex(0xd8c4a0),
                    alpha(Color::from_hex(0xd8c4a0), 0.0),
                    alpha(Color::from_hex(0xd8c4a0), 0.0),
                ],
            );
        }
        let x = x + sway;
        // trailing vines below the pot, swaying
        for v in 0..4u32 {
            let vx = x - 7.0 + v as f32 * 4.6;
            let len = 14.0 + hash01(seed + v + i as u32 * 5) * 16.0;
            let swing = (st.t * 0.8 + v as f32 + i).sin() * 1.5;
            let mut p = vec2(vx, py + 2.0);
            for s in 0..4 {
                let q = vec2(
                    vx + swing * (s as f32 / 3.0),
                    py + 2.0 + len * (s + 1) as f32 / 4.0,
                );
                draw_line(p.x, p.y, q.x, q.y, 1.0, c::LEAF_DARK);
                let col = if (s + v) % 2 == 0 {
                    c::LEAF
                } else {
                    c::LEAF_DARK
                };
                leaf(
                    q,
                    PI / 2.0 + if s % 2 == 0 { 0.7 } else { -0.7 },
                    5.5,
                    2.4,
                    col,
                );
                p = q;
            }
        }
        // the pot (a small terracotta bowl) with leaves on top
        rrect_v(
            x - 9.0,
            py - 9.0,
            18.0,
            11.0,
            4.0,
            c::POT,
            shade(c::POT, 0.62),
        );
        ellipse_v(x, py - 9.0, 9.5, 2.8, tint_light(c::POT, 0.15), c::POT);
        for l in 0..5 {
            let a = -PI / 2.0 + (l as f32 - 2.0) * 0.55 + sway * 0.03;
            let col = if l % 2 == 0 { c::LEAF } else { c::LEAF_DARK };
            leaf(
                vec2(x, py - 9.0),
                a,
                10.0 + hash01(seed + l) * 3.0,
                3.6,
                col,
            );
        }
    }
}

// ───────────────────────── newspaper stand ─────────────────────────

fn newspaper_stand(o: Vec2, w: f32, d: f32, st: &FurnitureState, seed: u32) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d * 0.5 + 14.0;
    soft_shadow(cx + 2.0, fy - 2.0, 18.0, 6.0, 0.42);
    let wood = c::WOOD;
    if side(st.facing) {
        // an A-frame seen from the side: two legs, the slanted shelves between them
        let k = flip(st.facing);
        let (bx, tx) = (cx - 12.0 * k, cx + 6.0 * k);
        capsule(vec2(bx, fy), vec2(tx, fy - 62.0), 2.2, c::WOOD_DARK);
        capsule(vec2(cx + 14.0 * k, fy), vec2(tx, fy - 62.0), 2.2, wood);
        for i in 0..3 {
            let u = 0.25 + i as f32 * 0.25;
            let a = vec2(bx + (tx - bx) * u, fy - 62.0 * u);
            capsule(a, a + vec2(7.0 * k, 3.0), 1.6, c::WOOD_LIGHT);
            // the papers' edges
            draw_line(
                a.x + 1.5 * k,
                a.y - 2.0,
                a.x + 1.5 * k,
                a.y - 13.0,
                2.4,
                PAPER,
            );
        }
        return;
    }
    let back = st.facing == Facing::Up;
    let (x, wdt) = (cx - 22.0, 44.0);
    // legs
    for lx in [x + 3.0, x + wdt - 3.0] {
        capsule(vec2(lx, fy), vec2(lx, fy - 66.0), 2.0, c::WOOD_DARK);
    }
    // a back board
    rrect_v(
        x + 1.0,
        fy - 70.0,
        wdt - 2.0,
        56.0,
        3.0,
        shade(wood, 0.85),
        shade(wood, 0.6),
    );
    if back {
        // the plain back of the board, two cross rails
        for ry in [fy - 56.0, fy - 34.0] {
            rect_v(x + 1.0, ry, wdt - 2.0, 4.0, c::WOOD_LIGHT, wood);
        }
        return;
    }
    // three slanted shelves, each with folded papers (a headline bar, a photo, columns)
    for i in 0..3 {
        let sy = fy - 58.0 + i as f32 * 18.0;
        for p in 0..2 {
            let px = x + 4.0 + p as f32 * 19.0;
            let tilt = (hash01(seed + i * 2 + p) - 0.5) * 2.0;
            let r = Rect::new(px, sy - 12.0 + tilt, 17.0, 15.0);
            rrect_v(r.x, r.y, r.w, r.h, 1.0, PAPER, shade(PAPER, 0.82));
            let head = if (i + p) % 2 == 0 { RED_CSD } else { c::INK };
            rect_v(r.x + 2.0, r.y + 2.0, r.w - 4.0, 2.2, head, head);
            rrect(
                r.x + 2.0,
                r.y + 5.5,
                6.0,
                5.0,
                0.8,
                Color::from_hex(0x8a8aa0),
            );
            for l in 0..3 {
                let ly = r.y + 6.0 + l as f32 * 2.0;
                draw_line(r.x + 9.5, ly, r.right() - 2.0, ly, 0.7, alpha(c::INK, 0.45));
            }
        }
        // the shelf lip
        rect_v(
            x + 1.0,
            sy + 2.0,
            wdt - 2.0,
            3.5,
            c::WOOD_LIGHT,
            shade(wood, 0.8),
        );
    }
    draw_line(
        x + 1.5,
        fy - 69.0,
        x + wdt - 1.5,
        fy - 69.0,
        1.2,
        alpha(c::LAVENDER_RIM, 0.4),
    );
}

// ───────────────────────── waiting-room bench ─────────────────────────

fn bench(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let h = 22.0;
    let slat = Color::from_hex(0xb07a4c);
    if side(st.facing) {
        // along y: the seat is a long box, the iron ends at the top and bottom of it
        let (x, y0, sw, sd) = (o.x + 14.0, o.y + 6.0, w - 28.0, d - 12.0);
        soft_shadow(x + sw / 2.0 + 3.0, y0 + sd * 0.6, sw * 0.7, sd * 0.45, 0.4);
        for ly in [y0 + 4.0, y0 + sd - 4.0] {
            rrect_v(x - 2.0, ly - h, sw + 4.0, h, 2.0, IRON_LIGHT, IRON);
        }
        box3(x, y0, sw, sd, h, slat, shade(slat, 0.7), 2.0);
        for i in 1..5 {
            let sx = x + i as f32 * sw / 5.0;
            draw_line(
                sx,
                y0 - h + 1.0,
                sx,
                y0 + sd - h - 1.0,
                1.0,
                alpha(shade(slat, 0.55), 0.8),
            );
        }
        // the timetable plaque on the end that faces the room
        plaque(vec2(x + sw / 2.0, y0 + sd - h + 12.0));
        return;
    }
    let (x, y0, sw, sd) = (o.x + 6.0, o.y + 18.0, w - 12.0, d - 30.0);
    soft_shadow(
        x + sw / 2.0 + 3.0,
        y0 + sd * 0.7,
        sw * 0.58,
        sd * 0.55 + 4.0,
        0.42,
    );
    // cast-iron ends with a curl
    for lx in [x + 6.0, x + sw - 12.0] {
        rrect_v(lx, y0 + sd - h - 2.0, 6.0, h + 2.0, 2.0, IRON_LIGHT, IRON);
        arc(
            vec2(lx + 3.0, y0 + sd - 4.0),
            5.0,
            3.0,
            PI,
            PI * 2.0,
            1.6,
            IRON,
        );
    }
    box3(x, y0, sw, sd, h, slat, shade(slat, 0.72), 3.0);
    // slats along the length
    for i in 1..4 {
        let sy = y0 - h + i as f32 * sd / 4.0;
        draw_line(
            x + 3.0,
            sy,
            x + sw - 3.0,
            sy,
            1.0,
            alpha(shade(slat, 0.5), 0.85),
        );
    }
    if st.facing == Facing::Down {
        // the enamel timetable plaque on the front apron
        plaque(vec2(x + sw / 2.0, y0 + sd - h + 8.0));
    }
}

/// A small enamel plate with a timetable (lines, a red stripe).
fn plaque(c0: Vec2) {
    rrect_v(
        c0.x - 11.0,
        c0.y - 5.0,
        22.0,
        10.0,
        1.5,
        PAPER,
        shade(PAPER, 0.85),
    );
    rect_v(c0.x - 11.0, c0.y - 5.0, 22.0, 2.0, RED_CSD, RED_CSD);
    for l in 0..2 {
        let ly = c0.y - 0.5 + l as f32 * 2.4;
        draw_line(c0.x - 9.0, ly, c0.x + 9.0, ly, 0.6, alpha(c::INK, 0.55));
    }
}

// ───────────────────────── station clock ─────────────────────────

fn station_clock(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d * 0.5 + 12.0;
    soft_shadow(cx + 2.0, fy, 14.0, 5.0, 0.45);
    // the foot and the post
    ellipse_v(cx, fy - 1.0, 11.0, 4.0, IRON_LIGHT, IRON);
    rrect_v(cx - 6.0, fy - 10.0, 12.0, 9.0, 2.0, IRON_LIGHT, IRON);
    rect_v(cx - 2.5, fy - 92.0, 5.0, 84.0, IRON_LIGHT, IRON);
    draw_line(
        cx - 1.5,
        fy - 90.0,
        cx - 1.5,
        fy - 12.0,
        0.8,
        alpha(c::LAVENDER_RIM, 0.35),
    );
    // a bracket and the clock: double-faced, round, white with black hands
    let cyk = fy - 108.0;
    let r = 16.0;
    rrect_v(cx - 5.0, fy - 94.0, 10.0, 6.0, 2.0, IRON_LIGHT, IRON);
    if side(st.facing) {
        // edge-on: a thin drum
        rrect_v(cx - 4.0, cyk - r, 8.0, 2.0 * r, 4.0, IRON_LIGHT, IRON);
        ellipse(cx, cyk, 1.6, r - 2.0, alpha(PAPER, 0.5));
        return;
    }
    ellipse_v(cx, cyk, r + 2.0, r + 2.0, IRON_LIGHT, IRON);
    ellipse(cx, cyk, r, r, PAPER);
    radial(
        cx - 4.0,
        cyk - 5.0,
        r * 0.9,
        r * 0.9,
        alpha(WHITE, 0.25),
        alpha(WHITE, 0.0),
    );
    for i in 0..12 {
        let a = i as f32 / 12.0 * PI * 2.0;
        let (s, cs) = a.sin_cos();
        let (r0, th) = if i % 3 == 0 {
            (r - 4.5, 1.8)
        } else {
            (r - 3.0, 1.0)
        };
        draw_line(
            cx + s * r0,
            cyk - cs * r0,
            cx + s * (r - 1.2),
            cyk - cs * (r - 1.2),
            th,
            c::INK,
        );
    }
    // the hands: the back face shows the same time mirrored; the red second hand ticks
    let m = if st.facing == Facing::Up { -1.0 } else { 1.0 };
    let hand = |a: f32, len: f32, th: f32, col: Color| {
        let (s, cs) = a.sin_cos();
        draw_line(cx, cyk, cx + s * len * m, cyk - cs * len, th, col);
    };
    // 3:33 — the minute the old platform clock stood still
    hand((3.0 + 33.0 / 60.0) / 12.0 * PI * 2.0, r * 0.55, 2.2, c::INK);
    hand(33.0 / 60.0 * PI * 2.0, r * 0.85, 1.5, c::INK);
    let sec = (st.t.floor() % 60.0) / 60.0 * PI * 2.0;
    hand(sec, r * 0.9, 0.8, RED_CSD);
    ellipse(cx, cyk, 1.6, 1.6, c::INK);
}

// ───────────────────────── radiator with a cat bed ─────────────────────────

fn radiator(o: Vec2, w: f32, _d: f32, st: &FurnitureState) {
    let cx = o.x + w / 2.0;
    let h = 34.0;
    let iron = Color::from_hex(0xd9d2c4);
    let iron_d = Color::from_hex(0x9c9384);
    // footprints chosen so the bed's top sits at the same spot in every facing
    // (`RADIATOR_BED_TOP` above the cat's feet on the tile)
    let (x, y0, rw, rd) = if side(st.facing) {
        (cx - 10.0, o.y + 12.0, 20.0, 40.0)
    } else {
        (o.x + 7.0, o.y + 24.0, w - 14.0, 20.0)
    };
    box3(x, y0, rw, rd, h, iron, iron_d, 3.0);
    // the fins (columns) on the face towards the camera / along the top
    if side(st.facing) {
        for i in 0..6 {
            let fy = y0 - h + 3.0 + i as f32 * (rd - 6.0) / 5.0;
            draw_line(x + 2.0, fy, x + rw - 2.0, fy, 1.4, alpha(iron_d, 0.9));
        }
    } else {
        let n = 8;
        for i in 0..n {
            let fx = x + 4.0 + i as f32 * (rw - 8.0) / (n - 1) as f32;
            draw_line(
                fx,
                y0 + rd - h + 3.0,
                fx,
                y0 + rd - 3.0,
                2.0,
                alpha(iron_d, 0.75),
            );
            draw_line(
                fx + 1.2,
                y0 + rd - h + 3.0,
                fx + 1.2,
                y0 + rd - 3.0,
                0.8,
                alpha(WHITE, 0.25),
            );
        }
        // the valve, brass
        ellipse_v(
            x + rw - 3.0,
            y0 + rd - 8.0,
            3.0,
            3.0,
            Color::from_hex(0xe0b45c),
            Color::from_hex(0x9a6a2c),
        );
    }
    // the cat bed on top: a woven basket with a rose cushion
    let top = vec2(cx, o.y + 2.0);
    ellipse_v(
        top.x,
        top.y + 2.0,
        17.0,
        8.0,
        Color::from_hex(0xb08a5a),
        Color::from_hex(0x7a5a38),
    );
    ellipse_v(
        top.x,
        top.y,
        14.0,
        6.0,
        c::FABRIC_ROSE,
        shade(c::FABRIC_ROSE, 0.75),
    );
    arc(
        top + vec2(0.0, 1.0),
        16.0,
        7.0,
        PI * 0.05,
        PI * 0.95,
        1.2,
        alpha(Color::from_hex(0x5e4428), 0.8),
    );
    if st.active {
        // warm: a soft amber glow and steam curling up off the iron
        glow(
            cx,
            y0 + rd * 0.5 - h * 0.5,
            30.0,
            alpha(c::AMBER_DEEP, 0.18),
        );
        for (i, dx) in [-14.0_f32, 12.0].iter().enumerate() {
            draw_steam_ex(
                vec2(cx + dx, top.y - 4.0 - i as f32 * 2.0),
                st.t + i as f32 * 0.9,
                0.55,
                0.8,
            );
        }
    }
}

// ───────────────────────── board-game shelf ─────────────────────────

fn board_games(o: Vec2, w: f32, d: f32, st: &FurnitureState, seed: u32) {
    let h = 56.0;
    let wood = c::WOOD_PLUM;
    let boxes = [
        0x3f8a8c, 0xc79a3e, 0xb5603f, 0x5b6f9a, 0xe8dcc6, 0x7b4f8e, 0x4d6b57,
    ];
    if side(st.facing) {
        let (x, y0, sw, sd) = (o.x + 18.0, o.y + 8.0, w - 36.0, d - 18.0);
        box3(
            x,
            y0,
            sw,
            sd,
            h,
            tint_light(wood, 0.1),
            shade(wood, 0.8),
            3.0,
        );
        // the box spines stick out a little over the side
        for (i, hex) in boxes.iter().take(3).enumerate() {
            let by = y0 + sd - h + 8.0 + i as f32 * 15.0;
            let col = Color::from_hex(*hex);
            rect_v(x + 2.0, by, sw - 4.0, 2.0, alpha(col, 0.8), alpha(col, 0.6));
        }
        return;
    }
    let (x, y0, sw, sd) = (o.x + 6.0, o.y + 28.0, w - 12.0, d - 40.0);
    box3(
        x,
        y0,
        sw,
        sd,
        h,
        tint_light(wood, 0.1),
        shade(wood, 0.8),
        3.0,
    );
    let fy = y0 + sd - h;
    if st.facing == Facing::Up {
        // the back panel: plain, with a hanging hook
        ellipse(x + sw / 2.0, fy + 8.0, 2.0, 2.0, c::STEEL);
    } else {
        rrect_v(
            x + 4.0,
            fy + 4.0,
            sw - 8.0,
            h - 8.0,
            2.0,
            Color::from_hex(0x2c1e2a),
            Color::from_hex(0x3a2830),
        );
        // two shelves of stacked boxes, lying flat (a stack of lids of different widths)
        for s in 0..2 {
            let base = fy + 4.0 + (s + 1) as f32 * (h - 8.0) / 2.0 - 1.0;
            let mut by = base;
            for b in 0..3u32 {
                let k = seed.wrapping_add(s * 5 + b);
                let bw = sw - 14.0 - hash01(k) * 14.0;
                let bh = 4.5 + hash01(k + 9) * 2.5;
                let col = Color::from_hex(boxes[(k % boxes.len() as u32) as usize]);
                let bx = x + 7.0 + hash01(k + 3) * 5.0;
                rrect_v(
                    bx,
                    by - bh,
                    bw,
                    bh,
                    1.0,
                    tint_light(col, 0.1),
                    shade(col, 0.75),
                );
                draw_line(
                    bx + 2.0,
                    by - bh * 0.5,
                    bx + bw * 0.4,
                    by - bh * 0.5,
                    0.8,
                    alpha(WHITE, 0.5),
                );
                by -= bh + 0.5;
            }
            rect_v(
                x + 4.0,
                base,
                sw - 8.0,
                2.0,
                shade(wood, 0.9),
                shade(wood, 0.7),
            );
        }
    }
    // on top: a folded chessboard and two dice
    let ty = y0 + sd * 0.5 - h;
    let bx = x + 8.0;
    for i in 0..4 {
        for j in 0..2 {
            let col = if (i + j) % 2 == 0 {
                c::CREAM
            } else {
                Color::from_hex(0x3a2a24)
            };
            rect(
                bx + i as f32 * 5.0,
                ty - 5.0 + j as f32 * 4.0,
                5.0,
                4.0,
                col,
            );
        }
    }
    for (k, dx) in [(0u32, 30.0_f32), (1, 37.0)] {
        let dc = vec2(x + dx, ty - 2.0 - k as f32);
        rrect(dc.x - 3.0, dc.y - 3.0, 6.0, 6.0, 1.2, PAPER);
        ellipse(dc.x - 1.0 + k as f32 * 2.0, dc.y - 0.5, 0.8, 0.8, c::INK);
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32, col: Color) {
    draw_rectangle(x, y, w, h, col);
}

// ───────────────────────── vintage railway poster ─────────────────────────

fn poster(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d * 0.5 + 14.0;
    soft_shadow(cx + 2.0, fy - 1.0, 18.0, 6.0, 0.42);
    let frame = Color::from_hex(0x5a3a2a);
    if side(st.facing) {
        // edge-on on its easel: the frame leans back, the strut behind it
        let k = flip(st.facing);
        capsule(
            vec2(cx - 4.0 * k, fy),
            vec2(cx + 3.0 * k, fy - 86.0),
            2.6,
            frame,
        );
        capsule(
            vec2(cx + 12.0 * k, fy),
            vec2(cx + 2.0 * k, fy - 60.0),
            1.8,
            c::WOOD_DARK,
        );
        return;
    }
    // the easel legs
    for (a, b) in [
        ((cx - 16.0, fy), (cx - 10.0, fy - 40.0)),
        ((cx + 16.0, fy), (cx + 10.0, fy - 40.0)),
    ] {
        capsule(vec2(a.0, a.1), vec2(b.0, b.1), 2.0, c::WOOD_DARK);
    }
    let (pw, ph) = (38.0, 54.0);
    let (px, py) = (cx - pw / 2.0, fy - 34.0 - ph);
    rrect(
        px + 2.5,
        py + 3.0,
        pw,
        ph,
        2.0,
        Color::new(0.03, 0.02, 0.08, 0.35),
    );
    rrect_v(px, py, pw, ph, 2.0, tint_light(frame, 0.2), frame);
    if st.facing == Facing::Up {
        // the back board and the strut
        rrect_v(
            px + 3.0,
            py + 3.0,
            pw - 6.0,
            ph - 6.0,
            1.0,
            Color::from_hex(0x8a6a4a),
            Color::from_hex(0x6a4e36),
        );
        capsule(vec2(cx, py + 10.0), vec2(cx, fy - 2.0), 1.8, c::WOOD_DARK);
        return;
    }
    // the poster: a dusk sky, the hills, a red-and-cream train crossing a viaduct, a title band
    let (ix, iy, iw, ih) = (px + 3.0, py + 3.0, pw - 6.0, ph - 6.0);
    rect_v(
        ix,
        iy,
        iw,
        ih * 0.62,
        Color::from_hex(0xf2c879),
        Color::from_hex(0xe8836a),
    );
    ellipse(
        ix + iw * 0.7,
        iy + ih * 0.3,
        5.0,
        5.0,
        Color::from_hex(0xfff1c2),
    );
    poly_v(
        &[
            vec2(ix, iy + ih * 0.5),
            vec2(ix + iw * 0.35, iy + ih * 0.38),
            vec2(ix + iw * 0.7, iy + ih * 0.48),
            vec2(ix + iw, iy + ih * 0.42),
            vec2(ix + iw, iy + ih * 0.66),
            vec2(ix, iy + ih * 0.66),
        ],
        Color::from_hex(0x6f8a6a),
        Color::from_hex(0x3f5e4c),
    );
    // the viaduct and the train
    rect_v(
        ix,
        iy + ih * 0.58,
        iw,
        2.0,
        Color::from_hex(0x5a4a5e),
        Color::from_hex(0x5a4a5e),
    );
    for a in 0..4 {
        let ax = ix + 2.0 + a as f32 * iw / 4.0;
        arc(
            vec2(ax + 2.5, iy + ih * 0.66),
            3.0,
            3.5,
            PI,
            PI * 2.0,
            1.0,
            Color::from_hex(0x5a4a5e),
        );
    }
    rrect_v(
        ix + 4.0,
        iy + ih * 0.5,
        iw * 0.62,
        4.0,
        1.5,
        RED_CSD,
        shade(RED_CSD, 0.75),
    );
    rect_v(ix + 4.0, iy + ih * 0.5 + 1.0, iw * 0.62, 1.0, PAPER, PAPER);
    // the title band (letters as cream strokes) and the little winged wheel
    rect_v(
        ix,
        iy + ih * 0.7,
        iw,
        ih * 0.3,
        Color::from_hex(0x2f3b5e),
        Color::from_hex(0x1f2846),
    );
    for l in 0..2 {
        let ly = iy + ih * 0.76 + l as f32 * 4.5;
        let lw = if l == 0 { iw - 8.0 } else { iw * 0.55 };
        draw_line(
            ix + 4.0,
            ly,
            ix + 4.0 + lw,
            ly,
            if l == 0 { 2.2 } else { 1.2 },
            PAPER,
        );
    }
    ellipse(
        ix + iw - 6.0,
        iy + ih * 0.9,
        2.4,
        2.4,
        Color::from_hex(0xe0b45c),
    );
    // glass glint
    draw_line(
        px + 6.0,
        py + 6.0,
        px + 14.0,
        py + 16.0,
        1.4,
        alpha(WHITE, 0.25),
    );
}

// ───────────────────────── fish tank ─────────────────────────

fn fish_tank(o: Vec2, w: f32, d: f32, st: &FurnitureState, seed: u32) {
    let cx = o.x + w / 2.0;
    let sidev = side(st.facing);
    let (tw, td) = if sidev { (26.0, 40.0) } else { (50.0, 22.0) };
    let (x, y0) = (cx - tw / 2.0, o.y + d * 0.5 - td / 2.0 + 6.0);
    // the cabinet
    let stand_h = 28.0;
    box3(
        x - 2.0,
        y0,
        tw + 4.0,
        td,
        stand_h,
        c::WOOD,
        c::WOOD_DARK,
        2.5,
    );
    if !sidev && st.facing == Facing::Down {
        draw_line(
            cx,
            y0 + td - stand_h + 3.0,
            cx,
            y0 + td - 3.0,
            1.0,
            alpha(shade(c::WOOD_DARK, 0.6), 0.8),
        );
        ellipse(
            cx - 3.0,
            y0 + td - stand_h * 0.5,
            1.2,
            1.2,
            Color::from_hex(0xe0b45c),
        );
        ellipse(
            cx + 3.0,
            y0 + td - stand_h * 0.5,
            1.2,
            1.2,
            Color::from_hex(0xe0b45c),
        );
    }
    // the tank: the glass box above the cabinet (front face + the water's surface)
    let th = 34.0;
    let base = y0 + td - stand_h; // the front bottom edge of the tank
    let top_front = base - th;
    let back = y0 - stand_h - th; // the back top edge
    let water = Rect::new(x + 1.0, top_front + 5.0, tw - 2.0, th - 5.0);
    let glow_k = if st.active { 1.0 } else { 0.6 };
    // inside: the water (deep at the bottom), the back glass seen through
    rect_v(
        water.x,
        back + 4.0,
        water.w,
        top_front + 5.0 - back - 4.0,
        alpha(WATER_TOP, 0.55 * glow_k),
        alpha(WATER_TOP, 0.7 * glow_k),
    );
    rect_v(
        water.x,
        water.y,
        water.w,
        water.h,
        mix(WATER_TOP, WHITE, 0.1 * glow_k),
        WATER_DEEP,
    );
    // gravel and two swaying fronds
    rect_v(
        water.x,
        water.bottom() - 4.0,
        water.w,
        4.0,
        Color::from_hex(0xc9a978),
        Color::from_hex(0x8a6e4a),
    );
    for (i, fx) in [0.22_f32, 0.78].iter().enumerate() {
        let sway = (st.t * 0.9 + i as f32 * 2.0).sin() * 0.18;
        for l in 0..3 {
            leaf(
                vec2(water.x + water.w * fx, water.bottom() - 3.0),
                -PI / 2.0 + (l as f32 - 1.0) * 0.35 + sway,
                13.0 + l as f32 * 2.0,
                2.6,
                if l == 1 { c::LEAF } else { c::LEAF_DARK },
            );
        }
    }
    // neon tetras crossing back and forth
    for f in 0..4u32 {
        let sp = 0.12 + hash01(seed + f) * 0.1;
        let ph = (st.t * sp + hash01(seed + f * 7)) % 2.0;
        let (u, dir) = if ph < 1.0 {
            (ph, 1.0)
        } else {
            (2.0 - ph, -1.0)
        };
        let fxp = water.x + 5.0 + u * (water.w - 10.0);
        let fyp = water.y
            + 5.0
            + hash01(seed + f * 3) * (water.h - 13.0)
            + (st.t * 1.3 + f as f32).sin() * 1.2;
        let body = if f % 2 == 0 {
            Color::from_hex(0x5fd0e8)
        } else {
            Color::from_hex(0xf08a5d)
        };
        ellipse(fxp, fyp, 3.2, 1.5, body);
        ellipse(
            fxp + 0.5 * dir,
            fyp + 0.4,
            2.2,
            0.7,
            Color::from_hex(0xd84a5a),
        );
        poly(
            &[
                vec2(fxp - 3.0 * dir, fyp),
                vec2(fxp - 5.5 * dir, fyp - 1.6),
                vec2(fxp - 5.5 * dir, fyp + 1.6),
            ],
            body,
        );
    }
    // bubbles from the left corner
    for b in 0..3u32 {
        let ph = (st.t * 0.5 + b as f32 / 3.0) % 1.0;
        let by = water.bottom() - 4.0 - ph * (water.h - 6.0);
        ellipse(
            water.x + 4.0 + (ph * 9.0).sin(),
            by,
            1.1,
            1.1,
            alpha(WHITE, 0.6 * (1.0 - ph * 0.5)),
        );
    }
    // the water's surface, the glass edges and a lid with its light
    quad(
        [
            vec2(x + 1.0, back + 4.0),
            vec2(x + tw - 1.0, back + 4.0),
            vec2(x + tw - 1.0, top_front + 5.0),
            vec2(x + 1.0, top_front + 5.0),
        ],
        [
            alpha(c::INDIGO_SOFT, 0.25),
            alpha(c::INDIGO_SOFT, 0.25),
            alpha(WHITE, 0.25),
            alpha(WHITE, 0.25),
        ],
    );
    let glass = alpha(c::LAVENDER_RIM, 0.55);
    draw_rectangle_lines(x, top_front, tw, th, 1.4, glass);
    draw_line(x, top_front, x, back, 1.0, glass);
    draw_line(x + tw, top_front, x + tw, back, 1.0, glass);
    // a slim hood with its lamp along the back edge (the water shows in front of it)
    rrect_v(
        x - 1.5,
        back - 3.0,
        tw + 3.0,
        (top_front - back) * 0.4 + 3.0,
        2.0,
        Color::from_hex(0x4a4566),
        Color::from_hex(0x2a2640),
    );
    if st.active {
        glow(
            cx,
            water.y + 8.0,
            26.0,
            alpha(Color::from_hex(0x5fc7d6), 0.22),
        );
    }
    draw_line(
        x + 3.0,
        top_front + 3.0,
        x + 8.0,
        base - 4.0,
        1.2,
        alpha(WHITE, 0.22),
    );
}

// ───────────────────────── upright piano ─────────────────────────

fn piano(o: Vec2, w: f32, d: f32, st: &FurnitureState) {
    let wood = Color::from_hex(0x3a2230);
    let wood_t = Color::from_hex(0x5a3446);
    let h = 70.0;
    if side(st.facing) {
        // along y: a deep box, the keyboard ledge on the side it faces
        let (x, y0, pw, pd) = (o.x + 16.0, o.y + 8.0, w - 30.0, d - 16.0);
        box3(x, y0, pw, pd, h, wood_t, wood, 3.0);
        let k = flip(st.facing);
        let kx = if k < 0.0 { x - 9.0 } else { x + pw - 1.0 };
        rrect_v(
            kx,
            y0 + 10.0 - 36.0,
            10.0,
            pd - 20.0,
            2.0,
            tint_light(wood_t, 0.25),
            wood_t,
        );
        // the keys seen on edge
        draw_line(
            kx + if k < 0.0 { 1.5 } else { 8.5 },
            y0 - 24.0,
            kx + if k < 0.0 { 1.5 } else { 8.5 },
            y0 + pd - 38.0,
            2.0,
            PAPER,
        );
        return;
    }
    let (x, y0, pw, pd) = (o.x + 8.0, o.y + 14.0, w - 16.0, d - 30.0);
    box3(x, y0, pw, pd, h, wood_t, wood, 3.0);
    let front_top = y0 + pd - h;
    if st.facing == Facing::Up {
        // the back: a frame of rails
        for ry in [front_top + 14.0, front_top + 44.0] {
            rect_v(x + 3.0, ry, pw - 6.0, 4.0, wood_t, wood);
        }
        for rx in [x + pw * 0.3, x + pw * 0.7] {
            rect_v(rx, front_top + 4.0, 4.0, h - 8.0, wood_t, wood);
        }
        return;
    }
    // the front panel's inlay and the brass candle sconces
    rrect_v(
        x + 8.0,
        front_top + 6.0,
        pw - 16.0,
        24.0,
        2.0,
        shade(wood_t, 0.9),
        shade(wood, 0.9),
    );
    draw_rectangle_lines(
        x + 10.0,
        front_top + 8.0,
        pw - 20.0,
        20.0,
        0.8,
        alpha(Color::from_hex(0xe0b45c), 0.5),
    );
    for sx in [x + 6.0, x + pw - 6.0] {
        ellipse(sx, front_top + 10.0, 2.4, 2.4, Color::from_hex(0xe0b45c));
    }
    // the music stand with a sheet
    rrect_v(
        x + pw / 2.0 - 14.0,
        front_top + 9.0,
        28.0,
        16.0,
        1.0,
        PAPER,
        shade(PAPER, 0.85),
    );
    for l in 0..3 {
        let ly = front_top + 13.0 + l as f32 * 3.6;
        draw_line(
            x + pw / 2.0 - 11.0,
            ly,
            x + pw / 2.0 + 11.0,
            ly,
            0.5,
            alpha(c::INK, 0.5),
        );
    }
    // the keyboard ledge sticking out towards the room, then the keys
    let ky = front_top + 34.0;
    box3(
        x + 2.0,
        y0 + pd - 4.0,
        pw - 4.0,
        12.0,
        36.0,
        wood_t,
        wood,
        1.5,
    );
    let keys = Rect::new(x + 6.0, ky - 2.0, pw - 12.0, 8.0);
    rrect(keys.x, keys.y, keys.w, keys.h, 1.0, PAPER);
    let n = 26;
    for i in 1..n {
        let kx = keys.x + i as f32 * keys.w / n as f32;
        draw_line(kx, keys.y, kx, keys.bottom(), 0.5, alpha(c::INK, 0.35));
        if !matches!(i % 7, 0 | 3) {
            rect(kx - 0.9, keys.y, 1.8, keys.h * 0.6, c::INK);
        }
    }
    // pedals
    for px in [-6.0_f32, 0.0, 6.0] {
        ellipse(
            x + pw / 2.0 + px,
            y0 + pd - 3.0,
            1.8,
            1.2,
            Color::from_hex(0xe0b45c),
        );
    }
    draw_line(
        x + 3.0,
        front_top + 1.0,
        x + pw - 3.0,
        front_top + 1.0,
        1.2,
        alpha(c::LAVENDER_RIM, 0.35),
    );
    let _ = st.t;
}

// ───────────────────────── little Christmas tree ─────────────────────────

fn tiny_tree(o: Vec2, w: f32, d: f32, st: &FurnitureState, seed: u32) {
    let cx = o.x + w / 2.0;
    let fy = o.y + d * 0.5 + 12.0;
    soft_shadow(cx + 2.0, fy, 15.0, 5.5, 0.42);
    // a low wooden stool
    let sh = 18.0;
    for lx in [cx - 10.0, cx + 10.0] {
        capsule(
            vec2(lx, fy),
            vec2(lx * 0.9 + cx * 0.1, fy - sh),
            1.8,
            c::WOOD_DARK,
        );
    }
    ellipse_v(cx, fy - sh, 15.0, 5.0, c::WOOD_LIGHT, c::WOOD);
    // an enamel bucket (cream, a red rim)
    let by = fy - sh - 1.0;
    rrect_v(
        cx - 8.0,
        by - 13.0,
        16.0,
        13.0,
        2.5,
        PAPER,
        shade(PAPER, 0.75),
    );
    ellipse_v(cx, by - 13.0, 8.5, 2.6, RED_CSD, shade(RED_CSD, 0.8));
    // two tiers of boughs
    let top = by - 13.0 - 40.0;
    for (base_y, half, k) in [(by - 14.0, 15.0, 0.0_f32), (by - 28.0, 10.5, 1.0)] {
        let apex = vec2(cx, if k == 0.0 { top + 14.0 } else { top });
        let mut pts = vec![apex];
        for i in 0..=5 {
            let u = i as f32 / 5.0;
            pts.push(vec2(
                cx + half - 2.0 * half * u,
                base_y + (u * PI * 2.5).sin().abs() * 2.5,
            ));
        }
        poly_v(
            &pts,
            mix(
                Color::from_hex(0x3f8a5f),
                Color::from_hex(0x5aa874),
                k * 0.3,
            ),
            Color::from_hex(0x24523c),
        );
        draw_line(
            apex.x - 1.0,
            apex.y + 3.0,
            cx - half * 0.9,
            base_y - 1.0,
            1.0,
            alpha(c::LAVENDER_RIM, 0.4),
        );
    }
    // a straw star
    let s = vec2(cx, top - 2.0);
    for i in 0..4 {
        let a = i as f32 * PI / 4.0;
        let (sn, cs) = a.sin_cos();
        draw_line(
            s.x - cs * 4.0,
            s.y - sn * 4.0,
            s.x + cs * 4.0,
            s.y + sn * 4.0,
            1.2,
            Color::from_hex(0xe8cf8a),
        );
    }
    // the string of lights: on in Advent, dark bulbs otherwise
    let bulbs = [
        (0.0, 0.25),
        (0.55, 0.15),
        (-0.6, 0.45),
        (0.2, 0.55),
        (0.75, 0.7),
        (-0.35, 0.78),
        (0.05, 0.9),
    ];
    let cols = [
        c::AMBER,
        Color::from_hex(0xf06a7a),
        c::INDIGO_SOFT,
        Color::from_hex(0x8fe3a8),
    ];
    for (i, (u, v)) in bulbs.iter().enumerate() {
        let half = 4.0 + v * 11.0;
        let p = vec2(cx + u * half, top + 6.0 + v * 36.0);
        let col = cols[i % cols.len()];
        if st.active {
            let tw = 0.65 + 0.35 * (st.t * 2.3 + hash01(seed + i as u32) * 6.0).sin();
            glow(p.x, p.y, 5.0, alpha(col, 0.45 * tw));
            ellipse(p.x, p.y, 1.5, 1.5, mix(col, WHITE, 0.35 * tw));
        } else {
            ellipse(p.x, p.y, 1.3, 1.3, shade(col, 0.45));
        }
    }
}
