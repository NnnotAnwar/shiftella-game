//! Façade pieces shared by the side-on outside scenes (the walk home [`super::dawn`], the
//! endings' [`super::exterior`], the back step [`super::backstep`], the menu backdrop): window
//! bays with depth (a reveal, a hood moulding, a sill that sticks out and casts a shadow), lit
//! windows with a hint of the room behind (curtains, a plant on the sill, a lamp, a shelf),
//! cornices with dentils, drainpipes, balconies, small Czech shop fronts, wet reflections on
//! the cobbles, snow on every ledge, steam from a manhole, the tram's overhead wire and a
//! delivery drone crossing the sky.
//!
//! Same "violet dollhouse" rules as the rest of the world: smooth vector shapes and soft
//! gradients, no outlines; volume from a lit top edge and a soft shadow under each ledge.
//! Everything is deterministic: a piece's look comes from its `seed`, motion from `t`.
//! Cheap: a window is ~10–20 quads.

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::outside::world_text;

/// How the street is lit right now (built by each scene from its own sky).
#[derive(Debug, Clone, Copy)]
pub struct FacadeLight {
    /// The light on the walls (multiplied into trims, ledges and frames).
    pub key: Color,
    /// The sky mirrored in dark glass: top and bottom of a pane.
    pub sky_hi: Color,
    pub sky_lo: Color,
    /// 1 = deep night (lit windows glow fully) … 0 = morning (they fade).
    pub night: f32,
    /// The low dawn sun catching the top edges of ledges (0…1, warm peach).
    pub sun: f32,
    /// Snow lying on ledges (0…1).
    pub snow: f32,
}

impl FacadeLight {
    /// A night street with nothing special: lavender key, dark violet sky in the glass.
    pub fn night() -> FacadeLight {
        FacadeLight {
            key: Color::from_hex(0x3a3366),
            sky_hi: Color::from_hex(0x2a2250),
            sky_lo: Color::from_hex(0x15112a),
            night: 1.0,
            sun: 0.0,
            snow: 0.0,
        }
    }
}

const SNOW_TOP: Color = Color::from_hex(0xeeeaff);
const SNOW_SHADE: Color = Color::from_hex(0xbdb4e2);
const SUN: Color = Color::from_hex(0xffc9a0);
/// The soft shadow under a ledge.
const LEDGE_SHADOW: Color = Color::new(0.06, 0.03, 0.12, 0.38);

/// A ledge's top edge colour: the wall's trim lit by the key, warmed by the low sun.
fn ledge_top(trim: Color, l: &FacadeLight) -> Color {
    mix(mix(trim, l.key, 0.25), SUN, 0.35 * l.sun)
}

/// A soft cap of snow lying on a ledge from `x` to `x + w` at `y` (its top), `h` thick.
pub fn snow_cap(x: f32, y: f32, w: f32, h: f32, amount: f32) {
    if amount <= 0.01 || w <= 2.0 {
        return;
    }
    let h = h * amount.min(1.0);
    let r = h.min(w * 0.5);
    rrect_v(
        x - 1.0,
        y - h,
        w + 2.0,
        h + 1.0,
        r,
        alpha(SNOW_TOP, 0.95 * amount),
        alpha(SNOW_SHADE, 0.95 * amount),
    );
}

/// A shadow band falling down a wall from a ledge at `y`.
fn ledge_shadow(x: f32, y: f32, w: f32, h: f32, k: f32) {
    rect_v(
        x,
        y,
        w,
        h,
        alpha(LEDGE_SHADOW, LEDGE_SHADOW.a * k),
        alpha(LEDGE_SHADOW, 0.0),
    );
}

/// What a lit window shows of the room behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Room {
    Curtains,
    Plant,
    Lamp,
    Shelf,
    Blind,
}

fn room_of(seed: u32) -> Room {
    match hash(seed ^ 0x51ed) % 5 {
        0 => Room::Curtains,
        1 => Room::Plant,
        2 => Room::Lamp,
        3 => Room::Shelf,
        _ => Room::Blind,
    }
}

