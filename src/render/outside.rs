//! The street behind the café walls: wet cobbles with puddles, a streetlamp, the road,
//! the platform edge, rails, a train, fog and city lights. Plus rain,
//! drops on the glass and the holographic sign.
//!
//! All stateless: the picture is a function of time `t` (handy for screenshots); the static
//! pavement is only recorded once per street rect (`draw_pavement`), and in the café baked
//! in screen pixels while the camera holds still ([`set_pavement_bake`]).

use std::cell::OnceCell;

use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use macroquad::prelude::*;

use super::colors as c;
use super::draw::*;
use super::furniture::holo_flicker;
use super::light::Light;
use crate::map::TILE;

/// Street bands from the bottom (by the café wall) upwards (into the distance).
#[derive(Debug, Clone, Copy)]
pub(super) struct Bands {
    pub sidewalk: (f32, f32),
    pub street: (f32, f32),
    pub platform: (f32, f32),
    pub tracks: (f32, f32),
    pub far: (f32, f32),
}

pub(super) fn bands(r: Rect) -> Bands {
    let b = r.y + r.h;
    let sw = (b - 1.5 * TILE, b);
    let st = (sw.0 - 1.7 * TILE, sw.0);
    let pl = (st.0 - 1.1 * TILE, st.0);
    let tr = (pl.0 - 1.2 * TILE, pl.0);
    let far = (r.y, tr.0);
    Bands {
        sidewalk: sw,
        street: st,
        platform: pl,
        tracks: tr,
        far,
    }
}

/// One house silhouette on the far side of the tracks.
#[derive(Debug, Clone, Copy)]
pub(super) struct FarHouse {
    pub x: f32,
    pub w: f32,
    /// The top of the walls (a pointed roof rises 18 px above it).
    pub top: f32,
    pub pointed: bool,
    pub i: u32,
}

/// The far houses (deterministic from the rect).
pub(super) fn far_houses(r: Rect) -> Vec<FarHouse> {
    let b = bands(r);
    let mut v = Vec::new();
    let mut x = r.x - 20.0;
    let mut i = 0u32;
    while x < r.x + r.w {
        let w = 60.0 + hash01(i * 3 + 1) * 90.0;
        let h = 30.0 + hash01(i * 3 + 2) * (b.far.1 - b.far.0 - 30.0).max(10.0) * 0.8;
        v.push(FarHouse {
            x,
            w,
            top: b.far.1 - h,
            pointed: hash01(i * 7) > 0.5,
            i,
        });
        x += w + 6.0 + hash01(i * 11) * 20.0;
        i += 1;
    }
    v
}

/// x coordinates of the streetlamps along the pavement.
pub(super) fn lamp_xs(r: Rect) -> impl Iterator<Item = f32> {
    let step = 7.0 * TILE;
    let first = (r.x / step).ceil() * step + 2.5 * TILE;
    (0..)
        .map(move |i| first + i as f32 * step)
        .take_while(move |x| *x < r.x + r.w)
        // none in front of the café's door (x 22–23, in the back wall since 0.3.11)
        .filter(|x| !(21.5 * TILE..24.5 * TILE).contains(x))
}

/// Street lights for `Lighting` (lamps, their reflections).
pub fn outside_lights(rect_world: Rect) -> Vec<Light> {
    let b = bands(rect_world);
    let mut v = Vec::new();
    for x in lamp_xs(rect_world) {
        let base = vec2(x, b.sidewalk.0 + 0.5 * TILE);
        v.push(Light::new(base, 3.2 * TILE, c::AMBER, 0.9).flicker(0.02));
        v.push(Light::new(
            base - vec2(0.0, 2.0 * TILE),
            0.9 * TILE,
            c::AMBER,
            0.8,
        ));
    }
    // cool platform lights
    let mut x = rect_world.x + 3.0 * TILE;
    while x < rect_world.x + rect_world.w {
        v.push(Light::new(
            vec2(x, b.platform.0 + 0.4 * TILE),
            2.2 * TILE,
            c::INDIGO_SOFT,
            0.45,
        ));
        x += 5.0 * TILE;
    }
    v
}

/// The pavement behind the café: a band of cobbles with wet highlights. Static, so it is
/// recorded once per street rect (≈ 1700 little rounded stones, ~45k vertices) and the
/// meshes are replayed every frame — the same triangles in the same order.
fn draw_pavement(r: Rect, wy0: f32, wy1: f32) {
    rect_v(
        r.x,
        wy0,
        r.w,
        wy1 - wy0,
        Color::from_hex(0x3a3352),
        Color::from_hex(0x2e2842),
    );
    let stone = 16.0;
    let mut row = 0;
    let mut yy = wy0 + 2.0;
    while yy < wy1 {
        let off = if row % 2 == 0 { 0.0 } else { stone / 2.0 };
        let mut xx = r.x - off;
        let mut k = 0;
        while xx < r.x + r.w {
            let v = hash2(row, k);
            let col = mix(Color::from_hex(0x4a4266), Color::from_hex(0x5a5078), v);
            rrect_v(
                xx + 1.0,
                yy + 1.0,
                stone - 2.0,
                stone * 0.7 - 2.0,
                3.0,
                col,
                shade(col, 0.8),
            );
            // wet highlight
            if v > 0.6 {
                line(
                    xx + 3.0,
                    yy + 2.5,
                    xx + stone - 6.0,
                    yy + 2.5,
                    1.0,
                    alpha(c::LAVENDER_RIM, 0.35),
                );
            }
            xx += stone;
            k += 1;
        }
        yy += stone * 0.7;
        row += 1;
    }
}

/// A recorded pavement: the street rect's bits, the bounds of what it paints, its meshes.
type RecordedPavement = ([u32; 4], Rect, Vec<macroquad::models::Mesh>);

thread_local! {
    /// Recorded pavements by street rect (the café, a cutscene, a polaroid may differ).
    static PAVEMENTS: std::cell::RefCell<Vec<RecordedPavement>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// The café's pavement baked into a screen-sized render target ([`set_pavement_bake`]).
    static PAVEMENT_BAKE: std::cell::RefCell<PavementBake> =
        std::cell::RefCell::new(PavementBake::default());
}

static SCREEN_SAMPLES: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);

/// The window's MSAA samples (set once at start-up): a bake of the screen uses as many,
/// so it holds the very pixels a direct draw would.
pub fn set_screen_samples(n: i32) {
    SCREEN_SAMPLES.store(n.max(1), std::sync::atomic::Ordering::Relaxed);
}

