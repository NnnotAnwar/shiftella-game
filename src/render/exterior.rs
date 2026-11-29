//! The café seen from outside, side-on — the endings' epilogues (0.3.3).
//!
//! * **From the platform** ([`Shot::Platform`], «Light in the Window»): the next evening across
//!   the tracks. A train glides out of the foreground and behind it the café is at work: the
//!   sign lit, guests at the tables, Karolina taking an order at the window table, grandma's
//!   lamp burning beside her.
//! * **Through the train window** ([`Shot::TrainWindow`], «Last Train»): the 06:12 pulls out
//!   and the café slides past — the installers swapping Café Nocturne for NONSTOP 24 and Mr
//!   Šindelář carrying the lamp out of the door ([`Facade::Changing`], signed this morning),
//!   the cold NONSTOP 24 shop with no lamp ([`Facade::Nonstop`], signed earlier), or the dark,
//!   closed café ([`Facade::Closed`]).
//!
//! One strip in its own units ([`VIEW_H`] tall, like [`super::dawn`]); the café's left end is
//! its door, then grandma's window (the lamp), the middle window, the sign's post and the bar
//! window — the same order as the top-down café. Built from the game's own pieces: the
//! person rig, the furniture sprites (the floor lamp, round tables, chairs), the holo and
//! NONSTOP signs, the promo screen. Stateless: the picture is a function of the
//! [`ExteriorFrame`].

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::furniture::{FurnitureState, draw_furniture};
use super::look::{Facing, PersonLook, PersonPose, Pose, TopStyle};
use super::outside::{
    NONSTOP_CYAN, NONSTOP_WHITE, Weather as Rain, draw_ad_screen, draw_holo_sign,
    draw_nonstop_sign, world_text,
};
use super::person::{draw_person, sit_anchor};
use super::season::Snowfall;

/// The strip's height in its own units (a person is ~83 tall).
pub const VIEW_H: f32 = 430.0;
/// The pavement in front of the café (feet outside).
pub const GROUND_Y: f32 = 364.0;
/// The café's floor behind the windows (feet inside; the sill hides them).
const FLOOR_Y: f32 = 338.0;
/// The roof line of the café's house.
const ROOF_Y: f32 = 44.0;
/// The cornice between the flats upstairs and the café.
const CORNICE_Y: f32 = 182.0;
/// The shop windows' glass.
const WIN_TOP: f32 = 200.0;
const WIN_BOTTOM: f32 = 320.0;
/// The house: from the door's side to the bar's.
const HOUSE_X0: f32 = -170.0;
const HOUSE_X1: f32 = 880.0;
/// The three shop windows (x0, x1): grandma's (the lamp), the middle one, the bar's.
const WINDOWS: [(f32, f32); 3] = [(20.0, 230.0), (290.0, 490.0), (630.0, 840.0)];
/// The door (x0, x1).
const DOOR: (f32, f32) = (-120.0, -50.0);
/// The sign's post on the pavement, between the middle and the bar window.
pub const SIGN_X: f32 = 560.0;
/// Grandma's lamp in her window (its centre x).
pub const LAMP_X: f32 = 180.0;
/// The installers' van, left of the door.
const VAN_X: f32 = -470.0;

/// What the café's front looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facade {
    /// Café Nocturne at work: the holo sign, warm windows, grandma's lamp.
    Nocturne,
    /// The morning after the last-morning signature: the installers at the sign, Šindelář
    /// carrying the lamp out of the door to the van.
    Changing,
    /// NONSTOP 24: the LED sign, the promo screen in grandma's window, cold empty shelves.
    Nonstop,
    /// Closed for good: the sign dark, the chairs up on the tables, a note on the door.
    Closed,
}

/// Which shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    /// From the platform across the tracks (the camera stands on the near platform).
    Platform,
    /// From inside the train: the window frame around the view, the near platform rushing.
    TrainWindow,
}

/// One frame of the shot.
#[derive(Debug, Clone, Copy)]
pub struct ExteriorFrame {
    pub shot: Shot,
    pub facade: Facade,
    /// Seconds since the cut (animation).
    pub t: f32,
    /// The view's centre along the street (strip units; the café spans about −170…880).
    pub look_at: f32,
    /// 0 = deep night … 1 = full morning.
    pub light: f32,
    /// Guests inside (0…5; the platform shot).
    pub guests: usize,
    /// Seconds since a train began to glide out of the platform shot's foreground.
    pub train: Option<f32>,
    /// 0 dry, 1 rain, 2 downpour.
    pub rain: f32,
    /// Snowfall 0…2.
    pub snow: f32,
    /// Fog down the line, 0…1 (rises as the train leaves the town).
    pub fog: f32,
}

/// The strip rect a screen of `aspect` (w / h) shows for this frame: the whole height from
/// the platform; from the train, the window's band is the café's front.
pub fn view_rect(f: &ExteriorFrame, aspect: f32) -> Rect {
    // the platform: the sky over the roof to the near platform, the windows above the
    // narration box; the train: its window's band is the shop front and the pavement
    let (y, h) = match f.shot {
        Shot::Platform => (-140.0, 640.0),
        Shot::TrainWindow => (-5.0, 615.0),
    };
    let w = h * aspect.max(0.5);
    Rect::new(f.look_at - w / 2.0, y, w, h)
}

/// The train window's opening on screen (fractions of the screen: x, y, w, h).
pub const TRAIN_WINDOW: (f32, f32, f32, f32) = (0.06, 0.07, 0.88, 0.62);

// ───────────────────────── light ─────────────────────────

struct Sky {
    top: Color,
    mid: Color,
    horizon: Color,
    /// Light on the façades.
    key: Color,
    /// 0 night … 1 morning.
    day: f32,
}

fn sky(light: f32) -> Sky {
    let l = light.clamp(0.0, 1.0);
    Sky {
        top: mix(Color::from_hex(0x0f0c22), Color::from_hex(0x3e3b86), l),
        mid: mix(Color::from_hex(0x1f1838), Color::from_hex(0x8a7cc4), l),
        horizon: mix(Color::from_hex(0x3a2a55), Color::from_hex(0xe8b8a8), l),
        key: mix(Color::from_hex(0x3a3366), Color::from_hex(0xd8c4c8), l),
        day: l,
    }
}

/// A façade colour in this light (dark at night, greyed by the dawn).
fn lit(base: Color, sk: &Sky, k: f32) -> Color {
    mix(shade(base, 0.32 + 0.38 * sk.day + 0.12 * k), sk.key, 0.16)
}

/// x of a parallax layer (`p` = 1 moves with the café, 0 stays put, > 1 rushes past).
fn px(x: f32, look_at: f32, p: f32) -> f32 {
    x + look_at * (1.0 - p)
}