/// A sash window bay in a wall of colour `wall`: the reveal, a frame with a cross of glazing
/// bars, a hood moulding over it, a sill that sticks out. `lit` (0…1) = a warm room behind
/// it, otherwise the sky in the glass. `seed` picks what the room shows (curtains, a plant,
/// a lamp, a shelf, a half-drawn blind) and whether a flower box hangs under it.
pub fn window(r: Rect, wall: Color, l: &FacadeLight, lit: f32, seed: u32, t: f32) {
    window_ex(r, wall, l, lit, seed, t, hash01(seed ^ 0xf10) > 0.72);
}

/// [`window`] with the flower box under the sill decided by the caller.
pub fn window_ex(
    r: Rect,
    wall: Color,
    l: &FacadeLight,
    lit: f32,
    seed: u32,
    t: f32,
    with_box: bool,
) {
    let trim = tint_light(wall, 0.28);
    let deep = shade(wall, 0.5);
    let frame = mix(shade(wall, 0.42), c::WOOD_PLUM, 0.35);
    // the reveal: the wall's thickness, dark at the top and the left (light from above right)
    rect_v(
        r.x - 3.0,
        r.y - 3.0,
        r.w + 6.0,
        r.h + 6.0,
        deep,
        shade(wall, 0.7),
    );
    // the glass
    let g = Rect::new(r.x + 1.5, r.y + 1.5, r.w - 3.0, r.h - 3.0);
    let lit = (lit * (0.35 + 0.65 * l.night)).clamp(0.0, 1.0);
    if lit > 0.01 {
        let warm_hi = mix(l.sky_hi, Color::from_hex(0xffd08a), lit);
        let warm_lo = mix(l.sky_lo, Color::from_hex(0xd9824a), lit);
        rect_v(g.x, g.y, g.w, g.h, warm_hi, warm_lo);
        room_hint(g, room_of(seed), lit, seed, t);
    } else {
        rect_v(g.x, g.y, g.w, g.h, l.sky_hi, l.sky_lo);
        // a closed curtain or a blind behind dark glass, now and then
        if hash01(seed ^ 0x77) > 0.6 {
            let cc = mix(l.sky_lo, Color::from_hex(0x6a4a7a), 0.35);
            rect_v(g.x, g.y, g.w * 0.3, g.h, cc, shade(cc, 0.8));
            rect_v(
                g.right() - g.w * 0.3,
                g.y,
                g.w * 0.3,
                g.h,
                cc,
                shade(cc, 0.8),
            );
        }
    }
    // the sky's sheen across the pane (stronger on dark glass)
    let sheen = 0.04 + 0.05 * (1.0 - lit) + 0.06 * l.sun;
    quad(
        [
            vec2(g.x + g.w * 0.55, g.y),
            vec2(g.x + g.w * 0.85, g.y),
            vec2(g.x + g.w * 0.35, g.bottom()),
            vec2(g.x + g.w * 0.05, g.bottom()),
        ],
        [alpha(mix(WHITE, SUN, l.sun), sheen); 4],
    );
    // the frame: a bar down the middle and the transom across the upper third
    let bar = (r.w * 0.06).clamp(1.0, 2.5);
    draw_rectangle(g.center().x - bar * 0.5, g.y, bar, g.h, frame);
    draw_rectangle(g.x, g.y + g.h * 0.32, g.w, bar, frame);
    // the hood moulding over it: a lit top, a shadow beneath
    let hood = Rect::new(r.x - 5.0, r.y - 7.0, r.w + 10.0, 4.5);
    ledge_shadow(hood.x + 2.0, hood.bottom(), hood.w - 4.0, 4.0, 0.8);
    rect_v(
        hood.x,
        hood.y,
        hood.w,
        hood.h,
        ledge_top(trim, l),
        shade(trim, 0.72),
    );
    snow_cap(hood.x, hood.y, hood.w, (r.w * 0.14).clamp(1.5, 3.5), l.snow);
    // the sill sticks out: its top lit, its front face, a shadow under it on the wall
    let sill = Rect::new(r.x - 4.0, r.bottom() + 1.0, r.w + 8.0, 4.0);
    ledge_shadow(sill.x + 1.0, sill.bottom(), sill.w - 2.0, 6.0, 1.0);
    draw_rectangle(sill.x, sill.y, sill.w, 1.5, ledge_top(trim, l));
    rect_v(
        sill.x,
        sill.y + 1.5,
        sill.w,
        sill.h - 1.5,
        shade(trim, 0.85),
        shade(trim, 0.6),
    );
    // a flower box under some sills (geraniums, or bare twigs in the snow)
    if with_box {
        flower_box(
            Rect::new(r.x - 1.0, sill.bottom() - 0.5, r.w + 2.0, 4.0),
            l,
            seed,
        );
    } else {
        snow_cap(sill.x, sill.y, sill.w, (r.w * 0.12).clamp(1.5, 3.0), l.snow);
    }
}

