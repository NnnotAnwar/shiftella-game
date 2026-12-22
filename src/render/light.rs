//! Night lighting: a light map in a render target, laid over the world as a "2× multiply".
//!
//! How it works:
//! 1. `begin` remembers the world camera and the overall darkness colour (`ambient`).
//! 2. `add_light` / `add_quad` collect sources (no GPU calls).
//! 3. `apply` draws the light map (half resolution) = ambient/2 + Σ lights (additive),
//!    then lays it on the screen with the blend `src·dst + dst·src` = 2·world·light.
//!    So 0.5 in the map = the world as is, less = darker, more = overexposed
//!    (warm lamp pools really "glow" instead of just being "less dark").
//! 4. A soft additive glow (bloom-lite) around bright lamps on top.
//!
//! Works on macOS GL (GLSL 100, like macroquad's own shaders).

use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use macroquad::prelude::*;

use super::colors as c;
use super::draw::{alpha, glow, hash01, mix, noise1, radial};
use crate::map::TILE;

/// A point light (a pool on the floor / wall) in world pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub pos: Vec2,
    pub radius: f32,
    pub color: Color,
    /// 1.0 in the centre ≈ +100 % of the world's brightness over the darkness.
    pub intensity: f32,
    /// Flicker amplitude 0..1 (candle ~0.12, lamp ~0.03).
    pub flicker: f32,
}

impl Light {
    pub fn new(pos: Vec2, radius: f32, color: Color, intensity: f32) -> Light {
        Light {
            pos,
            radius,
            color,
            intensity,
            flicker: 0.0,
        }
    }
    pub fn flicker(self, amount: f32) -> Light {
        Light {
            flicker: amount,
            ..self
        }
    }
    /// The glow of a phone screen (for the blackout).
    pub fn phone(pos: Vec2) -> Light {
        Light::new(pos, 0.9 * TILE, c::INDIGO_SOFT, 0.45).flicker(0.05)
    }
    /// A candle on a table (for the blackout).
    pub fn candle(pos: Vec2) -> Light {
        Light::new(pos, 1.5 * TILE, c::AMBER_DEEP, 0.6).flicker(0.12)
    }
    /// A soft lavender "spotlight" on a cutscene actor.
    pub fn actor_spot(feet: Vec2) -> Light {
        Light::new(feet - vec2(0.0, 30.0), 1.8 * TILE, c::LAVENDER_RIM, 0.55)
    }
}

/// Darkness by night progress: 0.0 — 22:00 (violet dusk),
/// ~0.55 — 3:00 (the deepest indigo night), 1.0 — 6:00 (blue pre-dawn).
/// The value multiplies the world's brightness (1,1,1 = no darkening).
pub fn ambient_for(night_progress: f32) -> Color {
    let p = night_progress.clamp(0.0, 1.0);
    let dusk = Color::new(0.56, 0.44, 0.78, 1.0);
    let night = Color::new(0.30, 0.28, 0.54, 1.0);
    let deep = Color::new(0.25, 0.24, 0.48, 1.0);
    let predawn = Color::new(0.48, 0.56, 0.82, 1.0);
    if p < 0.3 {
        mix(dusk, night, p / 0.3)
    } else if p < 0.6 {
        mix(night, deep, (p - 0.3) / 0.3)
    } else if p < 0.85 {
        mix(deep, mix(deep, predawn, 0.5), (p - 0.6) / 0.25)
    } else {
        mix(mix(deep, predawn, 0.5), predawn, (p - 0.85) / 0.15)
    }
}

/// Blackout darkness: only candles and phones give light.
pub fn ambient_blackout() -> Color {
    Color::new(0.13, 0.12, 0.25, 1.0)
}

const VERTEX: &str = r#"#version 100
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

/// Additive light: colour × alpha is added to the map.
const FRAG_ADD: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    vec4 c = color * texture2D(Texture, uv);
    gl_FragColor = vec4(c.rgb * c.a, c.a);
}"#;

/// Laying the light map on: output its colour (+ dithering against banding); the blend does 2·src·dst.
const FRAG_MUL: &str = r#"#version 100
precision mediump float;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    vec3 l = texture2D(Texture, uv).rgb;
    float n = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    l += (n - 0.5) / 255.0;
    gl_FragColor = vec4(l, 1.0);
}"#;

