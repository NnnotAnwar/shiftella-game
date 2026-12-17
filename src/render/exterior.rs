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
//! One strip in its own units ([`VIEW_H`] tall, like [`super::dawn`]); from the café's left end
//! grandma's window (the lamp), the middle window, the door under the sign and the bar window —
//! the same order as the top-down café's back wall, which faces the station (0.3.11). Built from the game's own pieces: the
//! person rig, the furniture sprites (the floor lamp, round tables, chairs), the holo and
//! NONSTOP signs, the promo screen. Stateless: the picture is a function of the
//! [`ExteriorFrame`].

use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::facade::{self, FacadeLight};
use super::look::{Facing, PersonLook, PersonPose, Pose, TopStyle};
use super::outside::{NONSTOP_CYAN, NONSTOP_WHITE, Weather as Rain, draw_ad_screen, world_text};
use super::person::draw_person;
use super::season::Snowfall;

/// The strip's height in its own units (a person is ~83 tall).
pub const VIEW_H: f32 = 430.0;
/// The pavement in front of the café (feet outside).
pub const GROUND_Y: f32 = 364.0;
/// The café's floor behind the windows (feet inside; the sill hides them).
const FLOOR_Y: f32 = 330.0;
/// The roof line of the café's house.
const ROOF_Y: f32 = 44.0;
/// The cornice between the flats upstairs and the café.
const CORNICE_Y: f32 = 132.0;
/// The fascia band over the shop windows, where the café's sign is mounted (top, bottom).
const FASCIA: (f32, f32) = (150.0, 194.0);
/// The shop windows' glass.
const WIN_TOP: f32 = 200.0;
const WIN_BOTTOM: f32 = 320.0;
/// The house: from the door's side to the bar's.
const HOUSE_X0: f32 = -170.0;
const HOUSE_X1: f32 = 880.0;
/// The three shop windows (x0, x1): grandma's (the lamp), the middle one, the bar's.
const WINDOWS: [(f32, f32); 3] = [(20.0, 230.0), (290.0, 490.0), (630.0, 840.0)];
/// The sign's centre, over the door between the middle and the bar window.
pub const SIGN_X: f32 = 560.0;
/// The sign's panel on the fascia (half width).
const SIGN_HALF_W: f32 = 104.0;
/// Grandma's lamp in her window (its centre x).
pub const LAMP_X: f32 = 202.0;
/// The café's door, under the sign between the middle and the bar window (x0, x1).
const DOOR: (f32, f32) = (502.0, 560.0);
/// The door's top (its frame reaches the pavement).
const DOOR_TOP: f32 = 244.0;
/// The installers' van, left of the house.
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

/// How the façades are lit in this shot (and whether snow lies on the ledges).
fn facade_light(f: &ExteriorFrame, sk: &Sky) -> FacadeLight {
    FacadeLight {
        key: sk.key,
        sky_hi: mix(sk.mid, sk.top, 0.45),
        sky_lo: mix(sk.top, Color::from_hex(0x0a0814), 0.4),
        night: 1.0 - 0.7 * sk.day,
        sun: 0.0,
        snow: f.snow.min(1.0),
    }
}

/// The street is damp in the evening even without rain; snow covers it instead.
fn wetness(f: &ExteriorFrame) -> f32 {
    (0.3 + 0.7 * f.rain.min(1.0)) * (1.0 - f.snow.min(1.0))
}

// ───────────────────────── the frame ─────────────────────────