/// The room behind lit glass, as silhouettes in the warm light.
fn room_hint(g: Rect, room: Room, lit: f32, seed: u32, t: f32) {
    let sil = Color::new(0.24, 0.12, 0.2, 0.55 * lit);
    let drape = mix(
        Color::from_hex([0xb86b7f, 0x7b4f8e, 0x3f8a8c, 0xc9a05a][(seed % 4) as usize]),
        Color::from_hex(0xffd08a),
        0.25,
    );
    match room {
        Room::Curtains => {
            // two drapes tied back: wide at the bottom, narrow at the tie
            let d = alpha(drape, 0.85 * lit);
            let dd = alpha(shade(drape, 0.75), 0.85 * lit);
            for (x0, s) in [(g.x, 1.0f32), (g.right(), -1.0)] {
                quad(
                    [
                        vec2(x0, g.y),
                        vec2(x0 + s * g.w * 0.3, g.y),
                        vec2(x0 + s * g.w * 0.12, g.y + g.h * 0.6),
                        vec2(x0, g.y + g.h * 0.6),
                    ],
                    [d, d, dd, dd],
                );
                quad(
                    [
                        vec2(x0, g.y + g.h * 0.6),
                        vec2(x0 + s * g.w * 0.12, g.y + g.h * 0.6),
                        vec2(x0 + s * g.w * 0.24, g.bottom()),
                        vec2(x0, g.bottom()),
                    ],
                    [dd, dd, d, d],
                );
            }
        }
        Room::Plant => {
            // a pot plant on the inner sill, its leaves dark against the room
            let px = g.x + g.w * (0.25 + 0.5 * hash01(seed ^ 0x3));
            let by = g.bottom() - 1.0;
            rect_v(px - 3.0, by - 5.0, 6.0, 5.0, sil, sil);
            for k in 0..5 {
                let a = -2.6 + k as f32 * 0.55 + 0.05 * (t * 0.8 + k as f32).sin();
                let len = g.h * (0.22 + 0.08 * hash01(seed + k));
                let tip = vec2(px + a.cos() * len, by - 5.0 + a.sin() * len);
                capsule(vec2(px, by - 5.0), tip, 1.6, sil);
            }
        }
        Room::Lamp => {
            // a standing lamp with its shade: the brightest spot of the pane
            let lx = g.x + g.w * (0.2 + 0.6 * hash01(seed ^ 0x9));
            let ty = g.y + g.h * 0.35;
            glow(
                lx,
                ty,
                g.w * 0.55,
                alpha(Color::from_hex(0xfff1d6), 0.55 * lit),
            );
            draw_line(lx, ty + 3.0, lx, g.bottom(), 1.0, sil);
            quad(
                [
                    vec2(lx - 2.5, ty - 3.0),
                    vec2(lx + 2.5, ty - 3.0),
                    vec2(lx + 4.5, ty + 3.0),
                    vec2(lx - 4.5, ty + 3.0),
                ],
                [alpha(Color::from_hex(0xfff6e0), lit); 4],
            );
        }
        Room::Shelf => {
            // a bookshelf against the back wall, books in a row
            let sy = g.y + g.h * 0.55;
            draw_rectangle(g.x, sy, g.w, 1.2, sil);
            let mut x = g.x + 1.0;
            let mut k = 0;
            while x < g.right() - 2.0 {
                let h = 3.0 + 3.0 * hash01(seed + k);
                draw_rectangle(x, sy - h, 1.6, h, sil);
                x += 2.4;
                k += 1;
            }
            // a ceiling lamp's warm spot
            glow(
                g.center().x,
                g.y + 2.0,
                g.w * 0.5,
                alpha(Color::from_hex(0xfff1d6), 0.35 * lit),
            );
        }
        Room::Blind => {
            // a roller blind half down
            let b = alpha(mix(drape, Color::from_hex(0xf3e6d0), 0.6), 0.8 * lit);
            let k = 0.25 + 0.3 * hash01(seed ^ 0x21);
            rect_v(g.x, g.y, g.w, g.h * k, b, shade(b, 0.88));
            draw_rectangle(g.x, g.y + g.h * k - 1.0, g.w, 1.2, alpha(sil, 0.8 * lit));
        }
    }
}