// ───────────────────────── the frame ─────────────────────────

/// Draws the shot in the current camera (`view` = [`view_rect`]). The train window's frame is
/// drawn separately over the screen ([`draw_train_window_frame`]).
pub fn draw_exterior(view: Rect, f: &ExteriorFrame) {
    let sk = sky(f.light);
    draw_sky(view, f, &sk);
    draw_far_town(view, f, &sk);
    draw_neighbours(f, &sk);
    draw_house(f, &sk);
    draw_interiors(f, &sk);
    draw_shopfront(f, &sk);
    draw_sign(f, &sk);
    draw_pavement(view, f, &sk);
    draw_outside_people(f, &sk);
    match f.shot {
        Shot::Platform => draw_tracks_and_platform(view, f, &sk),
        Shot::TrainWindow => draw_rushing_platform(view, f, &sk),
    }
    let rain = Rain {
        intensity: f.rain,
        wind: if f.shot == Shot::TrainWindow {
            0.9
        } else {
            0.12
        },
    };
    rain.draw_rain(view, f.t);
    Snowfall {
        intensity: f.snow,
        wind: if f.shot == Shot::TrainWindow {
            1.2
        } else {
            0.1
        },
    }
    .draw(view, f.t);
    if f.fog > 0.01 {
        draw_rectangle(
            view.x,
            view.y,
            view.w,
            view.h,
            alpha(mix(sk.horizon, sk.mid, 0.4), 0.85 * f.fog.min(1.0)),
        );
    }
    if f.shot == Shot::Platform {
        draw_train(view, f, &sk);
        // a soft vignette, like the walk home
        rect_v(
            view.x,
            view.y,
            view.w,
            60.0,
            Color::new(0.05, 0.03, 0.12, 0.45),
            Color::new(0.05, 0.03, 0.12, 0.0),
        );
    }
}

fn draw_sky(view: Rect, _f: &ExteriorFrame, sk: &Sky) {
    let mid = 170.0;
    rect_v(view.x, view.y, view.w, mid - view.y, sk.top, sk.mid);
    rect_v(view.x, mid, view.w, 200.0, sk.mid, sk.horizon);
    // a few stars at night
    if sk.day < 0.4 {
        for i in 0..40u32 {
            let x = view.x + hash01(i * 7 + 1) * view.w;
            let y = view.y + hash01(i * 13 + 5) * 150.0;
            let tw = 0.5 + 0.5 * ((i as f32) * 1.7).sin();
            draw_circle(
                x,
                y,
                0.8 + hash01(i) * 0.7,
                alpha(WHITE, (0.5 - sk.day) * 0.8 * tw),
            );
        }
    }
}

/// The town far behind (towers, the TV tower, roofs), slow parallax.
fn draw_far_town(view: Rect, f: &ExteriorFrame, sk: &Sky) {
    let col = mix(sk.mid, sk.top, 0.35);
    let base = 250.0;
    let mut x = (view.x / 70.0).floor() * 70.0 - 140.0;
    while x < view.right() + 140.0 {
        let k = hash01((x / 70.0) as i32 as u32 ^ 0x9e37);
        let h = 40.0 + k * 70.0;
        let wx = px(x, f.look_at, 0.25);
        if wx > view.x - 100.0 && wx < view.right() + 100.0 {
            draw_rectangle(wx, base - h, 64.0, h + 200.0, col);
            // a lit window here and there
            if k > 0.6 && sk.day < 0.5 {
                draw_rectangle(wx + 20.0, base - h + 14.0, 6.0, 8.0, alpha(c::AMBER, 0.5));
            }
        }
        x += 70.0;
    }
    // the TV tower and two church towers
    let tv = px(900.0, f.look_at, 0.25);
    draw_rectangle(tv - 5.0, 70.0, 10.0, 200.0, col);
    draw_rectangle(tv - 14.0, 96.0, 28.0, 18.0, col);
    draw_circle(tv, 68.0, 2.5, alpha(c::ROSE, 0.7 + 0.3 * (f.t * 2.0).sin()));
    for (i, cx) in [-260.0f32, -200.0].iter().enumerate() {
        let x = px(*cx, f.look_at, 0.25);
        draw_rectangle(x - 12.0, 120.0, 24.0, 140.0, col);
        draw_triangle(
            vec2(x - 14.0, 120.0),
            vec2(x + 14.0, 120.0),
            vec2(x, 84.0 - i as f32 * 4.0),
            col,
        );
    }
}