/// `Camera2D` isn't `Clone` — copy it by hand (no render target needed).
fn copy_cam(v: &Camera2D) -> Camera2D {
    Camera2D {
        target: v.target,
        zoom: v.zoom,
        offset: v.offset,
        rotation: v.rotation,
        render_target: None,
        viewport: v.viewport,
    }
}

/// Any light shape (a window, a train's beam).
#[derive(Debug, Clone, Copy)]
struct LightQuad {
    p: [Vec2; 4],
    c: [Color; 4],
}

/// The lighting system. Create it once (`Lighting::new()`), then every frame:
/// `begin` → `add_light`… → `apply`.
pub struct Lighting {
    rt: Option<RenderTarget>,
    rt_size: (u32, u32),
    add_mat: Material,
    mul_mat: Material,
    lights: Vec<Light>,
    quads: Vec<LightQuad>,
    /// Rects pulled toward "the world as is" (0.5 in the map), see [`Lighting::add_steady`].
    steady: Vec<(Rect, f32)>,
    windows: Vec<Rect>,
    ambient: Color,
    view: Option<Camera2D>,
    time: f32,
    /// Light map resolution relative to the screen (0.5 = half, soft and fast).
    pub resolution: f32,
    /// A soft additive glow of bright sources on top (0 = off).
    pub bloom: f32,
    /// The hall's coziness 0..1 (0.5 = neutral): higher = warmer lamps, softer shadows,
    /// more bloom (`design/handson.md` §11.3). See also `draw_dust_motes`.
    pub coziness: f32,
    /// Rain on the windows 0..2 (`Weather::intensity`): the panes of moonlight on the floor
    /// get the moving shadows of the streaks running down the glass. 0 = dry.
    pub window_rain: f32,
    /// The render target the view camera draws into (`None` = the screen).
    out: Option<RenderTarget>,
}

impl Default for Lighting {
    fn default() -> Self {
        Self::new()
    }
}