/// A flower box hanging under a sill: geraniums (bare twigs and a snow cap in winter).
fn flower_box(r: Rect, l: &FacadeLight, seed: u32) {
    let pot = mix(c::POT, l.key, 0.3);
    rect_v(r.x, r.y, r.w, r.h, pot, shade(pot, 0.7));
    if l.snow > 0.3 {
        for k in 0..4 {
            let x = r.x + 2.0 + k as f32 * (r.w - 4.0) / 3.0;
            draw_line(x, r.y, x + 1.0, r.y - 4.0, 0.8, shade(pot, 0.6));
        }
        snow_cap(r.x, r.y, r.w, 2.5, l.snow);
        return;
    }
    let n = ((r.w / 5.0) as u32).max(3);
    let red = mix(
        Color::from_hex([0xd9485a, 0xe86a8a, 0xf0a04a][(seed % 3) as usize]),
        l.key,
        0.2,
    );
    let leaf = mix(c::LEAF_DARK, l.key, 0.25);
    for k in 0..n {
        let x = r.x + 1.5 + k as f32 * (r.w - 3.0) / (n - 1) as f32;
        ellipse(x, r.y - 1.0, 2.6, 2.0, leaf);
        if hash01(seed + k * 7) > 0.35 {
            ellipse(x + 0.5, r.y - 2.6, 1.8, 1.6, red);
        }
    }
}

/// A cornice along the top of a wall at `y` (its bottom), `w` wide: a lit cap, a cove, a row
/// of dentils and the shadow it throws down the wall. `depth` = how far it sticks out (px).
pub fn cornice(x: f32, y: f32, w: f32, wall: Color, l: &FacadeLight, depth: f32) {
    let trim = tint_light(wall, 0.22);
    ledge_shadow(x, y, w, depth * 2.2, 1.0);
    // dentils
    let dy = y - depth * 0.55;
    draw_rectangle(
        x - depth * 0.3,
        dy,
        w + depth * 0.6,
        depth * 0.55,
        shade(trim, 0.68),
    );
    let step = (depth * 0.9).max(4.0);
    let mut dx = x + step * 0.25;
    while dx < x + w - 2.0 {
        draw_rectangle(dx, dy, step * 0.5, depth * 0.45, shade(trim, 0.88));
        dx += step;
    }
    // the cove and the cap
    rect_v(
        x - depth * 0.7,
        dy - depth * 0.5,
        w + depth * 1.4,
        depth * 0.5,
        shade(trim, 0.6),
        shade(trim, 0.8),
    );
    rect_v(
        x - depth,
        dy - depth * 0.85,
        w + depth * 2.0,
        depth * 0.38,
        ledge_top(trim, l),
        shade(trim, 0.78),
    );
    snow_cap(x - depth, dy - depth * 0.85, w + depth * 2.0, 4.5, l.snow);
}

/// A thin string course between two floors at `y`.
pub fn string_course(x: f32, y: f32, w: f32, wall: Color, l: &FacadeLight) {
    let trim = tint_light(wall, 0.18);
    ledge_shadow(x, y + 3.0, w, 4.0, 0.7);
    rect_v(x, y, w, 3.0, ledge_top(trim, l), shade(trim, 0.7));
    snow_cap(x, y, w, 2.5, l.snow * 0.8);
}