/// The pavement (~45k vertices of cobbles) baked in screen pixels.
///
/// While the world camera is drawn straight to the screen ([`set_pavement_bake`]), the
/// visible part of the café's pavement is rendered once into a render target with the
/// screen's MSAA, its pixels lined up 1:1 with the screen's, and drawn as one quad after
/// that: the same picture for 4 vertices (the MSAA resolve rounds a few edge pixels ±1–2
/// differently, nothing more). It is baked again when the camera
/// (pan / zoom), the window size or the street rect changes, and only once the camera has
/// held still for a frame: a moving camera draws the recorded pavement as before.
/// [`invalidate_pavement_bake`] forces a rebake (the pavement is a function of the street
/// rect alone: anything that paints on it must go into the key or call that).
#[derive(Default)]
struct PavementBake {
    /// The framebuffer being drawn to, while the café's world is drawn.
    target: Option<(u32, u32)>,
    /// The key of the previous frame's draw (camera, framebuffer, street).
    last: Option<[u32; 23]>,
    /// The key the bake holds, its world rect and target.
    baked: Option<([u32; 23], Rect, RenderTarget)>,
    /// The compositing material (premultiplied "over") and the baking one.
    mats: Option<(Material, Material)>,
}

/// Turns the screen-aligned pavement bake on while the café's world is drawn straight to
/// a `w`×`h` framebuffer (`Some`), off afterwards (`None`).
pub fn set_pavement_bake(target: Option<(u32, u32)>) {
    PAVEMENT_BAKE.with(|b| b.borrow_mut().target = target);
}

/// Throws the pavement bake away (it is made again on the next still frame).
pub fn invalidate_pavement_bake() {
    PAVEMENT_BAKE.with(|b| {
        let mut b = b.borrow_mut();
        b.baked = None;
        b.last = None;
    });
}