impl Lighting {
    pub fn new() -> Lighting {
        let add_mat = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX,
                fragment: FRAG_ADD,
            },
            MaterialParams {
                pipeline_params: PipelineParams {
                    color_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::One,
                        BlendFactor::One,
                    )),
                    alpha_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::Zero,
                        BlendFactor::One,
                    )),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .expect("light add shader");
        let mul_mat = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX,
                fragment: FRAG_MUL,
            },
            MaterialParams {
                pipeline_params: PipelineParams {
                    color_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::Value(BlendValue::DestinationColor),
                        BlendFactor::Value(BlendValue::SourceColor),
                    )),
                    alpha_blend: Some(BlendState::new(
                        Equation::Add,
                        BlendFactor::Zero,
                        BlendFactor::One,
                    )),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .expect("light multiply shader");
        Lighting {
            rt: None,
            rt_size: (0, 0),
            add_mat,
            mul_mat,
            lights: Vec::with_capacity(128),
            quads: Vec::with_capacity(32),
            steady: Vec::new(),
            windows: Vec::new(),
            ambient: WHITE,
            view: None,
            time: 0.0,
            resolution: 0.5,
            bloom: 1.0,
            coziness: 0.5,
            window_rain: 0.0,
            out: None,
        }
    }

    /// Start a frame. `view` — the camera the world is drawn to the screen with
    /// (`WorldCamera::to_camera2d()`), `ambient` — from `ambient_for` / `ambient_blackout`.
    /// A view camera with a `render_target` lights that target instead of the screen
    /// (used for polaroid snapshots).
    pub fn begin(&mut self, view: &Camera2D, ambient: Color) {
        self.view = Some(copy_cam(view));
        self.out = view.render_target.clone();
        self.ambient = ambient;
        self.lights.clear();
        self.quads.clear();
        self.steady.clear();
        self.time = get_time() as f32;
    }

    /// Set the time used for flicker (default: `get_time()`); useful for screenshots.
    pub fn set_time(&mut self, t: f32) {
        self.time = t;
    }

    pub fn add_light(&mut self, light: Light) {
        self.lights.push(light);
    }

    /// Any convex light quad with a colour per vertex (alpha = strength).
    pub fn add_quad(&mut self, p: [Vec2; 4], c: [Color; 4]) {
        self.quads.push(LightQuad { p, c });
    }

    /// A world rect whose light is pulled toward "as is" (0.5 in the map) by `amount`
    /// (0..1) after every light: a sign meant to be read keeps its own colours — no window
    /// panes or lamp glare across its face, no night murk over its chalk.
    pub fn add_steady(&mut self, r: Rect, amount: f32) {
        self.steady.push((r, amount.clamp(0.0, 1.0)));
    }

    /// Window panes (world rects of the glass, see `window_glass_rect`).
    /// Needed for the cool light from the windows and for `train_sweep`.
    pub fn set_windows(&mut self, glass: Vec<Rect>) {
        self.windows = glass;
    }

    pub fn windows(&self) -> &[Rect] {
        &self.windows
    }

    /// Cool moon-and-streetlamp light from the windows: trapezoids on the floor. `strength` 0..1.
    pub fn add_window_light(&mut self, strength: f32) {
        let col = Color::from_hex(0x8ea6ff);
        for i in 0..self.windows.len() {
            let g = self.windows[i];
            let floor = g.y + g.h + 0.9 * TILE; // bottom of the wall
            let a = alpha(col, 0.32 * strength);
            // the glass itself glows
            self.add_quad(
                [
                    vec2(g.x, g.y),
                    vec2(g.x + g.w, g.y),
                    vec2(g.x + g.w, g.y + g.h),
                    vec2(g.x, g.y + g.h),
                ],
                [alpha(col, 0.5 * strength); 4],
            );
            self.add_soft_beam(
                g.x + 2.0,
                g.x + g.w - 2.0,
                floor,
                2.4 * TILE,
                0.45 * TILE,
                a,
            );
            self.add_window_panes(g, floor, strength, i as u32);
        }
    }

    /// Coloured light from the windows (the fireworks outside, `render::fireworks`): the glass
    /// and a short beam on the floor in `col`, `strength` 0..1.
    pub fn add_window_tint(&mut self, col: Color, strength: f32) {
        if strength <= 0.01 {
            return;
        }
        for i in 0..self.windows.len() {
            let g = self.windows[i];
            let floor = g.y + g.h + 0.9 * TILE;
            self.add_quad(
                [
                    vec2(g.x, g.y),
                    vec2(g.x + g.w, g.y),
                    vec2(g.x + g.w, g.y + g.h),
                    vec2(g.x, g.y + g.h),
                ],
                [alpha(col, 0.4 * strength); 4],
            );
            self.add_soft_beam(
                g.x + 2.0,
                g.x + g.w - 2.0,
                floor,
                2.0 * TILE,
                0.45 * TILE,
                alpha(col, 0.22 * strength),
            );
        }
    }

    /// The window's four panes laid on the floor as soft lavender patches (stretched and
    /// drifting right with distance, like the beam), split by the shadows of the glazing
    /// bars. In the rain each pane is cut into strips whose light wavers and dips as the
    /// streaks run down the glass.
    fn add_window_panes(&mut self, g: Rect, floor: f32, strength: f32, seed: u32) {
        let col = Color::from_hex(0x9fb0ff);
        let top = floor + 0.12 * TILE;
        let depth = 1.5 * TILE;
        // the glazing bars as in `tiles::draw_window`: one upright, one transom at 38 %
        let bar = 3.0;
        let mx = g.w / 2.0;
        let split = 0.38;
        let skew = |y: f32| 0.22 * (y - floor);
        let rain = self.window_rain.clamp(0.0, 2.0);
        let t = self.time;
        // dry: one patch per pane; rain: strips that can each be shadowed
        let cols = if rain > 0.01 { 6 } else { 1 };
        for (ry0, ry1) in [(0.0, split), (split, 1.0)] {
            let y0 = top + ry0 * depth + if ry0 > 0.0 { bar * 0.5 } else { 0.0 };
            let y1 = top + ry1 * depth - if ry1 < 1.0 { bar * 0.5 } else { 0.0 };
            // fade with depth: the far end of the patch is dimmer
            let fade = |y: f32| 1.0 - 0.6 * ((y - top) / depth).clamp(0.0, 1.0);
            for (cx0, cx1) in [(2.0, mx - bar * 0.5), (mx + bar * 0.5, g.w - 2.0)] {
                let w = (cx1 - cx0) / cols as f32;
                for k in 0..cols {
                    let (a, b) = (g.x + cx0 + k as f32 * w, g.x + cx0 + (k + 1) as f32 * w);
                    let mut i = 0.26 * strength;
                    if rain > 0.01 {
                        let s = seed
                            .wrapping_mul(97)
                            .wrapping_add((cx0 as u32) * 13 + k as u32);
                        // a streak passes this strip now and then: its shadow dips the light
                        let n = noise1(t * (0.6 + 0.5 * hash01(s)) + hash01(s ^ 7) * 40.0, s);
                        let dip = ((n - 0.55) / 0.45).clamp(0.0, 1.0);
                        i *= 1.0 - (0.25 + 0.45 * dip) * (rain * 0.7).min(1.0);
                    }
                    let (c0, c1) = (alpha(col, i * fade(y0)), alpha(col, i * fade(y1)));
                    self.add_quad(
                        [
                            vec2(a + skew(y0), y0),
                            vec2(b + skew(y0), y0),
                            vec2(b + skew(y1), y1),
                            vec2(a + skew(y1), y1),
                        ],
                        [c0, c0, c1, c1],
                    );
                }
            }
        }
    }

    /// Light of a passing train: its lit carriage windows shine through the café windows
    /// and onto the floor, exactly where the train is (`street` — the same rect as
    /// `outside::draw_train`). `progress` 0..1 — from appearing to leaving (outside — nothing).
    pub fn train_sweep(&mut self, progress: f32, street: Rect) {
        if !(0.0..=1.0).contains(&progress) || self.windows.is_empty() {
            return;
        }
        let fade = (progress * (1.0 - progress) * 4.0).clamp(0.0, 1.0).sqrt();
        let col = Color::from_hex(0xfff0d8);
        let k = 0.5 * fade;
        for (bx0, bx1) in super::outside::train_window_runs(street, progress) {
            for wi in 0..self.windows.len() {
                let g = self.windows[wi];
                let l = bx0.max(g.x);
                let r = bx1.min(g.x + g.w);
                if r <= l {
                    continue;
                }
                let floor = g.y + g.h + 0.9 * TILE;
                // a band on the glass and a stretched pool on the floor (shifted — the light falls at an angle)
                self.add_quad(
                    [
                        vec2(l, g.y),
                        vec2(r, g.y),
                        vec2(r, g.y + g.h),
                        vec2(l, g.y + g.h),
                    ],
                    [alpha(col, k * 1.2); 4],
                );
                self.add_soft_beam(l, r, floor, 3.2 * TILE, 0.9 * TILE, alpha(col, k));
            }
        }
    }

    /// A beam of light onto the floor from the segment [x0, x1] on line `y`: widens and fades downwards,
    /// soft edges (fading bands at the sides), `skew` — drift to the right.
    fn add_soft_beam(&mut self, x0: f32, x1: f32, y: f32, len: f32, skew: f32, col: Color) {
        let z = alpha(col, 0.0);
        let feather = 0.35 * TILE;
        let spread = 0.35 * TILE;
        let (bl, br) = (x0 - spread + skew, x1 + spread + skew);
        let y1 = y + len;
        self.add_quad(
            [vec2(x0, y), vec2(x1, y), vec2(br, y1), vec2(bl, y1)],
            [col, col, z, z],
        );
        self.add_quad(
            [
                vec2(x0 - feather * 0.4, y),
                vec2(x0, y),
                vec2(bl, y1),
                vec2(bl - feather, y1),
            ],
            [z, col, z, z],
        );
        self.add_quad(
            [
                vec2(x1, y),
                vec2(x1 + feather * 0.4, y),
                vec2(br + feather, y1),
                vec2(br, y1),
            ],
            [col, z, z, z],
        );
    }

    fn ensure_rt(&mut self) -> RenderTarget {
        let (sw, sh) = match &self.out {
            Some(o) => (o.texture.width(), o.texture.height()),
            None => (screen_width(), screen_height()),
        };
        let w = ((sw * self.resolution) as u32).max(1);
        let h = ((sh * self.resolution) as u32).max(1);
        if self.rt.is_none() || self.rt_size != (w, h) {
            let rt = render_target(w, h);
            crate::profile::count(crate::profile::Counter::RenderTargets, 1);
            rt.texture.set_filter(FilterMode::Linear);
            self.rt = Some(rt);
            self.rt_size = (w, h);
        }
        self.rt.clone().expect("light rt")
    }

    fn flicker_k(&self, l: &Light, i: usize) -> f32 {
        // calm motion (Settings → Accessibility): lamps burn steady
        if l.flicker <= 0.0 || crate::ui::motion::calm() {
            return 1.0;
        }
        let seed = (l.pos.x as i32 as u32).wrapping_mul(7) ^ (l.pos.y as i32 as u32) ^ i as u32;
        let n = noise1(self.time * 9.0 + hash01(seed) * 50.0, seed) * 0.7
            + noise1(self.time * 23.0, seed.wrapping_add(5)) * 0.3;
        1.0 - l.flicker + l.flicker * 2.0 * n
    }

    /// Draw the light map and lay it over the world already drawn.
    /// Afterwards the world camera `view` is active again (emotes / selection can be drawn).
    pub fn apply(&mut self) {
        let Some(view) = self.view.as_ref().map(copy_cam) else {
            return;
        };
        let rt = self.ensure_rt();
        // 1) the light map: the same world camera, but into the render target
        //    (on this macOS GL the RT texture and the screen agree in Y, no flip)
        let light_cam = Camera2D {
            target: view.target,
            zoom: view.zoom,
            offset: view.offset,
            rotation: view.rotation,
            render_target: Some(rt.clone()),
            viewport: None,
        };
        set_camera(&light_cam);
        let grade = CozyGrade::from_coziness(self.coziness);
        let a = grade.ambient(self.ambient);
        clear_background(Color::new(a.r * 0.5, a.g * 0.5, a.b * 0.5, 1.0));
        gl_use_material(&self.add_mat);
        for (i, l) in self.lights.iter().enumerate() {
            let k = self.flicker_k(l, i) * l.intensity * 0.5 * grade.light_gain;
            let lc = grade.light_color(l.color);
            let col = Color::new(lc.r, lc.g, lc.b, k.min(1.0));
            radial(
                l.pos.x,
                l.pos.y,
                l.radius,
                l.radius * 0.92,
                col,
                alpha(col, 0.0),
            );
        }
        for q in &self.quads {
            let mut cc = q.c;
            for col in &mut cc {
                col.a *= 0.5;
            }
            super::draw::quad(q.p, cc);
        }
        gl_use_default_material();
        // (an ordinary "over": the map goes toward 0.5 there)
        for (r, a) in &self.steady {
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.5, 0.5, 0.5, *a));
        }

        // 2) onto the screen (or the output target): 2 × world × light
        let view = Camera2D {
            render_target: self.out.clone(),
            ..view
        };
        match &self.out {
            None => {
                set_default_camera();
                gl_use_material(&self.mul_mat);
                draw_texture_ex(
                    &rt.texture,
                    0.0,
                    0.0,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(screen_width(), screen_height())),
                        ..Default::default()
                    },
                );
            }
            Some(_) => {
                // the light map covers exactly the view: draw it over the view's world rect
                set_camera(&view);
                gl_use_material(&self.mul_mat);
                let hw = 1.0 / view.zoom.x.abs();
                let hh = 1.0 / view.zoom.y.abs();
                draw_texture_ex(
                    &rt.texture,
                    view.target.x - hw,
                    view.target.y - hh,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(2.0 * hw, 2.0 * hh)),
                        flip_y: view.zoom.y < 0.0,
                        ..Default::default()
                    },
                );
            }
        }
        gl_use_default_material();

        // 3) a soft glow around bright warm sources
        set_camera(&view);
        let bloom = self.bloom * grade.bloom;
        if bloom > 0.0 {
            for (i, l) in self.lights.iter().enumerate() {
                if l.intensity < 0.5 {
                    continue;
                }
                let k = self.flicker_k(l, i);
                glow(
                    l.pos.x,
                    l.pos.y,
                    l.radius * 0.45,
                    alpha(grade.light_color(l.color), 0.05 * l.intensity * k * bloom),
                );
            }
        }
    }

    /// Dust motes drifting slowly in the warm lamp pools — only at high coziness
    /// (fades in from 0.6). Call after `apply` (the world camera is active).
    pub fn draw_dust_motes(&self, t: f32) {
        let k = ((self.coziness - 0.6) / 0.3).clamp(0.0, 1.0);
        if k <= 0.0 {
            return;
        }
        for l in &self.lights {
            // lamps: warm, strong, wide (not candles, phones or the street)
            let warm = l.color.r > l.color.b + 0.2;
            if !warm || l.intensity < 0.8 || l.radius < 2.5 * TILE || l.radius > 3.6 * TILE {
                continue;
            }
            let seed = (l.pos.x as i32 as u32).wrapping_mul(31) ^ (l.pos.y as i32 as u32);
            for i in 0..9u32 {
                let ph = hash01(seed.wrapping_add(i * 7));
                // a slow drift inside a column above the pool, looping
                let life = 9.0 + ph * 6.0;
                let a = ((t + ph * life) % life) / life;
                let x = l.pos.x
                    + (hash01(seed.wrapping_add(i * 7 + 1)) - 0.5) * l.radius * 0.9
                    + (t * 0.3 + ph * 9.0).sin() * 8.0;
                let y = l.pos.y + 0.3 * l.radius - a * l.radius * 1.1;
                let fade = (a * (1.0 - a) * 4.0).min(1.0);
                let tw = 0.6 + 0.4 * (t * 1.7 + ph * 20.0).sin();
                let r = 0.7 + hash01(seed.wrapping_add(i * 7 + 2)) * 0.9;
                let col = mix(l.color, WHITE, 0.6);
                glow(x, y, r * 3.0, alpha(col, 0.18 * fade * tw * k));
                draw_circle(x, y, r * 0.6, alpha(col, 0.55 * fade * tw * k));
            }
        }
    }
}