/// A drainpipe down a wall at `x` from the gutter (`top`) to the pavement (`bottom`): a
/// round pipe (lit on its left), brackets, a hopper head and a shoe at the foot. `wet` adds a
/// glistening streak.
pub fn drainpipe(x: f32, top: f32, bottom: f32, l: &FacadeLight, wet: f32) {
    let metal = mix(Color::from_hex(0x5a5878), l.key, 0.3);
    let hi = mix(tint_light(metal, 0.35), SUN, 0.4 * l.sun);
    // its soft shadow on the wall
    rect_h(
        x + 2.5,
        top,
        3.0,
        bottom - top,
        alpha(LEDGE_SHADOW, 0.3),
        alpha(LEDGE_SHADOW, 0.0),
    );
    rect_h(x - 2.5, top, 5.0, bottom - top, hi, shade(metal, 0.7));
    // the hopper head under the gutter
    quad(
        [
            vec2(x - 6.0, top - 6.0),
            vec2(x + 6.0, top - 6.0),
            vec2(x + 3.0, top + 2.0),
            vec2(x - 3.0, top + 2.0),
        ],
        [hi, hi, shade(metal, 0.75), shade(metal, 0.75)],
    );
    let mut y = top + 30.0;
    while y < bottom - 10.0 {
        draw_rectangle(x - 3.5, y, 7.0, 2.0, shade(metal, 0.6));
        y += 46.0;
    }
    // the shoe
    quad(
        [
            vec2(x - 2.5, bottom - 8.0),
            vec2(x + 2.5, bottom - 8.0),
            vec2(x + 7.0, bottom),
            vec2(x - 2.5, bottom),
        ],
        [
            shade(metal, 0.85),
            shade(metal, 0.85),
            shade(metal, 0.6),
            shade(metal, 0.6),
        ],
    );
    if wet > 0.05 {
        draw_line(
            x - 1.2,
            top + 4.0,
            x - 1.2,
            bottom - 4.0,
            0.8,
            alpha(WHITE, 0.35 * wet),
        );
    }
}

/// A small balcony on a wall: the slab (lit top, its shadow below), an iron railing, a pot.
/// `x`, `w` = the slab, `y` = its top.
pub fn balcony(x: f32, y: f32, w: f32, wall: Color, l: &FacadeLight, seed: u32) {
    let stone = tint_light(wall, 0.15);
    let iron = mix(Color::from_hex(0x2c2a3e), l.key, 0.25);
    ledge_shadow(x + 2.0, y + 5.0, w - 4.0, 12.0, 1.0);
    draw_rectangle(x, y, w, 1.5, ledge_top(stone, l));
    rect_v(x, y + 1.5, w, 4.0, shade(stone, 0.82), shade(stone, 0.55));
    // the railing: a top rail, balusters, a bottom rail
    let rh = 18.0;
    draw_rectangle(x + 1.0, y - rh, w - 2.0, 1.8, iron);
    draw_rectangle(x + 1.0, y - 3.0, w - 2.0, 1.2, iron);
    let mut bx = x + 3.0;
    while bx < x + w - 2.0 {
        draw_rectangle(bx, y - rh, 1.0, rh, alpha(iron, 0.9));
        bx += 4.0;
    }
    // a pot with something green (or a small spruce in the snow)
    if hash01(seed ^ 0xba1) > 0.4 {
        let px = x + 6.0 + hash01(seed) * (w - 14.0);
        let pot = mix(c::POT, l.key, 0.3);
        rect_v(px - 3.0, y - 6.0, 6.0, 6.0, pot, shade(pot, 0.7));
        let leaf = mix(c::LEAF, l.key, 0.35);
        ellipse(px, y - 9.0, 5.0, 4.0, leaf);
        ellipse(px - 2.0, y - 12.0, 3.0, 3.0, shade(leaf, 1.1));
    }
    snow_cap(x + 1.0, y - rh, w - 2.0, 2.0, l.snow * 0.8);
    snow_cap(x, y, w, 3.5, l.snow);
}