/// The houses either side of the café and the station hall past the bar's end.
fn draw_neighbours(_f: &ExteriorFrame, sk: &Sky) {
    // houses down the street (the door's side)
    let mut x = HOUSE_X0 - 40.0;
    let mut i = 0u32;
    while x > -1900.0 {
        let w = 230.0 + hash01(i * 3 + 1) * 120.0;
        let h = 220.0 + hash01(i * 5 + 2) * 100.0;
        let top = GROUND_Y - h;
        let base = [0x6a5a8a, 0x5a6a8a, 0x7a5a6a, 0x5a5a72][i as usize % 4];
        let wall = lit(Color::from_hex(base), sk, 0.6);
        rect_v(x - w, top, w, h, wall, shade(wall, 0.8));
        draw_rectangle(x - w - 4.0, top - 8.0, w + 8.0, 9.0, lit(c::WALL_CAP, sk, 1.0));
        for r in 0..3 {
            for j in 0..((w / 70.0) as i32) {
                let wx = x - w + 22.0 + j as f32 * 70.0;
                let wy = top + 26.0 + r as f32 * 66.0;
                if wy + 40.0 > GROUND_Y - 10.0 {
                    continue;
                }
                let on = hash01(i * 31 + r * 7 + j as u32) > 0.82 && sk.day < 0.6;
                let glass = if on {
                    mix(c::AMBER, c::AMBER_DEEP, 0.4)
                } else {
                    mix(sk.mid, sk.top, 0.5)
                };
                draw_rectangle(wx, wy, 26.0, 38.0, glass);
            }
        }
        x -= w + 12.0;
        i += 1;
    }
    // the station hall past the bar's end: a glass roof on iron arches, the clock
    let sx = HOUSE_X1 + 60.0;
    let iron = lit(Color::from_hex(0x4a4566), sk, 0.8);
    for k in 0..6 {
        let x0 = sx + k as f32 * 190.0;
        draw_rectangle(x0, 120.0, 8.0, GROUND_Y - 120.0, iron);
        arc(
            vec2(x0 + 95.0, 160.0),
            95.0,
            50.0,
            std::f32::consts::PI,
            std::f32::consts::TAU,
            5.0,
            iron,
        );
    }
    draw_rectangle(
        sx,
        110.0,
        6.0 * 190.0,
        10.0,
        lit(Color::from_hex(0x3a3550), sk, 1.0),
    );
    let glass = alpha(mix(sk.horizon, c::INDIGO_SOFT, 0.3), 0.18);
    draw_rectangle(sx, 120.0, 6.0 * 190.0, 110.0, glass);
    // the clock over the hall
    let cc = vec2(sx + 300.0, 150.0);
    draw_circle(cc.x, cc.y, 18.0, lit(Color::from_hex(0xf3e6d0), sk, 1.4));
    draw_circle_lines(cc.x, cc.y, 18.0, 2.0, iron);
    let (h, m) = if sk.day > 0.15 { (6.0, 12.0) } else { (22.0, 10.0) };
    let ha = (h / 12.0 + m / 720.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let ma = m / 60.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    draw_line(cc.x, cc.y, cc.x + ha.cos() * 9.0, cc.y + ha.sin() * 9.0, 2.0, iron);
    draw_line(cc.x, cc.y, cc.x + ma.cos() * 14.0, cc.y + ma.sin() * 14.0, 1.5, iron);
    world_text(
        "Praha-Holešovice",
        vec2(sx + 300.0, 196.0),
        13.0,
        lit(Color::from_hex(0xeef0ff), sk, 1.2),
        true,
    );
}

/// The café's house: the flats upstairs, the roof, the cornice, the wall of the shop.
fn draw_house(f: &ExteriorFrame, sk: &Sky) {
    let w = HOUSE_X1 - HOUSE_X0;
    let wall = lit(c::WALL_PLASTER_TOP, sk, 1.0);
    rect_v(
        HOUSE_X0,
        ROOF_Y,
        w,
        GROUND_Y - ROOF_Y,
        wall,
        lit(c::WALL_PLASTER_BOTTOM, sk, 0.9),
    );
    // the roof and its gutter
    rect_v(
        HOUSE_X0 - 10.0,
        ROOF_Y - 26.0,
        w + 20.0,
        26.0,
        lit(Color::from_hex(0x5a3a4e), sk, 0.8),
        lit(Color::from_hex(0x3a2a40), sk, 0.8),
    );
    draw_rectangle(
        HOUSE_X0 - 12.0,
        ROOF_Y - 2.0,
        w + 24.0,
        5.0,
        lit(c::WALL_CAP_EDGE, sk, 1.0),
    );
    // the flats upstairs: dark windows, one lit (somebody up late)
    for i in 0..7 {
        let wx = HOUSE_X0 + 50.0 + i as f32 * 148.0;
        let lit_up = i == 4 && sk.day < 0.5;
        let glass = if lit_up {
            mix(c::AMBER, c::AMBER_DEEP, 0.5)
        } else {
            mix(sk.mid, sk.top, 0.55)
        };
        draw_rectangle(wx - 4.0, 74.0, 52.0, 82.0, lit(c::WOOD_PLUM, sk, 1.0));
        rect_v(wx, 78.0, 44.0, 74.0, glass, shade(glass, 0.8));
        draw_line(wx + 22.0, 78.0, wx + 22.0, 152.0, 2.0, lit(c::WOOD_PLUM, sk, 1.0));
        draw_rectangle(wx - 8.0, 156.0, 60.0, 5.0, lit(c::WALL_TRIM, sk, 0.8));
        if lit_up {
            glow(wx + 22.0, 115.0, 40.0, alpha(c::AMBER, 0.25));
        }
    }
    // the cornice over the café
    rect_v(
        HOUSE_X0 - 6.0,
        CORNICE_Y,
        w + 12.0,
        12.0,
        lit(c::WALL_CAP_EDGE, sk, 1.2),
        lit(c::WALL_CAP, sk, 1.0),
    );
    // the plinth along the pavement
    rect_v(
        HOUSE_X0,
        WIN_BOTTOM + 14.0,
        w,
        GROUND_Y - WIN_BOTTOM - 14.0,
        lit(c::WAINSCOT_TOP, sk, 1.0),
        lit(c::WAINSCOT_BOTTOM, sk, 1.0),
    );
    let _ = f;
}

/// How the café looks inside, behind its windows.
fn interior_light(f: &ExteriorFrame) -> (Color, Color) {
    match f.facade {
        Facade::Nocturne => (Color::from_hex(0xd9a070), Color::from_hex(0x8a5a48)),
        Facade::Changing | Facade::Closed => {
            let k = f.light.clamp(0.0, 1.0);
            (
                mix(Color::from_hex(0x2a2238), Color::from_hex(0x6a6078), k),
                mix(Color::from_hex(0x1a1426), Color::from_hex(0x3e3650), k),
            )
        }
        Facade::Nonstop => (Color::from_hex(0xdff4ff), Color::from_hex(0x9ab8c8)),
    }
}

/// The rooms behind the glass: the back wall, the pendant lamps, the tables and who is there.
fn draw_interiors(f: &ExteriorFrame, _sk: &Sky) {
    let (top, bottom) = interior_light(f);
    for (i, (x0, x1)) in WINDOWS.iter().enumerate() {
        let w = x1 - x0;
        rect_v(*x0, WIN_TOP, w, WIN_BOTTOM - WIN_TOP + 20.0, top, bottom);
        // the wainscot inside
        rect_v(
            *x0,
            296.0,
            w,
            40.0,
            shade(bottom, 0.8),
            shade(bottom, 0.65),
        );
        match f.facade {
            Facade::Nocturne => {
                // pendant lamps
                for k in 0..2 {
                    let lx = x0 + w * (0.3 + 0.4 * k as f32);
                    draw_line(lx, WIN_TOP, lx, 222.0, 1.2, Color::from_hex(0x2a2433));
                    glow(lx, 228.0, 46.0, alpha(c::AMBER, 0.35));
                    ellipse_v(
                        lx,
                        226.0,
                        11.0,
                        6.0,
                        Color::from_hex(0xffe2b0),
                        Color::from_hex(0xf99c4e),
                    );
                }
                // grandma's photo in the middle window
                if i == 1 {
                    let px = x0 + 22.0;
                    draw_rectangle(px - 2.0, 224.0, 30.0, 36.0, c::WOOD_DARK);
                    draw_rectangle(px + 2.0, 228.0, 22.0, 28.0, Color::from_hex(0xc9b48a));
                    draw_circle(px + 13.0, 238.0, 5.0, Color::from_hex(0x8a6a50));
                }
            }
            Facade::Nonstop => {
                // shelves of the same things, a self-checkout, nobody
                for r in 0..3 {
                    let y = 236.0 + r as f32 * 26.0;
                    draw_rectangle(*x0 + 10.0, y, w - 20.0, 4.0, Color::from_hex(0x8a9aa8));
                    let mut x = *x0 + 14.0;
                    let mut k = 0u32;
                    while x < x1 - 16.0 {
                        let col = [0x38e1ff, 0xf4fbff, 0x7cf7c5, 0x9db7ff][(k % 4) as usize];
                        draw_rectangle(x, y - 14.0, 9.0, 14.0, Color::from_hex(col));
                        x += 13.0;
                        k += 1;
                    }
                }
                // the cold strip lights
                draw_rectangle(*x0 + 8.0, WIN_TOP + 6.0, w - 16.0, 3.0, NONSTOP_WHITE);
            }
            Facade::Changing | Facade::Closed => {
                // chairs up on the tables, lamps off
                let s = Color::from_hex(0x1f1730);
                for j in 0..2 {
                    let tx = x0 + w * (0.3 + 0.4 * j as f32);
                    let ty = 300.0;
                    draw_rectangle(tx - 20.0, ty, 40.0, 4.0, s);
                    draw_rectangle(tx - 2.0, ty, 4.0, 34.0, s);
                    draw_line(tx - 12.0, ty, tx - 12.0, ty - 18.0, 2.0, s);
                    draw_line(tx + 8.0, ty, tx + 8.0, ty - 18.0, 2.0, s);
                    draw_rectangle(tx - 14.0, ty - 4.0, 24.0, 3.0, s);
                }
            }
        }
    }
    // the people and things in the windows
    match f.facade {
        Facade::Nocturne => draw_cafe_at_work(f),
        Facade::Closed => {
            // grandma's lamp in her window, off, waiting for nobody
            draw_lamp(LAMP_X, FLOOR_Y, false, f.t);
        }
        Facade::Changing | Facade::Nonstop => {}
    }
}

fn st(active: bool, facing: Facing, t: f32) -> FurnitureState {
    FurnitureState {
        active,
        t,
        facing,
        ..Default::default()
    }
}

/// Grandma's floor lamp standing at `x` (its foot on `floor`), lit or not.
fn draw_lamp(x: f32, floor: f32, on: bool, t: f32) {
    if on {
        glow(x, floor - 92.0, 70.0, alpha(c::AMBER, 0.45));
    }
    draw_furniture(
        "floor_lamp",
        vec2(x - 32.0, floor - 36.0),
        (1, 1),
        &st(on, Facing::Down, t),
    );
}

/// A round table with a chair beside it; the chair's tile origin so a sitter can use it.
fn table_with_chair(table_x: f32, chair_x: f32, facing: Facing, t: f32) -> Vec2 {
    let ty = FLOOR_Y - 70.0;
    let chair = vec2(chair_x - 32.0, ty);
    draw_furniture("chair", chair, (1, 1), &st(false, facing, t));
    draw_side_table(table_x);
    chair
}

/// A round café table seen side-on: the top's ellipse on a pedestal.
fn draw_side_table(x: f32) {
    let top = FLOOR_Y - 46.0;
    draw_rectangle(x - 3.0, top, 6.0, FLOOR_Y - top - 4.0, c::WOOD_DARK);
    ellipse_v(x, FLOOR_Y - 4.0, 16.0, 4.0, c::WOOD_DARK, shade(c::WOOD_DARK, 0.8));
    ellipse_v(x, top + 3.0, 30.0, 6.0, c::WOOD_LIGHT, c::WOOD);
    draw_rectangle(x - 30.0, top + 3.0, 60.0, 4.0, c::WOOD_DARK);
}

fn sitter(look: &PersonLook, chair: Vec2, facing: Facing, t: f32) {
    let pose = PersonPose {
        feet: sit_anchor(chair, facing),
        facing,
        pose: Pose::Sit,
        t,
    };
    draw_person(look, &pose);
}

/// The café at work, the next evening: a guest at grandma's window table and Karolina
/// taking the order, the lamp beside them; the regulars at the middle window and the bar.
fn draw_cafe_at_work(f: &ExteriorFrame) {
    let t = f.t;
    // grandma's window: the guest by the window, Karolina standing at the table, the lamp
    let chair = vec2(40.0 - 32.0, FLOOR_Y - 70.0);
    draw_furniture("chair", chair, (1, 1), &st(false, Facing::Right, t));
    let guest = PersonLook::random(7333, false);
    sitter(&guest, chair, Facing::Right, t);
    draw_side_table(92.0);
    draw_cup(vec2(88.0, FLOOR_Y - 44.0), t);
    let karolina = PersonLook::preset("player");
    let kpose = PersonPose {
        feet: vec2(136.0, FLOOR_Y + 2.0),
        facing: Facing::Left,
        pose: Pose::Idle,
        t,
    };
    draw_person(&karolina, &kpose);
    // her order pad
    let pad = vec2(124.0, FLOOR_Y - 46.0);
    draw_rectangle(pad.x - 5.0, pad.y - 7.0, 10.0, 13.0, c::CREAM);
    draw_line(pad.x - 3.0, pad.y - 3.0, pad.x + 3.0, pad.y - 3.0, 1.0, c::INK);
    draw_line(pad.x - 3.0, pad.y, pad.x + 2.0, pad.y, 1.0, c::INK);
    draw_lamp(LAMP_X, FLOOR_Y, true, t);
    // the middle window: two regulars at one table
    if f.guests >= 2 {
        let (x0, x1) = WINDOWS[1];
        let mid = (x0 + x1) / 2.0 + 20.0;
        let left = table_with_chair(mid, mid - 46.0, Facing::Right, t);
        sitter(&PersonLook::preset("vera"), left, Facing::Right, t);
        let right = vec2(mid + 46.0 - 32.0, FLOOR_Y - 70.0);
        draw_furniture("chair", right, (1, 1), &st(false, Facing::Left, t));
        sitter(&PersonLook::preset("mirek"), right, Facing::Left, t);
        draw_cup(vec2(mid - 10.0, FLOOR_Y - 44.0), t + 1.3);
        draw_cup(vec2(mid + 12.0, FLOOR_Y - 44.0), t + 2.1);
    }
    // the bar window: the counter, the coffee machine, a guest on a stool
    let (bx0, bx1) = WINDOWS[2];
    let counter_y = FLOOR_Y - 34.0;
    rect_v(
        bx0 + 70.0,
        counter_y,
        bx1 - bx0 - 70.0,
        48.0,
        c::WOOD,
        c::WOOD_DARK,
    );
    draw_rectangle(bx0 + 66.0, counter_y - 5.0, bx1 - bx0 - 62.0, 6.0, c::WOOD_LIGHT);
    // the machine with its warm little lights
    let mx = bx1 - 70.0;
    rrect_v(
        mx - 18.0,
        counter_y - 44.0,
        36.0,
        40.0,
        4.0,
        c::STEEL_LIGHT,
        c::STEEL,
    );
    draw_circle(mx - 6.0, counter_y - 32.0, 2.0, c::AMBER);
    draw_circle(mx + 6.0, counter_y - 32.0, 2.0, c::EMERALD);
    let steam = (t * 1.5).sin() * 2.0;
    draw_line(
        mx,
        counter_y - 48.0,
        mx + steam,
        counter_y - 60.0,
        1.5,
        alpha(WHITE, 0.4),
    );
    if f.guests >= 3 {
        let stool = vec2(bx0 + 48.0 - 32.0, FLOOR_Y - 70.0);
        draw_furniture("stool", stool, (1, 1), &st(false, Facing::Right, t));
        sitter(&PersonLook::preset("filip"), stool, Facing::Right, t);
    }
    if f.guests >= 4 {
        let look = PersonLook::preset("hana");
        draw_person(
            &look,
            &PersonPose {
                feet: vec2(bx0 + 130.0, FLOOR_Y + 4.0),
                facing: Facing::Right,
                pose: Pose::Idle,
                t,
            },
        );
    }
    if f.guests >= 5 {
        // somebody at the middle window's end, reading
        let (x0, _) = WINDOWS[1];
        let chair = vec2(x0 + 30.0 - 32.0, FLOOR_Y - 70.0);
        draw_furniture("chair", chair, (1, 1), &st(false, Facing::Right, t));
        sitter(&PersonLook::random(4242, false), chair, Facing::Right, t);
    }
}

/// A cup on a table, steaming.
fn draw_cup(p: Vec2, t: f32) {
    super::person::draw_cup(p, 0.8, t, true);
}

/// The window frames, the sills, the glass, the door — over the interiors.
fn draw_shopfront(f: &ExteriorFrame, sk: &Sky) {
    let frame = lit(c::WOOD_PLUM, sk, 1.2);
    let frame_dark = shade(frame, 0.75);
    for (i, (x0, x1)) in WINDOWS.iter().enumerate() {
        let w = x1 - x0;
        // the wall between the windows' tops and the cornice (over the interior's top)
        draw_rectangle(
            *x0 - 8.0,
            WIN_TOP - 6.0,
            w + 16.0,
            8.0,
            frame,
        );
        draw_rectangle(*x0 - 8.0, WIN_TOP - 6.0, 8.0, WIN_BOTTOM - WIN_TOP + 12.0, frame);
        draw_rectangle(*x1, WIN_TOP - 6.0, 8.0, WIN_BOTTOM - WIN_TOP + 12.0, frame);
        // the sill, over the feet inside
        rect_v(
            *x0 - 12.0,
            WIN_BOTTOM,
            w + 24.0,
            16.0,
            lit(c::WALL_TRIM, sk, 1.0),
            frame_dark,
        );
        // the panes: a run of four, like the café's window tiles
        for k in 1..4 {
            let mx = x0 + w * k as f32 / 4.0;
            draw_line(mx, WIN_TOP, mx, WIN_BOTTOM, 2.5, frame);
        }
        // the promo screen fills grandma's window after the sale
        if i == 0 && f.facade == Facade::Nonstop {
            draw_ad_screen(
                Rect::new(*x0 + 4.0, WIN_TOP + 4.0, w - 8.0, WIN_BOTTOM - WIN_TOP - 8.0),
                f.t,
            );
        }
        // the glass: a pale sheen, the street's reflection
        let sheen = if f.facade == Facade::Nocturne {
            0.05
        } else {
            0.12
        };
        quad(
            [
                vec2(*x0 + w * 0.15, WIN_TOP),
                vec2(*x0 + w * 0.32, WIN_TOP),
                vec2(*x0 + w * 0.12, WIN_BOTTOM),
                vec2(*x0 - w * 0.05, WIN_BOTTOM),
            ],
            [alpha(WHITE, sheen); 4],
        );
        // warm light falling out onto the pavement
        let spill = match f.facade {
            Facade::Nocturne => Some(c::AMBER),
            Facade::Nonstop => Some(NONSTOP_CYAN),
            _ => None,
        };
        if let Some(col) = spill {
            rect_v(
                *x0,
                GROUND_Y - 4.0,
                w,
                26.0,
                alpha(col, 0.22),
                alpha(col, 0.0),
            );
        }
        if i == 0 && f.facade == Facade::Nocturne {
            // grandma's lamp: the window glows
            glow(LAMP_X, 240.0, 110.0, alpha(c::AMBER, 0.22));
        }
    }
    // the door
    let (d0, d1) = DOOR;
    let dt = 222.0;
    draw_rectangle(d0 - 7.0, dt - 7.0, d1 - d0 + 14.0, GROUND_Y - dt + 7.0, frame);
    let open = f.facade == Facade::Changing && (f.t % 22.0) > 6.0 && (f.t % 22.0) < 12.0;
    let door_col = lit(c::WOOD_DARK, sk, 1.0);
    rect_v(
        d0,
        dt,
        d1 - d0,
        GROUND_Y - dt,
        if open { Color::from_hex(0x2a2238) } else { door_col },
        if open {
            Color::from_hex(0x1a1426)
        } else {
            shade(door_col, 0.8)
        },
    );
    let pane = match f.facade {
        Facade::Nocturne => Color::from_hex(0xd9a070),
        Facade::Nonstop => Color::from_hex(0xdff4ff),
        _ => Color::from_hex(0x2a1f3a),
    };
    draw_rectangle(d0 + 10.0, dt + 12.0, d1 - d0 - 20.0, 46.0, pane);
    draw_circle(d1 - 10.0, dt + 76.0, 2.5, Color::from_hex(0xe8b04b));
    // the lamp over the door
    let on = matches!(f.facade, Facade::Nocturne);
    if on {
        glow((d0 + d1) / 2.0, dt - 20.0, 40.0, alpha(c::AMBER, 0.55));
    }
    draw_circle(
        (d0 + d1) / 2.0,
        dt - 20.0,
        4.0,
        if on {
            Color::from_hex(0xfff1d6)
        } else {
            Color::from_hex(0x6a5a7a)
        },
    );
    if f.facade == Facade::Closed {
        // a note on the door: to let
        let n = Rect::new(d0 + 12.0, dt + 66.0, d1 - d0 - 24.0, 22.0);
        draw_rectangle(n.x, n.y, n.w, n.h, Color::from_hex(0xf3ecdc));
        world_text(
            "K PRONÁJMU",
            vec2(n.center().x, n.y + 14.0),
            6.5,
            c::INK,
            true,
        );
    }
}

/// The sign on its post out front.
fn draw_sign(f: &ExteriorFrame, sk: &Sky) {
    let pos = vec2(SIGN_X, GROUND_Y + 2.0);
    match f.facade {
        Facade::Nocturne => draw_holo_sign(pos, "Café Nocturne", f.t),
        Facade::Nonstop => draw_nonstop_sign(pos, f.t),
        Facade::Closed => {
            // the projector off: the post and a dark plate
            draw_rectangle(pos.x - 2.0, pos.y - 70.0, 4.0, 70.0, Color::from_hex(0x2a2540));
            let (w, h) = (183.0, 34.0);
            rrect(
                pos.x - w / 2.0,
                pos.y - 70.0 - h,
                w,
                h,
                8.0,
                lit(Color::from_hex(0x2a2048), sk, 1.0),
            );
            world_text(
                "Café Nocturne",
                vec2(pos.x + 10.0, pos.y - 70.0 - h / 2.0 + 6.0),
                16.0,
                alpha(c::INDIGO_SOFT, 0.35),
                true,
            );
        }
        Facade::Changing => {
            // the franchise's mast is up, its panel lit; an installer on a ladder bolts it on
            draw_nonstop_sign(pos, f.t);
            let lx = pos.x + 70.0;
            let rail = Color::from_hex(0xc9d2de);
            draw_line(lx, GROUND_Y, lx - 22.0, GROUND_Y - 120.0, 2.5, rail);
            draw_line(lx + 16.0, GROUND_Y, lx - 6.0, GROUND_Y - 120.0, 2.5, rail);
            for r in 1..7 {
                let k = r as f32 / 7.0;
                draw_line(
                    lx - 22.0 * k,
                    GROUND_Y - 120.0 * k,
                    lx + 16.0 - 22.0 * k,
                    GROUND_Y - 120.0 * k,
                    2.0,
                    rail,
                );
            }
            let installer = installer_look(0);
            let bob = (f.t * 3.0).sin().abs() * 2.0;
            draw_person(
                &installer,
                &PersonPose {
                    feet: vec2(lx - 8.0, GROUND_Y - 62.0 - bob),
                    facing: Facing::Up,
                    pose: Pose::Work,
                    t: f.t,
                },
            );
        }
    }
}

/// The installers in their hi-vis jackets.
fn installer_look(i: u32) -> PersonLook {
    let mut l = PersonLook::random(9100 + i as u64, false);
    l.top = Color::from_hex(0xf08a24);
    l.top_style = TopStyle::Jacket;
    l.apron = false;
    l.elder = false;
    l
}

/// Mr Šindelář: slim, the silver suit.
fn sindelar_look() -> PersonLook {
    let mut l = PersonLook::random(1717, false);
    l.top = Color::from_hex(0xc0c4d0);
    l.top_style = TopStyle::Jacket;
    l.hair = Color::from_hex(0x2e2226);
    l.hair_style = super::look::HairStyle::Short;
    l.apron = false;
    l.elder = false;
    l.bottom = Color::from_hex(0x3a3d4a);
    l
}

/// The pavement and the street in front of the café.
fn draw_pavement(view: Rect, f: &ExteriorFrame, sk: &Sky) {
    let pave = lit(Color::from_hex(0x6a6488), sk, 0.9);
    rect_v(
        view.x - 10.0,
        GROUND_Y,
        view.w + 20.0,
        14.0,
        pave,
        shade(pave, 0.8),
    );
    draw_rectangle(
        view.x - 10.0,
        GROUND_Y,
        view.w + 20.0,
        2.0,
        lit(c::WALL_TRIM, sk, 0.7),
    );
    // the kerb and the cobbled street
    let street = lit(Color::from_hex(0x3a3552), sk, 0.9);
    rect_v(
        view.x - 10.0,
        GROUND_Y + 14.0,
        view.w + 20.0,
        16.0,
        street,
        shade(street, 0.8),
    );
    let mut x = (view.x / 18.0).floor() * 18.0;
    while x < view.right() + 18.0 {
        draw_line(x, GROUND_Y + 15.0, x - 4.0, GROUND_Y + 29.0, 1.0, shade(street, 0.7));
        x += 18.0;
    }
    // street lamps along the pavement
    // between the windows, never in front of the sign
    for lx in [-1500.0, -1060.0, -620.0, -250.0, 260.0, 960.0, 1400.0, 1840.0] {
        if lx < view.x - 40.0 || lx > view.right() + 40.0 {
            continue;
        }
        let iron = lit(Color::from_hex(0x2a2540), sk, 1.0);
        draw_rectangle(lx - 2.0, GROUND_Y - 150.0, 4.0, 150.0, iron);
        draw_rectangle(lx - 8.0, GROUND_Y - 156.0, 16.0, 8.0, iron);
        let on = 1.0 - (sk.day - 0.2).clamp(0.0, 1.0) * 1.6;
        if on > 0.0 {
            glow(lx, GROUND_Y - 150.0, 46.0, alpha(c::AMBER, 0.4 * on));
            draw_circle(lx, GROUND_Y - 148.0, 3.0, alpha(Color::from_hex(0xfff1d6), on));
        }
    }
    let _ = f;
}

/// Who is out on the pavement: the van, the installer with the old sign, Šindelář carrying
/// grandma's lamp out of the door (the morning after the last-morning signature).
fn draw_outside_people(f: &ExteriorFrame, sk: &Sky) {
    if f.facade != Facade::Changing {
        return;
    }
    draw_van(VAN_X, sk, f.t);
    let t = f.t;
    // the installer carrying Café Nocturne's old plate to the van
    let walk = 14.0;
    let x = 380.0 - ((t * walk) % 520.0);
    let look = installer_look(1);
    let pose = PersonPose {
        feet: vec2(x, GROUND_Y + 2.0),
        facing: Facing::Left,
        pose: Pose::Walk,
        t,
    };
    draw_person(&look, &pose);
    let plate = Rect::new(x - 84.0, GROUND_Y - 50.0, 120.0, 28.0);
    rrect_v(
        plate.x,
        plate.y,
        plate.w,
        plate.h,
        6.0,
        Color::from_hex(0x3b3ea8),
        Color::from_hex(0x2a2070),
    );
    draw_rectangle_lines(plate.x, plate.y, plate.w, plate.h, 1.2, alpha(c::INDIGO_SOFT, 0.6));
    world_text(
        "Café Nocturne",
        vec2(plate.center().x, plate.y + 18.0),
        11.0,
        alpha(Color::from_hex(0xeef0ff), 0.75),
        true,
    );
    // Šindelář out of the door with grandma's lamp, to the van
    let (d0, d1) = DOOR;
    let door = (d0 + d1) / 2.0;
    let k = ((t - 9.0) / 12.0).clamp(0.0, 1.0);
    let sx = door - k * (door - (VAN_X + 150.0));
    let walking = k > 0.0 && k < 1.0;
    let pose = PersonPose {
        feet: vec2(sx, GROUND_Y + 4.0),
        facing: Facing::Left,
        pose: if walking { Pose::Walk } else { Pose::Idle },
        t,
    };
    draw_person(&sindelar_look(), &pose);
    // the lamp in his arms, upright, its foot off the ground
    draw_lamp(sx - 24.0, GROUND_Y - 8.0, false, t);
}

/// The installers' white van, NONSTOP 24 · MONTÁŽ.
fn draw_van(x: f32, sk: &Sky, _t: f32) {
    let body = lit(Color::from_hex(0xf4f6fa), sk, 1.4);
    let y = GROUND_Y - 96.0;
    rrect_v(x, y, 260.0, 86.0, 10.0, body, shade(body, 0.85));
    rrect_v(
        x - 46.0,
        y + 26.0,
        60.0,
        60.0,
        10.0,
        body,
        shade(body, 0.85),
    );
    draw_rectangle(x - 40.0, y + 32.0, 34.0, 22.0, mix(sk.mid, sk.top, 0.4));
    draw_rectangle(x, y + 50.0, 260.0, 8.0, NONSTOP_CYAN);
    world_text(
        "NONSTOP 24 · MONTÁŽ",
        vec2(x + 130.0, y + 36.0),
        14.0,
        Color::from_hex(0x05080d),
        true,
    );
    for wx in [x - 16.0, x + 200.0] {
        draw_circle(wx, GROUND_Y - 8.0, 15.0, Color::from_hex(0x1a1826));
        draw_circle(wx, GROUND_Y - 8.0, 6.0, Color::from_hex(0x8e96ad));
    }
    // the back doors open
    draw_rectangle(x + 252.0, y + 4.0, 10.0, 78.0, shade(body, 0.7));
}

/// The platform shot's foreground: the tracks and the near platform the camera stands on.
fn draw_tracks_and_platform(view: Rect, f: &ExteriorFrame, sk: &Sky) {
    let bed = GROUND_Y + 30.0;
    rect_v(
        view.x - 10.0,
        bed,
        view.w + 20.0,
        22.0,
        lit(Color::from_hex(0x2a2638), sk, 1.0),
        lit(Color::from_hex(0x1a1826), sk, 1.0),
    );
    let steel = lit(c::STEEL, sk, 1.2);
    draw_line(view.x - 10.0, bed + 6.0, view.right() + 10.0, bed + 6.0, 2.0, steel);
    draw_line(view.x - 10.0, bed + 15.0, view.right() + 10.0, bed + 15.0, 2.0, steel);
    // the near platform's edge, its yellow line
    let near = bed + 22.0;
    rect_v(
        view.x - 10.0,
        near,
        view.w + 20.0,
        view.bottom() - near + 10.0,
        lit(Color::from_hex(0x7a7498), sk, 1.0),
        lit(Color::from_hex(0x4a4566), sk, 1.0),
    );
    draw_rectangle(
        view.x - 10.0,
        near + 4.0,
        view.w + 20.0,
        3.0,
        alpha(Color::from_hex(0xe8c547), 0.85),
    );
    // a bench and a lamp post on the platform (a little closer than the café: faster)
    let lx = px(-120.0, f.look_at, 1.25);
    let iron = Color::from_hex(0x1a1726);
    draw_rectangle(lx - 3.0, near - 230.0, 6.0, 260.0, iron);
    draw_rectangle(lx - 10.0, near - 236.0, 20.0, 10.0, iron);
    glow(lx, near - 228.0, 50.0, alpha(c::AMBER, 0.35));
    let bx = px(840.0, f.look_at, 1.25);
    draw_rectangle(bx - 50.0, near - 4.0, 100.0, 6.0, iron);
    draw_rectangle(bx - 46.0, near + 2.0, 4.0, 16.0, iron);
    draw_rectangle(bx + 42.0, near + 2.0, 4.0, 16.0, iron);
}

/// The train window shot: the near platform's edge and its masts rushing past.
fn draw_rushing_platform(view: Rect, f: &ExteriorFrame, sk: &Sky) {
    let edge = GROUND_Y + 40.0;
    rect_v(
        view.x - 10.0,
        edge,
        view.w + 20.0,
        view.bottom() - edge + 10.0,
        lit(Color::from_hex(0x6a6488), sk, 1.0),
        lit(Color::from_hex(0x3a3552), sk, 1.0),
    );
    draw_rectangle(
        view.x - 10.0,
        edge + 3.0,
        view.w + 20.0,
        3.0,
        alpha(Color::from_hex(0xe8c547), 0.8),
    );
    // catenary masts close to the train: now and then one flicks past
    let gap = 900.0;
    let shift = px(0.0, f.look_at, 2.4);
    let start = ((view.x - shift) / gap).floor() as i32 - 1;
    for k in start..start + (view.w / gap) as i32 + 3 {
        let x = shift + k as f32 * gap;
        let col = Color::from_hex(0x15121f);
        draw_rectangle(x - 4.0, view.y - 20.0, 8.0, view.h + 40.0, col);
        draw_rectangle(x - 14.0, view.y + 40.0, 28.0, 5.0, col);
    }
}

/// A train gliding out of the platform shot's foreground (leaves to the left).
fn draw_train(view: Rect, f: &ExteriorFrame, sk: &Sky) {
    let Some(tt) = f.train else {
        return;
    };
    let len = 2400.0;
    // its back end starts beyond the right edge, the whole view covered; it pulls away
    // slowly while the picture fades in, then gathers speed
    let back = view.right() + 60.0 - (60.0 * tt + 45.0 * tt * tt);
    let front = back - len;
    if back < view.x - 10.0 {
        return;
    }
    let top = 196.0;
    let bottom = GROUND_Y + 44.0;
    let body = lit(Color::from_hex(0xdcd8ea), sk, 1.5);
    rrect_v(
        front,
        top,
        len,
        bottom - top,
        22.0,
        body,
        shade(body, 0.75),
    );
    draw_rectangle(front, bottom - 52.0, len, 10.0, c::VIOLET);
    // the lit window band, its warm passengers' light
    let mut x = front + 60.0;
    while x < back - 60.0 {
        if x > view.x - 200.0 && x < view.right() + 200.0 {
            rrect_v(
                x,
                top + 34.0,
                130.0,
                70.0,
                8.0,
                Color::from_hex(0xffe2b0),
                Color::from_hex(0xd9a070),
            );
            draw_rectangle(x + 64.0, top + 34.0, 3.0, 70.0, shade(body, 0.6));
        }
        x += 170.0;
    }
    // its back: the red lights
    draw_circle(back - 18.0, bottom - 70.0, 5.0, c::ROSE);
    glow(back - 18.0, bottom - 70.0, 24.0, alpha(c::ROSE, 0.5));
    // a motion blur at the back edge
    rect_h(
        back - 4.0,
        top,
        40.0,
        bottom - top,
        alpha(body, 0.35),
        alpha(body, 0.0),
    );
}

/// The inside of the train around the window (screen units `s` = the whole screen): the dark
/// panelling, the rounded window, a reflection on the glass, the little shelf under it.
pub fn draw_train_window_frame(s: Rect, t: f32) {
    let (fx, fy, fw, fh) = TRAIN_WINDOW;
    let win = Rect::new(s.x + s.w * fx, s.y + s.h * fy, s.w * fw, s.h * fh);
    let r = (win.h * 0.12).min(44.0);
    let wall = Color::from_hex(0x221c30);
    let wall_lo = Color::from_hex(0x15111f);
    // the panelling around the opening
    rect_v(s.x, s.y, s.w, win.y - s.y, wall, wall);
    rect_v(s.x, win.bottom(), s.w, s.bottom() - win.bottom(), wall, wall_lo);
    draw_rectangle(s.x, win.y, win.x - s.x, win.h, wall);
    draw_rectangle(win.right(), win.y, s.right() - win.right(), win.h, wall);
    // rounded inner corners: a fan from each corner of the opening to its arc
    let pi = std::f32::consts::PI;
    for (corner, centre, a0) in [
        (vec2(win.x, win.y), vec2(win.x + r, win.y + r), pi),
        (vec2(win.right(), win.y), vec2(win.right() - r, win.y + r), 1.5 * pi),
        (
            vec2(win.right(), win.bottom()),
            vec2(win.right() - r, win.bottom() - r),
            0.0,
        ),
        (vec2(win.x, win.bottom()), vec2(win.x + r, win.bottom() - r), 0.5 * pi),
    ] {
        let n = 12;
        for i in 0..n {
            let a = a0 + 0.5 * pi * i as f32 / n as f32;
            let b = a0 + 0.5 * pi * (i + 1) as f32 / n as f32;
            draw_triangle(
                corner,
                centre + vec2(a.cos(), a.sin()) * r,
                centre + vec2(b.cos(), b.sin()) * r,
                wall,
            );
        }
    }
    // the rubber seal and a highlight on the frame
    let seal = Color::from_hex(0x0d0a14);
    for (a, b) in [
        (vec2(win.x + r, win.y), vec2(win.right() - r, win.y)),
        (vec2(win.x + r, win.bottom()), vec2(win.right() - r, win.bottom())),
        (vec2(win.x, win.y + r), vec2(win.x, win.bottom() - r)),
        (vec2(win.right(), win.y + r), vec2(win.right(), win.bottom() - r)),
    ] {
        draw_line(a.x, a.y, b.x, b.y, 4.0, seal);
    }
    draw_line(
        win.x + r,
        win.y - 7.0,
        win.right() - r,
        win.y - 7.0,
        1.0,
        alpha(Color::from_hex(0x8a7cc4), 0.4),
    );
    // the glass: a faint cold reflection sliding, the cabin's light on it
    let sweep = (t * 0.06).fract();
    let gx = win.x + sweep * win.w * 1.4 - win.w * 0.2;
    quad(
        [
            vec2(gx, win.y),
            vec2(gx + win.w * 0.08, win.y),
            vec2(gx - win.w * 0.06, win.bottom()),
            vec2(gx - win.w * 0.14, win.bottom()),
        ],
        [alpha(WHITE, 0.05); 4],
    );
    rect_v(
        win.x,
        win.y,
        win.w,
        win.h * 0.3,
        alpha(Color::from_hex(0xa5b4fc), 0.07),
        alpha(Color::from_hex(0xa5b4fc), 0.0),
    );
    // the little shelf under the window, a paper cup on it
    let shelf = Rect::new(win.x + win.w * 0.1, win.bottom() + 10.0, win.w * 0.8, 12.0);
    rect_v(
        shelf.x,
        shelf.y,
        shelf.w,
        shelf.h,
        Color::from_hex(0x3a3048),
        Color::from_hex(0x2a2238),
    );
    let cup = vec2(shelf.x + shelf.w * 0.78, shelf.y);
    let k = (s.h / 720.0).max(0.6);
    rrect_v(
        cup.x - 9.0 * k,
        cup.y - 26.0 * k,
        18.0 * k,
        26.0 * k,
        3.0 * k,
        Color::from_hex(0xf3ecdc),
        Color::from_hex(0xd8cdb8),
    );
    draw_rectangle(
        cup.x - 9.0 * k,
        cup.y - 18.0 * k,
        18.0 * k,
        7.0 * k,
        c::INDIGO_600,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(shot: Shot) -> ExteriorFrame {
        ExteriorFrame {
            shot,
            facade: Facade::Nocturne,
            t: 0.0,
            look_at: 380.0,
            light: 0.0,
            guests: 5,
            train: None,
            rain: 0.0,
            snow: 0.0,
            fog: 0.0,
        }
    }

    #[test]
    fn the_view_holds_the_cafe_and_follows_its_look() {
        let f = frame(Shot::Platform);
        let v = view_rect(&f, 16.0 / 9.0);
        assert!((v.center().x - 380.0).abs() < 0.01);
        assert!(v.y <= ROOF_Y && v.bottom() >= GROUND_Y, "roof to pavement");
        let tw = frame(Shot::TrainWindow);
        let v = view_rect(&tw, 16.0 / 9.0);
        assert!(v.y < WIN_TOP && v.bottom() > GROUND_Y, "the windows and the pavement");
    }

    #[test]
    fn the_lamp_stands_in_grandmas_window_and_the_sign_between_the_others() {
        let (x0, x1) = WINDOWS[0];
        assert!(LAMP_X > x0 && LAMP_X < x1);
        assert!(SIGN_X > WINDOWS[1].1 && SIGN_X < WINDOWS[2].0);
        assert!(DOOR.1 < WINDOWS[0].0, "the door is the café's left end");
    }
}