/// How the coziness value shapes the light (warmth, shadow softness, bloom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CozyGrade {
    /// −1 (bare, cool) … 0 (neutral) … +1 (like home, warm).
    pub warmth: f32,
    /// Ambient lift (softer shadows) multiplier.
    pub lift: f32,
    /// Lamp intensity multiplier.
    pub light_gain: f32,
    /// Bloom multiplier.
    pub bloom: f32,
}

impl CozyGrade {
    pub fn from_coziness(coziness: f32) -> CozyGrade {
        let z = ((coziness.clamp(0.0, 1.0) - 0.5) * 2.0).clamp(-1.0, 1.0);
        CozyGrade {
            warmth: z,
            lift: 1.0 + 0.1 * z,
            light_gain: 1.0 + 0.1 * z,
            bloom: (1.0 + 0.9 * z).max(0.3),
        }
    }

    /// The darkness colour graded: warmer and a little lighter when cozy.
    pub fn ambient(&self, a: Color) -> Color {
        let z = self.warmth;
        let warm = if z >= 0.0 {
            Color::new(a.r * 1.18, a.g * 1.05, a.b * 0.94, 1.0)
        } else {
            Color::new(a.r * 0.9, a.g * 0.95, a.b * 1.05, 1.0)
        };
        let m = mix(a, warm, z.abs() * 0.6);
        Color::new(
            (m.r * self.lift).min(1.0),
            (m.g * self.lift).min(1.0),
            (m.b * self.lift).min(1.0),
            1.0,
        )
    }