/// The Czech shops on the ground floors (in-world lettering, like the station's name).
pub const SHOP_NAMES: [&str; 12] = [
    "PEKAŘSTVÍ",
    "POTRAVINY",
    "TRAFIKA",
    "KADEŘNICTVÍ",
    "LÉKÁRNA",
    "ANTIKVARIÁT",
    "ZELENINA",
    "ČISTÍRNA",
    "KNIHY",
    "HODINÁŘSTVÍ",
    "VINÁRNA",
    "OPRAVNA OBUVI",
];

/// A small shop on a ground floor: a fascia with its name, a display window (dark, or lit
/// for the early ones — `open` 0…1), a glazed door, maybe a striped awning. `x`, `w` = the
/// shop front, `bottom` = the pavement, `h` = from the pavement to the fascia's top.
pub fn shop_front(x: f32, w: f32, bottom: f32, h: f32, l: &FacadeLight, seed: u32, open: f32) {
    let top = bottom - h;
    let paint = mix(
        Color::from_hex(
            [0x3f5a7a, 0x5a3f6a, 0x2f6a5a, 0x7a4a3f, 0x3a3a5a][(hash(seed) % 5) as usize],
        ),
        l.key,
        0.3,
    );
    // the fascia board with its name
    let fh = (h * 0.16).clamp(10.0, 16.0);
    rect_v(x, top, w, fh, tint_light(paint, 0.1), shade(paint, 0.8));
    draw_rectangle(x, top, w, 1.2, ledge_top(tint_light(paint, 0.3), l));
    let name = SHOP_NAMES[(hash(seed ^ 0x5a0) % SHOP_NAMES.len() as u32) as usize];
    let size = (fh * 0.62)
        .min(w / (name.chars().count() as f32 * 0.72))
        .max(5.0);
    let gold = mix(Color::from_hex(0xf3dca0), SUN, 0.3 * l.sun);
    world_text(
        name,
        vec2(x + w / 2.0, top + fh * 0.5 + size * 0.36),
        size,
        gold,
        true,
    );
    snow_cap(x, top, w, 3.0, l.snow);
    // the shop's wooden front
    let body_top = top + fh;
    rect_v(
        x,
        body_top,
        w,
        bottom - body_top,
        shade(paint, 0.85),
        shade(paint, 0.6),
    );
    let door_w = (w * 0.24).clamp(16.0, 26.0);
    let win = Rect::new(
        x + 4.0,
        body_top + 5.0,
        w - door_w - 12.0,
        bottom - body_top - 16.0,
    );
    let door = Rect::new(
        win.right() + 4.0,
        body_top + 4.0,
        door_w,
        bottom - body_top - 4.0,
    );
    let open = (open * (0.4 + 0.6 * l.night)).clamp(0.0, 1.0);
    for g in [
        win,
        Rect::new(door.x + 3.0, door.y + 3.0, door.w - 6.0, door.h * 0.55),
    ] {
        if open > 0.01 {
            rect_v(
                g.x,
                g.y,
                g.w,
                g.h,
                mix(l.sky_hi, Color::from_hex(0xffe2b0), open),
                mix(l.sky_lo, Color::from_hex(0xe0a060), open),
            );
        } else {
            rect_v(g.x, g.y, g.w, g.h, l.sky_hi, l.sky_lo);
        }
        quad(
            [
                vec2(g.x + g.w * 0.5, g.y),
                vec2(g.x + g.w * 0.75, g.y),
                vec2(g.x + g.w * 0.4, g.bottom()),
                vec2(g.x + g.w * 0.15, g.bottom()),
            ],
            [alpha(WHITE, 0.08); 4],
        );
    }
    // wares in the display window: a row of shapes on a shelf
    let sil = if open > 0.01 {
        Color::new(0.35, 0.18, 0.2, 0.55)
    } else {
        alpha(shade(paint, 0.5), 0.8)
    };
    let sy = win.y + win.h * 0.62;
    draw_rectangle(win.x, sy, win.w, 1.2, sil);
    let mut wx = win.x + 3.0;
    let mut k = 0u32;
    while wx < win.right() - 5.0 {
        let s = 2.5 + 2.5 * hash01(seed + k * 13);
        ellipse(wx + s, sy - s * 0.8, s, s * 0.8, sil);
        wx += s * 2.0 + 2.0;
        k += 1;
    }
    // the stall riser under the window
    rect_v(
        x + 3.0,
        win.bottom() + 1.0,
        win.w + 2.0,
        bottom - win.bottom() - 1.0,
        shade(paint, 0.7),
        shade(paint, 0.5),
    );
    // a striped awning on some (rolled out over the window)
    if hash01(seed ^ 0xa3) > 0.55 {
        let a0 = body_top + 1.0;
        let reach = 9.0;
        let stripes = ((win.w + 8.0) / 8.0) as u32;
        let cols = [
            mix(
                Color::from_hex([0xd9485a, 0x3f8a8c, 0x6366f1][(seed % 3) as usize]),
                l.key,
                0.25,
            ),
            mix(Color::from_hex(0xf3e6d0), l.key, 0.25),
        ];
        for s in 0..stripes {
            let sx = win.x - 4.0 + s as f32 * 8.0;
            let col = cols[(s % 2) as usize];
            quad(
                [
                    vec2(sx, a0),
                    vec2(sx + 8.0, a0),
                    vec2(sx + 8.0, a0 + reach),
                    vec2(sx, a0 + reach),
                ],
                [col, col, shade(col, 0.8), shade(col, 0.8)],
            );
            ellipse(sx + 4.0, a0 + reach, 4.0, 2.0, shade(col, 0.8));
        }
        snow_cap(win.x - 4.0, a0, stripes as f32 * 8.0, 3.0, l.snow);
    }
    // a light over the door when it's open
    if open > 0.2 {
        glow(
            door.center().x,
            door.y - 2.0,
            18.0,
            alpha(c::AMBER, 0.4 * open),
        );
    }
}