fn pavement_mats() -> (Material, Material) {
    let shader = || ShaderSource::Glsl {
        vertex: super::tiles::VERTEX,
        fragment: super::tiles::FRAGMENT,
    };
    // drawn into a clear target with a proper alpha "over": premultiplied colour, coverage
    // in alpha (the MSAA edges of the band) ...
    let bake = load_material(
        shader(),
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
    .expect("pavement bake shader");
    // ... and laid over the street premultiplied
    let over = load_material(
        shader(),
        MaterialParams {
            pipeline_params: PipelineParams {
                color_blend: Some(BlendState::new(
                    Equation::Add,
                    BlendFactor::One,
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
    .expect("pavement over shader");
    (over, bake)
}

/// Bounds of what `meshes` paint.
fn mesh_bounds(meshes: &[macroquad::models::Mesh]) -> Rect {
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for v in meshes.iter().flat_map(|m| &m.vertices) {
        lo = lo.min(v.position.truncate());
        hi = hi.max(v.position.truncate());
    }
    if lo.x > hi.x {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    }
    Rect::new(lo.x, lo.y, hi.x - lo.x, hi.y - lo.y)
}

/// The part of `bounds` on a `fw`×`fh` framebuffer under the camera matrix `m`, grown to
/// whole pixels: (pixel rect, the world rect that maps onto exactly those pixels).
/// `None` when it is off screen or the camera is not a plain 2D one.
fn pixel_snap(m: Mat4, fw: f32, fh: f32, bounds: Rect) -> Option<(Rect, Rect)> {
    if m.x_axis.y != 0.0 || m.y_axis.x != 0.0 || m.x_axis.x == 0.0 || m.y_axis.y == 0.0 {
        return None;
    }
    let px = |wx: f32| (m.x_axis.x * wx + m.w_axis.x + 1.0) * 0.5 * fw;
    let py = |wy: f32| (1.0 - (m.y_axis.y * wy + m.w_axis.y)) * 0.5 * fh;
    let wx = |px: f32| (px / fw * 2.0 - 1.0 - m.w_axis.x) / m.x_axis.x;
    let wy = |py: f32| (1.0 - py / fh * 2.0 - m.w_axis.y) / m.y_axis.y;
    let (x0, x1) = (px(bounds.x), px(bounds.x + bounds.w));
    let (y0, y1) = (py(bounds.y), py(bounds.y + bounds.h));
    let (x0, x1) = (x0.min(x1).floor().max(0.0), x0.max(x1).ceil().min(fw));
    let (y0, y1) = (y0.min(y1).floor().max(0.0), y0.max(y1).ceil().min(fh));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (a, b) = (wx(x0), wx(x1));
    let (c, d) = (wy(y0), wy(y1));
    Some((
        Rect::new(x0, y0, x1 - x0, y1 - y0),
        Rect::new(a.min(b), c.min(d), (b - a).abs(), (d - c).abs()),
    ))
}

fn draw_pavement_cached(r: Rect, wy0: f32, wy1: f32) {
    let key = [r.x, r.y, r.w, r.h].map(f32::to_bits);
    PAVEMENTS.with(|p| {
        let mut p = p.borrow_mut();
        if !p.iter().any(|(k, _, _)| *k == key) {
            if p.len() >= 4 {
                p.remove(0);
            }
            let meshes = record(|| draw_pavement(r, wy0, wy1));
            p.push((key, mesh_bounds(&meshes), meshes));
        }
        let Some((_, bounds, meshes)) = p.iter().find(|(k, _, _)| *k == key) else {
            return;
        };
        if !draw_pavement_baked(key, *bounds, meshes) {
            for m in meshes {
                macroquad::models::draw_mesh(m);
            }
        }
    });
}

/// Draws the pavement from (or into, then from) the bake; false = draw it directly.
fn draw_pavement_baked(street: [u32; 4], bounds: Rect, meshes: &[macroquad::models::Mesh]) -> bool {
    PAVEMENT_BAKE.with(|b| {
        let mut b = b.borrow_mut();
        let Some((fw, fh)) = b.target else {
            return false;
        };
        let samples = SCREEN_SAMPLES.load(std::sync::atomic::Ordering::Relaxed);
        let gl = unsafe { get_internal_gl() };
        if samples > 1 && !gl.quad_context.info().features.resolve_attachments {
            return false;
        }
        let m = gl.quad_gl.get_projection_matrix();
        let mut key = [0u32; 23];
        key[..16].copy_from_slice(&m.to_cols_array().map(f32::to_bits));
        key[16..18].copy_from_slice(&[fw, fh]);
        key[18..22].copy_from_slice(&street);
        key[22] = samples as u32;
        let still = b.last == Some(key);
        b.last = Some(key);
        let Some((px, world)) = pixel_snap(m, fw as f32, fh as f32, bounds) else {
            // off screen (or an odd camera: draw it directly)
            return m.x_axis.y == 0.0 && m.y_axis.x == 0.0;
        };
        let fresh = b.baked.as_ref().is_some_and(|(k, _, _)| *k == key);
        if !fresh {
            if !still {
                return false;
            }
            // the camera held still: bake what's on screen
            let (w, h) = (px.w as u32, px.h as u32);
            let rt = match b.baked.take() {
                Some((_, _, rt))
                    if rt.texture.width() as u32 == w && rt.texture.height() as u32 == h =>
                {
                    rt
                }
                _ => {
                    crate::profile::count(crate::profile::Counter::RenderTargets, 1);
                    let rt = render_target_ex(
                        w,
                        h,
                        RenderTargetParams {
                            sample_count: samples,
                            ..Default::default()
                        },
                    );
                    rt.texture.set_filter(FilterMode::Nearest);
                    rt
                }
            };
            let bake = b.mats.get_or_insert_with(pavement_mats).1.clone();
            push_camera_state();
            // rows in the screen's order (not the usual upside-down target): the MSAA
            // samples then sit where the screen's do and the edges come out the same
            let mut cam = Camera2D::from_display_rect(world);
            cam.zoom.y = -cam.zoom.y;
            cam.render_target = Some(rt.clone());
            set_camera(&cam);
            clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
            gl_use_material(&bake);
            for mesh in meshes {
                macroquad::models::draw_mesh(mesh);
            }
            gl_use_default_material();
            pop_camera_state();
            b.baked = Some((key, world, rt));
        }
        let Some((_, world, rt)) = &b.baked else {
            return false;
        };
        let over = &b.mats.as_ref().expect("made with the bake").0;
        gl_use_material(over);
        draw_texture_ex(
            &rt.texture,
            world.x,
            world.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(world.size()),
                // (baked the right way up, see above)
                flip_y: false,
                ..Default::default()
            },
        );
        gl_use_default_material();
        true
    })
}

/// The street behind the café in the world rect `rect_world` (bottom = the café's back wall),
/// at the story's station.
pub fn draw_outside(rect_world: Rect, t: f32) {
    draw_outside_at(rect_world, t, crate::sim::STORY_TOWN);
}

/// [`draw_outside`] with the town on the platform's name board (a Sandbox café in Kraków
/// doesn't sit at Praha-Holešovice).
pub fn draw_outside_at(rect_world: Rect, t: f32, station: &str) {
    let r = rect_world;
    let b = bands(r);

    // ── distance: sky, fog, silhouettes of houses with windows
    rect_v(
        r.x,
        b.far.0,
        r.w,
        b.far.1 - b.far.0,
        c::VIOLET_NIGHT_0,
        c::VIOLET_NIGHT_1,
    );
    for house in far_houses(r) {
        let FarHouse {
            x,
            w,
            top,
            pointed,
            i,
        } = house;
        let h = b.far.1 - top;
        let col = mix(
            Color::from_hex(0x1d1636),
            Color::from_hex(0x2a2048),
            hash01(i * 5),
        );
        rect_v(x, top, w, h, col, shade(col, 0.85));
        // roofs: sometimes pointed
        if pointed {
            poly(
                &[
                    vec2(x - 4.0, top),
                    vec2(x + w + 4.0, top),
                    vec2(x + w / 2.0, top - 18.0),
                ],
                col,
            );
        }
        // warm windows
        let cols = (w / 14.0) as i32;
        let rows = (h / 16.0) as i32;
        for cy in 0..rows {
            for cx in 0..cols {
                let k = i * 131 + (cy * 17 + cx) as u32;
                if hash01(k) > 0.72 {
                    let wx = x + 6.0 + cx as f32 * 14.0;
                    let wy = top + 8.0 + cy as f32 * 16.0;
                    let warm = hash01(k + 9) > 0.3;
                    let wc = if warm { c::AMBER } else { c::INDIGO_SOFT };
                    let on = 0.7 + 0.3 * noise1(t * 0.2, k);
                    rect_v(
                        wx,
                        wy,
                        6.0,
                        7.0,
                        alpha(wc, 0.85 * on),
                        alpha(shade(wc, 0.8), 0.85 * on),
                    );
                }
            }
        }
    }
    // fog
    rect_v(
        r.x,
        b.far.1 - 50.0,
        r.w,
        50.0,
        alpha(Color::from_hex(0x4a3f7a), 0.0),
        alpha(Color::from_hex(0x4a3f7a), 0.55),
    );

    // ── rails
    let (ty0, ty1) = b.tracks;
    rect_v(
        r.x,
        ty0,
        r.w,
        ty1 - ty0,
        Color::from_hex(0x2a2538),
        Color::from_hex(0x221e30),
    );
    let mut sx = r.x;
    while sx < r.x + r.w {
        rect_v(
            sx,
            ty0 + 14.0,
            9.0,
            ty1 - ty0 - 28.0,
            Color::from_hex(0x3b3044),
            Color::from_hex(0x2c2434),
        );
        sx += 22.0;
    }
    for ry in [ty0 + 24.0, ty1 - 24.0] {
        draw_line(r.x, ry, r.x + r.w, ry, 3.0, Color::from_hex(0x6b6f8a));
        draw_line(
            r.x,
            ry - 1.0,
            r.x + r.w,
            ry - 1.0,
            1.0,
            alpha(c::LAVENDER_RIM, 0.6),
        );
    }

    // ── platform: concrete and the yellow tactile strip at the edge
    let (py0, py1) = b.platform;
    rect_v(
        r.x,
        py0,
        r.w,
        py1 - py0,
        Color::from_hex(0x5a5470),
        Color::from_hex(0x4a4560),
    );
    rect_v(
        r.x,
        py0,
        r.w,
        6.0,
        Color::from_hex(0xd8b24a),
        Color::from_hex(0xb8902e),
    );
    draw_line(r.x, py0 + 7.0, r.x + r.w, py0 + 7.0, 1.0, alpha(BLACK, 0.3));
    // reflections of the platform lamps on wet concrete
    let mut px = r.x + 3.0 * TILE;
    while px < r.x + r.w {
        rect_v(
            px - 2.0,
            py0 - 3.0 * TILE * 0.0 + 10.0,
            4.0,
            py1 - py0 - 12.0,
            alpha(c::INDIGO_SOFT, 0.25),
            alpha(c::INDIGO_SOFT, 0.0),
        );
        // platform lamp post
        draw_line(
            px,
            py0 + 12.0,
            px,
            py0 - 40.0,
            2.0,
            Color::from_hex(0x3a3550),
        );
        rrect(
            px - 8.0,
            py0 - 44.0,
            16.0,
            4.0,
            2.0,
            Color::from_hex(0x3a3550),
        );
        glow(px, py0 - 40.0, 14.0, alpha(c::INDIGO_SOFT, 0.5));
        px += 5.0 * TILE;
    }
    // station name board (wider for a longer name)
    let sign_x = r.x + r.w * 0.62;
    let station = match station.trim() {
        "" => crate::sim::STORY_TOWN,
        s => s,
    }
    .to_uppercase();
    let board_w = (world_text_width(&station, 12.0) + 24.0).max(156.0);
    rrect_v(
        sign_x - board_w / 2.0,
        py0 + 14.0,
        board_w,
        22.0,
        4.0,
        Color::from_hex(0x2f3b7a),
        Color::from_hex(0x232c60),
    );
    world_text(
        &station,
        vec2(sign_x, py0 + 30.0),
        12.0,
        WHITE,
        true,
    );
    draw_line(
        sign_x - 30.0,
        py0 + 36.0,
        sign_x - 30.0,
        py1,
        2.0,
        Color::from_hex(0x3a3550),
    );
    draw_line(
        sign_x + 30.0,
        py0 + 36.0,
        sign_x + 30.0,
        py1,
        2.0,
        Color::from_hex(0x3a3550),
    );

    // ── road: wet asphalt with reflections
    let (sy0, sy1) = b.street;
    rect_v(
        r.x,
        sy0,
        r.w,
        sy1 - sy0,
        Color::from_hex(0x2b2740),
        Color::from_hex(0x332d4a),
    );
    let mut dx = r.x + 10.0;
    let mid = (sy0 + sy1) / 2.0;
    while dx < r.x + r.w {
        rrect(
            dx,
            mid - 2.0,
            34.0,
            4.0,
            2.0,
            alpha(Color::from_hex(0xc9c2e0), 0.35),
        );
        dx += 70.0;
    }
    for lx in lamp_xs(r) {
        // a long trembling reflection of the lamp
        for k in 0..6 {
            let yy = sy0 + 6.0 + k as f32 * (sy1 - sy0 - 10.0) / 6.0;
            let wob = (t * 2.0 + k as f32 * 1.3).sin() * 3.0;
            let w = 10.0 - k as f32 * 0.8;
            rrect(
                lx - w / 2.0 + wob,
                yy,
                w,
                6.0,
                3.0,
                alpha(c::AMBER, 0.18 - k as f32 * 0.02),
            );
        }
    }
    // kerb
    rect_v(
        r.x,
        sy1 - 4.0,
        r.w,
        6.0,
        Color::from_hex(0x6a6488),
        Color::from_hex(0x4a4566),
    );

    // a manhole in the road now and then, breathing steam into the night (never in front of
    // the café's door)
    let step = 11.0 * TILE;
    let mut mx = (r.x / step).ceil() * step + 5.5 * TILE;
    while mx < r.x + r.w {
        let by_lamp = lamp_xs(r).any(|lx| (lx - mx).abs() < 1.5 * TILE);
        if !by_lamp && !(19.0 * TILE..27.0 * TILE).contains(&mx) {
            let my = b.street.0 + (b.street.1 - b.street.0) * 0.62;
            let iron = Color::from_hex(0x221e30);
            ellipse(mx, my, 15.0, 11.0, shade(iron, 0.8));
            ellipse(mx, my - 0.5, 12.5, 9.0, iron);
            for k in 0..3 {
                let dy = -4.0 + k as f32 * 4.0;
                draw_line(mx - 8.0, my + dy, mx + 8.0, my + dy, 0.8, shade(iron, 1.5));
            }
            super::facade::steam_puffs(mx, my - 4.0, t, 0.7, Color::from_hex(0x3a3366));
        }
        mx += step;
    }
    // ── pavement: cobbles (static: recorded once, see `draw_pavement`)
    let (wy0, wy1) = b.sidewalk;
    draw_pavement_cached(r, wy0, wy1);
    // puddles with reflections and rings from the drops
    let mut pi = 0u32;
    let mut pxx = r.x + 40.0;
    while pxx < r.x + r.w {
        let w = 40.0 + hash01(pi * 3) * 60.0;
        let cy = wy0 + 14.0 + hash01(pi * 3 + 1) * (wy1 - wy0 - 28.0);
        let cx = pxx + w / 2.0;
        ellipse_v(
            cx,
            cy,
            w / 2.0,
            9.0,
            Color::from_hex(0x1f1a38),
            Color::from_hex(0x2a2250),
        );
        // reflection of the sky and the lamp
        for lx in lamp_xs(r) {
            if (lx - cx).abs() < w / 2.0 + 10.0 {
                ellipse(lx, cy, 4.0, 7.0, alpha(c::AMBER, 0.55));
                glow(lx, cy, 14.0, alpha(c::AMBER, 0.3));
            }
        }
        draw_line(
            cx - w * 0.3,
            cy - 3.0,
            cx + w * 0.1,
            cy - 4.0,
            1.0,
            alpha(c::LAVENDER_RIM, 0.4),
        );
        for k in 0..2 {
            let life = 1.1;
            let a = ((t + hash01(pi * 13 + k) * life) % life) / life;
            let rx = cx + (hash01(pi * 7 + k + (t / life) as u32 * 3) - 0.5) * w * 0.7;
            let ry = cy + (hash01(pi * 5 + k) - 0.5) * 8.0;
            draw_ellipse_lines(
                rx,
                ry,
                1.0 + a * 7.0,
                0.5 + a * 2.6,
                0.0,
                1.0,
                alpha(c::LAVENDER_RIM, 0.45 * (1.0 - a)),
            );
        }
        pxx += w + 80.0 + hash01(pi * 9) * 140.0;
        pi += 1;
    }

    // ── streetlamps
    for lx in lamp_xs(r) {
        let base = vec2(lx, wy0 + 0.5 * TILE);
        soft_shadow(base.x + 4.0, base.y + 2.0, 12.0, 4.0, 0.4);
        ellipse_v(
            base.x,
            base.y,
            7.0,
            3.0,
            Color::from_hex(0x3a3550),
            Color::from_hex(0x221e30),
        );
        rect_v(
            base.x - 2.0,
            base.y - 2.1 * TILE,
            4.0,
            2.1 * TILE,
            Color::from_hex(0x4a4566),
            Color::from_hex(0x2a2540),
        );
        let head = base - vec2(0.0, 2.1 * TILE);
        capsule(
            head,
            head + vec2(12.0, -4.0),
            2.0,
            Color::from_hex(0x4a4566),
        );
        let bulb = head + vec2(14.0, 0.0);
        rrect_v(
            bulb.x - 8.0,
            bulb.y - 6.0,
            16.0,
            6.0,
            3.0,
            Color::from_hex(0x4a4566),
            Color::from_hex(0x2a2540),
        );
        glow(bulb.x, bulb.y + 2.0, 26.0, alpha(c::AMBER, 0.45));
        ellipse(bulb.x, bulb.y + 1.0, 6.0, 2.0, Color::from_hex(0xfff0c8));
        // cone of light with rain
        quad(
            [
                bulb + vec2(-5.0, 2.0),
                bulb + vec2(5.0, 2.0),
                bulb + vec2(34.0, 120.0),
                bulb + vec2(-34.0, 120.0),
            ],
            [
                alpha(c::AMBER, 0.14),
                alpha(c::AMBER, 0.14),
                alpha(c::AMBER, 0.0),
                alpha(c::AMBER, 0.0),
            ],
        );
    }
}

/// Train length and where it is: the x of its nose for `progress` (see [`draw_train`]).
const TRAIN_LEN: f32 = 14.0 * TILE;
const TRAIN_CAR: f32 = 3.5 * TILE;

fn train_x(r: Rect, progress: f32) -> f32 {
    r.x + r.w - (r.w + TRAIN_LEN + 2.0 * TILE) * progress
}

/// The lit carriage windows of a passing train as x-runs `(x0, x1)` in world px — exactly
/// where [`draw_train`] draws them, so the light through the café windows moves with the
/// train (`Lighting::train_sweep`).
pub fn train_window_runs(rect_world: Rect, progress: f32) -> Vec<(f32, f32)> {
    if !(0.0..=1.0).contains(&progress) {
        return Vec::new();
    }
    let x = train_x(rect_world, progress);
    let mut runs: Vec<(f32, f32)> = Vec::new();
    let mut cx = x + 30.0;
    while cx < x + TRAIN_LEN - 20.0 {
        if (cx - x) % TRAIN_CAR < TRAIN_CAR - 30.0 {
            match runs.last_mut() {
                Some(last) if cx - last.1 < 8.0 => last.1 = cx + 22.0,
                _ => runs.push((cx, cx + 22.0)),
            }
        }
        cx += 28.0;
    }
    runs
}

/// A train on the far tracks. `progress` 0..1 — passing right to left; outside — nothing.
pub fn draw_train(rect_world: Rect, progress: f32, t: f32) {
    if !(0.0..=1.0).contains(&progress) {
        return;
    }
    let r = rect_world;
    let b = bands(r);
    let len = TRAIN_LEN;
    let x = train_x(r, progress);
    let (ty0, ty1) = b.tracks;
    let bot = ty1 - 14.0;
    let h = 58.0;
    let top = bot - h;
    // body with a streamlined nose on the left
    rrect_v(
        x,
        top,
        len,
        h,
        14.0,
        Color::from_hex(0x3a3f6a),
        Color::from_hex(0x1f2140),
    );
    ellipse_v(
        x + 10.0,
        top + h * 0.55,
        26.0,
        h * 0.45,
        Color::from_hex(0x3a3f6a),
        Color::from_hex(0x23264a),
    );
    // indigo light band
    rect_v(
        x + 20.0,
        bot - 14.0,
        len - 30.0,
        3.0,
        c::INDIGO_GLOW,
        c::INDIGO,
    );
    glow(x + 8.0, bot - 22.0, 18.0, alpha(WHITE, 0.6));
    // carriage windows (warm), passengers' silhouettes
    let car = TRAIN_CAR;
    let mut cx = x + 30.0;
    let mut k = 0u32;
    while cx < x + len - 20.0 {
        let in_car = (cx - x) % car;
        if in_car < car - 30.0 {
            let wc = mix(Color::from_hex(0xfff0d0), c::AMBER, hash01(k) * 0.6);
            rrect_v(cx, top + 10.0, 22.0, 22.0, 4.0, wc, shade(wc, 0.85));
            if hash01(k + 7) > 0.6 {
                ellipse(
                    cx + 11.0,
                    top + 26.0,
                    5.0,
                    6.0,
                    alpha(Color::from_hex(0x3a2f45), 0.7),
                );
                ellipse(
                    cx + 11.0,
                    top + 17.0,
                    3.6,
                    3.8,
                    alpha(Color::from_hex(0x3a2f45), 0.7),
                );
            }
        }
        cx += 28.0;
        k += 1;
    }
    // speed glints
    for i in 0..6 {
        let yy = top + 6.0 + i as f32 * 9.0;
        let ox = ((t * 900.0 + i as f32 * 130.0) % (len + 200.0)) - 100.0;
        draw_line(
            x + ox,
            yy,
            x + ox + 60.0,
            yy,
            1.0,
            alpha(c::LAVENDER_RIM, 0.25),
        );
    }
    // soft glow on the rails
    glow(
        x + len / 2.0,
        ty0 + (ty1 - ty0) * 0.7,
        len * 0.45,
        alpha(c::AMBER, 0.12),
    );
}

// ───────────────────────── rain ─────────────────────────

/// Rain. Stateless: set the strength and wind, draw with any `t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weather {
    /// 0 — dry, 1 — ordinary rain, 2 — downpour.
    pub intensity: f32,
    /// Slant of the streaks (x share per unit of fall).
    pub wind: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Weather {
            intensity: 1.0,
            wind: 0.18,
        }
    }
}

impl Weather {
    /// Rain streaks and splashes in a world rect (outside). Two parallax layers.
    pub fn draw_rain(&self, rect_world: Rect, t: f32) {
        if self.intensity <= 0.01 {
            return;
        }
        let r = rect_world;
        let area = r.w * r.h / (TILE * TILE);
        let n = (area * 5.0 * self.intensity) as u32;
        for layer in 0..2u32 {
            let (speed, len, thick, a) = if layer == 0 {
                (520.0, 12.0, 0.9, 0.16)
            } else {
                (760.0, 20.0, 1.3, 0.24)
            };
            let count = if layer == 0 { n } else { n / 2 };
            for i in 0..count {
                let k = i * 2 + layer * 7919;
                let x0 = r.x + hash01(k) * r.w;
                let ph = hash01(k + 1);
                let travel = r.h + len;
                let y = r.y + ((ph * travel + t * speed * (0.85 + ph * 0.3)) % travel) - len;
                let x = x0 + (y - r.y) * self.wind;
                let x = r.x + (x - r.x).rem_euclid(r.w);
                let col = Color::new(0.78, 0.8, 1.0, a);
                draw_line(x, y, x + self.wind * len, y + len, thick, col);
            }
        }
        // splashes on the ground
        let splashes = (r.w / TILE * 2.5 * self.intensity) as u32;
        for i in 0..splashes {
            let life = 0.45;
            let ph = hash01(i * 3 + 11);
            let cycle = ((t + ph * life) / life).floor() as u32;
            let a = ((t + ph * life) % life) / life;
            let x = r.x + hash01(i * 7 + cycle * 13) * r.w;
            let y = r.y + r.h * (0.45 + hash01(i * 5 + cycle * 17) * 0.55);
            draw_ellipse_lines(
                x,
                y,
                1.0 + a * 5.0,
                0.6 + a * 1.8,
                0.0,
                0.9,
                Color::new(0.8, 0.82, 1.0, 0.4 * (1.0 - a)),
            );
        }
    }

    /// Drops and trickles on a window pane (`glass` — `window_glass_rect`).
    pub fn draw_window_rain(&self, glass: Rect, t: f32) {
        if self.intensity <= 0.01 {
            return;
        }
        let g = glass;
        let seed = (g.x as i32 as u32).wrapping_mul(2654435761);
        // small resting drops
        for i in 0..(10.0 * self.intensity) as u32 {
            let x = g.x + 2.0 + hash01(seed + i * 3) * (g.w - 4.0);
            let y = g.y + 2.0 + hash01(seed + i * 3 + 1) * (g.h - 4.0);
            ellipse(x, y, 0.9, 1.1, Color::new(0.85, 0.88, 1.0, 0.35));
        }
        // running drops: "stick, then slide"
        for i in 0..(4.0 * self.intensity).ceil() as u32 {
            let speed = 14.0 + hash01(seed + i * 5) * 20.0;
            let ph = hash01(seed + i * 5 + 1) * 10.0;
            let tt = t + ph;
            let stick = (tt * 0.7).floor() + ((tt * 0.7).fract()).powf(3.0);
            let travel = g.h + 10.0;
            let y = g.y + (stick * speed * 1.4) % travel - 4.0;
            let lane = ((stick * speed * 1.4) / travel).floor() as u32;
            let x = g.x + 3.0 + hash01(seed + i * 5 + 2 + lane * 31) * (g.w - 6.0);
            if y < g.y || y > g.y + g.h - 1.0 {
                continue;
            }
            let tail = (y - g.y).min(14.0);
            draw_line(x, y - tail, x, y, 1.0, Color::new(0.8, 0.84, 1.0, 0.22));
            ellipse(x, y, 1.3, 1.7, Color::new(0.9, 0.92, 1.0, 0.6));
            ellipse(x - 0.4, y - 0.5, 0.4, 0.4, alpha(WHITE, 0.9));
        }
    }
}

// ───────────────────────── sign ─────────────────────────

thread_local! {
    static FONT: OnceCell<Option<Font>> = const { OnceCell::new() };
    /// World text changes raster size with the zoom: new glyphs are cached between batches
    /// (see `ui::text::GlyphCache`), never in the middle of one.
    static GLYPHS: crate::ui::text::GlyphCache = crate::ui::text::GlyphCache::default();
}

fn prepare_glyphs(font: Option<&Font>, text: &str, fs: u16) {
    if let Some(f) = font {
        GLYPHS.with(|g| g.prepare(f, text, fs));
    }
}

fn with_font<R>(f: impl FnOnce(Option<&Font>) -> R) -> R {
    FONT.with(|cell| {
        let font = cell.get_or_init(|| {
            load_ttf_font_from_bytes(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")).ok()
        });
        f(font.as_ref())
    })
}

/// Text in world coordinates (crisp at any zoom). `y` is the baseline.
pub fn world_text(text: &str, pos: Vec2, size: f32, col: Color, centered: bool) {
    world_text_rot(text, pos, size, col, centered, 0.0);
}

/// Like [`world_text`], rotated by `rotation` radians around `pos`.
pub fn world_text_rot(text: &str, pos: Vec2, size: f32, col: Color, centered: bool, rotation: f32) {
    with_font(|font| {
        let (fs, scale, aspect) = camera_font_scale(size);
        prepare_glyphs(font, text, fs);
        let dim = measure_text(text, font, fs, scale);
        let off = if centered { dim.width / 2.0 } else { 0.0 };
        let (s, c0) = rotation.sin_cos();
        draw_text_ex(
            text,
            pos.x - off * c0,
            pos.y - off * s,
            TextParams {
                font,
                font_size: fs,
                font_scale: scale,
                font_scale_aspect: aspect,
                color: col,
                rotation,
            },
        );
    });
}

/// The width of `text` at `size` in the current camera's units.
pub fn world_text_width(text: &str, size: f32) -> f32 {
    with_font(|font| {
        let (fs, scale, _) = camera_font_scale(size);
        prepare_glyphs(font, text, fs);
        measure_text(text, font, fs, scale).width
    })
}

/// A flickering holographic sign (`pos` = bottom centre, on its projector post).
pub fn draw_holo_sign(pos: Vec2, text: &str, t: f32) {
    holo_sign(pos, text, t, true);
}

/// The same sign mounted on the café's wall over its door (0.3.11: the door faces the
/// station): no post, two brackets on the wall top. `pos` is where the post's foot would be
/// ([`WALL_SIGN_DROP`] below the panel), so [`super::season::draw_sign_season`] fits it too.
pub fn draw_holo_sign_on_wall(pos: Vec2, text: &str, t: f32) {
    holo_sign(pos, text, t, false);
}

/// How far below a sign's panel its `pos` (a post's foot) is.
pub const WALL_SIGN_DROP: f32 = 70.0;

/// Two short brackets and a shadow under a wall-mounted panel (`x`, `bottom`, `w`).
fn wall_brackets(x: f32, bottom: f32, w: f32) {
    soft_shadow(x + w / 2.0 + 3.0, bottom + 7.0, w * 0.42, 4.0, 0.4);
    for bx in [x + w * 0.2, x + w * 0.8] {
        rect_v(
            bx - 2.0,
            bottom - 2.0,
            4.0,
            9.0,
            Color::from_hex(0x4a4566),
            Color::from_hex(0x2a2540),
        );
    }
}

fn holo_sign(pos: Vec2, text: &str, t: f32, post: bool) {
    let fl = holo_flicker(t, 11);
    let w = (text.chars().count() as f32 * 11.0 + 40.0).max(90.0);
    let h = 34.0;
    let (x, y) = (pos.x - w / 2.0, pos.y - WALL_SIGN_DROP - h);
    if !post {
        wall_brackets(x, y + h, w);
    } else {
        holo_post(pos, x, y, w, h, fl);
    }
    holo_panel(pos, text, t, (x, y, w, h), fl);
}

fn holo_post(pos: Vec2, x: f32, y: f32, w: f32, h: f32, fl: f32) {
    // projector post
    soft_shadow(pos.x + 3.0, pos.y, 14.0, 5.0, 0.45);
    rect_v(
        pos.x - 2.0,
        pos.y - 70.0,
        4.0,
        70.0,
        Color::from_hex(0x4a4566),
        Color::from_hex(0x2a2540),
    );
    ellipse(pos.x, pos.y - 70.0, 7.0, 2.6, Color::from_hex(0x2a2540));
    quad(
        [
            vec2(pos.x - 3.0, pos.y - 71.0),
            vec2(pos.x + 3.0, pos.y - 71.0),
            vec2(x + w, y + h),
            vec2(x, y + h),
        ],
        [
            alpha(c::INDIGO_GLOW, 0.4 * fl),
            alpha(c::INDIGO_GLOW, 0.4 * fl),
            alpha(c::INDIGO_GLOW, 0.05),
            alpha(c::INDIGO_GLOW, 0.05),
        ],
    );
}

fn holo_panel(pos: Vec2, text: &str, t: f32, (x, y, w, h): (f32, f32, f32, f32), fl: f32) {
    glow(
        pos.x,
        y + h / 2.0,
        w * 0.75,
        alpha(c::INDIGO_GLOW, 0.3 * fl),
    );
    rrect_v(
        x,
        y,
        w,
        h,
        8.0,
        alpha(Color::from_hex(0x3b3ea8), 0.55 * fl),
        alpha(Color::from_hex(0x5b3aa8), 0.5 * fl),
    );
    let edge = alpha(c::INDIGO_SOFT, 0.95 * fl);
    draw_rectangle_lines(x, y, w, h, 1.5, edge);
    // cup icon
    let ic = vec2(x + 16.0, y + h / 2.0 + 4.0);
    rrect(
        ic.x - 6.0,
        ic.y - 8.0,
        12.0,
        9.0,
        3.0,
        alpha(c::AMBER, 0.95 * fl),
    );
    draw_circle_lines(ic.x + 7.0, ic.y - 4.0, 2.6, 1.4, alpha(c::AMBER, 0.95 * fl));
    for i in 0..2 {
        let sx = ic.x - 2.0 + i as f32 * 4.0;
        let wv = (t * 3.0 + i as f32 * 2.0).sin() * 1.5;
        draw_line(
            sx,
            ic.y - 10.0,
            sx + wv,
            ic.y - 15.0,
            1.2,
            alpha(WHITE, 0.6 * fl),
        );
    }
    world_text(
        text,
        vec2(x + 30.0 + (w - 30.0) / 2.0, y + h / 2.0 + 6.0),
        16.0,
        alpha(Color::from_hex(0xeef0ff), fl),
        true,
    );
    // scan line + a horizontal "glitch"
    let scan = (t * 0.8).fract();
    draw_line(
        x + 2.0,
        y + scan * h,
        x + w - 2.0,
        y + scan * h,
        1.0,
        alpha(WHITE, 0.2 * fl),
    );
    if fl < 0.8 {
        let gy = y + h * hash01((t * 20.0) as u32);
        draw_line(
            x - 6.0,
            gy,
            x + w + 6.0,
            gy,
            2.0,
            alpha(c::VIOLET_SOFT, 0.5),
        );
    }
}

/// Cold LED white of the NONSTOP 24 brand (the café's own sign is a cosy, cracked violet).
pub const NONSTOP_WHITE: Color = Color::from_hex(0xf4fbff);
/// The brand's cyan.
pub const NONSTOP_CYAN: Color = Color::from_hex(0x38e1ff);

/// The franchise's LED sign after the sale (`pos` = bottom centre, on the same post as
/// [`draw_holo_sign`]): NONSTOP 24, sharp corners, cold white and cyan, never a flicker and
/// never a cracked letter. A thin ticker line underneath says it is always open.
pub fn draw_nonstop_sign(pos: Vec2, t: f32) {
    nonstop_sign(pos, t, true);
}

/// [`draw_nonstop_sign`] mounted on the wall over the door (see [`draw_holo_sign_on_wall`]).
pub fn draw_nonstop_sign_on_wall(pos: Vec2, t: f32) {
    nonstop_sign(pos, t, false);
}

fn nonstop_sign(pos: Vec2, t: f32, post: bool) {
    let (w, h) = (176.0, 44.0);
    let drop = if post { 72.0 } else { WALL_SIGN_DROP };
    let (x, y) = (pos.x - w / 2.0, pos.y - drop - h);
    if post {
        // a steel mast, not a projector
        soft_shadow(pos.x + 3.0, pos.y, 14.0, 5.0, 0.45);
        rect_v(
            pos.x - 2.5,
            pos.y - 72.0,
            5.0,
            72.0,
            Color::from_hex(0xc9d2de),
            Color::from_hex(0x6d7a8a),
        );
    } else {
        wall_brackets(x, y + h, w);
    }
    glow(pos.x, y + h / 2.0, w * 0.8, alpha(NONSTOP_CYAN, 0.28));
    // the panel: black glass in a white frame
    draw_rectangle(
        x - 3.0,
        y - 3.0,
        w + 6.0,
        h + 6.0,
        alpha(NONSTOP_WHITE, 0.95),
    );
    draw_rectangle(x, y, w, h, Color::from_hex(0x05080d));
    // the logo block: a cyan square with "24"
    draw_rectangle(x + 6.0, y + 6.0, 34.0, h - 12.0, NONSTOP_CYAN);
    world_text(
        "24",
        vec2(x + 23.0, y + h / 2.0 + 7.0),
        18.0,
        Color::from_hex(0x05080d),
        true,
    );
    world_text(
        "NONSTOP",
        vec2(x + 46.0 + (w - 50.0) / 2.0, y + h / 2.0 + 3.0),
        22.0,
        NONSTOP_WHITE,
        true,
    );
    // ticker: OPEN ALWAYS, a moving dash of cyan
    let ty = y + h - 7.0;
    draw_line(
        x + 46.0,
        ty,
        x + w - 8.0,
        ty,
        1.0,
        alpha(NONSTOP_CYAN, 0.35),
    );
    let run = (t * 0.6).fract();
    let dx = x + 46.0 + run * (w - 68.0);
    draw_line(dx, ty, dx + 14.0, ty, 2.0, NONSTOP_CYAN);
}

/// The promo screen the franchise put in the café window (`glass` = the window's glass,
/// several panes): cold, bright, running through its colours — and nobody behind it.
pub fn draw_ad_screen(glass: Rect, t: f32) {
    let cycle = [
        Color::from_hex(0x38e1ff),
        Color::from_hex(0xf4fbff),
        Color::from_hex(0x7cf7c5),
        Color::from_hex(0x9db7ff),
    ];
    let k = t * 0.35;
    let i = k.floor() as usize % cycle.len();
    let f = k.fract();
    let col = mix(
        cycle[i],
        cycle[(i + 1) % cycle.len()],
        (f * 4.0 - 3.0).clamp(0.0, 1.0),
    );
    draw_rectangle(
        glass.x,
        glass.y,
        glass.w,
        glass.h,
        Color::from_hex(0x061019),
    );
    draw_rectangle(
        glass.x + 2.0,
        glass.y + 2.0,
        glass.w - 4.0,
        glass.h - 4.0,
        alpha(col, 0.32),
    );
    draw_rectangle_lines(
        glass.x + 1.0,
        glass.y + 1.0,
        glass.w - 2.0,
        glass.h - 2.0,
        2.0,
        NONSTOP_WHITE,
    );
    let c = glass.center();
    world_text(
        "NONSTOP 24",
        vec2(c.x, c.y + 1.0),
        13.0,
        NONSTOP_WHITE,
        true,
    );
    world_text(
        "OTEVŘENO VŽDY",
        vec2(c.x, c.y + 11.0),
        7.5,
        alpha(col, 0.95),
        true,
    );
    // a scan line wipes over it
    let sy = glass.y + (t * 0.9).fract() * glass.h;
    draw_line(
        glass.x + 2.0,
        sy,
        glass.x + glass.w - 2.0,
        sy,
        1.0,
        alpha(WHITE, 0.25),
    );
}

/// The window Lida's lamp stands in: the run of panes (`glass`, one rect per window tile)
/// next to the lamp at `lamp` (its top-left, world px), as one rect. `None` = the lamp
/// stands by no window.
pub fn lamp_window(glass: &[Rect], lamp: Vec2) -> Option<Rect> {
    let lc = lamp + vec2(0.5, 0.5) * TILE;
    let near = |g: &Rect| {
        (g.center().x - lc.x).abs() <= 1.6 * TILE && (g.center().y - lc.y).abs() <= 2.0 * TILE
    };
    let first = *glass
        .iter()
        .filter(|g| near(g))
        .min_by(|a, b| a.center().distance(lc).total_cmp(&b.center().distance(lc)))?;
    // grow along the row while the panes touch
    let mut run = first;
    loop {
        let next = glass.iter().find(|g| {
            (g.y - run.y).abs() < 1.0
                && !(g.x >= run.x && g.x + g.w <= run.x + run.w)
                && (g.x - (run.x + run.w)).abs() < 16.0
                || (g.y - run.y).abs() < 1.0
                    && !(g.x >= run.x && g.x + g.w <= run.x + run.w)
                    && (run.x - (g.x + g.w)).abs() < 16.0
        });
        match next {
            Some(g) => run = run.combine_with(*g),
            None => break,
        }
    }
    Some(run)
}

/// Lida's lamp seen in the window: the panes of `glass` glow warm (`k` 0..1 — off .. on).
pub fn draw_window_lamp_glass(glass: Rect, k: f32, t: f32) {
    if k <= 0.01 {
        return;
    }
    let breathe = 0.92 + 0.08 * (t * 1.3).sin();
    draw_rectangle(
        glass.x,
        glass.y,
        glass.w,
        glass.h,
        alpha(c::AMBER, 0.28 * k * breathe),
    );
    glow(
        glass.center().x,
        glass.center().y,
        glass.w * 0.45,
        alpha(c::AMBER, 0.35 * k),
    );
}

/// The light a lit window throws out onto the sidewalk (`glass` = the window, `sidewalk_y` =
/// the street side of the wall): a warm pool from Lida's lamp, or the cold glare of the promo
/// screen. `k` 0..1.
pub fn window_spill_lights(glass: Rect, sidewalk_y: f32, warm: bool, k: f32) -> Vec<Light> {
    if k <= 0.01 {
        return Vec::new();
    }
    let (col, inten) = if warm {
        (c::AMBER, 1.05)
    } else {
        (NONSTOP_CYAN, 0.9)
    };
    let cx = glass.center().x;
    vec![
        Light::new(
            vec2(cx, sidewalk_y - 0.4 * TILE),
            2.4 * TILE,
            col,
            inten * k,
        ),
        Light::new(glass.center(), 1.3 * TILE, col, 0.8 * inten * k),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pavement_bake_lines_up_with_whole_screen_pixels() {
        // a 1000×500 world view on a 2000×1000 framebuffer, panned off the pixel grid
        let cam = Camera2D::from_display_rect(Rect::new(3.37, -11.2, 1000.0, 500.0));
        let m = cam.matrix();
        let (px, world) =
            pixel_snap(m, 2000.0, 1000.0, Rect::new(10.3, 20.6, 100.0, 50.0)).unwrap();
        // whole pixels, covering the bounds
        for v in [px.x, px.y, px.w, px.h] {
            assert_eq!(v, v.round());
        }
        assert!(world.x <= 10.3 && world.x + world.w >= 110.3);
        assert!(world.y <= 20.6 && world.y + world.h >= 70.6);
        // 2 px per world unit: the world rect is the pixel rect's exact preimage
        assert!((world.w * 2.0 - px.w).abs() < 1e-3 && (world.h * 2.0 - px.h).abs() < 1e-3);
        // off screen: nothing to bake or draw
        assert!(pixel_snap(m, 2000.0, 1000.0, Rect::new(5000.0, 0.0, 10.0, 10.0)).is_none());
        // a rotated camera is not snapped
        let mut r = cam;
        r.rotation = 30.0;
        assert!(pixel_snap(r.matrix(), 2000.0, 1000.0, Rect::new(10.0, 20.0, 5.0, 5.0)).is_none());
    }

    #[test]
    fn street_bands_are_ordered_bottom_up() {
        let r = Rect::new(0.0, -8.0 * TILE, 30.0 * TILE, 6.5 * TILE);
        let b = bands(r);
        assert_eq!(b.sidewalk.1, r.y + r.h);
        assert!(b.sidewalk.0 > b.street.0 && b.street.0 > b.platform.0);
        assert!(b.platform.0 > b.tracks.0 && b.tracks.0 > b.far.0);
        assert!(b.far.1 > b.far.0, "room left for the town");
    }

    #[test]
    fn lamps_stay_inside_the_strip() {
        let r = Rect::new(-128.0, 0.0, 40.0 * TILE, 400.0);
        let xs: Vec<f32> = lamp_xs(r).collect();
        assert!(!xs.is_empty());
        assert!(xs.iter().all(|x| *x >= r.x && *x < r.x + r.w));
    }
}