    /// A light's colour graded: warm lamps get warmer when cozy (cool lights untouched).
    pub fn light_color(&self, col: Color) -> Color {
        if self.warmth > 0.0 && col.r > col.b {
            mix(col, c::AMBER_DEEP, 0.3 * self.warmth)
        } else if self.warmth < 0.0 && col.r > col.b {
            mix(col, Color::from_hex(0xf3ecff), 0.25 * -self.warmth)
        } else {
            col
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coziness_is_neutral_in_the_middle() {
        let g = CozyGrade::from_coziness(0.5);
        let a = ambient_for(0.4);
        assert_eq!(g.ambient(a), a);
        assert_eq!(g.light_color(c::AMBER), c::AMBER);
        let warm = CozyGrade::from_coziness(1.0);
        let lum = |c: Color| c.r + c.g + c.b;
        assert!(lum(warm.ambient(a)) > lum(a), "softer shadows");
        assert!(warm.ambient(a).r / warm.ambient(a).b > a.r / a.b, "warmer");
        assert!(warm.bloom > g.bloom && CozyGrade::from_coziness(0.0).bloom < g.bloom);
        // cool lights (windows, screens) keep their colour
        assert_eq!(warm.light_color(c::INDIGO_GLOW), c::INDIGO_GLOW);
    }

    #[test]
    fn night_is_darkest_in_the_middle() {
        let lum = |c: Color| c.r + c.g + c.b;
        let dusk = lum(ambient_for(0.0));
        let deep = lum(ambient_for(0.55));
        let dawn = lum(ambient_for(1.0));
        assert!(deep < dusk && deep < dawn);
        assert!(lum(ambient_blackout()) < deep);
        // pre-dawn bluer, dusk more violet
        let d = ambient_for(1.0);
        assert!(d.b > d.r);
        let v = ambient_for(0.0);
        assert!(v.r > v.g);
    }
}