/// Draws the shot in the current camera (`view` = [`view_rect`]). The train window's frame is
/// drawn separately over the screen ([`draw_train_window_frame`]).
pub fn draw_exterior(view: Rect, f: &ExteriorFrame) {
    let sk = sky(f.light);
    draw_sky(view, f, &sk);
    draw_far_town(view, f, &sk);
    if f.shot == Shot::Platform {
        facade::drone_pass(view.x - 40.0, view.right() + 40.0, -60.0, f.t, 21.0, 11);
    }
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
fn draw_neighbours(f: &ExteriorFrame, sk: &Sky) {
    // houses down the street, left of the café: cornices, drainpipes, windows with sills
    // and hoods, a shop on the nearest one's ground floor
    let fl = facade_light(f, sk);
    let mut x = HOUSE_X0 - 40.0;
    let mut i = 0u32;
    while x > -1900.0 {
        let w = 230.0 + hash01(i * 3 + 1) * 120.0;
        let h = 220.0 + hash01(i * 5 + 2) * 100.0;
        let top = GROUND_Y - h;
        let base = [0x6a5a8a, 0x5a6a8a, 0x7a5a6a, 0x5a5a72][i as usize % 4];
        let wall = lit(Color::from_hex(base), sk, 0.6);
        rect_v(x - w, top, w, h, wall, shade(wall, 0.8));
        rect_h(
            x - w,
            top,
            6.0,
            h,
            alpha(c::LAVENDER_RIM, 0.12),
            alpha(c::LAVENDER_RIM, 0.0),
        );
        facade::cornice(x - w, top, w, wall, &fl, 7.0);
        let shop = i.is_multiple_of(2);
        for r in 0..3 {
            for j in 0..((w / 70.0) as i32) {
                let wx = x - w + 22.0 + j as f32 * 70.0;
                let wy = top + 26.0 + r as f32 * 66.0;
                let floor_limit = if shop {
                    GROUND_Y - 80.0
                } else {
                    GROUND_Y - 10.0
                };
                if wy + 40.0 > floor_limit {
                    continue;
                }
                let seed = i * 31 + r * 7 + j as u32;
                let on = hash01(seed) > 0.82 && sk.day < 0.6;
                facade::window(
                    Rect::new(wx, wy, 26.0, 38.0),
                    wall,
                    &fl,
                    if on { 0.85 } else { 0.0 },
                    seed + 3000,
                    f.t,
                );
            }
        }
        if shop {
            facade::string_course(x - w, GROUND_Y - 74.0, w, wall, &fl);
            let open = if i == 0 { 0.0 } else { 0.8 };
            facade::shop_front(x - w + 14.0, w - 60.0, GROUND_Y, 66.0, &fl, i * 5 + 2, open);
        }
        facade::drainpipe(x - 8.0, top + 2.0, GROUND_Y, &fl, wetness(f));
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
    let (h, m) = if sk.day > 0.15 {
        (6.0, 12.0)
    } else {
        (22.0, 10.0)
    };
    let ha = (h / 12.0 + m / 720.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let ma = m / 60.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    draw_line(
        cc.x,
        cc.y,
        cc.x + ha.cos() * 9.0,
        cc.y + ha.sin() * 9.0,
        2.0,
        iron,
    );
    draw_line(
        cc.x,
        cc.y,
        cc.x + ma.cos() * 14.0,
        cc.y + ma.sin() * 14.0,
        1.5,
        iron,
    );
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
    // the sky's lavender rim down the house's left edge
    rect_h(
        HOUSE_X0,
        ROOF_Y,
        8.0,
        GROUND_Y - ROOF_Y,
        alpha(c::LAVENDER_RIM, 0.18),
        alpha(c::LAVENDER_RIM, 0.0),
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
    let fl = facade_light(f, sk);
    // the cornice under the roof's gutter
    facade::cornice(HOUSE_X0, ROOF_Y + 6.0, w, wall, &fl, 8.0);
    // the flats upstairs: dark windows behind sills and hoods, curtains drawn here and there
    // (all dark: nothing competes with grandma's lamp downstairs); a balcony in the middle
    for i in 0..7 {
        let wx = HOUSE_X0 + 50.0 + i as f32 * 148.0;
        facade::window_ex(
            Rect::new(wx, 60.0, 44.0, 58.0),
            wall,
            &fl,
            0.0,
            5100 + i,
            f.t,
            i == 1 || i == 5,
        );
        if i == 3 {
            facade::balcony(wx - 14.0, 122.0, 72.0, wall, &fl, 77);
        }
    }
    // the string course between the flats and the café
    facade::string_course(HOUSE_X0 - 6.0, CORNICE_Y, w + 12.0, wall, &fl);
    // drainpipes down both ends of the house
    facade::drainpipe(HOUSE_X0 + 6.0, ROOF_Y + 4.0, GROUND_Y, &fl, wetness(f));
    facade::drainpipe(HOUSE_X1 - 6.0, ROOF_Y + 4.0, GROUND_Y, &fl, wetness(f));
    // the fascia band over the shop front: the sign is mounted here, above the glass
    let (ft, fb) = FASCIA;
    rect_v(
        HOUSE_X0 + 14.0,
        ft,
        HOUSE_X1 - HOUSE_X0 - 28.0,
        fb - ft,
        lit(c::WAINSCOT_TOP, sk, 1.1),
        lit(c::WAINSCOT_BOTTOM, sk, 1.0),
    );
    draw_rectangle(
        HOUSE_X0 + 14.0,
        ft,
        HOUSE_X1 - HOUSE_X0 - 28.0,
        2.0,
        lit(c::WALL_TRIM, sk, 0.9),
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
}

/// How the café looks inside, behind its windows.
fn interior_light(f: &ExteriorFrame) -> (Color, Color) {
    match f.facade {
        Facade::Nocturne => (Color::from_hex(0xa87c62), Color::from_hex(0x5e4036)),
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
        rect_v(*x0, 296.0, w, 40.0, shade(bottom, 0.8), shade(bottom, 0.65));
        match f.facade {
            Facade::Nocturne => {
                // one soft pendant over the other two tables; none in grandma's window,
                // where her lamp is the light
                if i > 0 {
                    let lx = x0 + w * 0.5;
                    draw_line(lx, WIN_TOP, lx, 218.0, 1.2, Color::from_hex(0x2a2433));
                    glow(lx, 224.0, 40.0, alpha(c::AMBER, 0.16));
                    ellipse_v(
                        lx,
                        222.0,
                        9.0,
                        5.0,
                        Color::from_hex(0xe8c49a),
                        Color::from_hex(0xc0804a),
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
            draw_window_lamp(LAMP_X, false);
        }
        Facade::Changing | Facade::Nonstop => {}
    }
}

/// Grandma's lamp standing in her window, side-on and large: a brass foot, a tall pole, a
/// wide shade — lit, the brightest thing in the shot.
fn draw_window_lamp(x: f32, on: bool) {
    let foot = FLOOR_Y;
    let shade_b = FLOOR_Y - 88.0;
    let shade_t = FLOOR_Y - 114.0;
    if on {
        // the light it throws: a halo round the shade, a cone down to the floor
        glow(x, shade_b - 6.0, 110.0, alpha(c::AMBER, 0.5));
        glow(
            x,
            shade_b - 8.0,
            46.0,
            alpha(Color::from_hex(0xfff1d6), 0.7),
        );
        quad(
            [
                vec2(x - 20.0, shade_b),
                vec2(x + 20.0, shade_b),
                vec2(x + 62.0, foot),
                vec2(x - 62.0, foot),
            ],
            [
                alpha(c::AMBER, 0.32),
                alpha(c::AMBER, 0.32),
                alpha(c::AMBER, 0.0),
                alpha(c::AMBER, 0.0),
            ],
        );
    }
    ellipse_v(
        x,
        foot - 2.0,
        15.0,
        4.0,
        Color::from_hex(0xd9a85c),
        Color::from_hex(0x8a6234),
    );
    draw_line(x, foot - 3.0, x, shade_b, 3.0, Color::from_hex(0xb8894a));
    let (lt, lb) = if on {
        (Color::from_hex(0xfff6e0), Color::from_hex(0xffc46b))
    } else {
        (Color::from_hex(0xd8c6b0), Color::from_hex(0x9a8670))
    };
    quad(
        [
            vec2(x - 13.0, shade_t),
            vec2(x + 13.0, shade_t),
            vec2(x + 24.0, shade_b),
            vec2(x - 24.0, shade_b),
        ],
        [lt, lt, lb, lb],
    );
    draw_line(x - 24.0, shade_b, x + 24.0, shade_b, 1.5, shade(lb, 0.8));
}

/// A café chair seen side-on (its back away from the table, the way the sitter faces).
fn draw_side_chair(x: f32, facing: Facing) {
    let s = if facing == Facing::Left { -1.0 } else { 1.0 };
    let wood = c::WOOD_DARK;
    let seat_y = FLOOR_Y - 20.0;
    draw_rectangle(x - 12.0, seat_y, 24.0, 4.0, c::WOOD);
    draw_line(x - 10.0, seat_y + 4.0, x - 10.0, FLOOR_Y, 2.0, wood);
    draw_line(x + 10.0, seat_y + 4.0, x + 10.0, FLOOR_Y, 2.0, wood);
    let bx = x - s * 12.0;
    draw_line(bx, seat_y + 2.0, bx, seat_y - 32.0, 3.0, wood);
    draw_line(bx, seat_y - 30.0, bx, seat_y - 18.0, 5.0, c::FABRIC_PLUM);
}

/// Somebody seated at a table, side-on: the chair, the sitter, feet on the floor.
fn seated(look: &PersonLook, x: f32, facing: Facing, t: f32) {
    draw_side_chair(x, facing);
    draw_person(
        look,
        &PersonPose {
            feet: vec2(x, FLOOR_Y),
            facing,
            pose: Pose::Sit,
            t,
        },
    );
}

/// A round café table seen side-on, its top at the sitters' elbows, `w` wide.
fn draw_side_table(x: f32, w: f32) {
    let top = FLOOR_Y - 36.0;
    draw_rectangle(x - 3.0, top, 6.0, FLOOR_Y - top, c::WOOD_DARK);
    ellipse_v(
        x,
        FLOOR_Y - 2.0,
        14.0,
        3.0,
        c::WOOD_DARK,
        shade(c::WOOD_DARK, 0.8),
    );
    ellipse_v(x, top + 2.0, w / 2.0, 5.0, c::WOOD_LIGHT, c::WOOD);
    draw_rectangle(x - w / 2.0, top + 2.0, w, 4.0, c::WOOD_DARK);
}

/// A cup standing on a side table at `x`.
fn cup_on_table(x: f32, t: f32) {
    draw_cup(vec2(x, FLOOR_Y - 35.0), t);
}

/// A table for two in a window bay: chairs either side, whoever sits there facing each
/// other, the table in front of their knees, cups on it. (Bays have one mullion, at their
/// middle: the faces are clear of it.)
fn table_for_two(
    x: f32,
    left: Option<PersonLook>,
    right: Option<PersonLook>,
    t: f32,
    laptop: bool,
) {
    match left {
        Some(l) => seated(&l, x - 40.0, Facing::Right, t),
        None => draw_side_chair(x - 40.0, Facing::Right),
    }
    match right {
        Some(l) => seated(&l, x + 40.0, Facing::Left, t),
        None => draw_side_chair(x + 40.0, Facing::Left),
    }
    draw_side_table(x, 72.0);
    if left.is_some() {
        if laptop {
            // a laptop open towards the sitter on the left
            draw_rectangle(x - 26.0, FLOOR_Y - 38.0, 22.0, 3.0, c::GRAPHITE);
            draw_line(
                x - 6.0,
                FLOOR_Y - 37.0,
                x - 2.0,
                FLOOR_Y - 54.0,
                3.0,
                c::GRAPHITE,
            );
            draw_line(
                x - 5.0,
                FLOOR_Y - 38.0,
                x - 1.5,
                FLOOR_Y - 52.0,
                1.2,
                alpha(c::INDIGO_SOFT, 0.8),
            );
        } else {
            cup_on_table(x - 18.0, t);
        }
    }
    if right.is_some() {
        cup_on_table(x + 18.0, t + 1.7);
    }
}

/// The café at work, the next evening: in grandma's window a guest at the window table and
/// Karolina taking the order, grandma's lamp lit beside them; the regulars at the other
/// tables (a quiet café: empty chairs).
fn draw_cafe_at_work(f: &ExteriorFrame) {
    let t = f.t;
    // grandma's window: the guest seated facing Karolina across the window table
    let guest = PersonLook::random(7333, false);
    seated(&guest, 52.0, Facing::Right, t);
    draw_side_table(94.0, 64.0);
    cup_on_table(84.0, t);
    // Karolina — the game's own Karolina, apron and ponytail — standing at the table,
    // turned to the guest, the pad up, writing
    let karolina = PersonLook::preset("player");
    draw_person(
        &karolina,
        &PersonPose {
            feet: vec2(150.0, FLOOR_Y + 1.0),
            facing: Facing::Left,
            pose: Pose::Order,
            t,
        },
    );
    draw_window_lamp(LAMP_X, true);
    // the middle window and the bar window: a table for two in each
    let (x0, x1) = WINDOWS[1];
    table_for_two(
        (x0 + x1) / 2.0,
        (f.guests >= 2).then(|| PersonLook::preset("vera")),
        (f.guests >= 2).then(|| PersonLook::preset("mirek")),
        t,
        false,
    );
    let (x0, x1) = WINDOWS[2];
    table_for_two(
        (x0 + x1) / 2.0,
        (f.guests >= 3).then(|| PersonLook::preset("filip")),
        (f.guests >= 4).then(|| PersonLook::preset("hana")),
        t,
        true,
    );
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
        draw_rectangle(*x0 - 8.0, WIN_TOP - 6.0, w + 16.0, 8.0, frame);
        draw_rectangle(
            *x0 - 8.0,
            WIN_TOP - 6.0,
            8.0,
            WIN_BOTTOM - WIN_TOP + 12.0,
            frame,
        );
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
        // two panes, one mullion in the middle (clear of the faces inside)
        let mx = x0 + w / 2.0;
        draw_line(mx, WIN_TOP, mx, WIN_BOTTOM, 2.5, frame);
        // the promo screen fills grandma's window after the sale
        if i == 0 && f.facade == Facade::Nonstop {
            draw_ad_screen(
                Rect::new(
                    *x0 + 4.0,
                    WIN_TOP + 4.0,
                    w - 8.0,
                    WIN_BOTTOM - WIN_TOP - 8.0,
                ),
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
            let a = if i == 0 && f.facade == Facade::Nocturne {
                0.0
            } else {
                0.14
            };
            rect_v(*x0, GROUND_Y - 4.0, w, 26.0, alpha(col, a), alpha(col, 0.0));
        }
        if i == 0 && f.facade == Facade::Nocturne {
            // grandma's lamp: a halo on the glass and a warm pool out on the pavement and
            // across towards the platform — the light of the shot
            glow(
                LAMP_X,
                FLOOR_Y - 96.0,
                70.0,
                alpha(Color::from_hex(0xffe2b0), 0.35),
            );
            glow(LAMP_X - 20.0, GROUND_Y + 10.0, 150.0, alpha(c::AMBER, 0.35));
            quad(
                [
                    vec2(*x0, GROUND_Y - 2.0),
                    vec2(*x1, GROUND_Y - 2.0),
                    vec2(*x1 + 60.0, GROUND_Y + 70.0),
                    vec2(*x0 - 60.0, GROUND_Y + 70.0),
                ],
                [
                    alpha(c::AMBER, 0.4),
                    alpha(c::AMBER, 0.4),
                    alpha(c::AMBER, 0.0),
                    alpha(c::AMBER, 0.0),
                ],
            );
        }
    }
    draw_door(f, sk);
    if f.facade == Facade::Closed {
        // a note taped inside grandma's window: to let
        let (x0, _) = WINDOWS[0];
        let n = Rect::new(x0 + 14.0, WIN_TOP + 64.0, 50.0, 22.0);
        draw_rectangle(n.x, n.y, n.w, n.h, Color::from_hex(0xf3ecdc));
        world_text(
            "K PRONÁJMU",
            vec2(n.center().x, n.y + 14.0),
            7.0,
            c::INK,
            true,
        );
    }
}

/// The café's door under the sign (it faces the station, like the top-down café's): a wooden
/// frame, the glass with the room's light behind it, the handle, a step onto the pavement.
fn draw_door(f: &ExteriorFrame, sk: &Sky) {
    let (x0, x1) = DOOR;
    let w = x1 - x0;
    let frame = lit(c::WOOD_PLUM, sk, 1.2);
    let wood = lit(c::WOOD_DARK, sk, 1.0);
    // the frame and the leaf
    draw_rectangle(
        x0 - 6.0,
        DOOR_TOP - 6.0,
        w + 12.0,
        GROUND_Y - DOOR_TOP + 6.0,
        frame,
    );
    rect_v(x0, DOOR_TOP, w, GROUND_Y - DOOR_TOP, wood, shade(wood, 0.8));
    // the glass: the room behind it (lit at work, dim when closed, cold after the sale)
    let (top, bottom) = interior_light(f);
    let glass = Rect::new(x0 + 8.0, DOOR_TOP + 8.0, w - 16.0, 62.0);
    rect_v(glass.x, glass.y, glass.w, glass.h, top, bottom);
    quad(
        [
            vec2(glass.x + glass.w * 0.2, glass.y),
            vec2(glass.x + glass.w * 0.45, glass.y),
            vec2(glass.x + glass.w * 0.15, glass.bottom()),
            vec2(glass.x - glass.w * 0.05, glass.bottom()),
        ],
        [alpha(WHITE, 0.08); 4],
    );
    draw_rectangle_lines(glass.x, glass.y, glass.w, glass.h, 1.5, frame);
    // the lower panel and the handle
    let panel = Rect::new(
        x0 + 8.0,
        glass.bottom() + 10.0,
        w - 16.0,
        GROUND_Y - glass.bottom() - 18.0,
    );
    draw_rectangle_lines(panel.x, panel.y, panel.w, panel.h, 1.2, shade(wood, 0.7));
    draw_rectangle(
        x1 - 12.0,
        glass.bottom() + 2.0,
        4.0,
        14.0,
        lit(Color::from_hex(0xd9a85c), sk, 1.4),
    );
    // the step
    draw_rectangle(
        x0 - 10.0,
        GROUND_Y - 4.0,
        w + 20.0,
        5.0,
        lit(c::WALL_TRIM, sk, 1.0),
    );
    // light out of the door onto the pavement
    let spill = match f.facade {
        Facade::Nocturne => Some(c::AMBER),
        Facade::Nonstop => Some(NONSTOP_CYAN),
        _ => None,
    };
    if let Some(col) = spill {
        rect_v(
            x0,
            GROUND_Y - 2.0,
            w,
            20.0,
            alpha(col, 0.12),
            alpha(col, 0.0),
        );
    }
}

/// The sign, mounted on the fascia band above the shop windows (never over the glass or
/// anybody behind it).
fn draw_sign(f: &ExteriorFrame, sk: &Sky) {
    let (ft, fb) = FASCIA;
    let panel = Rect::new(
        SIGN_X - SIGN_HALF_W,
        ft + 5.0,
        2.0 * SIGN_HALF_W,
        fb - ft - 10.0,
    );
    match f.facade {
        Facade::Nocturne => nocturne_panel(panel, f.t, true, sk),
        Facade::Closed => nocturne_panel(panel, f.t, false, sk),
        Facade::Nonstop => nonstop_panel(panel, f.t),
        Facade::Changing => {
            // the franchise's panel bolted on; an installer up a ladder beside the door, in the
            // gap before the bar window, finishing the job
            nonstop_panel(panel, f.t);
            let lx = SIGN_X + 44.0;
            let rail = Color::from_hex(0xc9d2de);
            let top = fb + 2.0;
            let h = GROUND_Y - top;
            draw_line(lx - 16.0, GROUND_Y, lx - 8.0, top, 2.5, rail);
            draw_line(lx + 16.0, GROUND_Y, lx + 8.0, top, 2.5, rail);
            for r in 1..8 {
                let k = r as f32 / 8.0;
                draw_line(
                    lx - 16.0 + 8.0 * k,
                    GROUND_Y - h * k,
                    lx + 16.0 - 8.0 * k,
                    GROUND_Y - h * k,
                    2.0,
                    rail,
                );
            }
            let installer = installer_look(0);
            let bob = (f.t * 3.0).sin().abs() * 2.0;
            draw_person(
                &installer,
                &PersonPose {
                    feet: vec2(lx, top + 88.0 - bob),
                    facing: Facing::Up,
                    pose: Pose::Work,
                    t: f.t,
                },
            );
        }
    }
}

/// Café Nocturne's own violet sign on the fascia: lit (a soft holographic glow, the cup) or
/// switched off for good.
fn nocturne_panel(r: Rect, t: f32, on: bool, sk: &Sky) {
    let fl = if on {
        super::furniture::holo_flicker(t, 11)
    } else {
        0.0
    };
    if on {
        glow(
            r.center().x,
            r.center().y,
            r.w * 0.7,
            alpha(c::INDIGO_GLOW, 0.3 * fl),
        );
        rrect_v(
            r.x,
            r.y,
            r.w,
            r.h,
            8.0,
            alpha(Color::from_hex(0x3b3ea8), 0.8 * fl),
            alpha(Color::from_hex(0x5b3aa8), 0.75 * fl),
        );
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.5, alpha(c::INDIGO_SOFT, 0.95 * fl));
    } else {
        rrect(
            r.x,
            r.y,
            r.w,
            r.h,
            8.0,
            lit(Color::from_hex(0x2a2048), sk, 1.0),
        );
    }
    // the cup
    let ic = vec2(r.x + 22.0, r.center().y + 4.0);
    let cup = if on {
        alpha(c::AMBER, 0.95 * fl)
    } else {
        alpha(c::INDIGO_SOFT, 0.3)
    };
    rrect(ic.x - 7.0, ic.y - 9.0, 14.0, 10.0, 3.0, cup);
    draw_circle_lines(ic.x + 8.0, ic.y - 4.0, 3.0, 1.4, cup);
    world_text(
        "Café Nocturne",
        vec2(r.center().x + 12.0, r.center().y + 6.5),
        18.0,
        if on {
            alpha(Color::from_hex(0xeef0ff), fl)
        } else {
            alpha(c::INDIGO_SOFT, 0.35)
        },
        true,
    );
}

/// NONSTOP 24's LED panel on the fascia: a white frame, black glass, the cyan "24", a ticker.
fn nonstop_panel(r: Rect, t: f32) {
    glow(
        r.center().x,
        r.center().y,
        r.w * 0.75,
        alpha(NONSTOP_CYAN, 0.28),
    );
    draw_rectangle(
        r.x - 3.0,
        r.y - 3.0,
        r.w + 6.0,
        r.h + 6.0,
        alpha(NONSTOP_WHITE, 0.95),
    );
    draw_rectangle(r.x, r.y, r.w, r.h, Color::from_hex(0x05080d));
    draw_rectangle(r.x + 5.0, r.y + 4.0, 34.0, r.h - 8.0, NONSTOP_CYAN);
    world_text(
        "24",
        vec2(r.x + 22.0, r.center().y + 7.0),
        18.0,
        Color::from_hex(0x05080d),
        true,
    );
    world_text(
        "NONSTOP",
        vec2(r.x + 44.0 + (r.w - 48.0) / 2.0, r.center().y + 6.0),
        22.0,
        NONSTOP_WHITE,
        true,
    );
    let ty = r.bottom() - 5.0;
    draw_line(
        r.x + 44.0,
        ty,
        r.right() - 8.0,
        ty,
        1.0,
        alpha(NONSTOP_CYAN, 0.35),
    );
    let run = (t * 0.6).fract();
    let dx = r.x + 44.0 + run * (r.w - 66.0);
    draw_line(dx, ty, dx + 14.0, ty, 2.0, NONSTOP_CYAN);
}

/// Grandma's floor lamp carried at an angle (top-down scenes and the outside shots): its foot
/// at `foot`, the pole along `dir` (unit), `len` long, the shade at the far end, lit or not,
/// and two hands (`skin`) holding the pole.
pub fn draw_held_lamp(foot: Vec2, dir: Vec2, len: f32, lit: bool, skin: Color) {
    let d = dir.normalize_or_zero();
    let n = vec2(-d.y, d.x);
    let top = foot + d * len;
    let shade0 = foot + d * (len - 26.0);
    if lit {
        glow(shade0.x, shade0.y, 40.0, alpha(c::AMBER, 0.4));
    }
    // the foot: a brass disc seen edge-on
    let f0 = foot - n * 10.0;
    let f1 = foot + n * 10.0;
    draw_line(f0.x, f0.y, f1.x, f1.y, 5.0, Color::from_hex(0x8a6234));
    draw_line(
        f0.x,
        f0.y - 1.0,
        f1.x,
        f1.y - 1.0,
        2.0,
        Color::from_hex(0xd9a85c),
    );
    // the pole
    draw_line(
        foot.x,
        foot.y,
        shade0.x,
        shade0.y,
        2.4,
        Color::from_hex(0xb8894a),
    );
    // the shade: wide at the pole's end, narrow at the top
    let (lt, lb) = if lit {
        (Color::from_hex(0xffe2b0), Color::from_hex(0xffb35c))
    } else {
        (Color::from_hex(0xd8c6b0), Color::from_hex(0x9a8670))
    };
    let pts = [
        shade0 + n * 14.0,
        top + n * 8.0,
        top - n * 8.0,
        shade0 - n * 14.0,
    ];
    quad(pts, [lt, lt, lb, lb]);
    // the hands on the pole
    for k in [0.32, 0.52] {
        let h = foot + d * (len * k);
        draw_circle(h.x, h.y, 3.8, skin);
        draw_circle(h.x - 0.8, h.y - 0.8, 1.4, alpha(WHITE, 0.25));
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
        draw_line(
            x,
            GROUND_Y + 15.0,
            x - 4.0,
            GROUND_Y + 29.0,
            1.0,
            shade(street, 0.7),
        );
        x += 18.0;
    }
    // street lamps along the pavement
    // between the windows, never in front of the sign
    for lx in [
        -1500.0, -1060.0, -620.0, -250.0, 260.0, 960.0, 1400.0, 1840.0,
    ] {
        if lx < view.x - 40.0 || lx > view.right() + 40.0 {
            continue;
        }
        let iron = lit(Color::from_hex(0x2a2540), sk, 1.0);
        draw_rectangle(lx - 2.0, GROUND_Y - 150.0, 4.0, 150.0, iron);
        draw_rectangle(lx - 8.0, GROUND_Y - 156.0, 16.0, 8.0, iron);
        let on = 1.0 - (sk.day - 0.2).clamp(0.0, 1.0) * 1.6;
        if on > 0.0 {
            glow(lx, GROUND_Y - 150.0, 46.0, alpha(c::AMBER, 0.4 * on));
            draw_circle(
                lx,
                GROUND_Y - 148.0,
                3.0,
                alpha(Color::from_hex(0xfff1d6), on),
            );
        }
    }
    // snow lying on the pavement and the road
    if f.snow > 0.01 {
        let s = f.snow.min(1.0);
        rect_v(
            view.x - 10.0,
            GROUND_Y,
            view.w + 20.0,
            30.0,
            alpha(mix(Color::from_hex(0xe6e2f6), sk.key, 0.35), 0.8 * s),
            alpha(mix(Color::from_hex(0xb8b0dc), sk.key, 0.35), 0.7 * s),
        );
    }
    draw_street_reflections(view, f, sk);
    // a manhole in the road, breathing steam
    for mx in [-420.0, 1180.0] {
        if mx > view.x - 60.0 && mx < view.right() + 60.0 {
            facade::manhole_steam(mx, GROUND_Y + 23.0, f.t, 0.8, sk.key);
        }
    }
}

/// The damp pavement and road mirror the café's lights: the shop windows (warm, or the
/// franchise's cyan), the sign, the street lamps.
fn draw_street_reflections(view: Rect, f: &ExteriorFrame, sk: &Sky) {
    let wet = wetness(f);
    if wet <= 0.02 {
        return;
    }
    let (y, len) = (GROUND_Y + 2.0, 28.0);
    let window_col = match f.facade {
        Facade::Nocturne => Some(c::AMBER),
        Facade::Nonstop => Some(NONSTOP_CYAN),
        _ => None,
    };
    if let Some(col) = window_col {
        for (i, (x0, x1)) in WINDOWS.iter().enumerate() {
            let k = if i == 0 && f.facade == Facade::Nocturne {
                0.85
            } else {
                0.5
            };
            facade::wet_reflection((x0 + x1) / 2.0, x1 - x0, y, len, col, k * wet, f.t);
        }
        // the sign's glow
        let sign = if f.facade == Facade::Nocturne {
            c::INDIGO_GLOW
        } else {
            NONSTOP_WHITE
        };
        facade::wet_reflection(SIGN_X, SIGN_HALF_W * 1.6, y, len, sign, 0.35 * wet, f.t);
    }
    let on = 1.0 - (sk.day - 0.2).clamp(0.0, 1.0) * 1.6;
    if on > 0.0 {
        for lx in [
            -1500.0, -1060.0, -620.0, -250.0, 260.0, 960.0, 1400.0, 1840.0,
        ] {
            if lx > view.x - 40.0 && lx < view.right() + 40.0 {
                facade::wet_reflection(lx, 22.0, y, len, c::AMBER, 0.7 * on * wet, f.t);
            }
        }
    }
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
    // the old plate held at his side, ahead of him, his head and body in the clear
    let plate = Rect::new(x - 122.0, GROUND_Y - 60.0, 104.0, 24.0);
    rrect_v(
        plate.x,
        plate.y,
        plate.w,
        plate.h,
        6.0,
        Color::from_hex(0x3b3ea8),
        Color::from_hex(0x2a2070),
    );
    draw_rectangle_lines(
        plate.x,
        plate.y,
        plate.w,
        plate.h,
        1.2,
        alpha(c::INDIGO_SOFT, 0.6),
    );
    world_text(
        "Café Nocturne",
        vec2(plate.center().x, plate.y + 16.0),
        10.0,
        alpha(Color::from_hex(0xeef0ff), 0.75),
        true,
    );
    // his hand on its end
    draw_circle(plate.right() + 1.0, plate.center().y, 3.6, look.skin);
    // Šindelář out of the door with grandma's lamp and along the pavement to the van; the
    // camera's glide keeps pace with him
    let sx = (DOOR.0 + 0.5 * (DOOR.1 - DOOR.0) - 55.0 * t).max(VAN_X + 150.0);
    let walking = sx > VAN_X + 150.0;
    let pose = PersonPose {
        feet: vec2(sx, GROUND_Y + 4.0),
        facing: Facing::Left,
        pose: if walking { Pose::Walk } else { Pose::Idle },
        t,
    };
    let sl = sindelar_look();
    draw_person(&sl, &pose);
    // the lamp carried carefully across his body: its foot by his hip, the shade forward and
    // up, off the ground, moving with him
    let bob = if walking {
        (t * 9.0).sin().abs() * 1.5
    } else {
        0.0
    };
    draw_held_lamp(
        vec2(sx + 16.0, GROUND_Y - 32.0 - bob),
        vec2(-0.74, -0.67),
        104.0,
        true,
        sl.skin,
    );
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
    draw_line(
        view.x - 10.0,
        bed + 6.0,
        view.right() + 10.0,
        bed + 6.0,
        2.0,
        steel,
    );
    draw_line(
        view.x - 10.0,
        bed + 15.0,
        view.right() + 10.0,
        bed + 15.0,
        2.0,
        steel,
    );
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
    rrect_v(front, top, len, bottom - top, 22.0, body, shade(body, 0.75));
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
    rect_v(
        s.x,
        win.bottom(),
        s.w,
        s.bottom() - win.bottom(),
        wall,
        wall_lo,
    );
    draw_rectangle(s.x, win.y, win.x - s.x, win.h, wall);
    draw_rectangle(win.right(), win.y, s.right() - win.right(), win.h, wall);
    // rounded inner corners: a fan from each corner of the opening to its arc
    let pi = std::f32::consts::PI;
    for (corner, centre, a0) in [
        (vec2(win.x, win.y), vec2(win.x + r, win.y + r), pi),
        (
            vec2(win.right(), win.y),
            vec2(win.right() - r, win.y + r),
            1.5 * pi,
        ),
        (
            vec2(win.right(), win.bottom()),
            vec2(win.right() - r, win.bottom() - r),
            0.0,
        ),
        (
            vec2(win.x, win.bottom()),
            vec2(win.x + r, win.bottom() - r),
            0.5 * pi,
        ),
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
        (
            vec2(win.x + r, win.bottom()),
            vec2(win.right() - r, win.bottom()),
        ),
        (vec2(win.x, win.y + r), vec2(win.x, win.bottom() - r)),
        (
            vec2(win.right(), win.y + r),
            vec2(win.right(), win.bottom() - r),
        ),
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
        assert!(
            v.y < WIN_TOP && v.bottom() > GROUND_Y,
            "the windows and the pavement"
        );
    }

    #[test]
    fn the_lamp_stands_in_grandmas_window_and_the_sign_between_the_others() {
        let (x0, x1) = WINDOWS[0];
        assert!(LAMP_X > x0 && LAMP_X < x1);
        assert!(SIGN_X > WINDOWS[1].1 && SIGN_X < WINDOWS[2].0);
        const { assert!(VAN_X < HOUSE_X0, "the van waits past the house end") };
    }
}