/// The reflection of a light (a window, a lamp, a sign) in wet cobbles: a column of soft
/// horizontal streaks under `x` that breaks up downwards and shimmers with `t`.
/// `y` = where the pavement starts under it, `len` = how far down it reaches.
pub fn wet_reflection(x: f32, w: f32, y: f32, len: f32, col: Color, strength: f32, t: f32) {
    if strength <= 0.01 {
        return;
    }
    let n = 7;
    for i in 0..n {
        let k = i as f32 / n as f32;
        let sy = y + k * len;
        let jit = (t * 1.7 + i as f32 * 1.3 + x * 0.01).sin() * w * 0.08;
        let ww = w * (1.0 - 0.45 * k);
        let a = strength * (1.0 - k) * (0.55 + 0.45 * hash01(i as u32 + x as i32 as u32));
        let h = len / n as f32 * 0.55;
        rect_h(
            x - ww * 0.5 + jit,
            sy,
            ww * 0.5,
            h,
            alpha(col, 0.0),
            alpha(col, a),
        );
        rect_h(x + jit, sy, ww * 0.5, h, alpha(col, a), alpha(col, 0.0));
    }
}

/// A manhole cover in the road at `(x, y)` with steam curling up from it (`strength` 0…1).
pub fn manhole_steam(x: f32, y: f32, t: f32, strength: f32, key: Color) {
    let iron = mix(Color::from_hex(0x2a2638), key, 0.15);
    ellipse(x, y, 16.0, 4.0, shade(iron, 0.8));
    ellipse(x, y - 0.5, 13.0, 3.0, iron);
    for k in 0..3 {
        draw_line(
            x - 9.0 + k as f32 * 9.0,
            y - 2.0,
            x - 7.0 + k as f32 * 9.0,
            y + 1.5,
            0.8,
            shade(iron, 1.4),
        );
    }
    steam_puffs(x, y - 4.0, t, strength, key);
}

/// Steam rising from `(x, y)`: soft puffs that swell, drift and fade (`strength` 0…1).
pub fn steam_puffs(x: f32, y: f32, t: f32, strength: f32, key: Color) {
    if strength <= 0.01 {
        return;
    }
    // puffs rise, swell, drift and fade; each loops on its own phase
    let steam = mix(Color::from_hex(0xd8d0f0), key, 0.2);
    for i in 0..7u32 {
        let ph = (t * 0.22 + hash01(i * 17 + 3)) % 1.0;
        let rise = ph * 70.0;
        let drift = (t * 0.6 + i as f32).sin() * 6.0 + ph * 10.0;
        let r = 6.0 + ph * 16.0;
        let a = strength * 0.34 * (1.0 - ph) * (ph * 6.0).min(1.0);
        ellipse(x + drift, y - rise, r, r * 0.7, alpha(steam, a));
    }
}

/// The tram's overhead wire across `[x0, x1]`: a contact wire at `y` sagging between poles
/// every `span`, the messenger wire above it with droppers, and the span wires up to `anchor_y`.
pub fn tram_wire(x0: f32, x1: f32, y: f32, span: f32, anchor_y: f32, l: &FacadeLight) {
    let col = alpha(mix(Color::from_hex(0x1e1a30), l.key, 0.2), 0.85);
    let mut sx = (x0 / span).floor() * span;
    while sx < x1 {
        let mut prev = vec2(sx, y);
        let mut prev_m = vec2(sx, y - 10.0);
        for k in 1..=8 {
            let u = k as f32 / 8.0;
            let sag = 4.0 * (u * (1.0 - u)) * 6.0;
            let p = vec2(sx + u * span, y + sag * 0.4);
            let m = vec2(sx + u * span, y - 10.0 + sag);
            draw_line(prev.x, prev.y, p.x, p.y, 1.1, col);
            draw_line(prev_m.x, prev_m.y, m.x, m.y, 0.8, alpha(col, 0.6));
            if k % 2 == 0 && k < 8 {
                draw_line(m.x, m.y, p.x, p.y, 0.6, alpha(col, 0.5));
            }
            prev = p;
            prev_m = m;
        }
        // the span wire up to the house walls at the pole
        draw_line(sx, y - 10.0, sx - 30.0, anchor_y, 0.7, alpha(col, 0.35));
        draw_line(sx, y - 10.0, sx + 30.0, anchor_y, 0.7, alpha(col, 0.35));
        draw_circle(sx, y - 10.0, 1.4, col);
        sx += span;
    }
}

/// A delivery drone crossing the sky now and then (every `every` s, `seed` shifts the
/// schedule): a small body, two rotors, a parcel, a blinking light. Draws nothing between
/// passes. `x0`, `x1` = the stretch it crosses, `y` = its height.
pub fn drone_pass(x0: f32, x1: f32, y: f32, t: f32, every: f32, seed: u32) {
    let phase = (t + hash01(seed) * every) % every;
    let cross = 14.0;
    if phase > cross {
        return;
    }
    let u = phase / cross;
    let x = x0 + (x1 - x0) * u;
    let y = y + (t * 1.3).sin() * 3.0 + hash01(seed ^ 9) * 20.0;
    let body = Color::from_hex(0x3a3452);
    rrect_v(
        x - 7.0,
        y - 2.5,
        14.0,
        5.0,
        2.0,
        tint_light(body, 0.2),
        body,
    );
    for s in [-1.0f32, 1.0] {
        draw_line(x + s * 5.0, y - 2.0, x + s * 9.0, y - 5.0, 1.0, body);
        let spin = (t * 40.0 + s).sin().abs();
        ellipse(
            x + s * 9.0,
            y - 5.5,
            5.0 * (0.4 + 0.6 * spin),
            0.9,
            alpha(c::LAVENDER_RIM, 0.55),
        );
    }
    draw_line(x, y + 2.5, x, y + 7.0, 0.8, body);
    rect_v(
        x - 3.5,
        y + 7.0,
        7.0,
        6.0,
        Color::from_hex(0xc9a070),
        Color::from_hex(0x9a7048),
    );
    let blink = if (t * 2.2).fract() < 0.18 { 1.0 } else { 0.25 };
    glow(x - 7.0, y, 6.0, alpha(c::ROSE, 0.8 * blink));
    glow(x + 7.0, y, 6.0, alpha(c::INDIGO_GLOW, 0.6));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_seed_picks_a_room() {
        // all five room kinds come up over a street's worth of windows
        let mut seen = std::collections::HashSet::new();
        for s in 0..200 {
            seen.insert(format!("{:?}", room_of(s)));
        }
        assert_eq!(seen.len(), 5);
    }
}
